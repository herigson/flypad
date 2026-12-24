//! HID transport for Flydigi devices.
//!
//! - [`find_all`]: finds the configuration interfaces (controller and dock) among all HIDs.
//! - [`Dev`]: opens one of them, finds its report IDs and does sending, reading and request/ack
//!   (500 ms x 3 attempts).

mod error;

pub use error::HidError;

use anyhow::{bail, Context, Result};
use fd_proto::device::{classify, report_ids, DeviceKind};
use fd_proto::frame::{hex, strip_report_id, Ack, Packet};
use hidapi::{DeviceInfo, HidApi, HidDevice};
use std::time::{Duration, Instant};

pub struct Found {
    pub kind: DeviceKind,
    pub info: DeviceInfo,
}

/// Every Flydigi interface recognized. For the dock, prefers the vendor interface (usage page >= 0xFF00).
pub fn find_all(api: &HidApi) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    for info in api.device_list() {
        let Some(kind) = classify(info.vendor_id(), info.product_id(), info.usage_page()) else { continue };
        if kind == DeviceKind::Dock {
            if let Some(prev) = out.iter_mut().find(|f| f.kind == DeviceKind::Dock && f.info.product_id() == info.product_id()) {
                if info.usage_page() >= 0xFF00 && prev.info.usage_page() < 0xFF00 {
                    prev.info = info.clone();
                }
                continue;
            }
        }
        out.push(Found { kind, info: info.clone() });
    }
    out
}

pub struct Dev {
    pub dev: HidDevice,
    pub in_rid: Option<u8>,
    pub out_rid: u8,
    pub verbose: bool,
}

impl Dev {
    pub fn open(api: &HidApi, kind: DeviceKind, verbose: bool) -> Result<Self> {
        let found = find_all(api)
            .into_iter()
            .find(|f| f.kind == kind)
            .ok_or(HidError::NotFound(kind))?;
        let dev = found
            .info
            .open_device(api)
            .with_context(|| format!("opening {:?}", found.info.path()))?;
        let mut desc = [0u8; 4096];
        let ids = match dev.get_report_descriptor(&mut desc) {
            Ok(n) => report_ids(&desc[..n]),
            Err(e) => {
                if verbose {
                    eprintln!("warning: could not read the report descriptor ({e}); using report ID 0");
                }
                vec![]
            }
        };
        let in_rid = ids.first().copied();
        let out_rid = ids.last().copied().unwrap_or(0);
        if verbose {
            eprintln!("[{kind:?}] report IDs in the descriptor: {ids:?} -> in={in_rid:?} out={out_rid}");
        }
        Ok(Dev { dev, in_rid, out_rid, verbose })
    }

    pub fn send(&self, p: Packet) -> Result<()> {
        let p = p.with_report_id(self.out_rid);
        if self.verbose {
            eprintln!(">> {}", hex(&p.bytes));
        }
        self.dev.write(&p.bytes).with_context(|| format!("hid_write cmd 0x{:02X}", p.cmd))?;
        Ok(())
    }

    /// Writes a report that is already complete (with the report ID in byte 0), without Flydigi's framing.
    /// Used for the real DualSense.
    pub fn write_report(&self, report: &[u8]) -> Result<()> {
        if self.verbose {
            eprintln!(">> {}", hex(report));
        }
        self.dev.write(report).context("hid_write")?;
        Ok(())
    }

    /// Reads a report (without report ID). `None` on timeout.
    pub fn read(&self, timeout: Duration) -> Result<Option<Vec<u8>>> {
        let mut buf = [0u8; 65];
        let n = self.dev.read_timeout(&mut buf, timeout.as_millis() as i32)?;
        if n == 0 {
            return Ok(None);
        }
        Ok(Some(strip_report_id(&buf[..n], self.in_rid).to_vec()))
    }

    /// Sends and waits for an ack with the same cmd that `accept` approves. 500 ms x 3 attempts.
    pub fn request(&self, p: Packet, accept: impl Fn(&Ack) -> bool) -> Result<Vec<u8>> {
        self.request_with_timeout(p, Duration::from_millis(500), accept)
    }

    /// Like `request`, with another wait per attempt (e.g. storing a profile, 10 s).
    pub fn request_with_timeout(&self, p: Packet, timeout: Duration, accept: impl Fn(&Ack) -> bool) -> Result<Vec<u8>> {
        let cmd = p.cmd;
        for attempt in 1..=3 {
            self.send(p.clone())?;
            let deadline = Instant::now() + timeout;
            while let Some(left) = deadline.checked_duration_since(Instant::now()) {
                let Some(data) = self.read(left)? else { break };
                if self.verbose {
                    eprintln!("   received: {}", hex(&data));
                }
                if let Some(ack) = Ack::parse(&data) {
                    if ack.cmd() == cmd && accept(&ack) {
                        if self.verbose {
                            eprintln!("<< {}", hex(&data));
                        }
                        return Ok(data);
                    }
                }
            }
            if self.verbose {
                eprintln!("no ack for 0x{cmd:02X} (attempt {attempt}/3)");
            }
        }
        bail!(HidError::NoReply(cmd))
    }

    /// For replies in several packets (e.g. reading a profile, 0xA3): sends the command and
    /// hands `collect` each ack with the same cmd, until it returns `Some`. If 500 ms go by
    /// without a new packet, sends it again from the start (up to 3 times).
    pub fn request_until<T>(&self, p: Packet, mut collect: impl FnMut(&Ack) -> Option<T>) -> Result<T> {
        let cmd = p.cmd;
        for attempt in 1..=3 {
            self.send(p.clone())?;
            // The 500 ms count from the last useful packet (other packets don't extend the wait).
            let mut last_useful = Instant::now();
            while let Some(left) = (last_useful + Duration::from_millis(500)).checked_duration_since(Instant::now()) {
                let Some(data) = self.read(left)? else { break };
                let Some(ack) = Ack::parse(&data) else { continue };
                if ack.cmd() != cmd {
                    continue;
                }
                last_useful = Instant::now();
                if self.verbose {
                    eprintln!("<< {}", hex(&data));
                }
                if let Some(done) = collect(&ack) {
                    return Ok(done);
                }
            }
            if self.verbose {
                eprintln!("incomplete reply to 0x{cmd:02X} (attempt {attempt}/3)");
            }
        }
        bail!(HidError::Incomplete(cmd))
    }
}
