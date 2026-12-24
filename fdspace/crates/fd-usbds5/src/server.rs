//! USB/IP server: the program *is* the DualSense. The usbip-win2 driver connects over TCP on
//! `127.0.0.1`, imports the device and sends each USB request (URB); we answer the way a
//! wired DualSense would.
//!
//! ```text
//! game ─ HID / audio ─▶ usbip-win2 ─ TCP ─▶ session(): reads URBs ─▶ submit()
//!                                                │ EP0: control()   (descriptors, feature reports, audio)
//!                                                │ EP3: output 0x02 ─▶ output channel (triggers, rumble)
//!                                                │ EP1: ISO audio   ─▶ HapticsMeter + IsoClock
//!   ◀── input report 0x01 ── set_input() / clock() (every 8 ms) ◀── EP4
//!   ◀── completion of the ISO packets at the end of each 1 ms window ── clock()
//! ```
//!
//! Timing as in a real USB host controller: isochronous URBs take consecutive 1 ms
//! windows on an absolute clock and are only completed when their window ends; that way
//! Windows' audio engine runs in real time.
//!
//! Ported from DSZ (github.com/MaximumFreak/dsz, `virt/usbip/mod.rs`, MIT license), only with
//! what a DualSense needs.

use crate::descriptors as d;
use crate::features;
use crate::haptics::HapticsMeter;
use crate::wire::{self, Command, Submit};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const MS: Duration = Duration::from_millis(1);
/// How long an isochronous queue may stay empty and still have its time caught up.
const MAKE_UP: Duration = Duration::from_millis(250);
/// A DualSense sends input all the time; the last report is sent again every 8 ms.
const INPUT_KEEPALIVE: Duration = Duration::from_millis(8);

/// A mutex that stays usable if a thread panics while holding it.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Input report at rest: sticks at the center, nothing pressed, no finger on the touchpad.
pub(crate) fn idle_input() -> [u8; 64] {
    let mut r = [0u8; 64];
    r[0] = 0x01;
    r[1..5].copy_from_slice(&[0x80; 4]);
    r[8] = 0x08; // hat released
    r[33] = 0x80; // bit 7 = no touch (finger 1)
    r[37] = 0x80; // finger 2
    r[53] = 0x0A; // battery at 100%, until the first real input
    r[54] = 0x18; // on USB (data + power)
    r
}

// ------------------------------------------------------------------ shared state

/// Control state of the device (what the host configured).
struct Ctl {
    /// Alternate setting of each interface (1 = streaming audio).
    alt: [u8; 4],
    hid_idle: u8,
    speaker_mute: bool,
    speaker_volume: i16,
    mic_mute: bool,
    mic_volume: i16,
    /// How many times each feature report was asked for ([id][0] GET, [id][1] SET), for the log.
    feature_counts: [[u32; 2]; 256],
}

const SPEAKER_VOL: (i16, i16, i16) = (-100 * 256, 0, 256); // minimum, maximum, resolution
const MIC_VOL: (i16, i16, i16) = (0, 48 * 256, 0x7A);

pub(crate) struct Shared {
    pub stop: AtomicBool,
    /// The connection with the driver ended (the device is gone from Windows).
    pub ended: AtomicBool,
    serving: AtomicBool,
    pub conn: Mutex<Option<Conn>>,
    input: Mutex<[u8; 64]>,
    /// There is new input that no input URB has taken yet.
    fresh: AtomicBool,
    ctl: Mutex<Ctl>,
    output: Mutex<Sender<Vec<u8>>>,
    pub haptics: Arc<HapticsMeter>,
    epoch: Instant,
    pub busid: String,
    devnum: u32,
    /// With or without the audio functions.
    layout: d::Layout,
}

impl Shared {
    pub fn new(busid: String, devnum: u32, layout: d::Layout, output: Sender<Vec<u8>>) -> Shared {
        Shared {
            stop: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            serving: AtomicBool::new(false),
            conn: Mutex::new(None),
            input: Mutex::new(idle_input()),
            fresh: AtomicBool::new(false),
            ctl: Mutex::new(Ctl {
                alt: [0; 4],
                hid_idle: 0,
                speaker_mute: false,
                speaker_volume: SPEAKER_VOL.1,
                mic_mute: false,
                mic_volume: MIC_VOL.1,
                feature_counts: [[0; 2]; 256],
            }),
            output: Mutex::new(output),
            haptics: Arc::new(HapticsMeter::default()),
            epoch: Instant::now(),
            busid,
            devnum,
            layout,
        }
    }

