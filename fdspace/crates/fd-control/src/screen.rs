//! Uploading a picture to the screen (docs/13-controller-screen.md). The controller has to be **on the cable**.
//!
//! During the upload it leaves HID and answers on a serial port; at the end it restarts by itself. If it stops
//! halfway, turning it off and on with the switch on its back brings it back.

use crate::serial::{self, Serial};
use crate::{Controller, Transport};
use anyhow::{bail, ensure, Context, Result};
use fd_proto::screen::upload::{self, Reply, CHUNK, SECTOR};
use fd_proto::screen::{self, Clip};
use std::time::{Duration, Instant};

const BAUD: u32 = 921_600;
/// Wait between asking for the port and looking for it.
const SETTLE: Duration = Duration::from_secs(5);
const PORT_WAIT: Duration = Duration::from_secs(30);
/// How long to wait for a reply.
const REPLY_WAIT: Duration = Duration::from_secs(18);
/// The chip needs a moment after giving the address (OpenFlydigi).
const AFTER_BEGIN: Duration = Duration::from_millis(200);
/// The heartbeat's `connect_type` with the cable.
const WIRED: u8 = 1;

/// Why the upload didn't finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadError {
    /// Nothing was sent.
    NotWired,
    /// The controller didn't open the screen's serial port.
    NoPort,
    /// The address the chip gave isn't a picture's. Nothing was erased.
    StrangeAddress(u32),
    /// The chip answered the command with an error.
    Refused(u8),
    /// The chip didn't answer the command.
    Silent(u8),
}

impl std::fmt::Display for UploadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            UploadError::NotWired => write!(f, "the image can only be sent with the controller on its USB cable"),
            UploadError::NoPort => write!(f, "the controller didn't open the screen's port"),
            UploadError::StrangeAddress(at) => write!(f, "unexpected address for the image: {at:#X}. Nothing was erased"),
            UploadError::Refused(command) => write!(f, "the screen refused command {command:#04X}"),
            UploadError::Silent(command) => write!(f, "the screen didn't reply to command {command:#04X}"),
        }
    }
}

impl std::error::Error for UploadError {}

/// A channel that carries bytes both ways: the serial port, or the tests' simulated chip.
pub trait Line {
    fn send(&mut self, data: &[u8]) -> Result<()>;
    /// What arrived, or empty if nothing came within `wait`.
    fn receive(&mut self, wait: Duration) -> Result<Vec<u8>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// The controller is changing over to the serial port.
    Waiting,
    Erasing,
    Writing,
    /// Everything was sent; it checks and restarts.
    Finishing,
}

/// `progress(stage, done, total)`.
pub type Progress<'a> = &'a mut dyn FnMut(Stage, usize, usize);

/// From the heartbeat's `connect_type`.
pub fn is_wired(connect_type: u8) -> bool {
    connect_type == WIRED
}

impl<T: Transport> Controller<T> {
    /// Sends the picture and waits for the controller to accept it. The HID connection ends here: it restarts.
    pub fn upload_screen(self, clip: &Clip, progress: Progress) -> Result<()> {
        let hb = self.heartbeat()?;
        self.ensure_tested()?;
        ensure!(is_wired(hb.connect_type), UploadError::NotWired);
        progress(Stage::Waiting, 0, 1);
        self.dev().send(screen::enter_upload())?;
        drop(self);
        std::thread::sleep(SETTLE);
        upload_to(&mut open_port()?, clip, progress)
    }
}

