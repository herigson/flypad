//! A fake controller for the tests: 4 permanent profiles, the working copy of the active one and the same
//! commands as the Apex 5 (0xA1–0xA9, docs/12-profile-format.md), with failures on demand.

use crate::Transport;
use anyhow::{bail, Result};
use fd_hid::HidError;
use fd_proto::frame::{Ack, Packet};
use fd_proto::profile::{light, write, PACKET_DATA};
use std::cell::{Cell, RefCell};
use std::time::Duration;

/// Packets of the profile; the light's come after, in the same block.
const PACKETS: usize = 42;

struct State {
    active: u8,
    permanent: Vec<Vec<u8>>,
    in_use: Vec<u8>,
    versions: [u16; 4],
    /// Start of the stretch being written (0xA4), in packets.
    run_start: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    /// The command doesn't arrive; the channel goes on.
    Lost,
    /// The command doesn't arrive and nothing else answers until `reconnect`.
    LinkDown,
    /// The command works, but the acknowledgment doesn't arrive.
    AckLost,
    /// The data arrives changed.
    Corrupted,
}

pub struct FakeController {
    state: RefCell<State>,
    /// (command, how many times until it fails, kind)
    fault: Cell<Option<(u8, usize, Fault)>>,
    down: Cell<bool>,
    device_type: Cell<u8>,
    raw_mode: Cell<bool>,
    /// Bits of the on/off settings; 8 is the screen animation, which comes in another byte.
    features: Cell<u16>,
    /// What was sent without waiting for a reply.
    sent: RefCell<Vec<Vec<u8>>>,
    /// Buttons of the next raw packets.
    input: RefCell<Vec<u32>>,
}

impl FakeController {
    pub fn new() -> FakeController {
        let block = |slot: u8| -> Vec<u8> {
            let mut b: Vec<u8> = (0..light::AREA.end).map(|i| (i % 251) as u8 ^ slot).collect();
            for key in 0..32 {
                write::set_key(&mut b, key, None);
            }
            write::set_data_version(&mut b, 0x1000 + slot as u16);
            b
        };
        let permanent: Vec<_> = (0..4).map(block).collect();
        let state = State { active: 0, in_use: permanent[0].clone(), permanent, versions: [0x1000, 0x1001, 0x1002, 0x1003], run_start: 0 };
        FakeController { state: RefCell::new(state), fault: Cell::new(None), down: Cell::new(false), device_type: Cell::new(136), raw_mode: Cell::new(false), features: Cell::new(0), sent: RefCell::default(), input: RefCell::default() }
    }