    /// A new input report: delivered now if the host is waiting for one, otherwise kept.
    pub fn set_input(&self, report: &[u8; 64]) {
        *lock(&self.input) = *report;
        let mut g = lock(&self.conn);
        if let Some(c) = g.as_mut() {
            if let Some(seq) = c.int_in.pop_front() {
                c.complete_input(seq, report);
                return;
            }
        }
        self.fresh.store(true, Ordering::Release);
    }

    fn input_now(&self) -> [u8; 64] {
        *lock(&self.input)
    }

    fn send_output(&self, data: &[u8]) {
        let _ = lock(&self.output).send(data.to_vec());
    }
}

// ------------------------------------------------------------------ isochronous clock

/// An isochronous URB waiting for the end of its time window.
struct IsoJob {
    seq: u32,
    lens: Vec<u32>,
    offsets: Vec<u32>,
    due: Instant,
    frame: u32,
}

/// Queue of an endpoint's isochronous URBs, in consecutive 1 ms windows.
#[derive(Default)]
struct IsoClock {
    q: VecDeque<IsoJob>,
    /// End of the last window reserved.
    cursor: Option<Instant>,
}

impl IsoClock {
    /// Reserves the next window for `lens.len()` packets of 1 ms.
    fn admit(&mut self, seq: u32, lens: Vec<u32>, offsets: Vec<u32>, now: Instant, epoch: Instant) {
        let start = match self.cursor {
            // on time, or a little late: goes right after the last window (catches up)
            Some(c) if c + MAKE_UP >= now => c,
            // the queue was idle for too long: starts again from now
            _ => now,
        };
        let due = start + MS * lens.len().max(1) as u32;
        self.cursor = Some(due);
        let frame = start.saturating_duration_since(epoch).as_millis() as u32;
        self.q.push_back(IsoJob { seq, lens, offsets, due, frame });
    }

    fn remove(&mut self, seq: u32) -> bool {
        let Some(i) = self.q.iter().position(|j| j.seq == seq) else { return false };
        self.q.remove(i);
        if self.q.is_empty() {
            self.cursor = None;
        }
        true
    }
}

// ------------------------------------------------------------------ connection

/// The active connection with the driver: the socket's writing side and the URBs we are holding.
pub(crate) struct Conn {
    pub w: TcpStream,
    /// Input URBs waiting for a report.
    int_in: VecDeque<u32>,
    last_input: Instant,
    render: IsoClock,
    capture: IsoClock,
    broken: bool,
}

impl Conn {
    fn send(&mut self, bytes: &[u8]) {
        if self.broken {
            return;
        }
        if let Err(e) = self.w.write_all(bytes) {
            eprintln!("[virtual ds5] could not write to USB/IP: {e}");
            self.broken = true;
            let _ = self.w.shutdown(Shutdown::Both);
        }
    }

    fn ret(&mut self, seq: u32, status: i32, actual: u32, frame: u32, iso: Option<&[(u32, u32, u32)]>, data: &[u8]) {
        let bytes = wire::ret_submit(seq, status, actual, frame, iso, data);
        self.send(&bytes);
    }

    fn complete_input(&mut self, seq: u32, report: &[u8]) {
        self.ret(seq, 0, report.len() as u32, 0, None, report);
        self.last_input = Instant::now();
    }
}

// ------------------------------------------------------------------ server

fn device_info(s: &Shared) -> Vec<u8> {
    wire::usb_device(&wire::DeviceInfo {
        busid: &s.busid,
        busnum: 1,
        devnum: s.devnum,
        speed: d::SPEED_HIGH,
        vid: d::VID,
        pid: d::PID,
        bcd_device: 0x0100,
        num_interfaces: s.layout.num_interfaces(),
    })
}

