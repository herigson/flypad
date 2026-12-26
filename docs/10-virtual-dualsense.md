# The virtual DualSense

How FlyPad shows games a complete wired DualSense (`fdspace/crates/fd-usbds5`), and what it took for a game to accept it.

The virtual driver that comes with Flydigi's app only takes 21 bytes of input and has no audio, so it can't carry the battery level, the
touchpad or **haptics** ([adaptive triggers](04-adaptive-triggers.md)). It still works as a second option (`fd-vds5`).

## The idea

[usbip-win2](https://github.com/vadimgrn/usbip-win2) is an open-source driver, signed by Microsoft, that creates a virtual USB port. An
ordinary program then plays the part of the whole device, speaking the USB/IP protocol over TCP on `127.0.0.1`. Windows loads its normal
drivers (HID and USB audio), and games see a **wired DualSense** with its 4-channel sound card.

```
FlyPad ── fd-usbds5 (USB/IP) ──▶ usbip-win2 ──▶ complete DualSense (HID + 4-channel audio)
```

Other projects do the same, and we learned from them:

| Project | Language, license | What we took from it |
|---|---|---|
| [DSZ / DualSense Studio](https://github.com/MaximumFreak/dsz) | Rust, MIT | The design of the USB/IP server. `fd-usbds5` is based on it |
| [dualsense-companion](https://github.com/vingt-2/dualsense-companion) | Python, MIT | With the real DualSense's `bInterval = 4`, usbip-win2 **never starts the audio**; use `1` |
| [XInputDualSense](https://github.com/oskaraanstad/XInputDualSense), [VIIPER](https://github.com/hbashton/VIIPER), [ds5-bt-haptics](https://github.com/yyusvf/ds5-bt-haptics), [PadSense-CE](https://github.com/PadSense/PadSense-CE) | several | Same technique |

## How it works

- The device is attached with `IOCTL_PLUGIN_HARDWARE_ONCE` (`CTL_CODE(0x22, 0x806, 0, 3)`) on usbip-win2's `GUID_VHCI` interface, and
  removed with `IOCTL_PLUGOUT_HARDWARE` (`0x801`). There is no `usbip.exe` and no service: the server lives inside the program.
- Transfers: control (descriptors, `SET_CONFIGURATION`, `SET_INTERFACE`, HID and audio requests), interrupt IN (the input report, sent
  again every 8 ms), interrupt OUT (output report 0x02: triggers, rumble, LEDs) and **isochronous OUT** (audio: 4 channels, 48 kHz, i16;
  channels 3 and 4 are the haptics).
- **Haptics → vibration.** The peak of channels 3 and 4 in each audio block drives the left and right motors.
- **Motion.** The Apex's gyroscope and accelerometer, turned into the DualSense's axes. Checked against a real DualSense making the same movements
  (`cargo run -p fd-usbds5 --example motion`, with `--real` for the real one): the third axis points the other way, and 1 g is 8192 on the
  DualSense and 4096 on the Apex. Version 0.1.0 had both wrong.
- **Battery.** The level in the Apex's heartbeat goes in the report's status byte.
- Versions: use **usbip-win2 0.9.8.1** and avoid 0.9.7.8. The layout of the IOCTL changes between versions.
- Installing it: `system/driver.rs` in `fd-app` runs the official installer, which goes inside `flypad.exe`. Its exit code can't be trusted
  (0.9.8.1 sometimes crashes with 0xC0000374 while closing, with everything installed), so FlyPad looks for the driver itself. The USB
  hubs restart during the installation, and so do the devices on them. `flypad.exe --install-driver` does the same without a window.
- HidHide isn't needed: there is no real DualSense to hide.

To try it without a game: `cargo run -p fd-usbds5 --example smoke`. Plugging took 2 ms, and Windows sent audio blocks right away.

## Windows changes the default sound device

When a DualSense shows up, real or virtual, Windows makes it the default output, and the game's sound would be lost in the "controller".
FlyPad reads the default before plugging it in (Core Audio, `IMMDeviceEnumerator`) and puts it back afterwards
(`IPolicyConfig::SetDefaultEndpoint`, the interface the Sound panel uses). Windows may change it more than once, so it keeps watching.

## When a game ignores the controller

The first version worked in Steam and in Windows' game controller panel, but *Resident Evil Requiem* ignored it. The same game accepted the
one from Flydigi's driver, so we compared the two. What turned out **not** to be the cause:

| Tried | Result |
|---|---|
| Answering every feature report the descriptor declares, with zeros in the unknown ones | ignored |
| Product name `DualSense Wireless Controller` (`Wireless Controller` is the **DualShock 4**'s name) and `0x18` in input byte 54 | ignored |
| No serial number, like a real wired DualSense | ignored |
| HID interface only, without the sound card (`fdd --no-audio`) | ignored |
| Input reports based on a real one instead of zeros (`TEMPLATE` in `fd-proto/src/ds5/report.rs`) | ignored |

Process Monitor showed the game reading our device's `ContainerID` every 500 ms: it kept testing the device and turning it down.

**The cause was feature reports 0x20 and 0x22**, which describe the firmware and the hardware. Ours had only the date and version in 0x20,
and zeros in 0x22. Steam only looks at the date and version, so it was satisfied. With both filled in as on a real DualSense (and our own
address in 0x22), and the fixed bytes `08 25 00` in 0x09, the game ran its whole setup as soon as the device was plugged in: GET 0x09, GET 0x20, SET 0x08, GET 0x05
and an output report with the triggers off.

Two lessons for whoever debugs the next game:

- Requests for feature reports can't be seen from outside; Process Monitor doesn't show them. The server's own log is the only place, and
  it has to show **every** request. Ours showed only the first of each kind, and Steam's requests hid the game's.
- A game may not move the player to a controller that arrives while it is open. Turn on DualSense Mode **before** starting the game.

The changes that didn't solve it stayed, because they make the device closer to a real one. `fdctl ds5-features` shows the feature reports of
any DualSense, real or virtual, and `cargo run -p fd-usbds5 --example peek` shows its input; both only read.

## Checked in a game

*Resident Evil Requiem*, December 2026: menus and gameplay, the adaptive trigger when aiming, the real battery level in the game's icon, haptics as
vibration after each shot, and Windows' sound output kept where it was.
