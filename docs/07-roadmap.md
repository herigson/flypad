# Roadmap

## Goal

Replace Flydigi Space Station for the **Apex 5** and the **CD2 dock** with a light app: no telemetry, no network, no Electron and no
Windows service. DualSense Mode is something you turn on by hand to play a game that supports it. It never turns on by itself.

## Out of scope

| Item | Why |
|---|---|
| Firmware updates | They could leave a controller unusable |
| Account, cloud and sharing | FlyPad doesn't use the network |
| Keyboard and mouse through the controller | The PC does that, not the controller: a program would have to be always running |
| DSX mods (trigger effects over UDP) | Games with their own DualSense support are the focus |

## Works today

Buttons, turbo and macros; sticks and triggers; grip vibration; gyroscope; lights; the controller's screen; the dock; profile names, copies
and factory defaults; quick profile switch; DualSense Mode; the tray; English and Portuguese.

Saving follows the same steps everywhere: read again, compare, send only what changed, check, store, check again, and undo if something
fails ([profile format](12-profile-format.md)).

## Still to be tested on a controller

- Sticks: a negative center. Triggers: active travel in the normal mode, and the modes other than racing.
- Restoring a copy and saving it.
- Gyroscope: sensitivity, compensation, and whether the second button works together with the first or in its place.
- Motion in DualSense Mode: directions and gravity match a real DualSense. Turning seems 4 to 7% faster than it should; measure it with
  several full turns. Not tried yet in a game with gyro aiming.
- Lights: the reaction to vibration.
- Dock: turning off with the PC, and light sync with the controller away from it.
- Which paddle is M3 and which is M4: needs them attached (`fdctl watch`, bits 0x10 and 0x20 of `d13`).
- Whether the controller loses a change that was sent but not stored when it turns off.
- Installing the driver from the app on an ordinary PC, restarting and playing. GitHub's machine only checks that it installs.

## Next

- **More controllers.** Buttons, drawing and light window already come from each model's card. The screen, the LEDs, the trigger modes and
  the profile format still assume an Apex 5, because only a second controller can show what changes
  ([adding a controller](15-adding-a-controller.md)).
- **Live settings for DualSense Mode** in the app: strength of the haptics and of the shot kick. Today only `fdd` has them.

## Ideas, not decided

Device settings that the app only shows. The commands are in [profile format](12-profile-format.md), and **none was tested**:

- Time until sleep, and Home as the Xbox button.
- Stick debounce, automatic calibration and rebound. Calibration depends on debounce: turning one on turns on the other.
- Stick precision and sensitivity, audio, the controller's name, restart.

Also: the dock's custom effect, drawn frame by frame on its 162 LEDs.

## Known risks

- **Flydigi's service**, if it is running, talks to the same controller. Saving notices changes made elsewhere, but it's best to stop the
  service.
- **GPUI** still changes between versions, so its version is fixed in `Cargo.toml`.

## Making a release

Pushing a tag such as `v0.1.0` makes GitHub build `FlyPad-Setup.exe` and leave it in a draft release. "Run
workflow" on the *Release* workflow is a rehearsal: it builds the same file without creating a version. Never publish an `.exe` built on your own PC: the paths inside it
include your Windows user name.