/// Accepts the driver's connections. Only one is served at a time: the driver waits for the reply to the
/// import without a timeout, so a second connection is refused right away instead of ignored.
pub(crate) fn serve(s: &Arc<Shared>, listener: TcpListener) {
    let mut current: Option<std::thread::JoinHandle<()>> = None;
    loop {
        let Ok((mut stream, peer)) = listener.accept() else { break };
        if s.stop.load(Ordering::Acquire) {
            break;
        }
        if !peer.ip().is_loopback() {
            continue;
        }
        let Some(imported) = handshake(s, &mut stream) else { continue };
        if let Some(t) = current.take() {
            let _ = t.join();
        }
        let s2 = s.clone();
        current = std::thread::Builder::new().name("ds5-usbip-session".into()).spawn(move || session(&s2, imported)).ok();
    }
    s.ended.store(true, Ordering::Release);
    if let Some(t) = current {
        if let Some(c) = lock(&s.conn).as_ref() {
            let _ = c.w.shutdown(Shutdown::Both);
        }
        let _ = t.join();
    }
}

/// Handshake of a connection: device list or import.
/// Returns the socket to be served when our device was imported.
fn handshake(s: &Shared, st: &mut TcpStream) -> Option<TcpStream> {
    let _ = st.set_read_timeout(Some(Duration::from_secs(5)));
    let mut op = [0u8; 8];
    st.read_exact(&mut op).ok()?;
    match u16::from_be_bytes([op[2], op[3]]) {
        wire::OP_REQ_DEVLIST => {
            let mut r = wire::op_common(wire::OP_REP_DEVLIST, 0).to_vec();
            r.extend_from_slice(&1u32.to_be_bytes());
            r.extend_from_slice(&device_info(s));
            for &(class, sub, proto) in s.layout.interfaces() {
                r.extend_from_slice(&[class, sub, proto, 0]);
            }
            let _ = st.write_all(&r);
            None
        }
        wire::OP_REQ_IMPORT => {
            let mut busid = [0u8; 32];
            st.read_exact(&mut busid).ok()?;
            let want = String::from_utf8_lossy(&busid).trim_end_matches('\0').to_string();
            if want != s.busid {
                let _ = st.write_all(&wire::op_common(wire::OP_REP_IMPORT, wire::ST_NODEV));
                return None;
            }
            if s.ended.load(Ordering::Acquire) || s.serving.swap(true, Ordering::AcqRel) {
                let _ = st.write_all(&wire::op_common(wire::OP_REP_IMPORT, wire::ST_DEV_BUSY));
                return None;
            }
            let mut r = wire::op_common(wire::OP_REP_IMPORT, 0).to_vec();
            r.extend_from_slice(&device_info(s));
            if st.write_all(&r).is_err() {
                s.serving.store(false, Ordering::Release);
                return None;
            }
            st.try_clone().ok()
        }
        _ => None,
    }
}

/// Serves the imported connection: reads URBs until the driver disconnects.
fn session(s: &Arc<Shared>, stream: TcpStream) {
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_nodelay(true);
    let Ok(w) = stream.try_clone() else {
        s.ended.store(true, Ordering::Release);
        return;
    };
    *lock(&s.conn) = Some(Conn {
        w,
        int_in: VecDeque::new(),
        last_input: Instant::now(),
        render: IsoClock::default(),
        capture: IsoClock::default(),
        broken: false,
    });
    let mut r = io::BufReader::with_capacity(64 * 1024, stream);
    loop {
        match wire::read_command(&mut r) {
            Ok(Some(Command::Submit(u))) => submit(s, u),
            Ok(Some(Command::Unlink { seq, victim })) => unlink(s, seq, victim),
            Ok(None) => break,
            Err(e) => {
                if !s.stop.load(Ordering::Acquire) {
                    eprintln!("[virtual ds5] could not read from USB/IP: {e}");
                }
                break;
            }
        }
    }
    *lock(&s.conn) = None;
    s.haptics.clear();
    s.ended.store(true, Ordering::Release);
    s.serving.store(false, Ordering::Release);
}

