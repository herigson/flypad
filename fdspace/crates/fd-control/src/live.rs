//! Live reading: the controller sends raw sticks, triggers and buttons while somebody is looking.

use crate::{Controller, Transport};
use anyhow::{bail, Result};
use fd_proto::controller::enable_raw_data;
use fd_proto::frame::Ack;
use fd_proto::input::{RawInput, CMD_RAW_INPUT};
use fd_proto::profile::{parse_slots, read_slots, Slots};
use std::time::{Duration, Instant};

/// With no packets for this long, the controller is gone.
const SILENCE: Duration = Duration::from_secs(3);

/// How often to ask for the active profile: it can be switched on the controller.
const ASK_SLOTS_EVERY: Duration = Duration::from_secs(1);

/// What arrives during a live reading.
pub enum Live {
    Input(RawInput),
    Slots(Slots),
}

impl<T: Transport> Controller<T> {
    /// Hands each raw packet and, every second, the active profile to `each` until it returns `false` or `running` ends. The
    /// controller keeps working on the PC (XInput isn't turned off), and raw mode is turned off at the
    /// end, even if the reading fails.
    pub fn stream_input(&self, running: impl Fn() -> bool, each: impl FnMut(Live) -> bool) -> Result<()> {
        self.dev().request(enable_raw_data(None, Some(true), None, None, None), crate::TIMEOUT, &|_| true)?;
        let result = self.pump(running, each);
        let off = self.dev().request(enable_raw_data(None, Some(false), None, None, None), crate::TIMEOUT, &|_| true);
        result?;
        off?;
        Ok(())
    }

    fn pump(&self, running: impl Fn() -> bool, mut each: impl FnMut(Live) -> bool) -> Result<()> {
        let mut heard = Instant::now();
        let mut asked = Instant::now();
        while running() {
            if asked.elapsed() >= ASK_SLOTS_EVERY {
                self.dev().send(read_slots())?;
                asked = Instant::now();
            }
            let packet = self.dev().read(Duration::from_millis(50))?;
            match packet.as_deref().and_then(parse) {
                Some(live) => {
                    heard = Instant::now();
                    if !each(live) {
                        break;
                    }
                }
                None if heard.elapsed() > SILENCE => bail!(fd_hid::HidError::NoReply(CMD_RAW_INPUT)),
                None => {}
            }
        }
        Ok(())
    }
}

fn parse(data: &[u8]) -> Option<Live> {
    let slots = || Ack::parse(data).as_ref().and_then(parse_slots).map(Live::Slots);
    RawInput::parse(data).map(Live::Input).or_else(slots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_input_from_the_active_profile() {
        let mut input = vec![0u8; 31];
        input[..3].copy_from_slice(&[0x5A, 0xA5, CMD_RAW_INPUT]);
        assert!(matches!(parse(&input), Some(Live::Input(_))));
        let slots = [0x5A, 0xA5, 0xA1, 1, 0, 2, 1, 0, 2, 0, 3, 0, 4, 0, 0xFF];
        assert!(matches!(parse(&slots), Some(Live::Slots(s)) if s.active == 2 && s.versions == [1, 2, 3, 4]));
        assert!(parse(&[0x5A, 0xA5, 0x01, 0]).is_none());
    }
}
