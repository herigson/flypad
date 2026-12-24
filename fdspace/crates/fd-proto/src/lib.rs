//! HID protocol of Flydigi devices (Apex 5 / k5 controller and CD2 dock). What belongs to each
//! controller is in [`model`].
//!
//! Everything here is pure (no I/O): it builds packets and interprets replies.
//! The protocol is described in `docs/03-hid-protocol.md`.

pub mod controller;
pub mod device;
pub mod ds5;
pub mod dock;
pub mod frame;
pub mod input;
pub mod model;
pub mod profile;
pub mod remap;
pub mod screen;
pub mod settings;

pub use frame::{Ack, Packet};

/// Color of an LED.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// The color on the way to `other`: 0 = this one, 1 = the other.
    pub fn toward(self, other: Rgb, part: f32) -> Rgb {
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * part).round() as u8;
        Rgb(mix(self.0, other.0), mix(self.1, other.1), mix(self.2, other.2))
    }
}
