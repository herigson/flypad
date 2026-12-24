//! The active profile, read before turning raw mode on: in that mode the controller sends the
//! physical buttons, and the engine applies the profile (`fd_proto::remap::Remapper`).

use anyhow::{anyhow, Result};
use fd_control::Controller;
use fd_hid::Dev;
use fd_proto::ds5::{ExtraMapping, ExtraTarget};
use fd_proto::profile::{self, keys::KeyMapping, Profile};

pub fn read(dev: &Dev) -> Result<Profile> {
    let ctl = Controller::with_transport(dev);
    let active = ctl.slots()?.active;
    let block = ctl.read_active(active)?;
    profile::parse(active, &block).map_err(|e| anyhow!("unreadable active profile: {e}"))
}

/// A DualSense function asked for an extra button (`fdd`'s options) wins over the profile.
pub fn prefer_extras(keys: &mut [KeyMapping], extra: &ExtraMapping) {
    for (key, target) in [(18, extra.rear_right), (19, extra.rear_left), (22, extra.top_left), (23, extra.top_right)] {
        if target != ExtraTarget::None {
            if let Some(mapping) = keys.get_mut(key) {
                *mapping = KeyMapping::Same;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_extra_beats_the_profile() {
        let mut keys = vec![KeyMapping::Key(11); 32];
        prefer_extras(&mut keys, &ExtraMapping { rear_right: ExtraTarget::Touchpad, ..Default::default() });
        assert_eq!((keys[18], keys[19]), (KeyMapping::Same, KeyMapping::Key(11)));
    }
}
