//! A one-line text field (profile name). Enter or a click outside confirms; Esc gives up.
//!
//! [`Line`] is the editing itself, without interface. [`TextField`] connects it to gpui, including the
//! keyboard's composition of accents (`marked`).

use crate::theme::{Theme, Typography};
use gpui::{
    actions, canvas, div, prelude::*, px, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, KeyBinding, Pixels, Point, Subscription, UTF16Selection, Window,
};
use std::ops::Range;

actions!(text_field, [Backspace, Delete, Left, Right, Home, End, SelectAll, Paste, Copy, Confirm, Cancel]);

const CONTEXT: &str = "TextField";

pub fn key_bindings() -> Vec<KeyBinding> {
    let c = Some(CONTEXT);
    vec![
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("ctrl-a", SelectAll, c),
        KeyBinding::new("ctrl-v", Paste, c),
        KeyBinding::new("ctrl-c", Copy, c),
        KeyBinding::new("enter", Confirm, c),
        KeyBinding::new("escape", Cancel, c),
    ]
}

/// Text, selection (`start..end`, in bytes; empty = cursor) and the stretch being composed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Line {
    text: String,
    selection: Range<usize>,
    marked: Option<Range<usize>>,
    /// Largest size in UTF-16 units (the way the controller stores it).
    max: usize,
}

impl Line {
    fn new(text: &str, max: usize) -> Line {
        Line { text: text.into(), selection: 0..text.len(), marked: None, max }
    }

    /// Replaces `range` with `new`, cutting whatever goes over the limit.
    fn replace(&mut self, range: Range<usize>, new: &str) -> Range<usize> {
        let kept = self.text[..range.start].encode_utf16().count() + self.text[range.end..].encode_utf16().count();
        let mut room = self.max.saturating_sub(kept);
        let fits: String = new
            .chars()
            .filter(|c| !c.is_control())
            .take_while(|c| {
                let ok = c.len_utf16() <= room;
                room = room.saturating_sub(c.len_utf16());
                ok
            })
            .collect();
        self.text.replace_range(range.clone(), &fits);
        let inserted = range.start..range.start + fits.len();
        self.selection = inserted.end..inserted.end;
        inserted
    }

    fn insert(&mut self, range: Option<Range<usize>>, new: &str) {
        let range = range.or(self.marked.take()).unwrap_or(self.selection.clone());
        self.replace(range, new);
        self.marked = None;
    }

    fn compose(&mut self, range: Option<Range<usize>>, new: &str) {
        let range = range.or(self.marked.take()).unwrap_or(self.selection.clone());
        let inserted = self.replace(range, new);
        self.marked = (!inserted.is_empty()).then_some(inserted);
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }

    fn erase(&mut self, forward: bool) {
        let r = self.selection.clone();
        let range = match (r.is_empty(), forward) {
            (false, _) => r,
            (true, true) => r.start..self.after(r.start),
            (true, false) => self.before(r.start)..r.start,
        };
        self.replace(range, "");
    }

    fn move_to(&mut self, at: usize) {
        self.selection = at..at;
    }

    fn to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let count = |at: usize| self.text[..at].encode_utf16().count();
        count(r.start)..count(r.end)
    }

    fn from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        let byte = |units: usize| {
            let mut seen = 0;
            for (i, c) in self.text.char_indices() {
                if seen >= units {
                    return i;
                }
                seen += c.len_utf16();
            }
            self.text.len()
        };
        byte(r.start)..byte(r.end)
    }
}

pub enum TextFieldEvent {
    Confirm(String),
    Cancel,
}

