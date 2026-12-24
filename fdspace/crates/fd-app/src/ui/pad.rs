//! The controller, front and back, with filled parts. Each model has its own drawing ([`Art`]), in a
//! module in this folder.
//!
//! The drawings are in `assets/pad-*.svg`, with `{{ ... }}` markers in place of the colors. Here they
//! are filled with the theme's colors and become an image; the chosen button is in `accent`. On top
//! are the click areas, in the drawing's own measures. The pressed button and the one under the
//! mouse light up in the shape of the part, taken from the same drawing.
//!
//! The live reading (sticks, triggers and pressed buttons) goes on top, in the same measures.

mod apex5;

use crate::app::AppView;
use crate::live::{position, travel};
use crate::theme::Theme;
use crate::ui::page::{panel, Page, VIEWS_GAP};
use fd_proto::input::RawInput;
use fd_proto::model::Model;
use fd_proto::profile::response::StickResponse;
use fd_proto::profile::Hand;
use gpui::{div, img, prelude::*, px, relative, ClickEvent, Context, Div, Image, ImageFormat, Rgba, SharedString};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// The drawing of a controller.
pub struct Art {
    front: &'static str,
    back: &'static str,
    /// Buttons that can be chosen, by their [`keys`](fd_proto::profile::keys) number; M1–M6 follow `editor::key_label`.
    hotspots: &'static [Hotspot],
}

fn find(model: &Model) -> Option<&'static Art> {
    match model.code {
        "k5" => Some(&apex5::ART),
        _ => None,
    }
}

/// Every controller with a card has one (checked in the tests).
pub fn art(model: &Model) -> &'static Art {
    find(model).unwrap_or(&apex5::ART)
}

impl Art {
    fn template(&self, side: Side) -> &'static str {
        match side {
            Side::Front => self.front,
            Side::Back => self.back,
        }
    }

    fn spot(&self, key: u8) -> Option<&'static Hotspot> {
        self.hotspots.iter().find(|s| s.key == key)
    }

    fn on(&self, side: Side) -> impl Iterator<Item = &'static Hotspot> {
        self.hotspots.iter().filter(move |s| s.side == side)
    }
}

/// `viewBox="12 14 736 512"` of both views, in every drawing.
pub const VIEW: (f32, f32, f32, f32) = (12., 14., 736., 512.);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Front,
    Back,
}

/// Click area in the drawing's units: center, width and height.
pub struct Hotspot {
    pub key: u8,
    /// Name of the part in the drawing's markers.
    part: &'static str,
    pub side: Side,
    cx: f32,
    cy: f32,
    w: f32,
    h: f32,
}

/// How far a part may go beyond its click area, in the drawing's units.
const PIECE_MARGIN: f32 = 14.;

const fn spot(key: u8, part: &'static str, side: Side, cx: f32, cy: f32, w: f32, h: f32) -> Hotspot {
    Hotspot { key, part, side, cx, cy, w, h }
}

/// What can be chosen in the drawing and who gets the choice.
#[derive(Clone, Copy)]
pub struct Choice {
    pub art: &'static Art,
    /// `None` = all of the drawing's.
    pub keys: Option<&'static [u8]>,
    pub selected: Option<u8>,
    pub enabled: bool,
    pub on_pick: fn(&mut AppView, u8, &mut Context<AppView>),
}

impl Hotspot {
    /// Click area: a block the size of the part, on top of it, in a view `view_w` wide.
    fn cover(&self, view_w: f32) -> Div {
        let (left, top, vw, vh) = VIEW;
        let scale = view_w / vw;
        // Sticks and A, B, X, Y are round; the rest has rounded corners.
        let radius = if self.w == self.h { self.w / 2. * scale } else { 8. };
        div()
            .absolute()
            .left(relative((self.cx - self.w / 2. - left) / vw))
            .top(relative((self.cy - self.h / 2. - top) / vh))
            .w(relative(self.w / vw))
            .h(relative(self.h / vh))
            .rounded(px(radius))
    }

    /// The part lit up, in its shape, to put inside `cover`.
    fn glow_in_cover(&'static self, art: &'static Art, view_w: f32, glow: Glow, t: &Theme) -> Div {
        let scale = view_w / VIEW.2;
        let (_, _, w, h) = self.piece_box();
        div()
            .absolute()
            .left(px(-PIECE_MARGIN * scale))
            .top(px(-PIECE_MARGIN * scale))
            .w(px(w * scale))
            .h(px(h * scale))
            .child(img(image(art, Figure::Piece(self.key, glow), t)).size_full())
    }

    /// `viewBox` of the part alone. An image the size of the view for each one used more than 100 MB.
    fn piece_box(&self) -> (f32, f32, f32, f32) {
        let m = PIECE_MARGIN;
        (self.cx - self.w / 2. - m, self.cy - self.h / 2. - m, self.w + 2. * m, self.h + 2. * m)
    }
}

