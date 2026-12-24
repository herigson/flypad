# Profiles and settings: commands and format

How to read and write the four profiles stored in the Apex 5, its settings and its lights. Everything here was checked on an Apex 5
with firmware 7.0.4.5 (profile protocol `0x0301`), unless it says otherwise.

Packets are described in the [HID protocol](03-hid-protocol.md). `d` is the reply without the report ID: `[5A][A5][cmd]...`.
Code: `fd-proto/src/settings.rs` and `fd-proto/src/profile/`; the operations are in `fd-control`.

## Two things to be careful about

**Another program may be talking to the controller.** Space Station's service starts with Windows, and the replies it gets reach
us too. Always check `d[2]` (command) and, in `A3`, `d[5]` (profile).

**Reading a profile makes it active.** On the Apex 5, `A3` switches to the profile it reads: lights, buttons and triggers change
with it. After reading, always go back with `A2 [active profile]`, even if the reading fails halfway.

## `03`: device settings

No payload. The reply:

| Byte | Content |
|---|---|
| `d[5]` | options this device **has**, one bit each |
| `d[6]` | options **turned on**, same bits |
| `d[7]`, `d[8]` | has / on: bit 0 screen picture, bit 1 audio |
| `d[9]` | minutes until sleep (0 = never) |
| `d[10]` | report rate: 1 = 1000 Hz, 2 = 500, 4 = 250, 8 = 125; 0 = can't be changed |
| `d[11]` | stick precision: 1 = 8 bits, 2 = 10, 3 = 12, 4 = 9, 5 = 11, 6 = 14, 7 = 16; 0 = can't be changed |
| `d[12]` | sensitivity: 14 (highest) to 20 (lowest), 17 = medium; 0 = can't be changed |

Bits of `d[5]` and `d[6]`: 0 quick profile switch, 1 Home as Xbox, 2 gyroscope debounce, 3 mapping switch, 4 stick debounce,
5 automatic calibration, 6 rebound, 7 status bar always on.

The Apex 5 answers 0 for the report rate, and doesn't have the gyroscope debounce.

### Changing them

`13 [option, 0 or 1]`. The reply isn't always a confirmation (options 8 and 9 don't confirm at all), so **read `03` again** to know
if it worked.

| Command | Option | Checked? |
|---|---|---|
| `13 [1, x]` | quick profile switch: hold Fn and press A, B, X or Y for profile 1 to 4 | yes |
| `13 [8, x]` | status bar always on | yes |
| `13 [9, x]` | show the screen picture | yes |
| `13 [2, x]` | Home as Xbox | no |
| `13 [3, x]`, `[4, x]` | gyroscope debounce, mapping switch | no |
| `13 [5, x]`, `[6, x]` | stick debounce, automatic calibration. Calibration needs the debounce | no |
| `13 [7, x]` | rebound | no |
| `13 [10, x]` | audio | no |
| `14`, `15`, `16` `[value]` | report rate, precision, sensitivity | no |
| `17 [minutes]` | time until sleep | no |

FlyPad only changes the checked ones.

## `A1`: active profile and versions

No payload. `d[5]` = active profile (0–3; 4–7 mean the same profile minus 4), `d[6..14]` = four versions, u16 LE. The version changes at
each save; `FFFF` = never saved.

FlyPad keeps the names of the profiles with their versions, so it only reads a profile again when its version changed. In raw mode the
controller still answers `A1` between the input packets, which is how DualSense Mode notices a switch made on the controller.

## `A3`: read a profile

Payload `[profile 0–3, 20]`, where 20 is the number of data bytes per packet. The reply is a series of
`[5A A5 A3][total][index][profile][20 bytes]`, which may come out of order. On the Apex 5 there are 42, that is, **840 bytes**.

## The profile block

