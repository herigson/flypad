//! Virtual DualSense through the `flydigimapclient.dll` that Flydigi's app installs in
//! `C:\Program Files\Flydigi Space Station\driver\`.
//!
//! The DLL is a modified ViGEm client that talks to the "GeniTech Virtual Gamepad
//! Device" driver (`hidvirtualdriver.sys`). None of it comes with FlyPad: this only works if
//! Flydigi's app is installed. The functions used here:
//!
//! ```c
//! BOOL  InstallViGem(LPCSTR infPath, LPCSTR sysPath);   // makes sure of driver + connection
//! void* GenerateXgipGamePad(void);                      // creates the virtual DualSense
//! void  DestroyXgipGamePad(void* pad);
//! BOOL  RegisterDs4GetDataCb(void* pad, OutputCallback cb, UINT user);
//! void  UnRegisterDs4GetDataCb(void* pad);
//! BOOL  SendReportData2Ds4GamePad(void* pad, BYTE lx, BYTE ly, BYTE rx, BYTE ry,
//!                                 BYTE lt, BYTE rt, BYTE b1, BYTE b2, BYTE special,
//!                                 const BYTE motion[12]);
//! ```
//!
//! All of the project's `unsafe` related to the DLL is in this file.

use anyhow::{bail, Context, Result};
use fd_proto::ds5::Ds5Input;
use libloading::Library;
use std::ffi::{c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;

pub const DEFAULT_DRIVER_DIR: &str = r"C:\Program Files\Flydigi Space Station\driver";

// Signatures of the DLL's functions. On x64, "stdcall" and "system" are the same convention.
type InstallViGemFn = unsafe extern "system" fn(*const i8, *const i8) -> i32;
type GenerateFn = unsafe extern "system" fn() -> *mut c_void;
type DestroyFn = unsafe extern "system" fn(*mut c_void);
type OutputCallback = unsafe extern "system" fn(*mut c_void, *mut c_void, *const u8, i32, i32) -> i32;
type RegisterFn = unsafe extern "system" fn(*mut c_void, OutputCallback, u32) -> i32;
type UnregisterFn = unsafe extern "system" fn(*mut c_void);
#[allow(clippy::type_complexity)]
type SendFn = unsafe extern "system" fn(*mut c_void, u8, u8, u8, u8, u8, u8, u8, u8, u8, *const u8) -> i32;
// `vigem_target_ds4_update_ex` (complete 63-byte report, with battery and touchpad) isn't used:
// when tested, Flydigi's driver took the call but ignored the contents.
// `fd-usbds5` is there for battery and haptics.

/// Where the DLL's callback delivers the output reports.
/// The callback gets no useful context, so the channel is global (there is only one virtual DS5 at a time).
static OUTPUT_SINK: Mutex<Option<Sender<Vec<u8>>>> = Mutex::new(None);

/// Called by the DLL, on one of its threads, whenever the game sends an output report.
unsafe extern "system" fn on_output_report(
    _client: *mut c_void,
    pad: *mut c_void,
    data: *const u8,
    len: i32,
    _user: i32,
) -> i32 {
    if pad.is_null() || data.is_null() || !(1..=64).contains(&len) {
        return 0;
    }
    // SAFETY: the DLL guarantees `len` valid bytes in `data` during the call; they are copied right away.
    let bytes = std::slice::from_raw_parts(data, len as usize).to_vec();
    if let Ok(guard) = OUTPUT_SINK.lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(bytes);
        }
    }
    1
}

/// Function pointers found in the DLL.
struct Api {
    destroy: DestroyFn,
    unregister: UnregisterFn,
    send: SendFn,
}

/// An active virtual DualSense. When it goes out of scope, the device is removed from the system.
pub struct VirtualDs5 {
    api: Api,
    pad: *mut c_void,
    // Keeps the DLL loaded while the pointers in `api` are in use.
    // It is last so that it is freed after the `Drop` below.
    _lib: Library,
}

