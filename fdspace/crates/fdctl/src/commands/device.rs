//! `list`, `info` and `reset`.

use super::trigger::send_trigger;
use anyhow::Result;
use fd_hid::{find_all, Dev};
use fd_proto::controller::{self, Side, TriggerMode};
use fd_proto::device::{classify, DeviceKind, VID_FLYDIGI, VID_SONY};
use fd_proto::frame::Ack;
use fd_proto::model::identify;
use hidapi::HidApi;

pub fn list(api: &HidApi) -> Result<()> {
    println!("Flydigi and Sony HID interfaces:");
    for d in api.device_list().filter(|d| d.vendor_id() == VID_FLYDIGI || d.vendor_id() == VID_SONY) {
        let kind = classify(d.vendor_id(), d.product_id(), d.usage_page());
        println!(
            "  {:04X}:{:04X}  iface {:>2}  usage {:04X}:{:04X}  {:<10} {}",
            d.vendor_id(),
            d.product_id(),
            d.interface_number(),
            d.usage_page(),
            d.usage(),
            kind.map(|k| format!("{k:?}")).unwrap_or_else(|| "-".into()),
            d.product_string().unwrap_or("")
        );
    }
    let found = find_all(api);
    println!("\nSelected: {}", found.iter().map(|f| format!("{:?}", f.kind)).collect::<Vec<_>>().join(", "));
    Ok(())
}

pub fn info(api: &HidApi, v: bool) -> Result<()> {
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    let hb = dev.request(controller::heartbeat(), |a| controller::parse_heartbeat(a).is_some())?;
    let hb = controller::parse_heartbeat(&Ack::parse(&hb).unwrap()).unwrap();
    let model = identify(hb.device_type);
    let opt = |s: &Option<String>| s.clone().unwrap_or_else(|| "-".into());
    let tested = if model.card.is_some() { "" } else { "; never tested: read only" };
    println!("Controller : {} ({}, DeviceType {}{tested})", model.name, model.code, hb.device_type);
    println!("Connection : {}", hb.connect_name());
    println!("Battery    : {}", hb.battery_text());
    println!("MAC        : {}", hb.mac);
    println!("Firmware   : {}", opt(&hb.firmware));
    println!(
        "  dongle {} | trigger {} | screen {} | adc {} | switch {} | nearlink {}",
        opt(&hb.dongle), opt(&hb.trigger), opt(&hb.screen), opt(&hb.adc), opt(&hb.switch), opt(&hb.nearlink)
    );
    match dev.request(controller::read_uid(), |_| true) {
        Ok(d) => println!("UID        : {}", controller::parse_uid(&Ack::parse(&d).unwrap()).unwrap_or_default()),
        Err(e) => println!("UID        : error ({e})"),
    }
    Ok(())
}

pub fn reset(api: &HidApi, v: bool) -> Result<()> {
    let dev = Dev::open(api, DeviceKind::Controller, v)?;
    dev.request(controller::enable_raw_data(Some(true), Some(false), None, None, None), |_| true)?;
    send_trigger(&dev, TriggerMode::Off, Side::Both, false)?;
    dev.send(controller::vibration(0, 0, 0, 0))?;
    println!("Controller back to normal: raw mode off, XInput on, triggers and vibration cleared.");
    Ok(())
}
