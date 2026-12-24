//! Screen (Ctrl+7): the picture on the controller's screen, the same in the 4 profiles. The upload only changes
//! the one shown while the controller is idle: the startup animation isn't touched.

use crate::app::{AppView, Link};
use crate::i18n::tr;
use crate::picture::INTERVAL;
use crate::screen::{Chosen, SendState};
use crate::theme::{Theme, Typography};
use crate::ui::components::{button, no_controller, note, segment, segmented, setting_row, switch_with_word, toggle, ButtonKind};
use crate::ui::page::{page, panel, stack, Page};
use crate::ui::panel::{self, with_value};
use crate::ui::settings::option_problem;
use crate::ui::slider::slider;
use fd_control::screen::Stage;
use fd_proto::screen::{HEIGHT, MAX_FRAMES, WIDTH};
use fd_proto::settings::Toggle;
use gpui::{canvas, div, prelude::*, px, relative, rgb, ClickEvent, Context, Corners, Div};

/// Largest width of the preview.
const PICTURE_W: f32 = 480.;
const CORNER: f32 = 10.;
const NAME_W: f32 = 240.;

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    if matches!(view.link, Link::Untested(_)) {
        return page(tr().screen, None, t).child(no_controller(view, t));
    }
    let controls = stack().child(image(view, t, cx)).child(sending(view, t, cx)).children(options(view, t, cx));
    page(tr().screen, None, t).child(at.columns(preview(view, t, at), controls))
}

fn preview(view: &AppView, t: &Theme, at: &Page) -> Div {
    let width = at.column_inner().min(PICTURE_W);
    let screen = div().w(px(width)).h(px(width * HEIGHT as f32 / WIDTH as f32)).rounded(px(CORNER)).bg(rgb(0x000000));
    let screen = match &view.screen.shown {
        Some(shown) => {
            let (image, frame) = (shown.image.clone(), view.screen.frame());
            let paint = move |b, _, window: &mut gpui::Window, _: &mut gpui::App| {
                if let Err(e) = window.paint_image(b, b, Corners::all(px(CORNER)), image, frame, false) {
                    eprintln!("[screen preview] {e:#}");
                }
            };
            screen.child(canvas(|_, _, _| {}, paint).size_full())
        }
        // On black, in any theme.
        None => screen.flex().items_center().justify_center().ts_body().text_color(rgb(0x8A8F98)).child(tr().no_image),
    };
    panel(t)
        .child(panel::title(tr().preview, false, div(), t).pb(px(10.)))
        .child(div().flex().justify_center().py(px(12.)).child(screen))
}

fn image(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let opening = view.screen.opening;
    let label = if opening { tr().opening_image } else { tr().choose_image };
    let choose = button("choose-image", label, ButtonKind::Normal, !opening, t)
        .when(!opening, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.choose_image(cx))));
    let actions = div()
        .flex()
        .gap(px(8.))
        .when(view.screen.chosen.is_some(), |d| {
            let factory = button("factory-image", tr().factory_image, ButtonKind::Quiet, true, t);
            d.child(factory.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.forget_image(cx))))
        })
        .child(choose);
    let rows = match (&view.screen.chosen, &view.screen.shown) {
        (Some(chosen), _) => chosen_rows(chosen, t, cx),
        (None, Some(shown)) => vec![file_row(tr().factory_image.into(), shown.frames, t)],
        (None, None) => Vec::new(),
    };
    let problem = view.screen.problem.as_ref().map(|why| div().pt(px(8.)).ts_note().text_color(t.error).child(why.text()));
    panel(t)
        .child(panel::title(tr().image, false, actions, t).pb(px(10.)))
        .children(rows)
        .children(problem)
        .child(div().pt(px(8.)).child(note(tr().image_formats, t)))
}

fn file_row(name: String, frames: usize, t: &Theme) -> Div {
    let name = div().max_w(px(NAME_W)).truncate().ts_body().text_color(t.text_muted).child(name);
    setting_row(tr().file, Some((tr().frames)(frames).into()), name, t)
}

