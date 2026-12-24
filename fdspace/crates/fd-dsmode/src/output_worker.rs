//! Game -> controller.
//!
//! Receives the virtual DualSense's output reports, translates trigger effects and vibration and
//! sends them to the Apex 5. It takes care to:
//! - respect the report's valid bits (only touches the trigger the game updated);
//! - coalesce: between one send and the next, only each trigger's latest state matters;
//! - keep a minimum gap between trigger commands;
//! - send the current state again from time to time: the trigger command has no acknowledgment and, over
//!   wireless, we have seen one get lost (docs/09-calibration.md).
//!
//! The ordinary vibration comes from three sources (rumble, haptics, kick), combined in
//! [`VibrationMixer`](crate::vibration::VibrationMixer).

use crate::session::Session;
use crate::tuning::Tuning;
use crate::shot_kick::{wall_for, Walls};
use crate::vibration::VibrationMixer;
use fd_hid::Dev;
use fd_proto::controller::{self, Side, TriggerMode};
use fd_proto::ds5::{parse_output, translate, Calibration, TriggerEffect};
use fd_proto::profile::read_slots;
use fd_usbds5::HapticsMeter;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often to ask which profile is active. The reply arrives in `input_pump`.
const ASK_SLOTS_EVERY: Duration = Duration::from_secs(1);

pub struct Options {
    /// Minimum gap between two trigger commands.
    pub trigger_gap: Duration,
    /// Pass the game's rumble on to the grip motors.
    pub rumble: bool,
    pub verbose: bool,
    /// Strength and position scales (see `fd_proto::ds5::Calibration`).
    pub calibration: Calibration,
    /// How often to send the triggers' current state again (`None` = never).
    pub refresh: Option<Duration>,
    /// Strength of the haptics and the kick, adjustable while the mode runs.
    pub tuning: Arc<Tuning>,
}

/// The output's side of the kick: where to publish the walls and where the signals come from.
pub struct KickSource {
    pub walls: Arc<Walls>,
    pub events: Receiver<Side>,
}

/// State of a trigger: what was sent to the controller and what is waiting to be sent.
#[derive(Default)]
struct TriggerSlot {
    sent: Option<TriggerMode>,
    pending: Option<TriggerMode>,
    last_effect: Option<TriggerEffect>,
}

/// Data sources for the worker, besides the output reports.
pub struct Inputs {
    pub reports: Receiver<Vec<u8>>,
    pub kick: KickSource,
    pub haptics: Option<Arc<HapticsMeter>>,
}