/// Panel with the front and the back at the same size, leaving `below` of height for the rest of the
/// page. Shows the live reading and the settings in `block`.
pub fn both_views(page: &Page, below: f32, choice: Choice, block: &[u8], live: Option<&RawInput>, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let width = page.view_width(below, VIEW.2 / VIEW.3);
    let marks = live.map(|raw| LiveMarks {
        sticks: Hand::BOTH.map(|hand| {
            let physical = position(raw, hand);
            (physical, StickResponse::read(block, hand).apply(physical.0, physical.1))
        }),
        triggers: Hand::BOTH.map(|hand| travel(raw, hand)),
        buttons: raw.buttons,
    });
    let mut figure = |side: Side| {
        let marks = marks.as_ref().map(|m| live_marks(choice.art, side, width, choice.selected, m, t)).unwrap_or_default();
        view(side, width, choice, t, cx).children(marks)
    };
    let (front, back) = (figure(Side::Front), figure(Side::Back));
    panel(t).py(px(20.)).flex_row().justify_center().gap(px(VIEWS_GAP)).child(front).child(back)
}

/// A still view, with nothing to choose.
pub fn picture(art: &'static Art, side: Side, width: f32, t: &Theme) -> Div {
    frame(width).child(img(image(art, Figure::View(side, None), t)).size_full())
}

/// The height follows the drawing's proportion.
fn frame(width: f32) -> Div {
    div().relative().flex_none().w(px(width)).h(px(width * VIEW.3 / VIEW.2))
}

fn view(side: Side, width: f32, choice: Choice, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let art = choice.art;
    let spots = art.on(side).filter(|s| choice.keys.is_none_or(|keys| keys.contains(&s.key))).map(|s| {
        let key = s.key;
        let group = SharedString::from(format!("pad-{key}"));
        s.cover(width).id(("pad", key as u32)).when(choice.enabled, |d| {
            d.cursor_pointer()
                .when(choice.selected != Some(key), |d| {
                    let glow = s.glow_in_cover(art, width, Glow::Hover, t).invisible().group_hover(group.clone(), |s| s.visible());
                    d.group(group).child(glow)
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| (choice.on_pick)(this, key, cx)))
        })
    });
    // A button of the other view doesn't change this one.
    let selected = choice.selected.filter(|&key| art.on(side).any(|s| s.key == key));
    frame(width).child(img(image(art, Figure::View(side, selected), t)).size_full()).children(spots)
}

/// Where the sticks and triggers are now, on top of the view: on a stick, the hollow dot is the physical
/// position and the full one is what the game gets; on a trigger, the bar shows how far it is pressed; a pressed button lights up.
struct LiveMarks {
    /// Physical and in the game, −1 to 1, y up. Left and right.
    sticks: [((f32, f32), (f32, f32)); 2],
    /// 0 to 1, left and right.
    triggers: [f32; 2],
    /// One bit per button number.
    buttons: u32,
}

/// How far the dot moves in the drawing with the stick at the end of its travel.
const STICK_REACH: f32 = 38.;

fn live_marks(art: &'static Art, side: Side, width: f32, selected: Option<u8>, marks: &LiveMarks, t: &Theme) -> Vec<Div> {
    let (_, _, vw, vh) = VIEW;
    let find = |key: u8| art.spot(key).filter(|s| s.side == side);
    // LT and RT have their own bar.
    let lit = art.on(side).filter(|s| !matches!(s.key, 12 | 13) && marks.buttons >> s.key & 1 == 1);
    let mut out: Vec<Div> = lit.map(|s| s.cover(width).child(s.glow_in_cover(art, width, Glow::Pressed, t))).collect();
    for (key, (physical, game)) in [14, 15].into_iter().zip(marks.sticks) {
        let Some(s) = find(key) else { continue };
        let dot = |(x, y): (f32, f32), d: f32| {
            div()
                .absolute()
                .left(relative((s.cx + x * STICK_REACH - VIEW.0) / vw))
                .top(relative((s.cy - y * STICK_REACH - VIEW.1) / vh))
                .ml(px(-d / 2.))
                .mt(px(-d / 2.))
                .size(px(d))
                .rounded(px(d / 2.))
        };
        // The chosen stick is already in `accent`.
        let (outer, inner) = if selected == Some(key) { (t.on_accent, t.on_accent) } else { (t.text, t.accent) };
        out.push(dot(physical, 12.).border_2().border_color(outer));
        out.push(dot(game, 6.).bg(inner));
    }
    for (key, travel) in [12, 13].into_iter().zip(marks.triggers) {
        let Some(s) = find(key) else { continue };
        out.push(
            div()
                .absolute()
                .left(relative((s.cx - s.w / 2. - VIEW.0) / vw))
                .top(relative((s.cy + s.h / 2. - VIEW.1) / vh))
                .w(relative(travel * s.w / vw))
                .h(px(4.))
                .rounded(px(2.))
                .bg(t.accent),
        );
    }
    out
}

/// Why a part is lit without being chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Glow {
    Hover,
    Pressed,
}

