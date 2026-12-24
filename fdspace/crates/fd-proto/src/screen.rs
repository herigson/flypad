//! The picture on the Apex 5's screen (docs/13-controller-screen.md): the format of the frames and the
//! upload messages, which go through a serial port and not through HID.
//!
//! The upload uses the same path that updates the screen's chip. Only what changes the **picture** exists
//! here: no function builds a message for another chip or for this one's program.

use crate::frame::Packet;
use crate::Rgb;

pub const WIDTH: usize = 160;
pub const HEIGHT: usize = 80;
/// Space Station's limit for the Apex 5.
pub const MAX_FRAMES: usize = 150;
/// LVGL image header: color without transparency, 160 × 80.
const HEADER: [u8; 4] = [0x04, 0x80, 0x02, 0x0A];
const FRAME_BYTES: usize = HEADER.len() + WIDTH * HEIGHT * 2;

/// What is sent to the screen: a picture or an animation, in the controller's format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    data: Vec<u8>,
    /// How long each frame lasts, in tens of milliseconds.
    interval: u8,
    factory: bool,
}

impl Clip {
    /// Each frame has `WIDTH * HEIGHT` pixels, row by row. `None` if there are too few, too many or the size
    /// is another.
    pub fn new(frames: &[Vec<Rgb>], interval: u8) -> Option<Clip> {
        let fits = (1..=MAX_FRAMES).contains(&frames.len()) && frames.iter().all(|f| f.len() == WIDTH * HEIGHT);
        fits.then(|| Clip { data: frames.iter().flat_map(|f| encode(f)).collect(), interval, factory: false })
    }

    /// A model's factory image, from the file Space Station installs. `None` if it isn't one.
    pub fn factory(data: Vec<u8>) -> Option<Clip> {
        let whole = data.len() % FRAME_BYTES == 0 && (1..=MAX_FRAMES).contains(&(data.len() / FRAME_BYTES));
        let valid = whole && data.chunks_exact(FRAME_BYTES).all(|f| f.starts_with(&HEADER));
        // The timing is the controller's own: 0 is what it expects here.
        valid.then_some(Clip { data, interval: 0, factory: true })
    }

    pub fn len(&self) -> usize {
        self.data.len() / FRAME_BYTES
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// In tens of milliseconds; 0 = the controller's own.
    pub fn interval(&self) -> u8 {
        self.interval
    }

    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    /// The pixels of a frame, as the screen shows them (with the colors it has).
    pub fn frame(&self, index: usize) -> impl Iterator<Item = Rgb> + '_ {
        let at = index * FRAME_BYTES + HEADER.len();
        self.data[at..at + WIDTH * HEIGHT * 2].chunks_exact(2).map(|c| from_565(u16::from_be_bytes([c[0], c[1]])))
    }
}

fn encode(pixels: &[Rgb]) -> impl Iterator<Item = u8> + '_ {
    HEADER.into_iter().chain(pixels.iter().flat_map(|&p| to_565(p).to_be_bytes()))
}

