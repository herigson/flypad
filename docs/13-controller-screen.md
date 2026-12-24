# The Apex 5 screen

Format of the picture and how to send it. Checked on an Apex 5 with firmware 7.0.4.5: two GIFs sent by FlyPad, with the colors and speed of
the preview. The [OpenFlydigi](https://github.com/mkaliaha/openflydigi) project reached the same sequence independently.

## The picture

A series of equal frames, up to 150, without a general header. Each one has 25,604 bytes:

| Bytes | Content |
|---|---|
| 0–3 | `04 80 02 0A`: LVGL image header, u32 LE: format 4 (color, no transparency), width 160, height 80 |
| 4–25603 | 160 × 80 pixels, row by row, RGB565 **big-endian** |

## Sending it

**Only with the cable.** This is the same path used to update the screen's chip, so the order and the checks matter.

1. Send `1F [04]` to the controller. **04 is the screen's chip.** Other values put other chips in update mode, 0 being the main one: our
   code can only build the 04.
2. The controller leaves Windows and, some seconds later, a serial port appears: VID `FFAA`, PID `5555`, 921600 bps, 8N1, DTR and RTS on.
3. On the serial port, one command at a time, waiting for each reply, `[result][command][size u16][data]`. Result 0 is success.

| Command | Content | What for |
|---|---|---|
| `0B` | `04 00 [kind][frames][interval][factory]` | Asks for the base address, u32 LE in the reply. Kind: 1 animation, 2 picture. Interval in tens of ms |
| `0A` | `06 00` | Version |
| `03` | `06 00 [address u32]` | Erases 4096 bytes. Repeat to cover the picture |
| `05` | `[9+n] 00 [address u32] [n] 00 [n bytes]`, n up to 55 | Writes. Repeat to the end |
| `0C` | `08 00 [size u32][CRC u32]` | Checks and restarts |

The CRC uses the common CRC-32 table with its own formula: `crc = (crc << 8) ^ table[((crc / 256) ^ byte) & FF]`, starting at 0, with `crc` as a
**signed** 32-bit number (the division rounds towards zero, unlike a shift).

The address comes from the controller and points to the custom picture's area. Before erasing, FlyPad refuses any address below 655,360,
where the chip's program is, or that isn't the start of a sector.

The whole thing takes about a minute and the controller comes back by itself. If it stops halfway, turn the controller off and on with
the switch on its back and send again.

## Options

- `13 [8, x]`: status bar always on.
- `13 [9, x]`: show the stored picture (1), or keep the screen dark except for the menus (0).

Neither is confirmed by the reply: read `03` again. See the [profile format](12-profile-format.md#changing-them).

## In FlyPad

- `fd-proto::screen`: the format and the messages. `fd-control::screen`: the sequence.
- The app opens jpg, png and gif, crops or fits, and shows a preview in the screen's own colors. A GIF whose frames have different times
  gets the average, because the controller keeps a single time for all of them.
- Flydigi's default picture is **not part of this project**. If Space Station is installed, the app can read it from there.

## Not known yet

- Any way to **read** the stored picture.
- The animation shown when the controller turns on is a separate one, and sending a picture doesn't change it.
- The result codes other than 0.
