# Architecture

FlyPad replaces Flydigi Space Station for the **Apex 5** and the **CD2 dock**: no telemetry and better adaptive triggers. What is known about
the hardware is in [`../docs/`](../docs/README.md).

## Principles

1. **Logic apart from I/O.** Building and reading bytes doesn't touch the hardware, so it can be tested with real captures. Only the lower
   layers open devices, drivers or DLLs.
2. **One crate, one job.** Dependencies only point down in the diagram.
3. **No internet.** No crate makes HTTP requests.
4. **Comments say why.** What the controller and the dock do is described in `../docs/`, in our own words: no code and no internal names from
   Flydigi's program.

## Layers

```
             ┌──────────┐   ┌──────────────┐   ┌──────────┐
 programs    │  fdctl   │   │    fd-app    │   │   fdd    │
             │ terminal │   │ (flypad.exe, │   │ terminal │
             │          │   │  GPUI)       │   │          │
             └──┬───────┘   └──┬────────┬──┘   └────┬─────┘
                │              │        │           │
 operations  ┌──▼──────────────▼──┐  ┌──▼───────────▼─────────┐
             │     fd-control     │  │       fd-dsmode        │
             │ profiles, settings,│  │ DualSense Mode: input  │
             │ switching, saving  │  │ and output threads     │
             └──┬─────────────────┘  └──┬──────────────┬──────┘
                │                       │              │
 I/O         ┌──▼───────────────────────▼─┐ ┌──────────▼────────────┐
             │           fd-hid           │ │ fd-usbds5 / fd-vds5   │
             │ HID: open, read,           │ │ virtual DualSense     │
             │ request and ack            │ │ (usbip / Flydigi)     │
             └──┬─────────────────────────┘ └──────────┬────────────┘
                │                                      │
 pure        ┌──▼──────────────────────────────────────▼─────┐
 logic       │                   fd-proto                    │
             │          bytes <-> structs, no I/O            │
             └───────────────────────────────────────────────┘
```

`fdctl` also uses `fd-hid` directly for its diagnostic commands (triggers, raw data).

### `fd-proto`: pure logic