impl VirtualDs5 {
    /// Loads the DLL from `driver_dir`, creates the virtual DualSense and returns the channel where
    /// the game's output reports arrive (rumble and trigger effects).
    pub fn create(driver_dir: &Path) -> Result<(Self, Receiver<Vec<u8>>)> {
        let dll = driver_dir.join("flydigimapclient.dll");
        let inf = driver_dir.join("hiddevicedriver.inf");
        let sys = driver_dir.join("hidvirtualdriver.sys");

        // SAFETY: loading a DLL runs its DllMain; this is the signed DLL of Flydigi's app.
        let lib = unsafe { Library::new(&dll) }.with_context(|| format!("loading {}", dll.display()))?;

        // SAFETY: the types below are those of the exported functions, described at the top of the file.
        let (install, generate, register, api) = unsafe {
            (
                *lib.get::<InstallViGemFn>(b"InstallViGem\0")?,
                *lib.get::<GenerateFn>(b"GenerateXgipGamePad\0")?,
                *lib.get::<RegisterFn>(b"RegisterDs4GetDataCb\0")?,
                Api {
                    destroy: *lib.get::<DestroyFn>(b"DestroyXgipGamePad\0")?,
                    unregister: *lib.get::<UnregisterFn>(b"UnRegisterDs4GetDataCb\0")?,
                    send: *lib.get::<SendFn>(b"SendReportData2Ds4GamePad\0")?,
                },
            )
        };

        // InstallViGem checks the driver and
        // prepares the connection to the virtual bus. The strings are ANSI.
        let inf_c = path_to_cstring(&inf)?;
        let sys_c = path_to_cstring(&sys)?;
        // SAFETY: zero-terminated strings, valid during the call.
        if unsafe { install(inf_c.as_ptr(), sys_c.as_ptr()) } == 0 {
            bail!("InstallViGem failed (is Flydigi's virtual driver there?)");
        }

        // SAFETY: no arguments; returns null on failure.
        let pad = unsafe { generate() };
        if pad.is_null() {
            bail!("GenerateXgipGamePad returned null: could not create the virtual DualSense");
        }

        let (tx, rx) = channel();
        *OUTPUT_SINK.lock().unwrap() = Some(tx);
        // SAFETY: `pad` is valid; the callback is a static function that lives as long as the program.
        if unsafe { register(pad, on_output_report, 0) } == 0 {
            // SAFETY: `pad` was created above and hasn't been destroyed.
            unsafe { (api.destroy)(pad) };
            *OUTPUT_SINK.lock().unwrap() = None;
            bail!("RegisterDs4GetDataCb failed");
        }

        Ok((VirtualDs5 { api, pad, _lib: lib }, rx))
    }

    /// Sends the controller's current state to the virtual DualSense.
    pub fn send(&self, i: &Ds5Input) -> Result<()> {
        // SAFETY: `pad` is valid while `self` exists; `motion` has the 12 bytes expected.
        let ok = unsafe {
            (self.api.send)(
                self.pad, i.lx, i.ly, i.rx, i.ry, i.lt, i.rt, i.buttons1, i.buttons2, i.special,
                i.motion.as_ptr(),
            )
        };
        if ok == 0 {
            bail!("SendReportData2Ds4GamePad failed");
        }
        Ok(())
    }
}

impl Drop for VirtualDs5 {
    fn drop(&mut self) {
        // SAFETY: `pad` was created in `create` and is destroyed exactly once, here.
        unsafe {
            (self.api.unregister)(self.pad);
            (self.api.destroy)(self.pad);
        }
        if let Ok(mut sink) = OUTPUT_SINK.lock() {
            *sink = None;
        }
    }
}

fn path_to_cstring(p: &Path) -> Result<CString> {
    let s = p.to_str().context("path with non-ASCII characters")?;
    Ok(CString::new(s)?)
}

/// The driver's usual folder, or the one the person gave.
pub fn driver_dir(custom: Option<PathBuf>) -> PathBuf {
    custom.unwrap_or_else(|| PathBuf::from(DEFAULT_DRIVER_DIR))
}