fn chosen_rows(chosen: &Chosen, t: &Theme, cx: &mut Context<AppView>) -> Vec<Div> {
    let (picture, framing) = (&chosen.picture, chosen.framing);
    let mut rows = vec![file_row(chosen.name.clone(), picture.frame_count(), t)];
    if picture.has_surplus() {
        let segments = [true, false].into_iter().zip(tr().framings).map(|(fill, label)| {
            segment(label, framing.fill == fill, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.edit_framing(cx, |f| f.fill = fill)))
        });
        let segments = segmented(segments.collect::<Vec<_>>(), t);
        rows.push(setting_row(tr().framing, None, segments, t));
        if framing.fill {
            let change = cx.listener(|this, v: &i32, _, cx| this.edit_framing(cx, |f| f.position = *v as u8));
            let control = slider("image-position", framing.position as i32, 0..=100, true, t, change);
            rows.push(setting_row(tr().image_position, None, with_value(control, format!("{}%", framing.position), t), t));
        }
    }
    if picture.last_start() > 0 {
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_framing(cx, |f| f.start = *v as usize));
        let control = slider("image-start", framing.start as i32, 0..=picture.last_start() as i32, true, t, change);
        let about = (tr().image_start_note)(MAX_FRAMES);
        rows.push(setting_row(tr().image_start, Some(about.into()), with_value(control, (framing.start + 1).to_string(), t), t));
    }
    if picture.frame_count() > 1 {
        let change = cx.listener(|this, v: &i32, _, cx| this.edit_framing(cx, |f| f.interval = *v as u8));
        let control = slider("image-interval", framing.interval as i32, *INTERVAL.start() as i32..=*INTERVAL.end() as i32, true, t, change);
        rows.push(setting_row(tr().frame_time, None, with_value(control, format!("{} ms", framing.interval as u32 * 10), t), t));
    }
    rows
}

fn sending(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let enabled = view.can_send_image();
    let send = button("send-image", tr().send_image, ButtonKind::Primary, enabled, t)
        .when(enabled, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send_image(cx))));
    let line = |text: String, color| div().pt(px(8.)).ts_body().text_color(color).child(text);
    let state = match &view.screen.sending {
        SendState::Sending(stage, percent) => Some(progress(*stage, *percent, t)),
        SendState::Sent if view.link == Link::Online => Some(line(tr().image_sent.into(), t.text)),
        SendState::Sent => Some(line(tr().image_sent_restarting.into(), t.text)),
        SendState::Failed(why) => Some(line(why.text(), t.error)),
        // Why the button is dimmed, if it can be solved here.
        SendState::Idle if view.is_offline() || view.screen.shown.is_none() => None,
        SendState::Idle if view.ds.is_busy() => Some(line(tr().send_image_ds.into(), t.text_muted)),
        SendState::Idle if !view.is_wired() => Some(line(tr().send_image_wired.into(), t.text_muted)),
        SendState::Idle => None,
    };
    panel(t).child(panel::title(tr().controller_screen, false, send, t).pb(px(10.))).child(note(tr().send_image_note, t)).children(state)
}

fn progress(stage: Stage, percent: u8, t: &Theme) -> Div {
    let text = match stage {
        Stage::Waiting => tr().send_preparing.into(),
        _ => (tr().send_progress)(percent),
    };
    let bar = div().h(px(4.)).rounded(px(2.)).bg(t.rail).child(div().h_full().w(relative(percent as f32 / 100.)).rounded(px(2.)).bg(t.accent));
    div().pt(px(10.)).flex().flex_col().gap(px(8.)).child(bar).child(div().ts_body().text_color(t.text).child(text))
}

/// What the screen shows. Takes effect right away.
fn options(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Option<Div> {
    let settings = &view.snapshot.as_ref()?.settings;
    let enabled = view.can_change();
    let all = [(Toggle::ScreenAnimation, tr().show_image, Some(tr().show_image_note.into())), (Toggle::StatusBar, tr().status_bar, None)];
    let rows = all.into_iter().filter(|(option, ..)| option.read(settings).available).map(|(option, name, about)| {
        let on = option.read(settings).enabled;
        let switch = toggle(name, on, enabled, t)
            .when(enabled, |s| s.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.toggle_option(option, cx))));
        setting_row(name, about, switch_with_word(on, switch, t), t)
    });
    let failed = option_problem(view).map(|why| div().pt(px(8.)).ts_note().text_color(t.error).child(why));
    Some(panel(t).child(panel::title(tr().options_title, false, div(), t).pb(px(10.))).children(rows.collect::<Vec<_>>()).children(failed))
}
