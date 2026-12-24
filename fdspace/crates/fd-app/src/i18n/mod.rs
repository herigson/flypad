//! The app's texts in each language. Default: English.
//!
//! Each language is a file with a filled-in [`Strings`]; if a sentence is missing, it doesn't compile.
//! To add a language: create the file and include it in [`Lang`] and in [`Lang::strings`].
//! The pages use `tr().field`. The app's state keeps **what happened** (e.g.
//! `problem::Problem`), never the finished sentence: that way, changing languages works right away for everything.

mod en;
mod pt;

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Pt];

    /// The language's name in itself, so that people who can't read the current one find theirs.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pt => "Português",
        }
    }

    /// Code used in the preferences file.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Pt => "pt",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::En => &en::STRINGS,
            Lang::Pt => &pt::STRINGS,
        }
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn current() -> Lang {
    Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize]
}

pub fn set(lang: Lang) {
    let index = Lang::ALL.iter().position(|&l| l == lang).unwrap_or(0);
    CURRENT.store(index as u8, Ordering::Relaxed);
}

/// The texts in the current language.
pub fn tr() -> &'static Strings {
    current().strings()
}

pub struct Strings {
    /// Decimal separator for numbers.
    pub decimal: &'static str,

    // Sections of the menu
    pub home: &'static str,
    pub ds_mode: &'static str,
    pub sticks: &'static str,
    pub buttons: &'static str,
    pub gyro: &'static str,
    pub lights: &'static str,
    pub screen: &'static str,
    pub dock: &'static str,
    pub settings: &'static str,

    // State words
    pub on: &'static str,
    pub off: &'static str,
    pub none: &'static str,
    pub never: &'static str,
    pub reading: &'static str,
    pub disconnected: &'static str,

    // Actions
    pub open: &'static str,
    pub save: &'static str,
    pub try_again: &'static str,
    pub discard: &'static str,
    pub undo: &'static str,
    pub search_again: &'static str,

    // Connection and battery
    pub cable: &'static str,
    pub charging: &'static str,
    pub low_battery: &'static str,
    pub battery: &'static str,
    pub not_found_title: &'static str,
    pub not_found_help: &'static str,
    pub untested_title: fn(name: &str) -> String,
    pub untested_help: &'static str,
    pub offline_notice: fn(reason: &str) -> String,

    // Profiles
    pub profile_n: fn(n: u8) -> String,
    pub activating: &'static str,
    pub profile_menu: &'static str,
    pub read_all: &'static str,
    pub read_all_note: &'static str,
    pub quick_switch_note: &'static str,
    pub active_profile: &'static str,
    pub connection: &'static str,
    pub remapped_buttons: &'static str,
    pub macros: &'static str,
    pub choose_profile_note: &'static str,
    pub switch_save_first: &'static str,
    pub switch_pending_in: fn(n: u8) -> String,
    pub switch_offline: &'static str,
    pub switch_ds_mode: &'static str,

    // Buttons
    pub changed: &'static str,
    pub no_function: &'static str,
    pub default_key: fn(key: &str) -> String,
    pub macro_once: &'static str,
    pub macro_hold: &'static str,
    pub macro_toggle: &'static str,
    pub macro_pause: &'static str,
    pub macro_record: &'static str,
    pub macro_stop: &'static str,
    pub macro_add: &'static str,
    pub macro_remove: &'static str,
    pub macro_previous: &'static str,
    pub macro_next: &'static str,
    pub macro_recording: fn(presses: usize) -> String,
    pub macro_empty: &'static str,
    pub macro_start: &'static str,
    pub macro_hold_time: &'static str,
    pub macro_option: &'static str,
    pub paddles_note: &'static str,
    pub dpad_up: &'static str,
    pub dpad_down: &'static str,
    pub dpad_left: &'static str,
    pub dpad_right: &'static str,
    pub back_left: &'static str,
    pub back_right: &'static str,
    pub top_left: &'static str,
    pub top_right: &'static str,
    pub paddle_left: &'static str,
    pub paddle_right: &'static str,
    pub turbo: fn(key: &str, frequency: u8) -> String,
    pub turbo_off: &'static str,
    pub turbo_hold: &'static str,
    pub turbo_toggle: &'static str,
    pub turbo_speed: &'static str,
    pub turbo_rate: fn(per_second: u8) -> String,
    pub turbo_needs_function: &'static str,
    pub rename: &'static str,
    pub rename_note: &'static str,
    pub restore: &'static str,
    pub restore_factory: &'static str,
    pub restore_first_copy: &'static str,
    pub restore_none: &'static str,
    pub restore_note: &'static str,
    pub minutes_ago: fn(minutes: u64) -> String,
    pub differences: fn(n: usize) -> String,
    pub macro_word: &'static str,
    pub keyboard_or_special: &'static str,

