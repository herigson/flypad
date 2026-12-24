# CD2 dock

Checked on a CD2 with firmware 0.0.3.9. Code: `fd-proto/src/dock/` and `fd-control/src/dock.rs`.

## Finding it

VID `37D7`, PID `6xxx` (`6001` here), interface 0, usage `FFA0:0001`, no report IDs (send 0). Same packets as the
[controller](03-hid-protocol.md#packets), 32 bytes; the packets with light data have 64. Replies with `d[2] == EF` come on their own and
can be ignored.

## Commands

| cmd | What it does | Payload | Reply |
|---|---|---|---|
| `01` | Heartbeat | – | `d[6]` DeviceType, `d[15] & 0xF` chip, `d[16..17]` firmware, `d[18]` dark while charging, `d[19]` light sync, `d[20]` off with the PC, `d[21]` show the battery |
| `02` | Read the name | – | UTF-8 from `d[6]` |
| `04` | UID | – | 13 bytes in `d[6..19]` |
| `11` | Go dark while charging, and put the controller to sleep | `[0/1]` | `d[4] == 0` = ok |
| `12` | Same light on the controller | `[0/1]` | same |
| `13` | Turn off with the PC | `[0/1]` | same |
| `14` | Read the light | – | `d[4]` effect, `d[5]` brightness, `d[6]` period, `d[7]` direction, `d[8]` number of colors, RGB colors from `d[9]` |
| `18` | Change the name | UTF-8 | |
| `19` | Show the battery while charging | `[0/1]` | `d[4] == 0` = ok |
| `61`, `62` | Write the light | below | status in `d[4]` |

The dock also has commands for firmware updates (`E0`), to change its DeviceType (`FE`) and to reset (`AF`). **Don't send them**: we never
did, and the first two could leave the dock unusable.

- `11` and `19` exclude each other: turn one off when turning the other on.
- With `12`, **the controller copies the dock**, not the other way around. When it's turned off, the controller goes back to its own light.
- With `19`, the light rises like water, to the level of the controller's battery.

## Writing the light

```
[frames, period, brightness, effect, direction, colors, (R,G,B) × colors, (R,G,B) × 162 × frames]
```

1. `61 [10, start hi, start lo, packets hi, packets lo]`, with `packets = length / 50 + 1`.
2. For each 50 bytes, `62 [packets hi, packets lo, index hi, index lo, size, data...]`.

Effects: 0 off, 1 solid, 2 factory, 3 custom, 4 diagonal flow, 5 breathing, 6 gradient, 7 wave, 8 rainbow, 9 pulse.
Directions: 0 none, 1 right, 2 left, 3 down, 4 up.

**The PC draws the frames** (`dock/frames.rs`), once, when saving; the dock keeps them and repeats. There are 162 LEDs, row by row (14, 15, 16,
15, 14 … 3), with 1 frame for the solid color and 50 for most effects. **Without frames, the dock plays its factory animation**, whatever the
effect and colors are. That is how FlyPad's "factory" option works.

A lower period is faster; the app shows it as speed. Brightness goes from 1 to 100.

| Effect | Period (default, range) | Colors | Direction |
|---|---|---|---|
| Breathing | 3, 1–5 | 1 | – |
| Pulse | 2, 1–5 | 1 | – |
| Diagonal flow | 2, 1–5 | 2 | – |
| Gradient | 5, 1–10 | – | – |
| Wave | 2, 1–5 | 2 | yes |
| Rainbow | 2, 1–5 | – | yes |

With the custom effect, `14` doesn't return the frames, so there is no way to read them back.

```
>> 00 5A A5 14 02 16 ...                              read the light
<< 5A A5 14 0D 05 32 03 01 02 5F 83 FF 16 C7 84 A0    breathing, brightness 50, period 3, 2 colors
```

## Showing the battery can make the controller blink

With `19` on (show the battery while charging), an Apex 5 charging on the dock, almost full and with its profile's light off, lit up and went dark
every 12 or 13 seconds, with no program running on the PC. It stopped as soon as `19` was turned off. While the PC kept asking the controller
for its state, it didn't blink. Why is not known; the dock may be waking the controller to ask for its battery level.

## Not checked yet

- Light sync with the controller away from the dock.
- Turning off with the PC.
