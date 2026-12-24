//! What can be done to the CD2 dock (docs/08-dock.md). It is a separate device: it doesn't depend on the controller or
//! on DualSense Mode. What changes here takes effect right away and is stored in it.

use crate::{Transport, TIMEOUT};
use anyhow::{Context, Result};
use fd_hid::Dev;
use fd_proto::device::DeviceKind;
use fd_proto::dock::{self, DockInfo, LedConfig, Setting};
use fd_proto::frame::{Ack, Packet};
use hidapi::HidApi;

/// Connection to the dock.
pub struct Dock<T = Dev> {
    dev: T,
}

/// Everything it reports.
#[derive(Debug, Clone)]
pub struct DockState {
    pub info: DockInfo,
    pub led: LedConfig,
}

impl Dock {
    pub fn open(api: &HidApi, verbose: bool) -> Result<Dock> {
        Ok(Dock { dev: Dev::open(api, DeviceKind::Dock, verbose)? })
    }
}

impl<T: Transport> Dock<T> {
    pub fn with_transport(dev: T) -> Dock<T> {
        Dock { dev }
    }

    pub fn state(&self) -> Result<DockState> {
        Ok(DockState {
            info: self.ask(dock::heartbeat(), dock::parse_heartbeat).context("dock heartbeat")?,
            led: self.ask(dock::read_led_config(), dock::parse_led_config).context("dock light")?,
        })
    }

    pub fn uid(&self) -> Result<String> {
        self.ask(dock::read_uid(), dock::parse_uid)
    }

    /// `None` = no name stored.
    pub fn nickname(&self) -> Result<Option<String>> {
        self.ask(dock::read_nickname(), |a| Some(dock::parse_nickname(a)))
    }

    pub fn set_nickname(&self, name: &str) -> Result<()> {
        self.dev.request(dock::update_nickname(name), TIMEOUT, &|_| true).map(drop)
    }

    /// Changes an option and returns the state read back: the caller checks whether it worked.
    ///
    /// "Sleep while charging" and "show the charge" exclude each other: turning one on turns the other off first,
    /// as in Space Station.
    pub fn set(&self, setting: Setting, on: bool) -> Result<DockState> {
        let rival = match setting {
            Setting::SleepWhenCharging => Some(Setting::AnimationWhenCharging),
            Setting::AnimationWhenCharging => Some(Setting::SleepWhenCharging),
            Setting::LedSync | Setting::CloseWithSystem => None,
        };
        let now = self.ask(dock::heartbeat(), dock::parse_heartbeat)?;
        if let Some(rival) = rival.filter(|&r| on && now.is_on(r)) {
            self.send(dock::set(rival, false))?;
        }
        self.send(dock::set(setting, on))?;
        self.state()
    }

    /// Writes the light and returns the state read back.
    pub fn write_led(&self, led: &LedConfig) -> Result<DockState> {
        for p in dock::write_led_config(led) {
            self.send(p)?;
        }
        self.state()
    }

    /// Waits for the acknowledgment. If the dock refuses, reading back shows it.
    fn send(&self, p: Packet) -> Result<()> {
        self.dev.request(p, TIMEOUT, &|_| true).map(drop)
    }

    fn ask<R>(&self, p: Packet, parse: impl Fn(&Ack) -> Option<R>) -> Result<R> {
        let data = self.dev.request(p, TIMEOUT, &|a| parse(a).is_some())?;
        Ack::parse(&data).and_then(|a| parse(&a)).context("invalid reply from the dock")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fd_proto::dock::{cmd, Rgb};
    use std::cell::RefCell;
    use std::time::Duration;

    /// A fake dock: options (in the heartbeat's order) and the light, as they arrive in the packets.
    struct FakeDock {
        options: RefCell<[u8; 4]>,
        led: RefCell<Vec<u8>>,
        sent: RefCell<Vec<u8>>,
    }

    impl FakeDock {
        fn new() -> FakeDock {
            FakeDock { options: RefCell::new([0; 4]), led: RefCell::new(vec![5, 50, 3, 1, 1, 1, 2, 3]), sent: RefCell::default() }
        }
    }

    impl Transport for FakeDock {
        fn request(&self, p: Packet, _: Duration, accept: &dyn Fn(&Ack) -> bool) -> Result<Vec<u8>> {
            let payload = &p.bytes[5..];
            self.sent.borrow_mut().push(p.cmd);
            let mut ack = vec![0x5A, 0xA5, p.cmd, 2, 0, 0];
            match p.cmd {
                cmd::HEARTBEAT => {
                    ack.resize(18, 0);
                    ack.extend(*self.options.borrow());
                }
                cmd::READ_LED_CONFIG => {
                    ack.truncate(4);
                    ack.extend(self.led.borrow().iter());
                }
                cmd::SLEEP_WHEN_CHARGING => self.options.borrow_mut()[0] = payload[0],
                cmd::LED_SYNC => self.options.borrow_mut()[1] = payload[0],
                cmd::CLOSE_WITH_SYSTEM => self.options.borrow_mut()[2] = payload[0],
                cmd::ANIMATION_WHEN_CHARGING => self.options.borrow_mut()[3] = payload[0],
                cmd::LED_CONFIG_PACK => {
                    // [frames, period, brightness, mode, direction, number of colors, colors...]
                    let d = &payload[5..5 + payload[4] as usize];
                    *self.led.borrow_mut() = [&[d[3], d[2], d[1], d[4], d[5]], &d[6..]].concat();
                }
                _ => {}
            }
            assert!(accept(&Ack::parse(&ack).unwrap()));
            Ok(ack)
        }

        fn collect(&self, _: Packet, _: &mut dyn FnMut(&Ack) -> bool) -> Result<()> {
            unreachable!()
        }

        fn send(&self, _: Packet) -> Result<()> {
            unreachable!()
        }

        fn read(&self, _: Duration) -> Result<Option<Vec<u8>>> {
            unreachable!()
        }
    }

    #[test]
    fn writes_the_light_and_reads_it_back() {
        let dock = Dock::with_transport(FakeDock::new());
        let led = LedConfig { mode: 7, brightness: 80, period: 2, direction: 3, colors: vec![Rgb(9, 8, 7), Rgb(6, 5, 4)], frames: vec![] };
        assert_eq!(dock.write_led(&led).unwrap().led, led);
    }

    #[test]
    fn charging_options_exclude_each_other() {
        let dock = Dock::with_transport(FakeDock::new());
        assert!(dock.set(Setting::AnimationWhenCharging, true).unwrap().info.animation_when_charging);
        let info = dock.set(Setting::SleepWhenCharging, true).unwrap().info;
        assert_eq!((info.sleep_when_charging, info.animation_when_charging), (true, false));
        // Turning one off doesn't touch the other, and the light sync has no rival.
        dock.dev.sent.borrow_mut().clear();
        dock.set(Setting::LedSync, true).unwrap();
        assert_eq!(*dock.dev.sent.borrow(), [cmd::HEARTBEAT, cmd::LED_SYNC, cmd::HEARTBEAT, cmd::READ_LED_CONFIG]);
    }
}