    pub fn permanent(&self, slot: u8) -> Vec<u8> {
        self.state.borrow().permanent[slot as usize].clone()
    }
    pub fn in_use(&self) -> Vec<u8> {
        self.state.borrow().in_use.clone()
    }
    pub fn set_in_use(&self, block: &[u8]) {
        self.state.borrow_mut().in_use = block.to_vec();
    }
    pub fn play(&self, buttons: &[u32]) {
        self.input.replace(buttons.iter().rev().copied().collect());
    }
    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.sent.borrow().clone()
    }
    pub fn raw_mode(&self) -> bool {
        self.raw_mode.get()
    }
    pub fn power_cycle(&self) {
        let mut s = self.state.borrow_mut();
        s.in_use = s.permanent[s.active as usize].clone();
    }
    /// Becomes a controller of another model.
    pub fn become_type(&self, device_type: u8) {
        self.device_type.set(device_type);
    }
    pub fn reconnect(&self) {
        self.down.set(false);
    }
    /// The `nth` command `cmd` is lost.
    pub fn fail_once(&self, cmd: u8, nth: usize) {
        self.fault.set(Some((cmd, nth, Fault::Lost)));
    }
    /// The connection drops at the `nth` command `cmd`.
    pub fn drop_link_after(&self, cmd: u8, nth: usize) {
        self.fault.set(Some((cmd, nth, Fault::LinkDown)));
    }
    pub fn lose_ack_once(&self, cmd: u8) {
        self.fault.set(Some((cmd, 1, Fault::AckLost)));
    }
    pub fn corrupt_once(&self, cmd: u8) {
        self.fault.set(Some((cmd, 1, Fault::Corrupted)));
    }

    fn take_fault(&self, cmd: u8) -> Option<Fault> {
        let (when, left, fault) = self.fault.get()?;
        if when != cmd {
            return None;
        }
        self.fault.set((left > 1).then_some((when, left - 1, fault)));
        (left == 1).then_some(fault)
    }

    /// Runs the command and returns the acks (without report ID).
    fn run(&self, p: &Packet) -> Result<Vec<Vec<u8>>> {
        let fault = self.take_fault(p.cmd);
        if fault == Some(Fault::LinkDown) {
            self.down.set(true);
        }
        if self.down.get() || fault == Some(Fault::Lost) {
            bail!("no reply to command 0x{:02X}", p.cmd);
        }
        let mut s = self.state.borrow_mut();
        let payload = &p.bytes[5..];
        let mut acks = vec![vec![0x5A, 0xA5, p.cmd, 1, 0, 0]];
        match p.cmd {
            0x01 => {
                let mut a = vec![0; 31];
                a[..7].copy_from_slice(&[0x5A, 0xA5, 0x01, 1, 0, self.device_type.get(), 1]);
                acks = vec![a];
            }
            0xA1 => {
                let mut a = vec![0x5A, 0xA5, 0xA1, 1, 0, s.active];
                a.extend(s.versions.iter().flat_map(|v| v.to_le_bytes()));
                a.push(0);
                acks = vec![a];
            }
            0xA2 => {
                s.active = payload[0];
                s.in_use = s.permanent[s.active as usize].clone();
            }
            0xA3 => {
                // As on the Apex 5: reading a profile makes it active.
                if payload[0] != s.active {
                    s.active = payload[0];
                    s.in_use = s.permanent[s.active as usize].clone();
                }
                acks = answer(0xA3, s.active, &s.in_use[..light::AREA.start]);
            }
            0xA7 => acks = answer(0xA7, s.active, &s.in_use[light::AREA]),
            0xA4 => s.run_start = payload[1] as usize,
            0xA8 => s.run_start = PACKETS + payload[1] as usize,
            0xA5 | 0xA9 => {
                let at = (s.run_start + payload[0] as usize) * PACKET_DATA;
                s.in_use[at..at + PACKET_DATA].copy_from_slice(&payload[1..1 + PACKET_DATA]);
                if fault == Some(Fault::Corrupted) {
                    s.in_use[at] ^= 0x55;
                }
            }
            0xA6 => {
                let version = u16::from_le_bytes([payload[0], payload[1]]);
                let active = s.active as usize;
                s.versions[active] = version;
                write::set_data_version(&mut s.in_use, version);
                s.permanent[active] = s.in_use.clone();
            }
            0x03 => acks = vec![vec![0x5A, 0xA5, 0x03, 0x0B, 0, 0xFF, self.features.get() as u8, 3, (self.features.get() >> 8) as u8, 15, 0, 2, 17]],
            0x13 => {
                let bit = 1 << (payload[0] - 1);
                self.features.set(if payload[1] == 1 { self.features.get() | bit } else { self.features.get() & !bit });
                acks[0][5] = payload[0];
                // The screen's aren't acknowledged.
                if payload[0] >= 8 {
                    acks.clear();
                }
            }
            0x11 => self.raw_mode.set(payload[1] == 1),
            other => bail!("command 0x{other:02X} is not simulated"),
        }
        if fault == Some(Fault::AckLost) {
            bail!("no reply to command 0x{:02X}", p.cmd);
        }
        Ok(acks)
    }
}

impl Transport for FakeController {
    fn request(&self, p: Packet, _: Duration, accept: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>> {
        for data in self.run(&p)? {
            if accept(&Ack { data: &data }) {
                return Ok(data);
            }
        }
        bail!(HidError::NoReply(p.cmd))
    }

    fn collect(&self, p: Packet, done: &mut dyn FnMut(&Ack) -> bool) -> Result<()> {
        for data in self.run(&p)? {
            if done(&Ack { data: &data }) {
                return Ok(());
            }
        }
        bail!("incomplete reply to 0x{:02X}", p.cmd)
    }

    fn send(&self, p: Packet) -> Result<()> {
        self.sent.borrow_mut().push(p.bytes);
        Ok(())
    }

    fn read(&self, _: Duration) -> Result<Option<Vec<u8>>> {
        let Some(buttons) = self.input.borrow_mut().pop().filter(|_| self.raw_mode.get()) else { return Ok(None) };
        let mut packet = vec![0u8; 31];
        packet[..3].copy_from_slice(&[0x5A, 0xA5, 0xEF]);
        packet[11..15].copy_from_slice(&buttons.to_le_bytes());
        Ok(Some(packet))
    }
}

/// A block in packets of 20 bytes.
fn answer(cmd: u8, slot: u8, block: &[u8]) -> Vec<Vec<u8>> {
    let packets = block.chunks(PACKET_DATA);
    let total = packets.len() as u8;
    packets.enumerate().map(|(i, data)| [&[0x5A, 0xA5, cmd, total, i as u8, slot], data].concat()).collect()
}