    // Sticks and triggers
    pub stick_left: &'static str,
    pub stick_right: &'static str,
    pub trigger_left: &'static str,
    pub trigger_right: &'static str,
    pub copy_to: fn(name: &str) -> String,
    pub curve_names: [&'static str; 3],
    pub curve_custom: &'static str,
    pub curve_note: &'static str,
    pub stick_now: fn(name: &str, travel: u32, game: u32) -> String,
    pub center_zone: &'static str,
    pub center_sides: [&'static str; 2],
    pub edge_zone: &'static str,
    pub edge_sides: [&'static str; 2],
    pub stick_shape: &'static str,
    pub shape_square: &'static str,
    pub shape_circle: &'static str,
    pub trigger_modes: [&'static str; 6],
    pub trigger_mode_notes: [&'static str; 6],
    pub trigger_now: fn(name: &str, travel: u32) -> String,
    pub trigger_range: &'static str,
    pub trigger_range_note: &'static str,
    pub feel_start: &'static str,
    pub feel_resistance: &'static str,
    pub feel_pressure: &'static str,
    pub feel_strength: &'static str,
    pub feel_frequency: &'static str,
    pub feel_travel: &'static str,
    pub feel_intensity: &'static str,
    pub feel_ignore: &'static str,
    pub feel_stroke: &'static str,
    pub from_start: &'static str,
    pub from_start_note: &'static str,
    pub trigger_ds_note: &'static str,
    pub grips: &'static str,
    pub grip_left: &'static str,
    pub grip_right: &'static str,
    pub grip_left_range: &'static str,
    pub grip_right_range: &'static str,
    pub grip_note: &'static str,

    // Saving (status bar)
    pub pending: fn(n: usize) -> String,
    pub saving: &'static str,
    pub saved: &'static str,
    pub restored: &'static str,
    pub changed_showing_current: &'static str,
    pub uncertain_draft: &'static str,
    pub failed_unchanged: fn(why: &str) -> String,
    pub failed_uncertain: fn(why: &str) -> String,
    pub failed_conflict: fn(why: &str) -> String,
    pub block_offline: &'static str,
    pub block_ds_mode: &'static str,
    pub block_other_profile: fn(n: u8) -> String,
    pub block_reading: &'static str,
    pub block_capture: &'static str,
    pub block_empty_macro: fn(key: &str) -> String,

    // What the app is doing (status bar)
    pub doing_read_all: &'static str,
    pub doing_ds_start: &'static str,
    pub doing_ds_stop: &'static str,
    pub doing_read: &'static str,
    pub offline_status: &'static str,

    // Problems
    pub problem_not_found: &'static str,
    pub problem_out_of_range: &'static str,
    pub problem_no_reply: fn(detail: &str) -> String,
    pub problem_other_profile: fn(n: u8) -> String,
    pub problem_changed_outside: &'static str,
    pub problem_not_applied: &'static str,
    pub problem_backup: fn(detail: &str) -> String,
    pub problem_image: fn(detail: &str) -> String,
    pub problem_not_wired: &'static str,
    pub problem_send_stopped: fn(detail: &str) -> String,
    pub problem_ds_stopped: &'static str,
    pub problem_ds_unsupported: fn(name: &str) -> String,
    pub problem_ds_usbip: &'static str,

    // DualSense Mode
    pub driver_missing: &'static str,
    pub driver_missing_help: &'static str,
    pub driver_missing_note: &'static str,
    /// This build doesn't have the driver inside.
    pub driver_not_included: &'static str,
    pub driver_install: &'static str,
    pub driver_installing: &'static str,
    pub driver_installing_help: &'static str,
    pub driver_restart: &'static str,
    pub driver_restart_help: &'static str,
    pub driver_restart_now: &'static str,
    pub driver_restart_unsaved: &'static str,
    pub problem_driver_refused: &'static str,
    pub problem_driver: fn(detail: &str) -> String,
    pub problem_restart: fn(detail: &str) -> String,
    pub ds_starting: &'static str,
    pub ds_stopping: &'static str,
    pub ds_failed: &'static str,
    pub ds_intro: &'static str,
    pub ds_offline: &'static str,
    pub ds_steam: &'static str,
    pub ds_live: &'static str,
    pub ds_now: &'static str,
    pub ds_haptics: &'static str,
    pub ds_kick: &'static str,
    pub ds_kick_value: fn(level: u8, ms: u32) -> String,
    pub ds_defaults_note: &'static str,
    pub ds_live_note: &'static str,
    pub controller: &'static str,
    pub ds_virtual: &'static str,
    pub ds_reads: &'static str,
    pub ds_sent: &'static str,
    pub ds_pad_full: &'static str,
    pub ds_pad_no_audio: &'static str,
    pub ds_pad_flydigi: &'static str,
    pub ds_profile_note: &'static str,

    // Dock
    pub dock_absent: &'static str,
    pub dock_absent_help: &'static str,
    pub dock_failed: &'static str,
    pub doing_dock_read: &'static str,
    pub problem_dock_gone: &'static str,
    pub problem_dock_not_applied: &'static str,
    pub problem_dock_no_reply: fn(detail: &str) -> String,
    pub light_title: &'static str,
    pub dock_sync: &'static str,
    pub dock_sync_note: &'static str,
    pub effect: &'static str,
    /// In the order of `Effect::CHOICES`.
    pub dock_effects: [&'static str; 9],
    pub dock_effect_custom: &'static str,
    pub color: &'static str,
    pub colors: &'static str,
    pub hue: &'static str,
    pub saturation: &'static str,
    pub lightness: &'static str,
    pub brightness: &'static str,
    pub speed: &'static str,
    pub out_of: fn(n: u8, max: u8) -> String,
    pub direction: &'static str,
    /// Right, left, down, up.
    pub directions: [&'static str; 4],
    pub options_title: &'static str,
    pub dock_battery: &'static str,
    pub dock_battery_note: &'static str,
    pub dock_sleep: &'static str,
    pub dock_sleep_note: &'static str,
    pub dock_with_pc: &'static str,
    pub dock_with_pc_note: &'static str,
    pub dock_options_note: &'static str,
    pub save_dock: &'static str,
    pub pending_dock: &'static str,
    pub saving_dock: &'static str,
    pub saved_dock: &'static str,
    pub failed_dock: fn(why: &str) -> String,

    // Gyroscope
    pub gyro_use: &'static str,
    /// Off, left stick, right stick.
    pub gyro_targets: [&'static str; 3],
    pub gyro_off_note: &'static str,
    pub gyro_left_note: &'static str,
    pub gyro_right_note: &'static str,
    pub gyro_mouse_note: &'static str,
    pub gyro_way: &'static str,
    /// Toggled by each press; only while held.
    pub gyro_ways: [&'static str; 2],
    pub gyro_toggle_note: &'static str,
    pub gyro_hold_note: &'static str,
    pub gyro_key: &'static str,
    pub gyro_key_note: &'static str,
    pub gyro_second_key: &'static str,
    pub gyro_second_note: &'static str,
    pub gyro_no_key: &'static str,
    pub gyro_sensitivity: &'static str,
    pub gyro_compensation: &'static str,
    pub gyro_compensation_note: &'static str,
    pub gyro_ds_note: &'static str,
    pub gyro_rate_note: &'static str,
    pub gyro_now: &'static str,
    pub gyro_now_note: &'static str,
    /// In the sensor's order: forward/back, sideways, steering wheel.
    pub gyro_axes: [&'static str; 3],
    pub left_stick: &'static str,
    pub right_stick: &'static str,
    pub mouse: &'static str,

    // Settings
    pub device: &'static str,
    pub no_reading: &'static str,
    pub offline_values: &'static str,
    pub settings_later: &'static str,
    pub sleep_time: &'static str,
    pub report_rate: &'static str,
    pub stick_precision: &'static str,
    pub stick_sensitivity: &'static str,
    pub quick_switch: &'static str,
    pub quick_switch_keys: &'static str,
    pub option_failed: fn(why: &str) -> String,
    pub xbox_home: &'static str,
    pub stick_debounce: &'static str,
    pub auto_calibration: &'static str,
    pub rebound: &'static str,
    pub gyro_debounce: &'static str,
    pub status_bar: &'static str,
    pub audio: &'static str,
    /// Sensitivity, from the highest (14) to the lowest (20).
    pub sensitivities: [&'static str; 7],
    pub language: &'static str,
    pub theme: &'static str,
    pub dark: &'static str,
    pub light: &'static str,
    pub follow_windows: &'static str,
    pub shortcuts: &'static str,
    pub shortcut_names: [&'static str; 5],
    // Tray
    pub tray_open: &'static str,
    pub tray_quit: &'static str,
    pub tray_offline: &'static str,
    pub start_with_windows: &'static str,
    pub start_with_windows_note: &'static str,
    pub start_with_windows_failed: &'static str,
    pub app_note: &'static str,
    pub backup_note: &'static str,
    pub licenses: &'static str,
    pub licenses_text: &'static str,
    pub licenses_open: &'static str,

    // Lights
    /// In the order of the controller light's `Effect::CHOICES`.
    pub light_effects: [&'static str; 6],
    pub light_effect_other: &'static str,
    pub add_color: &'static str,
    pub remove_color: &'static str,
    pub cycle_time: &'static str,
    pub cycle_time_note: &'static str,
    pub preview: &'static str,
    pub light_with_vibration: &'static str,
    pub light_with_vibration_note: &'static str,
    pub light_from_dock: &'static str,
    pub light_unknown: &'static str,
    pub light_unknown_help: &'static str,

    // Controller's screen
    pub image: &'static str,
    pub choose_image: &'static str,
    pub image_formats: &'static str,
    pub opening_image: &'static str,
    pub factory_image: &'static str,
    pub no_image: &'static str,
    pub file: &'static str,
    pub frames: fn(n: usize) -> String,
    pub framing: &'static str,
    /// Fill the whole screen, show it whole.
    pub framings: [&'static str; 2],
    pub image_position: &'static str,
    pub image_start: &'static str,
    pub image_start_note: fn(max: usize) -> String,
    pub frame_time: &'static str,
    pub controller_screen: &'static str,
    pub send_image: &'static str,
    pub send_image_note: &'static str,
    pub send_image_wired: &'static str,
    pub send_image_ds: &'static str,
    pub send_preparing: &'static str,
    pub send_progress: fn(percent: u8) -> String,
    pub image_sent: &'static str,
    pub image_sent_restarting: &'static str,
    pub show_image: &'static str,
    pub show_image_note: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_is_the_default_and_languages_differ() {
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(Lang::ALL[0], Lang::default(), "CURRENT starts at 0");
        let (en, pt) = (Lang::En.strings(), Lang::Pt.strings());
        assert_eq!((en.home, pt.home), ("Home", "Início"));
        assert_eq!(((en.pending)(1), (en.pending)(2)), ("1 unsaved change".into(), "2 unsaved changes".into()));
        assert_eq!((pt.pending)(1), "1 alteração não gravada");
    }
}
