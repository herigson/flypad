# Controller HID protocol

How a program on the PC talks to the Apex 5. Everything marked *checked* was confirmed on an Apex 5 with firmware 7.0.4.5.
Code: `fdspace/crates/fd-proto/src/{frame,controller,input}.rs`.

## Finding the interface

- VID `37D7`, PID `2xxx` (except `28xx`, `2503` and `2F05`, which are other products), usage page `FFA0`.
- The Apex 5 is PID `2501`, interface 2, usage `FFA0:0001`, with the cable and with the dongle. A second collection,
  `FFEE:0001`, only exists with the dongle. *(checked)*
- The report IDs come from the report descriptor: the first `0x85` item is the input report and the last one is the output
  report. On the Apex 5, **in = 4, out = 3**. *(checked)*

## Packets

32 bytes, with the report ID:

```
byte: 0    1    2    3    4    5 ..         3+len
      RID  5A   A5   cmd  len  payload...   checksum
len      = payload + 2   (counts cmd and len)
checksum = 8-bit sum of bytes 3 .. 2+len
```

The reply comes without the report ID: `[5A][A5][cmd][...]`, called `d` in these documents. In commands that change something,
`d[4] == 0` means success. We wait 500 ms for a reply and try three times.

The **real-time** commands (triggers `51`/`52`, vibration `12`) have neither `len` nor checksum, and no reply.

Another program may be talking to the controller, and its replies reach us too. **Always check the command in `d[2]`.**

## Identification and modes

| cmd | What it does | Reply or payload |
|---|---|---|
| `01` | Heartbeat | DeviceType, connection (1 cable, 2 dongle, 3 Bluetooth), MAC, battery, chips and firmware versions (main, dongle, switch, trigger, screen, adc, nearlink). May take more than one packet |
| `04` | UID | 13 bytes in `d[5..18]` |
| `11` | Input modes | payload `[xinput, raw, keyboard, mouse, third party]`; `FF` = leave as is |
| `12` | Vibration | `[left grip, right grip, left trigger, right trigger]`, 0–255 |
| `1D` | Restart the controller | – |

Profiles, settings and lights: [profile format](12-profile-format.md). Screen: [controller screen](13-controller-screen.md).

A real heartbeat, with the MAC zeroed: `d[3]` = number of packets, `d[4]` = index of this one.

```
5A A5 01 01 00 88 02 00 00 00 00 14 45 01 00 70 45 21 31 45 25 00 00 01 28 00 00 11 31 1F 00
               │  │  └── MAC ──┘ │           └─ versions, two bytes each: 70 45 = 7.0.4.5
               │  └ dongle       └ battery 4 of 5, charging
               └ DeviceType 136
```

## Raw input (`EF`)

With raw mode on, the controller sends `5A A5 EF ...` packets, 31 bytes, 250 to 300 times a second through the dongle.
*(checked, with guided captures)*

| Bytes | Field |
|---|---|
| `d[3..4]`, `d[5..6]` | left stick X, Y: i16 LE, 0 at the center, ±32767, Y+ is up |
| `d[7..8]`, `d[9..10]` | right stick X, Y |
| `d[11]` | `01` up, `02` right, `04` down, `08` left, `10` A, `20` B, `40` View, `80` X |
| `d[12]` | `01` Y, `02` Menu, `04` LB, `08` RB, `10` LT, `20` RT, `40` L3, `80` R3 |
| `d[13]` | `04` M1 (back right), `08` M2 (back left), `10` M3, `20` M4 (paddles), `40` M5 (top left), `80` M6 (top right) |
| `d[14]` | `08` Home |
| `d[15]`, `d[16]` | left and right triggers, 0–255 |
| `d[17..22]` | gyroscope, 3 × i16: `[0]` pitch (+ pointing up), `[1]` roll (+ leaning right), `[2]` yaw (+ turning left) |
| `d[23..28]` | accelerometer, 3 × i16: 4096 ≈ 1 g; `[0]` + leaning left, `[1]` + pointing up, `[2]` + resting on a table |

- The bit number of each button in `d[11..14]` is also its id in the profile (A = 4, RB = 11, M1 = 18…).
- **These are the physical buttons.** The profile's remapping, dead zones, turbo and macros aren't applied: a program that uses raw
  mode has to apply them (`fd-proto::remap`).

## Adaptive triggers (`51`, `52`)

```
byte: 0    1    2    3    4    5        6..
      RID  5A   A5   51   0A   apply    side, mode, parameters...
      RID  5A   A5   52   0B   side, 2, filter, scale, start, pressure, strength, frequency
```

`apply`: 0 only tries the effect, which is what DualSense Mode uses; 1 applies it. `side`: 1 left, 2 right. Side 3 (both) is accepted but **has no effect**:
send one command per side, about 100 ms apart. *(checked)*

| Mode | Bytes after `side` | What it feels like |
|---|---|---|
| 0 Off | – | – |
| 1 Race | `start, resistance, match` | Steady resistance from `start` |
| 2 Sniper | `start, pressure, strength, frequency, match` | Vibrates when pressed |
| 3 Recoil | `start, end, strength, 0, match` | Resistance, then a kick when it gives way |
| 4 Lock | `start, strength, match` | A wall at `start` |
| 5 Vibration | `start, pressure, strength, frequency, match` | – |
| `52` Follow the grip | see above | Vibrates with the grip on the same side |

Everything is 0–255, and strengths and frequencies start at 1. The travel is linear: a start of 60 is felt at about a quarter of
the way. `match` = the game only sees the trigger from that point on.

The names are only labels. Modes 2 and 3 are shown to users as "machine gun" and "sniper", in that order.

Example, Race on the right trigger from 40 with resistance 100: `[RID] 5A A5 51 0A 01 02 01 28 64 00 ...`