| Bytes | Content |
|---|---|
| 0–1 | protocol version, u16 LE (`0x0301`) |
| 2 | 77 on the Apex 5; keep it |
| 3–12 | old lights; keep them |
| 13–108 | buttons: 32 × `[target, activation, frequency]` |
| 109–122 | sticks: 2 × `[curve, center, p1x, p1y, p2x, p2y, end]` |
| 123–136 | trigger travel: 2 × `[kind, zero, p1x, p1y, p2x, p2y, end]` |
| 137–144 | gyroscope: `[target, button, activation, compensation, sensitivity, sensitivity, mode, second button]` |
| 145–153 | grip vibration: `[0 = on, left (on, min, max, scale), right (same)]` |
| 154–182 | trigger vibration: `[on, 4 × 7 bytes]`. Not used by the Apex 5 |
| 183–184 | wheel, on other models; keep them |
| 185–224 | adaptive triggers: 2 × 20 bytes |
| 225–226 | the version, same as in `A1` |
| 230–767 | macros |
| 770–789 | name: UTF-16LE, up to 10 characters, ends at `FFFF` or `0000` |
| 790–813 | extra, sticks: 2 × `[curve, 9 points, circular, edge]` |
| 820–824 | extra: pause between the cycles of each macro, × 10 ms |
| 830–835 | extra: gyroscope smoothing |

The extra area exists when `protocol & 0xF ≥ 1`. **When writing, change only the bytes you understand** and keep the rest.

### Buttons

- `target` is a button id (list in `profile/keys.rs`: A 4, B 5, LB 10, RB 11, M1 18 … M6 23). 32 = macro; 254 = keyboard, mouse or
  special; 255 or anything else = the button itself.
- A `frequency` above 0 turns on turbo, in presses per second. `activation`: 1 = while held, 2 = on and off by a press.

### Sticks

- `center`, `edge` and `end` can be negative: a byte above 127 means `127 − byte` (137 = −10). Some profiles written by Space Station
  use two's complement instead (246 = −10), so we read both.
- Center above 0 = dead zone; below 0 = compensation for the game's dead zone. Edge above 0 = reaches the maximum before the end;
  below 0 = never reaches it.
- What the firmware uses is the curve of **9 points** in the extra area. `end` is always 127.

How the 9 points come from the choices, in % of the travel, with center `c` and edge `b`:

1. start = `(max(c,0), max(−c,0))`; end = `(100 − max(b,0), 100 + min(b,0))`.
2. Control points: `start + (end − start) × p / 127`, rounded.
3. Read the line start → p1 → p2 → end at x = 0, 12.5 … 100. Before the start, the first segment goes on downwards.
4. Round, limit to −50..100 and store with **50 added**.

A straight line gives `50 63 75 88 100 113 125 138 150`. Presets: default p1 = (63, 63), fast (64, 96), slow (64, 32), always with
p2 = (127, 127), center 0 and edge 0. Anything else is curve 3.

### Gyroscope

`target`: 0 off, then left stick, right stick and mouse. The second button only counts while the activation is "hold". Space Station
writes the same sensitivity in both bytes and uses the larger one. The mouse option needs its program on the PC, so FlyPad doesn't
offer it.

### Triggers

The Apex 5 only uses the adaptive area: 20 bytes per trigger, `[mode, 8 bytes to follow the grip, 1 byte, 10 parameters]`. The travel
and trigger vibration areas stay as they came.

| Mode | Shown as | Parameters, with the starting values |
|---|---|---|
| 0 | normal | start, end (0–255; 0 and 0 = whole travel) |
| 1 | racing | start 10 (0–192), resistance 30 |
| 2 | machine gun | start 30, force to begin 50, strength 50, frequency 17, match 1 |
| 3 | sniper | start 50, travel 60, resistance 60, 0, match 1 |
| 4 | lock | start 80 (20–200), 255, 1 |
| 5 | follows the grip | travel 1, frequency 128, 1, 90, 0 |

In mode 5 the bytes to follow the grip are `[2, filter 10, strength 50 (0–200), travel, 1, 1, frequency, 0]`; in the others the first one
is 0. After saving, the mode is also sent live (`51` or `52`) so it's felt right away.

### Macros

`[count, 5 offsets, units of 4 bytes...]`. Each macro is one unit `[button, number of steps u16 LE, activation]` and then one unit per
step, `[accumulated time u16 LE × 10 ms, button, event]`. Up to 5 macros sharing 133 units.

