//! Which virtual DualSense the mode uses. The rest of the engine only sees [`VirtualPad`].
//!
//! - **usbip** (the default when usbip-win2 is installed): `fd-usbds5`, a complete DualSense,
//!   with real battery, touchpad and the sound card where the **haptics** arrive.
//! - **flydigi**: `fd-vds5`, the virtual driver of Flydigi's app. Only buttons/sticks/motion; the game
//!   sees the battery at 5% and there are no haptics. Kept as an alternative.

use anyhow::{bail, Result};
use fd_proto::ds5::{usb_input_report, Battery, Ds5Input};
use fd_usbds5::{HapticsMeter, Layout, VirtualDualSense};
use fd_vds5::VirtualDs5;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// usbip if its driver is installed, otherwise flydigi
    Auto,
    Usbip,
    Flydigi,
}

/// The virtual DualSense in use, by what it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    /// Complete usbip-win2: battery and haptics.
    UsbipFull,
    /// usbip-win2 without the sound card: no haptics.
    UsbipNoAudio,
    /// Flydigi's driver: no battery, no haptics.
    Flydigi,
}

enum Kind {
    Usbip { pad: VirtualDualSense, sequence: u8, started: Instant, battery: Battery, audio: bool },
    Flydigi(VirtualDs5),
}

pub struct VirtualPad {
    kind: Kind,
}

impl VirtualPad {
    /// Creates the virtual DualSense and returns the channel with the game's output reports.
    /// `audio`: with usbip, include the sound card (haptics). Without it, the device is HID only.
    pub fn create(
        backend: Backend,
        flydigi_driver_dir: &Path,
        battery: Battery,
        audio: bool,
    ) -> Result<(VirtualPad, Receiver<Vec<u8>>)> {
        let use_usbip = match backend {
            Backend::Auto => fd_usbds5::available(),
            Backend::Usbip => {
                if !fd_usbds5::available() {
                    bail!(crate::DsError::UsbipMissing);
                }
                true
            }
            Backend::Flydigi => false,
        };
        if use_usbip {
            let layout = if audio { Layout::Full } else { Layout::HidOnly };
            let (pad, outputs) = VirtualDualSense::create(layout)?;
            let kind = Kind::Usbip { pad, sequence: 0, started: Instant::now(), battery, audio };
            Ok((VirtualPad { kind }, outputs))
        } else {
            let (pad, outputs) = VirtualDs5::create(flydigi_driver_dir)?;
            Ok((VirtualPad { kind: Kind::Flydigi(pad) }, outputs))
        }
    }

    pub fn kind(&self) -> PadKind {
        match self.kind {
            Kind::Usbip { audio: true, .. } => PadKind::UsbipFull,
            Kind::Usbip { audio: false, .. } => PadKind::UsbipNoAudio,
            Kind::Flydigi(_) => PadKind::Flydigi,
        }
    }

    /// Sends the controller's current state.
    pub fn send(&mut self, input: &Ds5Input) -> Result<()> {
        match &mut self.kind {
            Kind::Usbip { pad, sequence, started, battery, .. } => {
                *sequence = sequence.wrapping_add(1);
                // sensor timestamp in units of 1/3 µs (what games expect)
                let timestamp = (started.elapsed().as_micros() as u64 * 3) as u32;
                pad.set_input(&usb_input_report(input, *sequence, timestamp, *battery));
                Ok(())
            }
            Kind::Flydigi(pad) => pad.send(input),
        }
    }

    /// Haptics meter (only with the usbip backend).
    pub fn haptics(&self) -> Option<Arc<HapticsMeter>> {
        match &self.kind {
            Kind::Usbip { pad, audio: true, .. } => Some(pad.haptics()),
            Kind::Usbip { audio: false, .. } => None,
            Kind::Flydigi(_) => None,
        }
    }
}