fn open_port() -> Result<Serial> {
    let limit = Instant::now() + PORT_WAIT;
    loop {
        if let Some(port) = serial::find(upload::USB_ID) {
            return Serial::open(&port, BAUD);
        }
        ensure!(Instant::now() < limit, UploadError::NoPort);
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The whole conversation, in the order the chip expects. Nothing is erased before the address is checked.
pub fn upload_to(line: &mut impl Line, clip: &Clip, progress: Progress) -> Result<()> {
    let data = clip.bytes();
    let reply = ask(line, &upload::begin(clip))?;
    let base = reply.base_address().context("reply without an address")?;
    let room = base.checked_add(data.len() as u32).is_some();
    ensure!(base >= upload::PROGRAM_END && (base as usize).is_multiple_of(SECTOR) && room, UploadError::StrangeAddress(base));
    std::thread::sleep(AFTER_BEGIN);
    ask(line, &upload::version())?;

    let sectors = data.len().div_ceil(SECTOR);
    for i in 0..sectors {
        progress(Stage::Erasing, i, sectors);
        ask(line, &upload::erase(base + (i * SECTOR) as u32))?;
    }
    for (i, chunk) in data.chunks(CHUNK).enumerate() {
        progress(Stage::Writing, i * CHUNK, data.len());
        ask(line, &upload::write(base + (i * CHUNK) as u32, chunk))?;
    }
    progress(Stage::Finishing, 1, 1);
    ask(line, &upload::finish(data)).map(drop)
}

fn ask(line: &mut impl Line, message: &[u8]) -> Result<Reply> {
    let command = message[0];
    line.send(message)?;
    let limit = Instant::now() + REPLY_WAIT;
    let mut received = Vec::new();
    loop {
        while let Some(reply) = Reply::take(&mut received) {
            if reply.confirms(message) {
                return Ok(reply);
            }
            // One for another command is left over: skip it. One for this command that refuses it ends the upload.
            ensure!(reply.command != command, UploadError::Refused(command));
        }
        let left = limit.saturating_duration_since(Instant::now());
        if left.is_zero() {
            bail!(UploadError::Silent(command));
        }
        received.extend(line.receive(left.min(Duration::from_secs(1)))?);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_proto::screen::upload::cmd;
    use fd_proto::screen::{HEIGHT, WIDTH};
    use fd_proto::Rgb;

    const BASE: u32 = 0x0014_5000;

    /// The screen's chip: memory that can only be written where it was erased, and replies in pieces.
    struct Chip {
        base: u32,
        flash: Vec<Option<u8>>,
        pending: Vec<Vec<u8>>,
        finished: Option<Vec<u8>>,
        commands: Vec<u8>,
        /// Answers this command with an error.
        refuses: Option<u8>,
    }

    impl Chip {
        fn new(base: u32) -> Chip {
            Chip { base, flash: vec![None; 400_000], pending: vec![], finished: None, commands: vec![], refuses: None }
        }
    }

    impl Line for Chip {
        fn send(&mut self, m: &[u8]) -> Result<()> {
            if self.commands.last() != Some(&m[0]) {
                self.commands.push(m[0]);
            }
            let at = |m: &[u8]| (u32::from_le_bytes(m[3..7].try_into().unwrap()) - BASE) as usize;
            match m[0] {
                cmd::ERASE => self.flash[at(m)..][..SECTOR].fill(Some(0xFF)),
                cmd::WRITE => {
                    for (i, &b) in m[9..].iter().enumerate() {
                        let cell = &mut self.flash[at(m) + i];
                        assert_eq!(*cell, Some(0xFF), "written without erasing, or twice");
                        *cell = Some(b);
                    }
                }
                cmd::FINISH => self.finished = Some(m.to_vec()),
                _ => {}
            }
            let data = match m[0] {
                cmd::BEGIN => self.base.to_le_bytes().to_vec(),
                cmd::ERASE => m[3..7].to_vec(),
                cmd::WRITE => m[3..9].to_vec(),
                _ => vec![],
            };
            let result = (self.refuses == Some(m[0])) as u8;
            let mut reply = [&[result, m[0], data.len() as u8, 0][..], &data].concat();
            let rest = reply.split_off(2);
            self.pending = vec![rest, reply];
            Ok(())
        }

        fn receive(&mut self, _: Duration) -> Result<Vec<u8>> {
            Ok(self.pending.pop().unwrap_or_default())
        }
    }

    fn clip() -> Clip {
        let frame = |seed: usize| (0..WIDTH * HEIGHT).map(|i| Rgb((i + seed) as u8, (i / 7) as u8, seed as u8)).collect();
        Clip::new(&[frame(1), frame(90), frame(200)], 5).unwrap()
    }

    #[test]
    fn the_whole_image_arrives() {
        let (mut chip, clip) = (Chip::new(BASE), clip());
        let mut stages = vec![];
        upload_to(&mut chip, &clip, &mut |stage, done, total| {
            assert!(done <= total);
            if stages.last() != Some(&stage) {
                stages.push(stage);
            }
        })
        .unwrap();
        let written: Vec<u8> = chip.flash[..clip.bytes().len()].iter().map(|b| b.unwrap()).collect();
        assert!(written == clip.bytes());
        assert_eq!(chip.finished, Some(upload::finish(clip.bytes())));
        assert_eq!(chip.commands, [cmd::BEGIN, cmd::VERSION, cmd::ERASE, cmd::WRITE, cmd::FINISH]);
        assert_eq!(stages, [Stage::Erasing, Stage::Writing, Stage::Finishing]);
    }

    #[test]
    fn nothing_is_erased_at_a_strange_address() {
        for base in [0, 512_000, BASE + 1] {
            let mut chip = Chip::new(base);
            let failed = upload_to(&mut chip, &clip(), &mut |_, _, _| {}).unwrap_err();
            assert_eq!(failed.downcast_ref(), Some(&UploadError::StrangeAddress(base)));
            assert_eq!(chip.commands, [cmd::BEGIN]);
        }
    }

    #[test]
    fn a_refusal_stops_the_upload() {
        let mut chip = Chip { refuses: Some(cmd::ERASE), ..Chip::new(BASE) };
        let failed = upload_to(&mut chip, &clip(), &mut |_, _, _| {}).unwrap_err();
        assert_eq!(failed.downcast_ref(), Some(&UploadError::Refused(cmd::ERASE)));
        assert_eq!(chip.commands, [cmd::BEGIN, cmd::VERSION, cmd::ERASE]);
    }
}
