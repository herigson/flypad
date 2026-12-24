//! Settings: the controller's (for now only quick switch can be changed by the app) and the app's options.
//! Options the device doesn't have aren't shown (e.g. report rate on the Apex 5, which answers 0).

use crate::app::AppView;
use crate::i18n::{self, tr, Lang};
use crate::licenses;
use crate::options::OptionState;
use crate::prefs::Prefs;
use crate::system::startup;
use crate::theme::{Theme, ThemeMode, Typography};
use crate::ui::components::{button, data_row, heading, kbd, note, segment, segmented, setting_row, switch_with_word, toggle, ButtonKind};
use crate::ui::page::{page, panel, stack, Page};
use fd_proto::settings::{self, DeviceSettings, Feature, Toggle};
use gpui::{div, prelude::*, px, ClickEvent, Context, Div};

pub fn render(view: &AppView, t: &Theme, at: &Page, cx: &mut Context<AppView>) -> Div {
    let read = button("licenses", tr().licenses_open, ButtonKind::Normal, true, t).on_click(|_, _, _| licenses::open());
    let licenses = panel(t).flex_row().items_center().justify_between().gap(px(24.)).child(
        div().flex().flex_col().flex_1().min_w_0().gap(px(6.)).child(heading(tr().licenses, t)).child(note(tr().licenses_text, t)),
    ).child(read);
    page(tr().settings, None, t).child(at.columns(device(view, t, cx), stack().child(app(view, t, cx)).child(shortcuts(t)).child(licenses)))
}

fn device(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let offline = view.is_offline();
    let block = panel(t).child(heading(tr().device, t).pb(px(10.)));
    let Some(s) = view.snapshot.as_ref().map(|s| &s.settings) else {
        return block.child(note(tr().no_reading, t));
    };
    let on_off = |f: Feature| if f.enabled { tr().on } else { tr().off };
    let features = [
        (tr().xbox_home, s.xbox_home),
        (tr().stick_debounce, s.stick_debounce),
        (tr().auto_calibration, s.auto_calibration),
        (tr().rebound, s.rebound),
        (tr().gyro_debounce, s.motion_debounce),
        (tr().audio, s.audio),
    ];
    let values = div()
        .flex()
        .flex_col()
        .pt(px(8.))
        .border_t_1()
        .border_color(t.line)
        .child(data_row(tr().sleep_time, sleep_name(s.sleep_time), t))
        .when_some(settings::report_rate_hz(s.report_rate), |d, hz| d.child(data_row(tr().report_rate, format!("{hz} Hz"), t)))
        .when(s.precision != 0, |d| d.child(data_row(tr().stick_precision, settings::precision_name(s.precision), t)))
        .when(s.sensitivity != 0, |d| d.child(data_row(tr().stick_sensitivity, sensitivity_name(s.sensitivity), t)))
        .children(features.into_iter().filter(|(_, f)| f.available).map(|(name, f)| data_row(name, on_off(f), t)));
    let rows = div().flex().flex_col().when(s.quick_switch.available, |d| d.child(quick_switch(view, s, t, cx))).child(values);
    // Disconnected: the values are from the last reading; they are dimmed (45%), with the warning outside.
    let rows = if offline { rows.opacity(0.45) } else { rows };
    block
        .when(offline, |d| d.child(div().pb(px(10.)).ts_body().text_color(t.warn).child(tr().offline_values)))
        .child(rows)
        .child(note(tr().settings_later, t).pt(px(8.)))
}

fn quick_switch(view: &AppView, s: &DeviceSettings, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let on = s.quick_switch.enabled;
    let enabled = view.can_change();
    let switch = toggle("quick-switch", on, enabled, t)
        .when(enabled, |el| el.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_option(Toggle::QuickSwitch, cx))));
    div()
        .flex()
        .flex_col()
        .child(setting_row(tr().quick_switch, Some(tr().quick_switch_keys.into()), switch_with_word(on, switch, t), t))
        .when_some(option_problem(view), |d, why| d.child(div().pb(px(8.)).ts_note().text_color(t.error).child(why)))
}

/// Why the last change to a device setting didn't work.
pub fn option_problem(view: &AppView) -> Option<String> {
    match &view.option {
        OptionState::Failed(why) => Some((tr().option_failed)(&why.text())),
        _ => None,
    }
}

/// The shortcuts are only here: on the pages, the key labels got in the way.
fn shortcuts(t: &Theme) -> Div {
    let keys = ["Ctrl+1 – 9", "Ctrl+D", "Ctrl+S", "Ctrl+R", "F5"];
    let rows = keys.into_iter().zip(tr().shortcut_names).map(|(keys, what)| {
        div().flex().items_center().justify_between().h(px(32.)).child(div().ts_body().text_color(t.text_muted).child(what)).child(kbd(keys, t))
    });
    panel(t).child(heading(tr().shortcuts, t).pb(px(6.))).children(rows)
}

fn sleep_name(minutes: u8) -> String {
    match minutes {
        0 => tr().never.into(),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{m} min"),
    }
}

/// 14 (highest) to 20 (lowest).
fn sensitivity_name(raw: u8) -> &'static str {
    raw.checked_sub(14).and_then(|i| tr().sensitivities.get(i as usize)).copied().unwrap_or("?")
}

fn app(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let prefs = view.prefs;
    let themes = [(ThemeMode::Dark, tr().dark), (ThemeMode::Light, tr().light), (ThemeMode::System, tr().follow_windows)];
    let languages = Lang::ALL.map(|l| (l, l.name()));
    let theme = segmented(
        themes.map(|(mode, label)| {
            segment(label, prefs.theme == mode, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_prefs(Prefs { theme: mode, ..this.prefs }, cx)))
        }),
        t,
    );
    let language = segmented(
        languages.map(|(lang, label)| {
            segment(label, i18n::current() == lang, t)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_prefs(Prefs { lang, ..this.prefs }, cx)))
        }),
        t,
    );
    panel(t)
        .child(heading("App", t).pb(px(10.)))
        .child(setting_row(tr().language, None, language, t))
        .child(setting_row(tr().theme, None, theme, t))
        .child(start_with_windows(view, t, cx))
        .child(note(tr().app_note, t).pt(px(4.)))
        .child(note(tr().backup_note, t).pt(px(8.)))
}

fn start_with_windows(view: &AppView, t: &Theme, cx: &mut Context<AppView>) -> Div {
    let on = startup::is_enabled();
    let switch = toggle("start-with-windows", on, true, t).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_start_with_windows(!on, cx)));
    div()
        .flex()
        .flex_col()
        .child(setting_row(tr().start_with_windows, Some(tr().start_with_windows_note.into()), switch_with_word(on, switch, t), t))
        .when(view.startup_failed, |d| d.child(div().pb(px(8.)).ts_note().text_color(t.error).child(tr().start_with_windows_failed)))
}