pub fn run(dev: &Dev, inputs: Inputs, opts: &Options, session: &Session, running: &AtomicBool) {
    let mut left = TriggerSlot::default();
    let mut right = TriggerSlot::default();
    let mut vibration = VibrationMixer::default();
    let mut last_game_rumble: Option<(u8, u8)> = None;
    let mut last_trigger_cmd = Instant::now() - opts.trigger_gap;
    let mut last_refresh = Instant::now();
    let mut last_asked = Instant::now();
    let mut was_paused = false;

    while running.load(Ordering::Relaxed) {
        // 1. Waits for a report and drains everything that arrived with it (only the latest stays).
        match inputs.reports.recv_timeout(Duration::from_millis(5)) {
            Ok(first) => {
                let mut batch = vec![first];
                batch.extend(inputs.reports.try_iter());
                for raw in batch {
                    absorb_report(&raw, &mut left, &mut right, &mut vibration, &mut last_game_rumble, opts);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        // 2. Haptics: the actuators' latest peak becomes ordinary vibration.
        if let Some(meter) = &inputs.haptics {
            vibration.set_haptics(meter.levels(), opts.tuning.haptics_gain());
        }

        // 3. Kick: publishes the current walls and fires pulses (if it is on now).
        for (side, slot) in [(Side::Left, &left), (Side::Right, &right)] {
            let wall = match (slot.last_effect, slot.sent) {
                (Some(effect), Some(mode)) => wall_for(&effect, &mode),
                _ => None,
            };
            inputs.kick.walls.set(side, wall);
        }
        let fired = inputs.kick.events.try_iter().count() > 0;
        if let (true, Some(kick)) = (fired, opts.tuning.kick()) {
            vibration.kick(kick.level, Instant::now() + kick.duration);
            if opts.verbose {
                eprintln!("[kick] pulse {} for {} ms", kick.level, kick.duration.as_millis());
            }
        }

        // Pause: keeps what the game asked for, without talking to the controller. Afterwards, sends the
        // triggers again, since saving or switching profiles may have changed them.
        if session.is_paused() {
            was_paused = true;
            continue;
        }
        if std::mem::take(&mut was_paused) {
            for slot in [&mut left, &mut right] {
                slot.pending = slot.pending.or(slot.sent);
            }
        }

        // 4. Ordinary vibration: only sent when the result of the mix changes.
        if let Some((l, r)) = vibration.next(Instant::now()) {
            let _ = dev.send(controller::vibration(l, r, 0, 0));
        }

        // 5. Sending again from time to time: queues the current state, in case one got lost.
        if let Some(every) = opts.refresh {
            if last_refresh.elapsed() >= every {
                for slot in [&mut left, &mut right] {
                    if slot.pending.is_none() {
                        slot.pending = slot.sent;
                    }
                }
                last_refresh = Instant::now();
            }
        }

        // 6. Asks for the active profile: it can be switched on the controller itself (Fn + letter).
        if last_asked.elapsed() >= ASK_SLOTS_EVERY {
            let _ = dev.send(read_slots());
            last_asked = Instant::now();
        }

        // 7. Sends the pending triggers, respecting the gap.
        for (side, slot) in [(Side::Left, &mut left), (Side::Right, &mut right)] {
            let Some(mode) = slot.pending else { continue };
            if last_trigger_cmd.elapsed() < opts.trigger_gap {
                continue; // tries again on the next round
            }
            if let Err(e) = dev.send(controller::force_trigger(mode, side, false)) {
                eprintln!("[trigger] could not send: {e}");
            }
            if opts.verbose && slot.sent != Some(mode) {
                eprintln!("[trigger] {side:?} <- {mode:?}");
            }
            slot.sent = Some(mode);
            slot.pending = None;
            last_trigger_cmd = Instant::now();
        }
    }
}

/// Interprets an output report and updates the wanted state (sending nothing yet).
fn absorb_report(
    raw: &[u8],
    left: &mut TriggerSlot,
    right: &mut TriggerSlot,
    vibration: &mut VibrationMixer,
    last_game_rumble: &mut Option<(u8, u8)>,
    opts: &Options,
) {
    let Some(out) = parse_output(raw) else {
        if opts.verbose {
            eprintln!("[output] unknown report ({} bytes): {}", raw.len(), fd_proto::frame::hex(raw));
        }
        return;
    };

    let levels = (out.motor_left, out.motor_right);
    if *last_game_rumble != Some(levels) {
        if opts.verbose {
            // Shows the flags too: if the game sends motors without the valid bits
            // (0x01/0x02 in flags0), they are ignored, and this is where to see it.
            eprintln!(
                "[rumble] left {:>3} right {:>3}  flags {:02X} {:02X}{}",
                levels.0,
                levels.1,
                out.flags0,
                out.flags1,
                if out.rumble_valid { "" } else { "  (ignored: no valid bit)" }
            );
        }
        if opts.rumble && out.rumble_valid {
            vibration.set_game(levels.0, levels.1);
        }
        *last_game_rumble = Some(levels);
    }

    for (slot, effect, name) in [(left, out.left, "L2"), (right, out.right, "R2")] {
        let Some(effect) = effect else { continue }; // the game didn't update this trigger
        if slot.last_effect == Some(effect) {
            continue;
        }
        slot.last_effect = Some(effect);
        let mode = translate(&effect, &opts.calibration);
        if opts.verbose {
            eprintln!("[effect] {name}: {effect:?} -> {mode:?}");
        }
        slot.pending = if slot.sent == Some(mode) { None } else { Some(mode) };
    }
}
