//! Tests with an Apex 5 turned on; they don't run in the usual `cargo test`:
//! `cargo test -p fd-dsmode --test hardware -- --ignored --nocapture`.
//! They turn DualSense Mode on for a few seconds and only read: nothing is written to the controller.

use fd_control::Controller;
use fd_dsmode::{Config, DsMode};
use hidapi::HidApi;
use std::time::{Duration, Instant};

#[test]
#[ignore = "precisa do Apex 5 ligado"]
fn pauses_to_read_the_profile_and_comes_back() {
    let api = HidApi::new().unwrap();
    let mode = DsMode::start(&api, Config::default()).unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(mode.session().latest_input().is_some(), "the stick position reaches whoever is looking");

    // The question about the active profile is answered in the middle of the input packets, with no pause.
    std::thread::sleep(Duration::from_secs(2));
    let answered = mode.session().slots();
    println!("active profile seen by the engine: {answered:?}");

    let ctl = Controller::open(&api, false).unwrap();
    let real = mode.session().pause_for(&ctl, || ctl.slots().unwrap()).unwrap();
    assert_eq!(answered, Some(real));
    for round in 1..=3 {
        let started = Instant::now();
        let (packets, block) = mode
            .session()
            .pause_for(&ctl, || {
                std::thread::sleep(Duration::from_millis(100)); // the packets already on their way
                let before = mode.stats().packets;
                let active = ctl.slots().unwrap().active;
                let block = ctl.read_active(active).unwrap();
                (mode.stats().packets - before, block)
            })
            .unwrap();
        println!("pause {round}: {} ms, {packets} packets during the reading", started.elapsed().as_millis());
        assert_eq!((packets, block.len()), (0, 1220));
        let after = mode.stats().packets;
        std::thread::sleep(Duration::from_millis(500));
        let resumed = mode.stats().packets - after;
        println!("  de volta: {resumed} pacotes em 500 ms");
        assert!(mode.is_running() && resumed > 50);
    }
    mode.stop().unwrap();
}
