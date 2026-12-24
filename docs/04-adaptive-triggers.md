# Adaptive triggers and DualSense Mode

How a game's DualSense effects become what the Apex 5 triggers can do. Code: `fd-proto/src/ds5/` and `fd-dsmode`.

## What the firmware allows

The Apex 5 only accepts the ready-made modes in the [HID protocol](03-hid-protocol.md#adaptive-triggers-51-52). We know of no command
for an arbitrary force at each position, so every other effect has to be **approximated**.

A mode saved in a profile works without a PC. A game's effects change all the time, and the controller knows nothing about the
game: a program on the PC has to receive each effect, translate it and send a command. That is DualSense Mode.

## How DualSense Mode works

The controller never becomes a DualSense by itself. It all happens on the PC:

1. A virtual DualSense is created with usbip-win2 (`fd-usbds5`). Windows sees a wired one, with its sound card.
2. The controller is put in raw mode, and its Xbox output is turned off so games don't see two controllers moving.
3. Each raw packet becomes a DualSense input report, with the profile's remapping, dead zones, turbo and macros applied by us.
4. The game's output reports become trigger commands and vibration.
5. The haptics arrive as audio, in channels 3 and 4 of the virtual sound card, and become vibration in the grips. Some games,
   such as *Resident Evil Requiem*, use only this and never the classic rumble.

Found out on the way:

- Without a reply to confirm them, trigger commands can get lost over the dongle, so the current state is sent again every
  500 ms.
- Disabling the controller's Xbox interface in Windows needs an administrator and can stay pending until a restart. We only
  turn off its output (`11`).
- With raw mode and no Xbox output, the controller sends about 550 packets a second.

## The DualSense's effects

11 bytes per trigger, `[mode][p0..p9]`, as documented by the community (for example, Nielk1's *TriggerEffectGenerator*). In the USB
output report `02`, the right trigger starts at byte 11 and the left one at byte 22.

| Mode | Name | Parameters |
|---|---|---|
| `05` | Off | – |
| `01` | Simple feedback | p0 = start (0–255), p1 = force (0–255) |
| `02` | Simple weapon | p0 = start, p1 = end, p2 = force |
| `06` | Simple vibration | p0 = frequency, p1 = amplitude, p2 = position |
| `21` | Feedback | p0..p1 = active zones (10 bits, LE); p2..p5 = forces (3 bits per zone, value = force − 1) |
| `22` | Bow | p0..p1 = start and end zones; p2..p3 = (force − 1) \| (snap − 1) << 3 |
| `23` | Galloping | p0..p1 = start and end zones; p2 = second foot \| first foot << 3; p3 = frequency |
| `25` | Weapon | p0..p1 = one bit for the start zone and one for the end; p2 = force − 1 |
| `26` | Vibration | p0..p1 = active zones; p2..p5 = amplitudes (3 bits per zone); p8 = frequency |
| `27` | Machine | p0..p1 = zones; p2 = (A − 1) \| (B − 1) << 3; p3 = frequency; p4 = period |

## The translation

| DualSense | Apex 5 | How |
|---|---|---|
| Off | Off | – |
| Feedback | Race | starts at the first active zone; resistance from the average force |
| Weapon, Bow | Race | starts at the start zone; force from the calibration table. Recoil shook when passing the point |
| Vibration | Sniper (the mode that vibrates) | strength from the largest amplitude; same frequency |
| Galloping, Machine | Sniper | approximate frequency and amplitude |

The numbers come from comparing both controllers side by side: [calibration](09-calibration.md).

Commands are only sent when the result changes, with a minimum interval per trigger, and older ones waiting in line are dropped.