| Module | Content |
|---|---|
| `frame` | Framing `[RID][5A A5][cmd][len][payload][checksum]`, acks, versions |
| `device` | Recognizing interfaces (Apex, dock, real DualSense) and report IDs |
| `model` | The known models, and the **card** (`Card`) of the tested ones. Without a card, nothing is saved ([adding a controller](../docs/15-adding-a-controller.md)) |
| `controller` | Controller commands: heartbeat, UID, raw data, trigger modes, vibration |
| `input` | Raw input packet `EF` → `RawInput` (buttons, sticks, triggers, motion) |
| `dock` | Dock commands: settings, light, name. `dock::light` has the light by effect, only with what each one uses |
| `settings` | Device settings (0x03): options that are on or available, sleep, report rate, precision, sensitivity |
| `profile` | The profiles stored in the controller: reading the block, and `write`, which sends only the packets that changed. One module per part: `keys`, `sticks`, `triggers`, `feel` (the six trigger modes), `grip`, `gyro`, `macros`, `light`. Also `recorder` (recording a macro), `directions` (sticks in macros), `response` (what a stick's curve and zones do) and `factory`. The map is in [profile format](../docs/12-profile-format.md) |
| `screen` | The screen's picture: RGB565 frames and the messages that send them |
| `remap` | The profile applied by software, for raw mode: `Remapper` does the sticks, buttons, turbo and macros, and gets the time from outside |
| `ds5` | The DualSense: `input` (`RawInput` → its report), `effect` (what the game sends → rumble and `TriggerEffect`), `translate` (`TriggerEffect` → the Apex's trigger modes, with the `Calibration` tables) and `encode` (the way back, for calibrating) |

### `fd-hid`: HID transport

Finds the configuration interfaces among the HID devices and offers `Dev`: `send`, `read`, `request` with ack, and `request_until` for replies that
come in several packets. It doesn't know what the commands mean.

### `fd-usbds5`: the complete virtual DualSense

The program itself plays the part of a USB DualSense, served to the **usbip-win2** driver through USB/IP on `127.0.0.1`. Windows loads its normal HID and
audio drivers, so games get the battery level, and their **haptics** arrive through the 4-channel sound card (`HapticsMeter`). It
also gives Windows its default sound output back, which changes when a DualSense shows up. How it works and what a game checks:
[the virtual DualSense](../docs/10-virtual-dualsense.md). `unsafe` is only in `vhci`, `timer` and `audio_default`.

### `fd-vds5`: the other virtual DualSense

Uses `flydigimapclient.dll`, installed with Flydigi's app. An alternative without usbip-win2: buttons, sticks and motion only.

### `fd-control`: operations on the controller

- `Controller`: `heartbeat`, `settings`, `slots`, `read_profiles` (goes back to the active profile at the end, because reading a profile makes it
  active), `activate`, and **`save_profile`**, the whole save: it checks, undoes if needed and says how sure it is of how the controller ended up
  (`FailureKind`). `upload_screen` sends the screen's picture through a serial port.
- `Dock`: a separate device, with its own connection. `state`, `set` and `write_led` always return the state read again.
- `backup` keeps and lists the copies. `stream_input` reads the raw input live.
- On a model without a card, every save is refused with `UntestedModel`.

The channel is the `Transport` trait (and `Line` for the serial port): the real device, or the simulated one in the tests (`fake`). `fdctl` and the
app both go through here, so they take the same care.

### `fd-dsmode`: the DualSense Mode engine

Used by `fdd` and by the app. `DsMode::start(&api, Config)` turns it on; `stop()`, or just dropping it, puts everything back. It never turns on by
itself: whoever calls `start` is the person.

| Module | Content |
|---|---|
| `virtual_pad` | Chooses the virtual DualSense (`Backend::Auto`, `Usbip` or `Flydigi`) |
| `profile_keys` | Reads the active profile before raw mode. In raw mode the controller sends the physical buttons, and the engine applies the profile |
| `input_pump`, `output_worker` | The two threads |
| `vibration` | Mixes rumble, haptics and kick: the strongest of the three |
| `shot_kick` | Finds the wall of a gun's trigger effect and notices when it is passed |
| `tuning` | Haptics and kick strength, which can change while it runs |
| `session` | The handle of the running mode: live position, changing the applied profile, and `pause_for`, which stops raw mode while someone talks to the controller. The virtual DualSense stays connected, with everything released |

```
input thread    :  fd-hid.read ─▶ RawInput ─▶ Remapper ─▶ ds5::to_ds5 ─▶ VirtualPad.send (~250 Hz)
output reports  :  VirtualPad ─▶ ds5::parse_output ─▶ translate ─▶ command queue
haptics         :  HapticsMeter ─▶ VibrationMixer ─▶ ordinary vibration
output thread   :  queue ─▶ skips repeats, keeps a minimum gap ─▶ fd-hid.send (triggers, vibration)
shot kick       :  output publishes the wall; input notices it was passed ─▶ pulse
stopping        :  raw mode off, XInput back, triggers cleared, virtual DualSense removed
```

**Why the input thread owns the virtual DualSense.** The one in `fd-vds5` keeps a pointer from the DLL and can't change threads. So the input thread
creates it, uses it and lets it go, and only lets it go after `stop` has put the controller back to normal.

### `fdctl` and `fdd`: the terminal programs

`fdctl` is for diagnosing, configuring and calibrating; each group of commands is a file in `commands/`. `fdd` is DualSense Mode in the terminal: arguments →
`Config`, Ctrl+C, and the settings typed while it runs (`live`). How to use them: [README](README.md).

### `fd-app`: the app

GPUI, following [`design/DESIGN.md`](../design/DESIGN.md).

| Module | Content |
|---|---|
| `app` | `AppView`: section, last reading, connection (`Link`), draft, DualSense Mode, shortcuts and background tasks. It lives as long as the program; the window doesn't |
| `shell` | The app outside its window: lives in the tray, opens the window when asked and drops it when closed |
| `device` | Reading and saving, all **blocking**. One conversation with the controller at a time (`TALK`); the dock has its own (`DOCK_TALK`) |
| `editor` | Pure logic: `Draft`, `SaveState`, the functions a button can have, and how many changes there are |
| `editing`, `tuning`, `lights`, `options`, `dock`, `screen`, `restore` | What can be done in each part: they change the draft or talk to the device |
| `live` | Sticks, triggers and buttons live on the drawing, only while a page shows it and the window has the focus. Gives way to any other operation |
| `preview` | Moves the previews of the light and the screen |
| `picture`, `color` | Pure logic: opening and cropping pictures; colors as the page edits them |
| `driver`, `licenses` | Installing the driver of DualSense Mode; showing the licenses. `build.rs` puts both files inside the program |
| `names` | The names of the 4 profiles, kept on the PC so that they don't all have to be read |
| `prefs` | Language and theme |
| `problem` | What went wrong, without a language: library errors → a sentence in the current one |
| `i18n` | One file per language with the same `Strings`; a missing sentence doesn't compile |
| `theme`, `fonts` | Colors, text styles and fixed sizes; the Geist font |
| `system` | What the app asks Windows for: tray, starting with Windows, one copy only, registry, installing the driver. All the app's `unsafe` is here |
| `ui` | A file per page, the frame (`title_bar`, `sidebar`, `status_bar`, `page`, `profiles`) and the parts (`components`, `select`, `slider`, `curve`, `color`, `text_field`, `panel`, `icon`). `pad` draws the controller, with one file per model |

Rules:

- **No fixed text in the pages.** It goes in `i18n`. The state keeps what happened, not the finished sentence.
- No I/O on the window's thread: everything goes to `background_executor`.
- With DualSense Mode on, the app only talks to the controller through the engine.
- DualSense Mode never turns on by itself. Quitting from the tray turns it off; closing the window doesn't.

## External dependencies

All listed in `[workspace.dependencies]`, in the root `Cargo.toml`: `anyhow`, `clap`, `hidapi`, `libloading` (Flydigi's DLL), `ctrlc`, `windows-sys`,
and, for the app, `gpui`, `gpui_platform` and `image`. The app's build script also uses `embed-resource`, for the icon. Open an issue before
adding another.

## Tests

`cargo test` doesn't need a controller. The tests in `fd-proto` use packets captured from real hardware; the ones in `fd-control` use a simulated
controller that can fail at each step. `fd-dsmode/tests/hardware.rs` needs an Apex 5 and only runs when asked for.
