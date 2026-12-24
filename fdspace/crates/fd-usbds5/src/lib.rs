//! **Complete** virtual DualSense (HID + 4-channel audio) through usbip-win2.
//!
//! Unlike `fd-vds5` (Flydigi's driver, only 21 bytes of input), here the program itself
//! plays the part of the USB controller: Windows loads its normal HID and audio drivers and games
//! see a wired DualSense, with battery, touchpad and the "sound card" where the **haptics**
//! arrive. Needs the usbip-win2 0.9.8.1 driver installed (docs/10-virtual-dualsense.md).
//!
//! | Module | Job |
//! |---|---|
//! | `wire` | USB/IP protocol (bytes) |
//! | `descriptors` | The DualSense's USB identity |
//! | `features` | Neutral feature reports (calibration, pairing, firmware) |
//! | `server` | Server: handshake, URBs, isochronous clock |
//! | `haptics` | Strength of the actuators in the game's audio |
//! | `audio_default` | Puts back Windows' default sound device, which it changes to the "controller" |
//! | `vhci`, `timer`, `audio_default` | The only ones with `unsafe`: usbip-win2 driver, timer and audio COM |
//!
//! Based on DSZ (github.com/MaximumFreak/dsz), MIT license.

mod audio_default;
mod descriptors;
mod features;
mod haptics;
mod server;
mod timer;
mod vhci;
mod wire;

pub use descriptors::Layout;
pub use features::is_virtual_pairing_report;
pub use haptics::HapticsMeter;

use server::Shared;
use std::io;
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// Size of the DualSense's USB input report, with the report ID 0x01.
pub const INPUT_REPORT_LEN: usize = 64;

/// Id of Windows' default sound device (for diagnosis).
pub fn default_playback_device() -> Option<String> {
    audio_default::default_playback()
}

/// Is the usbip-win2 driver installed?
pub fn available() -> bool {
    vhci::available()
}

/// A virtual DualSense connected to Windows. It is unplugged when it goes out of scope.
pub struct VirtualDualSense {
    shared: Arc<Shared>,
    addr: std::net::SocketAddr,
    hub_port: i32,
    threads: Vec<JoinHandle<()>>,
    _timer: timer::OneMillisecond,
}

impl VirtualDualSense {
    /// Creates the device and returns the channel where the game's output reports arrive
    /// (report `0x02`: adaptive triggers, rumble, LEDs).
    ///
    /// `layout`: [`Layout::Full`] (with the haptics sound card) or [`Layout::HidOnly`].
    pub fn create(layout: Layout) -> io::Result<(Self, Receiver<Vec<u8>>)> {
        if !vhci::available() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "usbip-win2 is not installed"));
        }
        let timer = timer::OneMillisecond::new();
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let (tx, rx) = channel();
        let shared = Arc::new(Shared::new("1-1".into(), 1, layout, tx));

        let mut threads = Vec::new();
        {
            let s = shared.clone();
            threads.push(std::thread::Builder::new().name("ds5-usbip-serve".into()).spawn(move || server::serve(&s, listener))?);
            let s = shared.clone();
            threads.push(std::thread::Builder::new().name("ds5-usbip-clock".into()).spawn(move || server::clock(&s))?);
        }
        let mut pad = VirtualDualSense { shared, addr, hub_port: 0, threads, _timer: timer };
        // Windows will make the "controller" the default sound device: remember the current one to put it back.
        let saved_audio = (layout == Layout::Full).then(audio_default::SavedDefaults::read);
        // Blocks until the driver connects to the server and imports the device.
        pad.hub_port = vhci::plug_in(&pad.shared.busid, addr.port())?;
        if let Some(saved) = saved_audio {
            saved.restore_for_a_while();
        }
        Ok((pad, rx))
    }

    /// Sends the complete input report (64 bytes, starting with `0x01`).
    pub fn set_input(&self, report: &[u8; INPUT_REPORT_LEN]) {
        self.shared.set_input(report);
    }

    /// Meter of the haptics the game plays on the actuators.
    pub fn haptics(&self) -> Arc<HapticsMeter> {
        self.shared.haptics.clone()
    }

    /// Does Windows still have the device (the USB/IP connection didn't drop)?
    pub fn alive(&self) -> bool {
        !self.shared.ended.load(Ordering::Acquire)
    }
}

impl Drop for VirtualDualSense {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if self.hub_port > 0 {
            if let Err(e) = vhci::plug_out(self.hub_port) {
                eprintln!("[virtual ds5] could not unplug: {e}");
            }
        }
        if let Some(c) = self.shared.conn.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = c.w.shutdown(Shutdown::Both);
        }
        // wakes the thread that is waiting in accept()
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