pub struct TextField {
    line: Line,
    theme: Theme,
    focus: FocusHandle,
    /// Already confirmed or given up: losing the focus after that doesn't count.
    done: bool,
    _blur: Subscription,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl TextField {
    /// Opens with all of the text selected and the focus on it.
    pub fn new(text: &str, max: usize, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> TextField {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, _, cx| this.confirm(cx));
        TextField { line: Line::new(text, max), theme, focus, done: false, _blur: blur }
    }

    fn finish(&mut self, event: TextFieldEvent, cx: &mut Context<Self>) {
        if !std::mem::replace(&mut self.done, true) {
            cx.emit(event);
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let text = self.line.text.trim().to_string();
        self.finish(TextFieldEvent::Confirm(text), cx);
    }

    fn edit(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Line)) {
        change(&mut self.line);
        cx.notify();
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(&mut self, range: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let r = self.line.from_utf16(&range);
        actual.replace(self.line.to_utf16(&r));
        Some(self.line.text[r].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.line.to_utf16(&self.line.selection), reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.line.marked.as_ref().map(|r| self.line.to_utf16(r))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.edit(cx, |l| l.marked = None);
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, new: &str, _: &mut Window, cx: &mut Context<Self>) {
        let range = range.map(|r| self.line.from_utf16(&r));
        self.edit(cx, |l| l.insert(range, new));
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        _selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range.map(|r| self.line.from_utf16(&r));
        self.edit(cx, |l| l.compose(range, new));
    }

    /// Where Windows opens the composition window: below the field is enough.
    fn bounds_for_range(&mut self, _: Range<usize>, bounds: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        Some(bounds)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Render for TextField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let Range { start, end } = self.line.selection.clone();
        let part = |r: Range<usize>| div().flex_none().whitespace_nowrap().child(self.line.text[r].to_string());
        let caret = div().flex_none().w(px(1.)).h(px(16.)).bg(t.text);
        let (entity, focus) = (cx.entity(), self.focus.clone());
        div()
            .id("text-field")
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .relative()
            .flex()
            .items_center()
            .w_full()
            .h(px(30.))
            .px(px(8.))
            .overflow_hidden()
            .rounded(px(6.))
            .border_1()
            .border_color(t.accent)
            .bg(t.bg)
            .ts_body()
            .text_color(t.text)
            .cursor_text()
            .on_action(cx.listener(|this, _: &Backspace, _, cx| this.edit(cx, |l| l.erase(false))))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.edit(cx, |l| l.erase(true))))
            .on_action(cx.listener(|this, _: &Left, _, cx| {
                this.edit(cx, |l| l.move_to(if l.selection.is_empty() { l.before(l.selection.start) } else { l.selection.start }))
            }))
            .on_action(cx.listener(|this, _: &Right, _, cx| {
                this.edit(cx, |l| l.move_to(if l.selection.is_empty() { l.after(l.selection.end) } else { l.selection.end }))
            }))
            .on_action(cx.listener(|this, _: &Home, _, cx| this.edit(cx, |l| l.move_to(0))))
            .on_action(cx.listener(|this, _: &End, _, cx| this.edit(cx, |l| l.move_to(l.text.len()))))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.edit(cx, |l| l.selection = 0..l.text.len())))
            .on_action(cx.listener(|this, _: &Paste, _, cx| {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    this.edit(cx, |l| l.insert(None, &text));
                }
            }))
            .on_action(cx.listener(|this, _: &Copy, _, cx| {
                let selected = this.line.text[this.line.selection.clone()].to_string();
                if !selected.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(selected));
                }
            }))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Cancel, _, cx| this.finish(TextFieldEvent::Cancel, cx)))
            .child(part(0..start))
            .when(start == end, |d| d.child(caret))
            .when(start != end, |d| d.child(part(start..end).bg(t.rail)))
            .child(part(end..self.line.text.len()))
            // Only to receive the text typed through the system (accents, IME).
            .child(
                canvas(|_, _, _| (), move |bounds, (), window, cx| window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx))
                    .absolute()
                    .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_replaces_the_selection_and_respects_the_limit() {
        let mut l = Line::new("Padrão", 10);
        l.insert(None, "FPS");
        assert_eq!((l.text.as_str(), l.selection.clone()), ("FPS", 3..3));
        l.insert(None, " com acentuação");
        assert_eq!(l.text, "FPS com ac");
        assert_eq!(l.text.encode_utf16().count(), 10);
        l.insert(None, "x");
        assert_eq!(l.text, "FPS com ac");
    }

    #[test]
    fn accents_move_and_erase_whole_characters() {
        let mut l = Line::new("ação", 10);
        l.move_to(l.text.len());
        l.erase(false);
        l.erase(false);
        assert_eq!(l.text, "aç");
        let at = l.before(l.selection.start);
        l.move_to(at);
        l.erase(true);
        assert_eq!((l.text.as_str(), l.to_utf16(&(0..1))), ("a", 0..1));
        assert_eq!(Line::new("çã", 10).from_utf16(&(1..2)), 2..4);
    }

    #[test]
    fn composing_an_accent_ends_with_one_character() {
        let mut l = Line::new("", 10);
        l.compose(None, "~");
        l.insert(None, "ã");
        assert_eq!((l.text.as_str(), l.marked), ("ã", None));
    }
}
