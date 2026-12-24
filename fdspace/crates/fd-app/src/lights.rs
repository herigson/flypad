//! The lights in `AppView`. The controller's is part of the profile: it goes through its draft. Choosing
//! colors works the same for the controller and the dock ([`Lamp`]).

use crate::app::AppView;
use crate::color::{self, Hsv, Lamp, Picking};
use fd_proto::profile::light::{Effect, Light};
use fd_proto::Rgb;
use gpui::Context;
use std::time::Duration;

/// How long a frame of the effect lasts in the preview for each unit of the cycle time. Measured on
/// an Apex 5: in breathing with the cycle at 15, it takes 3 s from one
/// lit color to the next (2 frames).
const SECONDS_PER_PERIOD: f32 = 0.1;

/// What the Lights page keeps besides the draft.
#[derive(Default)]
pub struct LightsView {
    picking: Picking,
    /// The colors of the profile that was on the page, so that they come back after trying an effect that
    /// uses fewer (the block only stores the ones the effect uses).
    palette: (u8, Vec<Rgb>),
    /// Where in the cycle the preview is, in frames of the effect.
    pub preview_at: f32,
}

impl AppView {
    /// The controller's light in the active profile, with the draft.
    pub fn light(&self) -> Option<Light> {
        Light::read(self.shown_block()?)
    }

    pub fn set_light_effect(&mut self, effect: Effect, cx: &mut Context<Self>) {
        self.open_select = None;
        self.editing = None;
        let Some(light) = self.light() else { return };
        self.remember_colors(&light.colors);
        let palette = self.lights.palette.1.clone();
        self.edit_light(cx, |light| {
            light.colors.extend(palette.into_iter().skip(light.colors.len()));
            light.set_effect(effect);
        });
    }

    pub fn add_light_color(&mut self, cx: &mut Context<Self>) {
        self.editing = None;
        self.edit_light(cx, Light::add_color);
        let Some(light) = self.light() else { return };
        self.remember_colors(&light.colors);
        self.lights.picking.index = light.colors.len().saturating_sub(1);
    }

    /// Removes the chosen color.
    pub fn remove_light_color(&mut self, cx: &mut Context<Self>) {
        self.editing = None;
        let index = self.color_index(Lamp::Controller);
        self.edit_light(cx, |light| {
            if light.can_remove_color() {
                light.colors.remove(index);
            }
        });
        if let (Some(light), Some(slot)) = (self.light(), self.active_slot()) {
            self.lights.palette = (slot, light.colors);
        }
    }

    fn remember_colors(&mut self, now: &[Rgb]) {
        let Some(slot) = self.active_slot() else { return };
        if self.lights.palette.0 != slot {
            self.lights.palette = (slot, Vec::new());
        }
        let palette = &mut self.lights.palette.1;
        let more = palette.split_off(now.len().min(palette.len()));
        *palette = [now, &more].concat();
    }

    // ---- Preview ----

    /// Moves the preview's time on; `true` if the light changed.
    pub fn step_light(&mut self, passed: Duration) -> bool {
        let Some(light) = self.light().filter(|l| l.frames() > 1) else { return false };
        let frames = passed.as_secs_f32() / (light.period as f32 * SECONDS_PER_PERIOD);
        self.lights.preview_at = (self.lights.preview_at + frames) % light.frames() as f32;
        true
    }

    // ---- Colors, of the controller or the dock ----

    fn picking(&mut self, lamp: Lamp) -> &mut Picking {
        match lamp {
            Lamp::Controller => &mut self.lights.picking,
            Lamp::Dock => &mut self.dock.picking,
        }
    }

    /// The colors the effect in use lets you choose.
    pub fn lamp_colors(&self, lamp: Lamp) -> Vec<Rgb> {
        match lamp {
            Lamp::Controller => self.light().map(|l| l.colors).unwrap_or_default(),
            Lamp::Dock => self.dock.light().map(|l| l.colors[..l.effect.controls().colors].to_vec()).unwrap_or_default(),
        }
    }

    pub fn can_edit_lamp(&self, lamp: Lamp) -> bool {
        match lamp {
            Lamp::Controller => self.can_edit(),
            Lamp::Dock => self.dock.is_ready(),
        }
    }

    /// Which of the colors is being edited.
    pub fn color_index(&self, lamp: Lamp) -> usize {
        let index = match lamp {
            Lamp::Controller => self.lights.picking.index,
            Lamp::Dock => self.dock.picking.index,
        };
        index.min(self.lamp_colors(lamp).len().saturating_sub(1))
    }

    /// The color being edited.
    pub fn picked_color(&self, lamp: Lamp) -> Option<Rgb> {
        self.lamp_colors(lamp).get(self.color_index(lamp)).copied()
    }

    /// The color being edited, as the picker shows it.
    pub fn picked_hsv(&self, lamp: Lamp) -> Option<Hsv> {
        let picking = match lamp {
            Lamp::Controller => &self.lights.picking,
            Lamp::Dock => &self.dock.picking,
        };
        self.picked_color(lamp).map(|rgb| picking.shown(rgb))
    }

    pub fn select_color(&mut self, lamp: Lamp, index: usize, cx: &mut Context<Self>) {
        self.picking(lamp).index = index;
        self.editing = None;
        cx.notify();
    }

    pub fn set_color(&mut self, lamp: Lamp, color: Rgb, cx: &mut Context<Self>) {
        let index = self.color_index(lamp);
        match lamp {
            Lamp::Dock => self.edit_dock_light(cx, |light| light.colors[index] = color),
            Lamp::Controller => {
                self.edit_light(cx, |light| {
                    if let Some(at) = light.colors.get_mut(index) {
                        *at = color;
                    }
                });
                let colors = self.lamp_colors(lamp);
                self.remember_colors(&colors);
            }
        }
    }

    /// Changes the color being edited by hue, saturation or value.
    pub fn move_color(&mut self, lamp: Lamp, to: Hsv, cx: &mut Context<Self>) {
        self.picking(lamp).moved_to(to);
        self.set_color(lamp, to.to_rgb(), cx);
    }

    pub fn set_color_text(&mut self, lamp: Lamp, text: &str, cx: &mut Context<Self>) {
        if let Some(rgb) = color::from_hex(text) {
            self.set_color(lamp, rgb, cx);
        }
    }
}
