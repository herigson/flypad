//! A picture or animation from the PC and how it looks on the controller's screen. Pure and **slow** logic: the
//! interface calls it in the background.

use anyhow::{bail, Result};
use fd_proto::screen::{Clip, HEIGHT, MAX_FRAMES, WIDTH};
use fd_proto::Rgb;
use image::codecs::{gif::GifDecoder, png::PngDecoder};
use image::imageops::{self, FilterType};
use image::{AnimationDecoder, DynamicImage, Frames, ImageDecoder, ImageFormat, ImageReader, RgbImage, RgbaImage};
use std::io::{BufReader, Cursor};
use std::ops::RangeInclusive;
use std::path::Path;
use std::time::Duration;

/// The time per frame the page offers, in tens of milliseconds.
pub const INTERVAL: RangeInclusive<u8> = 2..=50;
/// Frames kept from a file, to choose a stretch from. The rest is left out.
const MAX_SOURCE_FRAMES: usize = 1000;
/// The longest side of a stored frame (only more than needed for a very long picture).
const MAX_SIDE: f32 = 1280.;

const W: u32 = WIDTH as u32;
const H: u32 = HEIGHT as u32;

/// The open file, already reduced to what the screen can use.
pub struct Picture {
    frames: Vec<RgbImage>,
    /// Average time of a frame, inside [`INTERVAL`].
    pub interval: u8,
}

/// How the picture fills the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    /// Fills the whole screen and cuts what is left over; otherwise it fits whole, with black bars.
    pub fill: bool,
    /// Which part of what is left over shows, from 0 (start) to 100 (end).
    pub position: u8,
    /// First frame, in an animation longer than the limit.
    pub start: usize,
    pub interval: u8,
}

impl Picture {
    pub fn open(path: &Path) -> Result<Picture> {
        Picture::decode(std::fs::read(path)?)
    }

    fn decode(data: Vec<u8>) -> Result<Picture> {
        let reader = ImageReader::new(Cursor::new(&data)).with_guessed_format()?;
        match reader.format() {
            Some(ImageFormat::Gif) => Picture::animated(GifDecoder::new(BufReader::new(Cursor::new(&data)))?.into_frames()),
            Some(ImageFormat::Png) => {
                let png = PngDecoder::new(Cursor::new(&data))?;
                if png.is_apng()? {
                    Picture::animated(png.apng()?.into_frames())
                } else {
                    Picture::still(png)
                }
            }
            // Phone photos come lying down, with the right position written in them.
            _ => Picture::still(reader.into_decoder()?),
        }
    }

    fn still(mut decoder: impl ImageDecoder) -> Result<Picture> {
        let orientation = decoder.orientation()?;
        let mut whole = DynamicImage::from_decoder(decoder)?;
        whole.apply_orientation(orientation);
        Ok(Picture { frames: vec![reduced(whole.into_rgba8())], interval: *INTERVAL.start() })
    }

    fn animated(source: Frames) -> Result<Picture> {
        let (mut frames, mut total) = (Vec::new(), Duration::ZERO);
        for frame in source.take(MAX_SOURCE_FRAMES) {
            let frame = frame?;
            total += shown_for(frame.delay().into());
            frames.push(reduced(frame.into_buffer()));
        }
        if frames.is_empty() {
            bail!("0 frames");
        }
        let average = total.as_millis() as f32 / frames.len() as f32 / 10.;
        let interval = (average.round() as u8).clamp(*INTERVAL.start(), *INTERVAL.end());
        Ok(Picture { frames, interval })
    }

    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Last value of [`Framing::start`]; 0 = it fits whole.
    pub fn last_start(&self) -> usize {
        self.frames.len().saturating_sub(MAX_FRAMES)
    }

    /// Is there picture left over at the sides, or above and below, when it fills the screen?
    pub fn has_surplus(&self) -> bool {
        let (w, h) = self.frames[0].dimensions();
        w * H != h * W
    }

    /// How the controller's screen will show it.
    pub fn to_clip(&self, framing: Framing) -> Option<Clip> {
        let start = framing.start.min(self.last_start());
        let frames: Vec<Vec<Rgb>> = self.frames.iter().skip(start).take(MAX_FRAMES).map(|f| on_screen(f, framing)).collect();
        Clip::new(&frames, framing.interval)
    }
}

/// Browsers show a gif frame without a time for 100 ms; many gifs count on that.
fn shown_for(delay: Duration) -> Duration {
    if delay <= Duration::from_millis(10) { Duration::from_millis(100) } else { delay }
}

/// Takes transparency away (over black) and shrinks to the smallest size that still covers the screen.
fn reduced(mut frame: RgbaImage) -> RgbImage {
    for p in frame.pixels_mut() {
        let [r, g, b, a] = p.0;
        let over_black = |v: u8| (v as u16 * a as u16 / 255) as u8;
        p.0 = [over_black(r), over_black(g), over_black(b), 255];
    }
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let scale = (W as f32 / w).max(H as f32 / h).min(MAX_SIDE / w.max(h));
    let opaque = DynamicImage::ImageRgba8(frame).into_rgb8();
    if scale >= 1. { opaque } else { resized(&opaque, w * scale, h * scale) }
}

