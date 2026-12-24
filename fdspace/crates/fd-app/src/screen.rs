//! The controller's screen picture in `AppView`: the factory one or a file from the PC, and its framing.
//!
//! The upload (docs/13-controller-screen.md) only works on the cable; while it lasts, nothing else talks to the controller.

use crate::app::{AppView, Link};
use crate::device;
use crate::picture::{Framing, Picture};
use crate::problem::Problem;
use crate::system::space_station;
use fd_control::screen::{self, Stage};
use fd_proto::screen::{Clip, HEIGHT, WIDTH};
use fd_proto::Rgb;
use gpui::{Context, PathPromptOptions, RenderImage};
use image::{Frame, RgbaImage};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Time per frame of the factory animation in the preview. The real one is the controller's, and isn't known.
const FACTORY_INTERVAL: u8 = 10;
const PROGRESS_EVERY: Duration = Duration::from_millis(200);

/// The chosen file and how to show it.
pub struct Chosen {
    pub name: String,
    pub picture: Arc<Picture>,
    pub framing: Framing,
}

/// What the controller's screen would show, ready to draw.
pub struct Shown {
    clip: Arc<Clip>,
    pub image: Arc<RenderImage>,
    pub frames: usize,
    interval: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum SendState {
    #[default]
    Idle,
    /// The stage and how much is done, in %.
    Sending(Stage, u8),
    Sent,
    Failed(Problem),
}

#[derive(Default)]
pub struct ScreenView {
    /// `None` = the factory picture.
    pub chosen: Option<Chosen>,
    pub shown: Option<Shown>,
    pub opening: bool,
    /// Why the last file didn't open.
    pub problem: Option<Problem>,
    pub sending: SendState,
    /// Preparing the preview in the background.
    drawing: bool,
    /// The controller edition whose factory picture was already looked for.
    factory_of: Option<u8>,
    /// How long the animation has been playing.
    playing: Duration,
}

impl ScreenView {
    pub fn is_sending(&self) -> bool {
        matches!(self.sending, SendState::Sending(..))
    }

    /// The current frame.
    pub fn frame(&self) -> usize {
        let Some(shown) = &self.shown else { return 0 };
        let each = Duration::from_millis(shown.interval.max(1) as u64 * 10);
        (self.playing.as_millis() / each.as_millis()) as usize % shown.frames
    }

    /// Moves the preview's time on; `true` if the frame changed.
    pub fn step(&mut self, passed: Duration) -> bool {
        let before = self.frame();
        self.playing += passed;
        self.frame() != before
    }
}

impl AppView {
    /// When the page opens with nothing chosen, shows this controller's factory picture, if Space Station
    /// is installed.
    pub fn show_factory_image(&mut self, cx: &mut Context<Self>) {
        let Some(edition) = self.snapshot.as_ref().map(|s| s.device_type) else { return };
        if self.screen.chosen.is_some() || self.screen.factory_of == Some(edition) {
            return;
        }
        self.screen.factory_of = Some(edition);
        cx.spawn(async move |this, cx| {
            let drawn = cx.background_executor().spawn(async move { Some(draw(space_station::factory_image(edition)?)) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.screen.chosen.is_none() {
                    this.show(drawn.map(|d| Shown { interval: FACTORY_INTERVAL, ..d }), cx);
                }
            });
        })
        .detach();
    }