impl Glow {
    fn opacity(self) -> f32 {
        match self {
            Glow::Hover => 0.18,
            Glow::Pressed => 0.45,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Figure {
    /// A whole view, with the chosen button.
    View(Side, Option<u8>),
    /// Only the button's part, in its place in the view.
    Piece(u8, Glow),
}

impl Figure {
    fn svg(self, art: &Art, t: &Theme) -> String {
        match self {
            Figure::View(side, selected) => fill(art.template(side), selected.and_then(|key| art.spot(key)), t),
            Figure::Piece(key, glow) => art.spot(key).map(|s| piece(art, s, glow, t)).unwrap_or_default(),
        }
    }
}

thread_local! {
    /// Ready images per controller (the address of its drawing), figure and theme.
    static CACHE: RefCell<HashMap<(*const Art, Figure, String), Arc<Image>>> = RefCell::new(HashMap::new());
}

fn image(art: &'static Art, figure: Figure, t: &Theme) -> Arc<Image> {
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry((std::ptr::from_ref(art), figure, hex(t.pad.body)))
            .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Svg, figure.svg(art, t).into_bytes())))
            .clone()
    })
}

/// A drawing with only the part's shape: the view's element that has its `f.` marker, without outline.
fn piece(art: &Art, spot: &Hotspot, glow: Glow, t: &Theme) -> String {
    let source = art.template(spot.side);
    let marker = format!("{{{{ f.{} }}}}", spot.part);
    let shape = source.find(&marker).and_then(|at| {
        let start = source[..at].rfind('<')?;
        let name = source[start + 1..].split(' ').next()?;
        let end = at + source[at..].find(&format!("</{name}>"))?;
        Some(format!("{}</{name}>", source[start..end].replace(&marker, &hex(t.accent))))
    });
    let (left, top, w, h) = spot.piece_box();
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{left} {top} {w} {h}"><g stroke="none" fill-opacity="{}">{}</g></svg>"#,
        glow.opacity(),
        shape.unwrap_or_default()
    )
}

/// Replaces the drawing's markers with the theme's colors.
fn fill(template: &str, selected: Option<&Hotspot>, t: &Theme) -> String {
    let part = selected.map(|s| s.part);
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{ ") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        let Some(end) = after.find(" }}") else { break };
        out.push_str(&hex(marker_color(&after[..end], part, t)));
        rest = &after[end + 3..];
    }
    out.push_str(rest);
    out.replace("currentColor", &hex(t.pad.line))
}

/// `f.` = fill of a part; `c.` = the letter on top of it.
fn marker_color(name: &str, selected: Option<&str>, t: &Theme) -> Rgba {
    match name.split_once('.') {
        Some(("f", part)) if Some(part) == selected => t.accent,
        Some(("c", part)) if Some(part) == selected => t.on_accent,
        Some(("c", _)) => t.pad.line,
        Some(_) => t.pad.part,
        None => match name {
            "body" => t.pad.body,
            "screen" => t.bg,
            _ => t.pad.plate,
        },
    }
}

fn hex(c: Rgba) -> String {
    let to = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    format!("#{:02X}{:02X}{:02X}", to(c.r), to(c.g), to(c.b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_proto::model::MODELS;

    /// The controllers with a card, with each one's drawing.
    fn drawn() -> impl Iterator<Item = (&'static Model, &'static Art)> {
        MODELS.iter().filter(|m| m.card.is_some()).map(|m| (m, find(m).unwrap_or_else(|| panic!("falta o desenho do {}", m.name))))
    }

    #[test]
    fn templates_have_no_markers_left() {
        let t = Theme::dark();
        for (model, art) in drawn() {
            for side in [Side::Front, Side::Back] {
                let svg = Figure::View(side, None).svg(art, &t);
                assert!(!svg.contains("{{"), "sobrou marcador: {}", model.name);
                assert!(!svg.contains("currentColor") && !svg.contains(&hex(t.accent)), "{}", model.name);
            }
        }
    }

    #[test]
    fn every_button_lights_its_own_part() {
        let t = Theme::dark();
        for (model, art) in drawn() {
            for spot in art.hotspots {
                let name = format!("{}: {}", model.name, spot.part);
                assert!(model.card.is_some_and(|card| card.keys.contains(&spot.key)), "{name} is not on the card");
                let svg = Figure::View(spot.side, Some(spot.key)).svg(art, &t);
                assert_eq!(svg.matches(&hex(t.accent)).count(), 1, "{name}");
                // Pressed or under the mouse: only that part, in the same shape.
                let alone = Figure::Piece(spot.key, Glow::Pressed).svg(art, &t);
                assert_eq!(alone.matches(&hex(t.accent)).count(), 1, "{name}");
                assert!(!alone.contains("{{") && !alone.contains("currentColor"), "{name}");
                assert_eq!(alone.matches("<path").count() + alone.matches("<circle").count() + alone.matches("<rect").count(), 1, "{name}");
            }
        }
    }
}
