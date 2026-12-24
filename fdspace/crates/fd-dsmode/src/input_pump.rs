//! Controller -> virtual DualSense.
//!
//! Reads the Apex 5's raw packets (~250 Hz), converts them and passes them on to the virtual DS5.
//! Only sends when something changed (with the gyro, that is almost always).
//! It also notices when a trigger goes past a gun's wall (for the kick, if it is on).

use crate::session::Session;
use crate::shot_kick::{KickDetector, Walls};
use crate::virtual_pad::VirtualPad;
use crate::Counters;
use anyhow::Result;
use fd_hid::Dev;
use fd_proto::controller::Side;
use fd_proto::ds5::{to_ds5, Ds5Input, ExtraMapping};
use fd_proto::frame::Ack;
use fd_proto::input::RawInput;
use fd_proto::profile::parse_slots;
use fd_proto::remap::Remapper;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Where to tell that a trigger went past the wall (the output decides whether the kick is on).
pub struct KickSink {
    pub walls: Arc<Walls>,
    pub events: Sender<Side>,
}

pub fn run(
    dev: &Dev,
    pad: &mut VirtualPad,
    session: &Session,
    extra: &ExtraMapping,
    kick: KickSink,
    counters: &Counters,
    running: &AtomicBool,
) -> Result<()> {
    let started = Instant::now();
    let mut last: Option<Ds5Input> = None;
    let mut remapper = session.take_remapper().unwrap_or_else(|| Remapper::new(Vec::new(), Vec::new()));
    let mut detectors = [KickDetector::default(), KickDetector::default()];

    while running.load(Ordering::Relaxed) {
        let data = dev.read(Duration::from_millis(100))?;
        if session.is_paused() {
            // Release everything in the game: while paused the controller doesn't say if a button was released.
            let released = to_ds5(&RawInput::default(), extra);
            if last != Some(released) {
                pad.send(&released)?;
                last = Some(released);
            }
            continue;
        }
        if let Some(new) = session.take_remapper() {
            remapper = new;
        }
        let Some(data) = data else { continue };
        let Some(raw) = RawInput::parse(&data) else {
            // The reply to `output_worker`'s question; the others don't matter here.
            if let Some(slots) = Ack::parse(&data).as_ref().and_then(parse_slots) {
                session.publish_slots(slots);
            }
            continue;
        };
        session.publish(raw);
        counters.packets.fetch_add(1, Ordering::Relaxed);

        let report = to_ds5(&remapper.apply(&raw, started.elapsed()), extra);
        if last != Some(report) {
            pad.send(&report)?;
            counters.sent.fetch_add(1, Ordering::Relaxed);
            last = Some(report);
        }

        // The kick follows the finger: it uses the physical triggers, not the remapped ones.
        let triggers = [(Side::Left, raw.lt), (Side::Right, raw.rt)];
        for (detector, (side, position)) in detectors.iter_mut().zip(triggers) {
            if detector.update(kick.walls.get(side), position) {
                let _ = kick.events.send(side);
            }
        }
    }
    Ok(())
}
