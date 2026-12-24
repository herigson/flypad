//! What `Controller` needs from the HID channel. In real life it is [`Dev`]; in the tests, a fake
//! controller that loses packets and drops halfway, to exercise saving without risking the device.

use anyhow::Result;
use fd_hid::Dev;
use fd_proto::frame::{Ack, Packet};
use std::time::Duration;

pub trait Transport {
    /// Sends and waits for an ack of the same command that `accept` approves.
    fn request(&self, p: Packet, timeout: Duration, accept: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>>;
    /// Sends and hands each ack of the same command to `done`, until it returns `true`.
    fn collect(&self, p: Packet, done: &mut dyn FnMut(&Ack) -> bool) -> Result<()>;
    /// Sends without waiting for a reply (commands the controller doesn't acknowledge).
    fn send(&self, p: Packet) -> Result<()>;
    /// The next packet to arrive, sending nothing. `None` on timeout.
    fn read(&self, timeout: Duration) -> Result<Option<Vec<u8>>>;
}

/// Borrowed: whoever already has the connection open uses a `Controller` in passing.
impl<T: Transport> Transport for &T {
    fn request(&self, p: Packet, timeout: Duration, accept: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>> {
        (**self).request(p, timeout, accept)
    }

    fn collect(&self, p: Packet, done: &mut dyn FnMut(&Ack) -> bool) -> Result<()> {
        (**self).collect(p, done)
    }

    fn send(&self, p: Packet) -> Result<()> {
        (**self).send(p)
    }

    fn read(&self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        (**self).read(timeout)
    }
}

impl Transport for Dev {
    fn request(&self, p: Packet, timeout: Duration, accept: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>> {
        self.request_with_timeout(p, timeout, accept)
    }

    fn collect(&self, p: Packet, done: &mut dyn FnMut(&Ack) -> bool) -> Result<()> {
        self.request_until(p, |a| done(a).then_some(()))
    }

    fn send(&self, p: Packet) -> Result<()> {
        Dev::send(self, p)
    }

    fn read(&self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        Dev::read(self, timeout)
    }
}