    pub fn choose_image(&mut self, cx: &mut Context<Self>) {
        if self.screen.opening {
            return;
        }
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| this.open_image(path, cx));
        })
        .detach();
    }

    fn open_image(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.screen.opening = true;
        self.screen.problem = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let result = cx.background_executor().spawn(async move { Picture::open(&path) }).await;
            let _ = this.update(cx, |this, cx| {
                this.screen.opening = false;
                match result {
                    Ok(picture) => {
                        let framing = Framing { fill: true, position: 50, start: 0, interval: picture.interval };
                        this.screen.chosen = Some(Chosen { name, picture: Arc::new(picture), framing });
                        this.redraw_screen(cx);
                    }
                    // The picture that was in the preview stays.
                    Err(e) => this.screen.problem = Some(Problem::Image(format!("{e:#}"))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Goes back to the factory picture in the preview.
    pub fn forget_image(&mut self, cx: &mut Context<Self>) {
        self.screen.chosen = None;
        self.screen.problem = None;
        self.screen.factory_of = None;
        self.show(None, cx);
        self.show_factory_image(cx);
    }

    pub fn edit_framing(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Framing)) {
        let Some(chosen) = &mut self.screen.chosen else { return };
        change(&mut chosen.framing);
        self.redraw_screen(cx);
        cx.notify();
    }

    /// Prepares the preview in the background. If the framing changes meanwhile, it prepares it again at the
    /// end: dragging a slider doesn't pile up work.
    fn redraw_screen(&mut self, cx: &mut Context<Self>) {
        if self.screen.drawing {
            return;
        }
        let Some(chosen) = &self.screen.chosen else { return };
        let (picture, framing) = (chosen.picture.clone(), chosen.framing);
        self.screen.drawing = true;
        cx.spawn(async move |this, cx| {
            let source = picture.clone();
            let drawn = cx.background_executor().spawn(async move { source.to_clip(framing).map(draw) }).await;
            let _ = this.update(cx, |this, cx| {
                this.screen.drawing = false;
                let Some(now) = &this.screen.chosen else { return };
                let is_current = now.framing == framing && Arc::ptr_eq(&now.picture, &picture);
                if Arc::ptr_eq(&now.picture, &picture) {
                    this.show(drawn, cx);
                }
                if !is_current {
                    this.redraw_screen(cx);
                }
            });
        })
        .detach();
    }

    /// Is the controller on the cable? (as of the last reading)
    pub fn is_wired(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| screen::is_wired(s.connect_type))
    }

    pub fn can_send_image(&self) -> bool {
        self.screen.shown.is_some() && self.can_talk() && self.is_wired()
    }

    /// Sends the preview's picture to the controller.
    pub fn send_image(&mut self, cx: &mut Context<Self>) {
        let Some(clip) = self.screen.shown.as_ref().map(|s| s.clip.clone()).filter(|_| self.can_send_image()) else { return };
        let live = Arc::new(Mutex::new((Stage::Waiting, 0)));
        self.screen.sending = SendState::Sending(Stage::Waiting, 0);
        cx.notify();
        let seen = live.clone();
        let ticker = cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(PROGRESS_EVERY).await;
            let (stage, percent) = *seen.lock().unwrap_or_else(|p| p.into_inner());
            let _ = this.update(cx, |this, cx| {
                this.screen.sending = SendState::Sending(stage, percent);
                cx.notify();
            });
        });
        cx.spawn(async move |this, cx| {
            let report = move |stage, percent| *live.lock().unwrap_or_else(|p| p.into_inner()) = (stage, percent);
            let result = cx.background_executor().spawn(async move { device::send_screen(&clip, report) }).await;
            drop(ticker);
            let _ = this.update(cx, |this, cx| {
                this.screen.sending = match result {
                    Ok(()) => SendState::Sent,
                    Err(e) => SendState::Failed(Problem::from_upload(&e)),
                };
                // The controller is restarting, or stuck on the serial port: no talking to it until the
                // presence watch sees it back. Without the cable, the upload didn't even start.
                if this.screen.sending != SendState::Failed(Problem::NotWired) {
                    this.link = Link::Offline(Problem::OutOfRange);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn show(&mut self, shown: Option<Shown>, cx: &mut Context<Self>) {
        if !self.screen.is_sending() {
            self.screen.sending = SendState::Idle;
        }
        // The graphics card keeps the picture until told it is no longer needed.
        if let Some(old) = std::mem::replace(&mut self.screen.shown, shown) {
            cx.drop_image(old.image, None);
        }
        cx.notify();
    }
}

fn draw(clip: Clip) -> Shown {
    let frames: Vec<Frame> = (0..clip.len())
        .map(|i| {
            // gpui expects blue, green, red.
            let bytes = clip.frame(i).flat_map(|Rgb(r, g, b)| [b, g, r, 255]).collect();
            Frame::new(RgbaImage::from_raw(WIDTH as u32, HEIGHT as u32, bytes).expect("um quadro inteiro"))
        })
        .collect();
    Shown { frames: frames.len(), interval: clip.interval(), image: Arc::new(RenderImage::new(frames)), clip: Arc::new(clip) }
}