/// The host canceled a URB we were holding.
fn unlink(s: &Shared, seq: u32, victim: u32) {
    let mut g = lock(&s.conn);
    let Some(c) = g.as_mut() else { return };
    let mut found = false;
    if let Some(i) = c.int_in.iter().position(|&q| q == victim) {
        c.int_in.remove(i);
        found = true;
    }
    found = found || c.render.remove(victim) || c.capture.remove(victim);
    c.send(&wire::ret_unlink(seq, if found { wire::ECONNRESET } else { 0 }));
}

/// Hands a URB to whoever takes care of its endpoint.
fn submit(s: &Shared, u: Submit) {
    match (u.ep, u.dir) {
        // EP0: control requests
        (0, _) => {
            let (status, data) = match control(s, &u) {
                Some(data) => (0, data),
                None => (wire::EPIPE, Vec::new()), // stall: request not supported
            };
            if let Some(c) = lock(&s.conn).as_mut() {
                if u.dir == wire::DIR_IN {
                    let n = data.len().min(u.length as usize);
                    c.ret(u.seq, status, n as u32, 0, None, &data[..n]);
                } else {
                    let n = if status == 0 { u.data.len() as u32 } else { 0 };
                    c.ret(u.seq, status, n, 0, None, &[]);
                }
            }
        }
        // EP4 IN: the host wants the next input report
        (d::EP_INPUT, wire::DIR_IN) => {
            let mut g = lock(&s.conn);
            let Some(c) = g.as_mut() else { return };
            if s.fresh.swap(false, Ordering::AcqRel) {
                c.complete_input(u.seq, &s.input_now());
            } else {
                c.int_in.push_back(u.seq);
            }
        }
        // EP3 OUT: the game's output report 0x02 (triggers, rumble, LEDs)
        (d::EP_OUTPUT, wire::DIR_OUT) => {
            if let Some(c) = lock(&s.conn).as_mut() {
                c.ret(u.seq, 0, u.data.len() as u32, 0, None, &[]);
            }
            s.send_output(&u.data);
        }
        // EP1 ISO OUT: 4-channel audio (speaker + haptics actuators)
        (d::EP_RENDER, wire::DIR_OUT) if u.packets.is_some() => {
            s.haptics.push_pcm(&u.data);
            if let Some(c) = lock(&s.conn).as_mut() {
                c.render.admit(u.seq, u.iso_lens, u.iso_offsets, Instant::now(), s.epoch);
            }
        }
        // EP2 ISO IN: microphone (answered with silence)
        (d::EP_CAPTURE, wire::DIR_IN) if u.packets.is_some() => {
            if let Some(c) = lock(&s.conn).as_mut() {
                c.capture.admit(u.seq, u.iso_lens, u.iso_offsets, Instant::now(), s.epoch);
            }
        }
        _ => {
            if let Some(c) = lock(&s.conn).as_mut() {
                c.ret(u.seq, wire::EPIPE, 0, 0, None, &[]);
            }
        }
    }
}

