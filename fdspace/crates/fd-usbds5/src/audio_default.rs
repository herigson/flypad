//! Keeps the person's default sound device when the virtual DualSense appears.
//!
//! When a DualSense (real or virtual) is connected, Windows makes it the default device for
//! playback and recording. With the virtual one, the game's sound would go to the "controller" and be
//! lost. So we remember the defaults before plugging in and put them back if Windows changes them.
//!
//! Reads with Core Audio (`IMMDeviceEnumerator`, documented) and puts back with `IPolicyConfig`, the
//! interface (undocumented, but stable for years) that the Sound panel itself uses.
//! Both are called through the raw vtable. Based on DSZ (`virt/audio_default.rs`, MIT license).

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

const CLSID_MM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const IID_IMM_DEVICE_ENUMERATOR: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870AF99C_171D_4F9E_AF0D_E63DF40C2BC9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xF8679F50_850A_41CF_9C72_430F290290C8);

/// (flow, role): playback/recording × console/multimedia/communications.
const SLOTS: [(i32, i32); 6] = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2)];

/// How long to watch after plugging in. Measured by DSZ: Windows changes the six defaults
/// less than 0.1 s after the controller's sound card becomes active, which takes ~1-2 s.
const WATCH: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(100);

/// The default sound devices at the moment they were read.
pub(crate) struct SavedDefaults(Vec<Option<String>>);

impl SavedDefaults {
    pub fn read() -> SavedDefaults {
        let ids = match Com::create(&CLSID_MM_DEVICE_ENUMERATOR, &IID_IMM_DEVICE_ENUMERATOR) {
            Some(en) => SLOTS.iter().map(|&(flow, role)| default_id(&en, flow, role)).collect(),
            None => vec![None; SLOTS.len()],
        };
        SavedDefaults(ids)
    }

    /// Watches for a few seconds and puts back each default that Windows changes.
    /// Runs on its own thread and ends by itself.
    pub fn restore_for_a_while(self) {
        let _ = std::thread::Builder::new().name("ds5-audio-default".into()).spawn(move || {
            let end = Instant::now() + WATCH;
            while Instant::now() < end {
                let restored = self.restore_changed();
                if restored > 0 {
                    eprintln!("[virtual ds5] Windows made the controller the default sound device; put back ({restored} setting(s))");
                }
                std::thread::sleep(POLL);
            }
        });
    }

    /// Puts back the defaults that changed. Returns how many were put back.
    fn restore_changed(&self) -> usize {
        let Some(en) = Com::create(&CLSID_MM_DEVICE_ENUMERATOR, &IID_IMM_DEVICE_ENUMERATOR) else { return 0 };
        let mut n = 0;
        for (&(flow, role), saved) in SLOTS.iter().zip(&self.0) {
            let Some(saved) = saved else { continue };
            if default_id(&en, flow, role).as_ref() != Some(saved) && set_default(saved, role) {
                n += 1;
            }
        }
        n
    }
}

/// A COM interface pointer, released (`Release`) when it goes out of scope.
struct Com(*mut c_void);

impl Com {
    fn create(clsid: &GUID, iid: &GUID) -> Option<Com> {
        // SAFETY: initializing COM again on the same thread is allowed (returns S_FALSE);
        // `p` is only used if the creation succeeded.
        unsafe {
            CoInitializeEx(null(), COINIT_MULTITHREADED as u32);
            let mut p = null_mut();
            let hr = CoCreateInstance(clsid, null_mut(), CLSCTX_ALL, iid, &mut p);
            (hr >= 0 && !p.is_null()).then_some(Com(p))
        }
    }

    /// Method number `index` of the vtable.
    ///
    /// SAFETY: the caller guarantees the index and the signature `T` of the interface.
    unsafe fn method<T: Copy>(&self, index: usize) -> T {
        let vtbl = *(self.0 as *const *const usize);
        std::mem::transmute_copy(&*vtbl.add(index))
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: IUnknown::Release is always method 2.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
            release(self.0);
        }
    }
}

/// Id of the default device for (flow, role).
fn default_id(enumerator: &Com, flow: i32, role: i32) -> Option<String> {
    // SAFETY: IMMDeviceEnumerator::GetDefaultAudioEndpoint is method 4 and IMMDevice::GetId is 5;
    // the returned string is freed with CoTaskMemFree.
    unsafe {
        let get_default: unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32 = enumerator.method(4);
        let mut device = null_mut();
        if get_default(enumerator.0, flow, role, &mut device) < 0 || device.is_null() {
            return None;
        }
        let device = Com(device);
        let get_id: unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32 = device.method(5);
        let mut id = null_mut();
        if get_id(device.0, &mut id) < 0 || id.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| *id.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(id, len));
        CoTaskMemFree(id as *const c_void);
        Some(s)
    }
}

/// Makes `id` the default for `role`.
fn set_default(id: &str, role: i32) -> bool {
    let Some(policy) = Com::create(&CLSID_POLICY_CONFIG, &IID_IPOLICY_CONFIG) else { return false };
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    // SAFETY: IPolicyConfig::SetDefaultEndpoint is method 13; `wide` lives for the whole call.
    unsafe {
        let set: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 = policy.method(13);
        set(policy.0, wide.as_ptr(), role) >= 0
    }
}

/// Id of the default playback device ("console" role), for diagnosis.
pub(crate) fn default_playback() -> Option<String> {
    let en = Com::create(&CLSID_MM_DEVICE_ENUMERATOR, &IID_IMM_DEVICE_ENUMERATOR)?;
    default_id(&en, 0, 0)
}