- Activation: 1 once, 2 while held, 3 on and off by a press.
- Events 2 and 3 move the left and right sticks. The "button" is then a direction: 160 center, 161 up, and clockwise to 168. It lasts
  until the next step of the same stick, so a macro has to go back to the center.

From protocol `0x0302` on, macros use another format and a separate command. We never saw a controller with it.

## Writing a profile

Only the **active** profile can be changed; activate it first with `A2 [profile]`. Two phases:

1. **Change the profile in use.** Compare the new block with the current one, 20 bytes at a time, and send each run of changed packets:
   `A4 [profile, first packet, count, 20]`, then one `A5 [i, 20 bytes]` per packet, with `i` counting **from 0 inside the run**. Each
   command is acknowledged and the change works right away.
2. **Save it permanently:** `A6 [new version, u16 LE]`. It may take up to 10 s. The controller also writes the version inside the block,
   in bytes 225–226.

Example: the name "Teste" in profile 4, without the report ID.

```
5A A5 A4 06 03 26 02 14 E9                              profile 3 (the fourth), packets 38 and 39
5A A5 A5 17 00 FF…FF 54 00 65 00 73 00 74 00 65 00 B7   bytes 760–779
5A A5 A5 17 01 FF…FF 00 32 3E 4B 57 64 70 7D 89 96 35   bytes 780–799
```

`A3` reads the copy **in use**, not the permanent one, and `A2` with the profile that is already active doesn't bring the permanent one
back.

### The safe sequence (`Controller::save_profile`)

If something fails halfway, the copy in use has a mix of old and new packets, and reading it shows the mix as if it had been saved. So:

1. Keep a copy of the profile on the PC. Without a copy, don't write.
2. Read again. The right profile must be active, and each packet must come from the block we started from, from the new one, or from an
   earlier attempt of ours. Anything else is a **conflict**, and nothing is sent.
3. Send the difference and **read it back before `A6`**.
4. Save. If the confirmation is lost, the version in `A1` tells whether it worked. Read and compare.
5. If it failed before saving, put the copy in use back as it was and check. Only then say that nothing changed.

It is tested with a simulated controller that loses packets, disconnects, corrupts data and changes the profile from outside
(`fd-control/src/fake.rs`).

### Going back to the factory profile

There is no special command in use: the factory profile is written like any other. Ours (`profile/factory.rs`) was read from an Apex 5
whose profiles 2, 3 and 4 had never been changed. They were identical, except for the number in the name.

## Lights (`A7`, `A8`, `A9`)

Each profile has a separate block of lights, 380 bytes, with the same steps: `A7 [profile, 20]` reads, `A8 [profile, first, count, 20]` and
`A9 [i, 20 bytes]` write, and the same `A6` saves everything.

| Byte | Content |
|---|---|
| 0–1 | version, `0x0300` |
| 2 | reacts to touch |
| 3, 4 | first and last frame of the cycle |
| 5 | speed, 1–100, 15 by default; lower is faster. Each unit is 0.1 s per frame, measured on the breathing effect |
| 6 | brightness, 1–100 |
| 7 | LEDs per frame: 12 |
| 8 | effect: 1 flow, 2 breathing, 3 gradient, 4 reacts to touch, 5 solid, 6 off, 7 default |
| 9 | special light while the grips vibrate |
| 10–19 | `FF` |
| 20–379 | 10 frames of 12 RGB LEDs |

**The PC draws the frames.** Solid uses frame 0. Gradient has one frame per color. Breathing alternates color and dark. Flow is a rainbow
that moves along the LEDs. The controller only plays them back.

**Where they are:** a line along the bottom of the body, between the grips, and, on the Super Saiyan edition (DeviceType 136), the letters in
a window on the left grip. LEDs 0–2 seem to be the window and 3–11 the line, from left to right. The direction was checked; which LED is
in the window is a deduction.

In FlyPad the lights travel at the end of the profile block (bytes 840–1219), so drafts, backups and Restore include them.