fn to_565(Rgb(r, g, b): Rgb) -> u16 {
    (r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3
}

fn from_565(v: u16) -> Rgb {
    let scale = |v: u16, max: u16| ((v & max) as u32 * 255 / max as u32) as u8;
    Rgb(scale(v >> 11, 31), scale(v >> 5, 63), scale(v, 31))
}

/// The screen's chip starts answering on the serial port, and the controller leaves HID until it restarts.
///
/// The number is the chip's. Others would send **other chips** into firmware
/// update mode (0 is the main one), which is why it isn't a parameter.
pub fn enter_upload() -> Packet {
    const SCREEN_CHIP: u8 = 4;
    Packet::framed(0x1F, &[SCREEN_CHIP])
}

/// The messages over the serial port. Each one waits for a reply with the same command.
pub mod upload {
    use super::Clip;

    /// Of the serial port the controller opens.
    pub const USB_ID: (u16, u16) = (0xFFAA, 0x5555);
    /// Erased one sector at a time.
    pub const SECTOR: usize = 4096;
    /// Written this much at a time.
    pub const CHUNK: usize = 55;
    /// Below this is the chip's own program (its two known partitions). An image
    /// address there would mean that something is wrong.
    pub const PROGRAM_END: u32 = 655_360;

    pub mod cmd {
        pub const ERASE: u8 = 0x03;
        pub const WRITE: u8 = 0x05;
        pub const VERSION: u8 = 0x0A;
        /// Says what is coming and asks where to write it.
        pub const BEGIN: u8 = 0x0B;
        /// Checks and restarts.
        pub const FINISH: u8 = 0x0C;
    }

    pub fn begin(clip: &Clip) -> Vec<u8> {
        const ANIMATION: u8 = 1;
        const PICTURE: u8 = 2;
        let kind = if clip.len() > 1 { ANIMATION } else { PICTURE };
        vec![cmd::BEGIN, 4, 0, kind, clip.len() as u8, clip.interval, clip.factory as u8]
    }

    pub fn version() -> Vec<u8> {
        vec![cmd::VERSION, 6, 0]
    }

    pub fn erase(address: u32) -> Vec<u8> {
        [&[cmd::ERASE, 6, 0][..], &address.to_le_bytes()].concat()
    }

    /// Up to [`CHUNK`] bytes. The last piece gives its real size (Space Station always says 55; the chip
    /// takes both, according to OpenFlydigi, who tested it on an Apex 5).
    pub fn write(address: u32, data: &[u8]) -> Vec<u8> {
        assert!(data.len() <= CHUNK, "trecho grande demais");
        [&[cmd::WRITE, data.len() as u8 + 9, 0][..], &address.to_le_bytes(), &[data.len() as u8, 0], data].concat()
    }

    pub fn finish(data: &[u8]) -> Vec<u8> {
        [&[cmd::FINISH, 8, 0][..], &(data.len() as u32).to_le_bytes(), &checksum(data).to_le_bytes()].concat()
    }

    /// `[result][command][size u16][data]`. Result 0 is success.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Reply {
        pub result: u8,
        pub command: u8,
        pub data: Vec<u8>,
    }

    impl Reply {
        /// Takes the first reply out of `received`, if it has fully arrived.
        pub fn take(received: &mut Vec<u8>) -> Option<Reply> {
            let size = u16::from_le_bytes([*received.get(2)?, *received.get(3)?]) as usize;
            if received.len() < 4 + size {
                return None;
            }
            let whole: Vec<u8> = received.drain(..4 + size).collect();
            Some(Reply { result: whole[0], command: whole[1], data: whole[4..].to_vec() })
        }

        /// Does it confirm `message`? Erasing and writing repeat the address, and writing the size too.
        pub fn confirms(&self, message: &[u8]) -> bool {
            let echoed = match message[0] {
                cmd::ERASE => &message[3..7],
                cmd::WRITE => &message[3..9],
                _ => &[],
            };
            self.result == 0 && self.command == message[0] && self.data.starts_with(echoed)
        }

        /// Where the picture goes, in the reply to [`begin`].
        pub fn base_address(&self) -> Option<u32> {
            Some(u32::from_le_bytes(self.data.get(..4)?.try_into().ok()?))
        }
    }

    /// The chip's CRC: the table is the usual CRC-32 one, but the math isn't. The number is signed, and dividing
    /// by 256 rounds towards zero; replacing it with a shift would give another result.
    fn checksum(data: &[u8]) -> i32 {
        data.iter().fold(0i32, |crc, &byte| (crc << 8) ^ TABLE[((crc / 256) ^ byte as i32) as usize & 0xFF] as i32)
    }

    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut v = i as u32;
            let mut bit = 0;
            while bit < 8 {
                v = if v & 1 == 1 { v >> 1 ^ 0xEDB8_8320 } else { v >> 1 };
                bit += 1;
            }
            table[i] = v;
            i += 1;
        }
        table
    };

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn table_is_the_one_in_the_original() {
            assert_eq!(TABLE[..4], [0, 1996959894, 3993919788, 2567524794]);
            assert_eq!(TABLE[253..], [3272380065, 1510334235, 755167117]);
        }

        #[test]
        fn checksum_rounds_to_zero() {
            // One byte: its entry in the table. The second starts from a negative number, where dividing and shifting give
            // different indexes.
            assert_eq!(checksum(&[2]), 3993919788u32 as i32);
            let first = 3993919788u32 as i32;
            assert_ne!(first / 256, first >> 8);
            assert_eq!(checksum(&[2, 0]), (first << 8) ^ TABLE[(first / 256) as usize & 0xFF] as i32);
        }

        #[test]
        fn messages() {
            assert_eq!(erase(0x0014_5000), [3, 6, 0, 0, 0x50, 0x14, 0]);
            assert_eq!(write(1, &[9, 8]), [5, 11, 0, 1, 0, 0, 0, 2, 0, 9, 8]);
            assert_eq!(finish(&[0; 300])[..7], [12, 8, 0, 44, 1, 0, 0]);
        }

        #[test]
        fn replies_come_in_pieces_and_echo_the_request() {
            // Seen on an Apex 5 by OpenFlydigi: the last piece of a picture, with 21 bytes.
            let mut received = vec![0, 5, 6, 0, 0x23, 0x68];
            assert_eq!(Reply::take(&mut received), None);
            received.extend([0x35, 0, 0x15, 0, 0, 12, 0, 0]);
            let written = Reply::take(&mut received).unwrap();
            assert!(written.confirms(&write(0x0035_6823, &[7; 21])));
            assert!(!written.confirms(&write(0x0035_6823, &[7; 22])) && !written.confirms(&write(0x0035_6824, &[7; 21])));
            assert!(Reply::take(&mut received).unwrap().confirms(&finish(&[1])) && received.is_empty());
            let refused = Reply { result: 1, command: cmd::VERSION, data: vec![] };
            assert!(!refused.confirms(&version()));
            assert_eq!(Reply { result: 0, command: cmd::BEGIN, data: vec![0, 0xF0, 0x2F, 0] }.base_address(), Some(0x002F_F000));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(color: Rgb) -> Vec<Rgb> {
        vec![color; WIDTH * HEIGHT]
    }

    #[test]
    fn frames_have_the_controllers_format() {
        let clip = Clip::new(&[solid(Rgb(255, 0, 0)), solid(Rgb(0, 255, 0))], 4).unwrap();
        assert_eq!((clip.len(), clip.bytes().len()), (2, 2 * 25_604));
        assert_eq!(clip.bytes()[..6], [0x04, 0x80, 0x02, 0x0A, 0xF8, 0x00]);
        assert_eq!(clip.frame(1).next(), Some(Rgb(0, 255, 0)));
        assert_eq!(upload::begin(&clip), [11, 4, 0, 1, 2, 4, 0]);
        assert_eq!(upload::begin(&Clip::new(&[solid(Rgb(1, 2, 3))], 1).unwrap())[3..], [2, 1, 1, 0]);
    }

    #[test]
    fn wrong_sizes_are_refused() {
        assert_eq!(Clip::new(&[], 1), None);
        assert_eq!(Clip::new(&[vec![Rgb(0, 0, 0); 10]], 1), None);
        assert_eq!(Clip::new(&vec![solid(Rgb(0, 0, 0)); MAX_FRAMES + 1], 1), None);
    }

    #[test]
    fn factory_file_is_checked() {
        let bytes = Clip::new(&[solid(Rgb(9, 9, 9))], 5).unwrap().bytes().to_vec();
        assert_eq!(upload::begin(&Clip::factory(bytes.clone()).unwrap()), [11, 4, 0, 2, 1, 0, 1]);
        assert_eq!(Clip::factory(bytes[1..].to_vec()), None);
        assert_eq!(Clip::factory([&[0; 4], &bytes[4..]].concat()), None);
        assert_eq!(Clip::factory(vec![]), None);
    }

    #[test]
    fn only_the_screen_chip() {
        assert_eq!(enter_upload().bytes[1..7], [0x5A, 0xA5, 0x1F, 3, 4, 0x26]);
    }
}
