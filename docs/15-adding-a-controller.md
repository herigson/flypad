# Adding a controller

FlyPad knows the names of nine Flydigi models, but only the **Apex 5** has been tested. For every other model, the app
shows the name, connection, firmware and battery, and **doesn't save anything**: its profile may use another format, and
writing Apex 5 bytes to it could damage a profile.

What makes a model supported is its **card**, in `fdspace/crates/fd-proto/src/model.rs`. No card, no writing. Adding one
says "somebody checked this on the real controller", so please do the steps in order.

## 1. Look, without changing anything

Quit Flydigi Space Station and stop its service (see the README) so that only one program talks to the controller. In
`fdspace/`:

```powershell
cargo run -p fdctl -- list                       # is the controller found?
cargo run -p fdctl -- info                       # model, DeviceType, firmware
cargo run -p fdctl -- -v profiles                # the four profiles, with the bytes received
cargo run -p fdctl -- profiles --out profile-dumps    # one file per profile (git ignores this folder)
cargo run -p fdctl -- watch                      # buttons, sticks, triggers and motion, live
```

- These don't save anything. Reading the four profiles makes each one active for a moment, so the lights change; the
  one that was active comes back at the end. `watch` puts the controller in raw mode and takes it out when it ends.
- Avoid `trigger`, `rumble` and `compare` at this stage. They aren't blocked and move the hardware right away.
- `profiles` reads the controller **as if it were an Apex 5**. Set something easy to recognize in Space Station (a button
  remapped, a dead zone of 20) and check that it shows up in the right place. If it doesn't, the format is different.

If the `DeviceType` isn't in `MODELS`, adding the number to its model's row is already a useful pull request.

## 2. Compare the format

The [profile format](12-profile-format.md) describes each byte on the Apex 5, and the [protocol notes](03-hid-protocol.md)
describe the packets. To find where a setting lives, change **only that one** in Space Station, save the profile with
`profiles --out`, and compare the two files.

Turn what you find into tests in `fd-proto`, using real captured bytes.

## 3. Write the card

1. **`fd-proto/src/model.rs`**: a `Card` with the buttons that can be remapped, used by the model's row in `MODELS`. The test
   `only_tested_controllers_have_a_card` will fail; add the model there too. That is on purpose.
2. **`fd-app/src/ui/pad/`**: a module like `apex5.rs`, with the front and back drawings (SVG) and the clickable area of each
   button, plus its line in `find`, in `ui/pad.rs`. In the SVG, `{{ f.a }}` is where the color of the button `a` goes. The tests
   check that every button of the drawing is on the card and lights up its own part only.

Draw the controller yourself. Don't trace or copy Flydigi's pictures.

## 4. Check what still assumes an Apex 5

The card doesn't cover everything yet, because there was only one controller to learn from. If yours differs in one of these,
move it to the card instead of adding an `if` to a screen:

| What | Where |
|---|---|
| Profile format and size | `fd-proto/src/profile/` |
| Factory profile, and the factory light of one edition (`DeviceType` 136) | `profile/factory.rs`, `profile/light.rs` |
| Number of LEDs, and where they are in the drawing | `profile/light.rs`, `fd-app/src/ui/light_preview.rs` |
| Screen: 160 × 80, up to 150 frames | `fd-proto/src/screen.rs` |
| The six trigger modes and their limits | `profile/feel.rs` |
| Raw input, used by DualSense Mode and the live view | `fd-proto/src/input.rs` |
| Trigger strength in DualSense Mode, measured on an Apex 5 | `fd-proto/src/ds5/translate.rs` |

The card also unlocks **DualSense Mode** and the **Screen** page. If your controller has no adaptive triggers or no screen,
the card needs a field that says so before it can go in.

## 5. Test on the controller

With the card in your copy, saving is unlocked. Start with a profile you don't mind losing, and keep the files from
`profiles --out`. FlyPad also keeps a copy before each save.

1. Rename the profile. Save, turn the controller off and on, and read it again.
2. Change one setting per page, save, and check it in a game or a controller tester.
3. Put the profile back, using the page's menu.
4. Only then, upload a picture to the screen and try DualSense Mode.

In the pull request, say which model, edition (`DeviceType`), firmware and connection (cable, dongle or Bluetooth) you used,
and what you did **not** test.

## Never include

- **The MAC and UID of your controller or dock.** `fdctl info` prints them, and with `-v` the heartbeat and UID replies contain
  them. Replace those bytes with zeros and check the packet's checksum again.
- **Profile names** that say something about you. They are inside the saved profile files.
- **Flydigi's files**, or code taken from its programs: pictures, animations, `.dat`, `.dll`, decompiled sources. Describe
  what you observed, in your own words.