fn resized(frame: &RgbImage, w: f32, h: f32) -> RgbImage {
    let side = |v: f32| (v.round() as u32).max(1);
    imageops::resize(frame, side(w), side(h), FilterType::Triangle)
}

fn on_screen(frame: &RgbImage, framing: Framing) -> Vec<Rgb> {
    let (w, h) = (frame.width() as f32, frame.height() as f32);
    let (across, down) = (W as f32 / w, H as f32 / h);
    let mut screen = RgbImage::new(W, H);
    if framing.fill {
        let scale = across.max(down);
        let side = |v: u32, of: u32| ((v as f32 / scale).round() as u32).clamp(1, of);
        let (cw, ch) = (side(W, frame.width()), side(H, frame.height()));
        let from = |of: u32, part: u32| (of - part) * framing.position as u32 / 100;
        let part = imageops::crop_imm(frame, from(frame.width(), cw), from(frame.height(), ch), cw, ch).to_image();
        screen = resized(&part, W as f32, H as f32);
    } else {
        let scale = across.min(down);
        let whole = resized(frame, w * scale, h * scale);
        imageops::replace(&mut screen, &whole, ((W - whole.width()) / 2) as i64, ((H - whole.height()) / 2) as i64);
    }
    screen.pixels().map(|p| Rgb(p[0], p[1], p[2])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::GifEncoder;
    use image::{Delay, Frame, Rgba};

    const RED: Rgba<u8> = Rgba([255, 0, 0, 255]);
    const BLUE: Rgba<u8> = Rgba([0, 0, 255, 255]);

    fn framing(fill: bool, position: u8) -> Framing {
        Framing { fill, position, start: 0, interval: 10 }
    }

    /// Top half red, bottom half blue.
    fn halves(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |_, y| if y < h / 2 { RED } else { BLUE })
    }

    fn png(image: &RgbaImage) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        image.write_to(&mut data, ImageFormat::Png).unwrap();
        data.into_inner()
    }

    fn gif(frames: usize, millis: u32) -> Vec<u8> {
        let mut data = Vec::new();
        let mut encoder = GifEncoder::new(&mut data);
        for i in 0..frames {
            let color = if i == 0 { RED } else { BLUE };
            let frame = Frame::from_parts(RgbaImage::from_pixel(16, 8, color), 0, 0, Delay::from_numer_denom_ms(millis, 1));
            encoder.encode_frame(frame).unwrap();
        }
        drop(encoder);
        data
    }

    fn pixel(clip: &Clip, frame: usize, x: usize, y: usize) -> Rgb {
        clip.frame(frame).nth(y * WIDTH + x).unwrap()
    }

    #[test]
    fn filling_cuts_the_surplus_where_asked() {
        let square = Picture::decode(png(&halves(400, 400))).unwrap();
        assert!(square.has_surplus());
        let top = square.to_clip(framing(true, 0)).unwrap();
        let bottom = square.to_clip(framing(true, 100)).unwrap();
        assert_eq!((pixel(&top, 0, 0, 0), pixel(&top, 0, 159, 60)), (Rgb(255, 0, 0), Rgb(255, 0, 0)));
        assert_eq!(pixel(&bottom, 0, 80, 20), Rgb(0, 0, 255));
    }

    #[test]
    fn fitting_shows_all_between_black_bars() {
        let square = Picture::decode(png(&halves(40, 40))).unwrap();
        let clip = square.to_clip(framing(false, 0)).unwrap();
        assert_eq!([(10, 40), (80, 2), (80, 77), (150, 40)].map(|(x, y)| pixel(&clip, 0, x, y)), [Rgb(0, 0, 0), Rgb(255, 0, 0), Rgb(0, 0, 255), Rgb(0, 0, 0)]);
    }

    #[test]
    fn transparency_becomes_black() {
        let clear = RgbaImage::from_pixel(160, 80, Rgba([255, 255, 255, 0]));
        let picture = Picture::decode(png(&clear)).unwrap();
        assert!(!picture.has_surplus());
        assert_eq!(pixel(&picture.to_clip(framing(true, 50)).unwrap(), 0, 5, 5), Rgb(0, 0, 0));
    }

    #[test]
    fn a_long_animation_keeps_a_stretch() {
        let long = Picture::decode(gif(MAX_FRAMES + 5, 40)).unwrap();
        assert_eq!((long.frame_count(), long.last_start(), long.interval), (MAX_FRAMES + 5, 5, 4));
        let first = long.to_clip(framing(true, 50)).unwrap();
        assert_eq!((first.len(), pixel(&first, 0, 3, 3)), (MAX_FRAMES, Rgb(255, 0, 0)));
        let later = long.to_clip(Framing { start: 900, ..framing(true, 50) }).unwrap();
        assert_eq!((later.len(), pixel(&later, 0, 3, 3)), (MAX_FRAMES, Rgb(0, 0, 255)));
    }

    #[test]
    fn a_gif_without_times_runs_at_100_ms() {
        assert_eq!(Picture::decode(gif(2, 0)).unwrap().interval, 10);
    }

    #[test]
    fn extreme_shapes_and_junk_are_handled() {
        let thread = Picture::decode(png(&halves(6000, 2))).unwrap();
        assert!(thread.to_clip(framing(true, 100)).is_some() && thread.to_clip(framing(false, 0)).is_some());
        assert!(Picture::decode(b"not a picture".to_vec()).is_err());
    }
}
