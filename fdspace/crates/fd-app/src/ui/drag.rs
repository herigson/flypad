//! Clicking or dragging inside an element: the base of the sliders and the curve editor.

use gpui::{canvas, prelude::*, App, Bounds, Div, DragMoveEvent, EmptyView, MouseButton, MouseDownEvent, Pixels, Point, Stateful, Window};
use std::cell::Cell;
use std::rc::Rc;

/// What is being dragged: the element and which of its handles. The handle is chosen at the start and
/// doesn't change until released, even when passing over the other one.
struct Dragging {
    id: &'static str,
    handle: Cell<Option<usize>>,
}

/// Position as a fraction of width and height (0 to 1), from the top left corner.
pub type Spot = (f32, f32);

/// `nearest` says which handle is closest to the pointer; `on_move` gets the handle and the position.
/// The element has to be `relative`.
pub fn draggable(
    el: Stateful<Div>,
    id: &'static str,
    nearest: impl Fn(Spot) -> usize + 'static,
    on_move: impl Fn(usize, Spot, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    // The click only gives the position in the window; the canvas notes where the element ended up.
    let bounds: Rc<Cell<Bounds<Pixels>>> = Rc::default();
    let measured = bounds.clone();
    let nearest = Rc::new(nearest);
    let on_move = Rc::new(on_move);
    let (nearest_drag, on_drag) = (nearest.clone(), on_move.clone());
    el.child(canvas(move |b, _, _| measured.set(b), |_, _, _, _| {}).absolute().size_full())
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |e: &MouseDownEvent, window, cx| {
            let at = spot(e.position, bounds.get());
            on_move(nearest(at), at, window, cx);
        })
        .on_drag(Dragging { id, handle: Cell::new(None) }, |_, _, _, cx| cx.new(|_| EmptyView))
        .on_drag_move(move |e: &DragMoveEvent<Dragging>, window, cx| {
            let at = spot(e.event.position, e.bounds);
            let dragging = e.drag(cx);
            if dragging.id == id {
                let handle = dragging.handle.get().unwrap_or_else(|| nearest_drag(at));
                dragging.handle.set(Some(handle));
                on_drag(handle, at, window, cx);
            }
        })
}

fn spot(p: Point<Pixels>, b: Bounds<Pixels>) -> Spot {
    let part = |v: Pixels, from: Pixels, size: Pixels| if size > Pixels::ZERO { ((v - from) / size).clamp(0., 1.) } else { 0. };
    (part(p.x, b.left(), b.size.width), part(p.y, b.top(), b.size.height))
}