/// The clock's thread: completes the isochronous windows at the right time and keeps input flowing.
pub(crate) fn clock(s: &Arc<Shared>) {
    let mut descs: Vec<(u32, u32, u32)> = Vec::with_capacity(64);
    while !s.stop.load(Ordering::Acquire) && !s.ended.load(Ordering::Acquire) {
        let now = Instant::now();
        let mut next = now + Duration::from_millis(4);
        if let Some(c) = lock(&s.conn).as_mut() {
            // the game's audio: completed with no data back
            while c.render.q.front().is_some_and(|j| j.due <= now) {
                let j = c.render.q.pop_front().unwrap();
                descs.clear();
                let mut off = 0;
                for &len in &j.lens {
                    descs.push((off, len, len));
                    off += len;
                }
                c.ret(j.seq, 0, off, j.frame, Some(&descs), &[]);
            }
            // microphone: packets of silence, at the positions of the host's original buffer
            while c.capture.q.front().is_some_and(|j| j.due <= now) {
                let j = c.capture.q.pop_front().unwrap();
                descs.clear();
                let mut total = 0u32;
                for (&len, &offset) in j.lens.iter().zip(&j.offsets) {
                    let actual = len.min(d::CAPTURE_PACKET as u32);
                    descs.push((offset, len, actual));
                    total += actual;
                }
                c.ret(j.seq, 0, total, j.frame, Some(&descs), &vec![0u8; total as usize]);
            }
            for j in c.render.q.front().into_iter().chain(c.capture.q.front()) {
                next = next.min(j.due);
            }
            // continuous input, like a real DualSense
            if !c.int_in.is_empty() {
                let due = c.last_input + INPUT_KEEPALIVE;
                if due <= now {
                    let seq = c.int_in.pop_front().unwrap();
                    c.complete_input(seq, &s.input_now());
                } else {
                    next = next.min(due);
                }
            }
        } else {
            next = now + Duration::from_millis(20);
        }
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
}

// ------------------------------------------------------------------ control requests (EP0)

/// Answers a control request. `None` = not supported (stall).
fn control(s: &Shared, u: &Submit) -> Option<Vec<u8>> {
    let st = u.setup;
    let (request_type, request) = (st[0], st[1]);
    let value = u16::from_le_bytes([st[2], st[3]]);
    let index = u16::from_le_bytes([st[4], st[5]]);
    let kind = (request_type >> 5) & 3; // 0 standard, 1 class
    let recipient = request_type & 0x1F; // 0 device, 1 interface, 2 endpoint
    let iface = (index & 0xFF) as u8;

    match (kind, request) {
        // ---- standard: GET_DESCRIPTOR
        (0, 0x06) => {
            let (ty, idx) = ((value >> 8) as u8, (value & 0xFF) as u8);
            match ty {
                1 => Some(d::DEVICE.to_vec()),
                2 => Some(s.layout.configuration()),
                3 => d::string(idx),
                0x21 if recipient == 1 && iface == s.layout.if_hid() => {
                    Some(d::hid_descriptor(d::HID_REPORT_DESCRIPTOR.len() as u16).to_vec())
                }
                0x22 if recipient == 1 && iface == s.layout.if_hid() => Some(d::HID_REPORT_DESCRIPTOR.to_vec()),
                _ => None,
            }
        }
        (0, 0x00) => Some(vec![0, 0]),                   // GET_STATUS
        (0, 0x01) | (0, 0x03) => Some(Vec::new()),       // CLEAR/SET_FEATURE
        (0, 0x08) => Some(vec![1]),                      // GET_CONFIGURATION
        (0, 0x09) => {
            // SET_CONFIGURATION: everything goes back to the initial state
            lock(&s.ctl).alt = [0; 4];
            reset_audio(s);
            Some(Vec::new())
        }
        (0, 0x0A) => Some(vec![lock(&s.ctl).alt.get(iface as usize).copied().unwrap_or(0)]), // GET_INTERFACE
        (0, 0x0B) => {
            // SET_INTERFACE: Windows opens/closes the audio stream by changing the alternate setting
            if iface as usize >= 4 {
                return None;
            }
            let alt = value as u8;
            let was = std::mem::replace(&mut lock(&s.ctl).alt[iface as usize], alt);
            if was != alt && iface == d::IF_RENDER {
                reset_audio(s);
            }
            Some(Vec::new())
        }
        // ---- HID class
        (1, _) if recipient == 1 && iface == s.layout.if_hid() => hid_request(s, request, value, &u.data),
        // ---- audio class: volume/mute units
        (1, 0x01 | 0x81..=0x84) if recipient == 1 && iface == d::IF_AUDIO_CONTROL => {
            audio_request(s, request, (index >> 8) as u8, (value >> 8) as u8, &u.data)
        }
        // ---- audio class: the endpoint's sampling rate (fixed at 48 kHz)
        (1, 0x01) if recipient == 2 => Some(Vec::new()),
        (1, 0x81..=0x84) if recipient == 2 => Some(vec![0x80, 0xBB, 0x00]),
        _ => None,
    }
}

fn reset_audio(s: &Shared) {
    s.haptics.clear();
    if let Some(c) = lock(&s.conn).as_mut() {
        c.render.cursor = None;
        c.capture.cursor = None;
    }
}

fn hid_request(s: &Shared, request: u8, value: u16, data: &[u8]) -> Option<Vec<u8>> {
    let (report_type, id) = ((value >> 8) as u8, (value & 0xFF) as u8);
    match request {
        // GET_REPORT: input (1) or feature (3)
        0x01 => match report_type {
            1 => Some(s.input_now().to_vec()),
            3 => {
                let answer = features::answer(id);
                log_feature(s, id, false, if answer.is_some() { "answered" } else { "REFUSED" });
                answer
            }
            _ => None,
        },
        // SET_REPORT: output (2) goes to the same channel as EP3; feature (3) is accepted and ignored
        0x09 => match report_type {
            2 => {
                s.send_output(data);
                Some(Vec::new())
            }
            3 => {
                log_feature(s, id, true, "accepted");
                Some(Vec::new())
            }
            _ => None,
        },
        0x02 => Some(vec![lock(&s.ctl).hid_idle]), // GET_IDLE
        0x0A => {
            lock(&s.ctl).hid_idle = (value >> 8) as u8; // SET_IDLE
            Some(Vec::new())
        }
        0x03 => Some(vec![1]),     // GET_PROTOCOL: report
        0x0B => Some(Vec::new()),  // SET_PROTOCOL
        _ => None,
    }
}

/// Logs each feature report the host asks for, with a count and the time since the creation.
/// Meant for finding out what a game's controller library expects from the DualSense: a
/// request repeated every few seconds is a device being tried and refused.
/// They are rare (only when somebody opens the controller), so logging them all isn't noisy.
fn log_feature(s: &Shared, id: u8, set: bool, outcome: &str) {
    let count = {
        let mut c = lock(&s.ctl);
        let n = &mut c.feature_counts[id as usize][set as usize];
        *n += 1;
        *n
    };
    let kind = if set { "SET" } else { "GET" };
    let secs = s.epoch.elapsed().as_secs_f32();
    eprintln!("[virtual ds5] {secs:7.1} s  feature {kind} 0x{id:02X} (#{count}): {outcome}");
}

/// Volume and mute of the speaker and the microphone (we only keep what Windows sets).
fn audio_request(s: &Shared, request: u8, unit: u8, selector: u8, data: &[u8]) -> Option<Vec<u8>> {
    let speaker = match unit {
        d::UNIT_SPEAKER => true,
        d::UNIT_MIC => false,
        _ => return None,
    };
    let (min, max, res) = if speaker { SPEAKER_VOL } else { MIC_VOL };
    let mut c = lock(&s.ctl);
    match (selector, request) {
        // mute: SET_CUR / GET_CUR
        (1, 0x01) => {
            let mute = data.first().copied().unwrap_or(0) != 0;
            if speaker { c.speaker_mute = mute } else { c.mic_mute = mute }
            Some(Vec::new())
        }
        (1, 0x81) => Some(vec![if speaker { c.speaker_mute } else { c.mic_mute } as u8]),
        // volume: SET_CUR / GET_CUR / GET_MIN / GET_MAX / GET_RES
        (2, 0x01) => {
            let v = data.get(..2).map(|b| i16::from_le_bytes([b[0], b[1]])).unwrap_or(max).clamp(min, max);
            if speaker { c.speaker_volume = v } else { c.mic_volume = v }
            Some(Vec::new())
        }
        (2, 0x81) => Some((if speaker { c.speaker_volume } else { c.mic_volume }).to_le_bytes().to_vec()),
        (2, 0x82) => Some(min.to_le_bytes().to_vec()),
        (2, 0x83) => Some(max.to_le_bytes().to_vec()),
        (2, 0x84) => Some(res.to_le_bytes().to_vec()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_windows_are_back_to_back() {
        let epoch = Instant::now();
        let mut c = IsoClock::default();
        c.admit(1, vec![392; 4], vec![0; 4], epoch, epoch);
        c.admit(2, vec![392; 4], vec![0; 4], epoch, epoch);
        assert_eq!(c.q[0].due, epoch + MS * 4);
        assert_eq!(c.q[1].due, epoch + MS * 8);
        assert!(c.remove(1));
        assert!(!c.remove(1));
    }

    #[test]
    fn idle_report_has_no_finger_on_the_touchpad() {
        let r = idle_input();
        assert_eq!((r[0], r[8], r[33], r[37]), (0x01, 0x08, 0x80, 0x80));
    }
}
