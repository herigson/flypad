//! `CurveEditor` (DESIGN.md, section 6): how much the game gets (height) for each stick position
//! (width). The two points can be dragged; the bands in the background are the dead zones. With the stick
//! live, the mark shows where it is on the curve.

use crate::theme::Theme;
use crate::ui::drag::draggable;
use fd_proto::profile::response::StickResponse;
use gpui::{canvas, div, fill, point, prelude::*, px, relative, size, App, Bounds, Div, PathBuilder, Pixels, Point, Rgba, Stateful, Window};

const ID: &str = "curve";
const GRID: usize = 4;
const HANDLE: f32 = 12.;
const LIVE: f32 = 8.;

/// `travel`: how far the stick is from the center (0 to 1), if there is a live reading. `on_move`
/// gets the point (0 or 1) and the position in %.
pub fn curve_editor(
    side: f32,
    response: &StickResponse,
    travel: Option<f32>,
    enabled: bool,
    t: &Theme,
    on_move: impl Fn(&(usize, (f32, f32)), &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let line = response.polyline();
    let handles = [line[1], line[2]];
    let theme = *t;
    let el = div()
        .id(ID)
        .relative()
        .flex_none()
        .size(px(side))
        .rounded(px(8.))
        .bg(t.bg)
        .child(canvas(|_, _, _| {}, move |b, _, window, _| paint(b, &line, &theme, window)).absolute().size_full())
        .children(handles.map(|p| dot(p, HANDLE).border_2().border_color(if enabled { t.text } else { t.rail }).bg(t.bg)))
        .when_some(travel, |d, x| d.child(dot((x * 100., response.output(x) * 100.), LIVE).bg(t.accent)));
    if !enabled {
        return el;
    }
    let nearest = move |at| {
        let distance = |p: (f32, f32)| (p.0 - percent(at).0).hypot(p.1 - percent(at).1);
        // A tie (both together in the corner): the first one, which is the one with somewhere to go.
        (distance(handles[1]) < distance(handles[0])) as usize
    };
    draggable(el, ID, nearest, move |handle, at, window, cx| on_move(&(handle, percent(at)), window, cx))
}

/// Position on screen (y down) → position on the graph (y up), in %.
fn percent((x, y): (f32, f32)) -> (f32, f32) {
    (x * 100., (1. - y) * 100.)
}

fn dot((x, y): (f32, f32), diameter: f32) -> Div {
    let half = px(-diameter / 2.);
    div().absolute().left(relative(x / 100.)).top(relative(1. - y / 100.)).ml(half).mt(half).size(px(diameter)).rounded(px(diameter / 2.))
}

fn paint(b: Bounds<Pixels>, line: &[(f32, f32); 4], t: &Theme, window: &mut Window) {
    let at = |(x, y): (f32, f32)| point(b.left() + b.size.width * (x / 100.), b.bottom() - b.size.height * (y / 100.));
    let band = |from: f32, to: f32| Bounds::new(at((from, 100.)), size(b.size.width * ((to - from) / 100.), b.size.height));
    for (from, to) in [(0., line[0].0), (line[3].0, 100.)] {
        if to > from {
            window.paint_quad(fill(band(from, to), t.panel));
        }
    }
    for i in 1..GRID {
        let v = 100. * i as f32 / GRID as f32;
        window.paint_quad(fill(Bounds::new(at((v, 100.)), size(px(1.), b.size.height)), t.line));
        window.paint_quad(fill(Bounds::new(at((0., v)), size(b.size.width, px(1.))), t.line));
    }
    stroke(PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(4.)]), [at((0., 0.)), at((100., 100.))], t.rail, window);
    // Inside the dead zone and after the edge the line goes straight.
    let first = if line[0].0 > 0. { (0., 0.) } else { line[0] };
    let points = [first, line[0], line[1], line[2], line[3], (100., line[3].1)].map(at);
    stroke(PathBuilder::stroke(px(2.)), points, t.accent, window);
}

fn stroke<const N: usize>(mut path: PathBuilder, points: [Point<Pixels>; N], color: Rgba, window: &mut Window) {
    path.move_to(points[0]);
    points[1..].iter().for_each(|&p| path.line_to(p));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
