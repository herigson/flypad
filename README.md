<p align="center">
  <img src="docs/images/banner.png" alt="FlyPad, a light, open-source app for Flydigi controllers" width="100%">
</p>

<p align="center">
  <b>Set up your controller. Close the app. Play.</b><br>
  No background service · No account · No telemetry
</p>

<p align="center">
  <a href="#what-it-does">What it does</a> ·
  <a href="#dualsense-mode">DualSense Mode</a> ·
  <a href="#supported-controllers">Supported controllers</a> ·
  <a href="#getting-started">Getting started</a> ·
  <a href="#contributing">Contributing</a>
</p>

---

FlyPad is a small Windows app that manages a Flydigi controller without Flydigi Space Station. It exists for two reasons:

- **Managing a controller should be light.** Your settings are saved in the controller itself, so nothing has to keep running
  after you change them.
- **Playing with DualSense features shouldn't depend on the manufacturer.** Turn on DualSense Mode and your PC sees a DualSense.
  No list of supported games to wait for.

> [!IMPORTANT]
> **FlyPad was made for the Apex 5**, and that is the only controller it has been tested on. If you have another Flydigi
> controller, you are welcome to [contribute support for it](#contributing) or make your own fork.

![Buttons and macros](docs/images/buttons.png)

|  | FlyPad | Flydigi Space Station 4.2 |
|---|---|---|
| Size on disk | 45 MB, with the DualSense driver inside | 666 MB |
| In the background | Nothing. The app can stay in the tray if you want | A Windows service that starts with the PC |
| Internet | Never connects | Used for account, cloud and usage data |

## What it does

<table>
  <tr>
    <td width="50%"><img src="docs/images/sticks.png" alt="Sticks and triggers"></td>
    <td width="50%"><img src="docs/images/lights.png" alt="Lights"></td>
  </tr>
  <tr>
    <td valign="top"><b>Sticks &amp; triggers.</b> Response curves, dead zones, range shape, six trigger modes and grip vibration, with a live view of what the game receives.</td>
    <td valign="top"><b>Lights.</b> Six effects, up to five colors, and a preview drawn on the controller.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/images/screen.png" alt="Controller screen"></td>
    <td width="50%"><img src="docs/images/dock.png" alt="Dock"></td>
  </tr>
  <tr>
    <td valign="top"><b>Screen.</b> Put your own picture or GIF on the controller's screen (needs the USB cable).</td>
    <td valign="top"><b>Dock.</b> Light effects and charging options for the CD2 dock, which can share its light with the controller.</td>
  </tr>
</table>

- **Buttons & macros:** remap almost any button (all but Home, Fn and Turbo), add turbo, or record a macro straight from the controller and edit it on a timeline.
- **Gyroscope:** use motion as either stick, while you hold a button or switched on by a press.
- **Profiles:** all four, with names. Before each save, FlyPad keeps a copy of the profile as it was, so you can go back.
- **English and Portuguese**, in a dark or light theme.

Not included, on purpose: firmware updates, cloud features, and using the controller as a keyboard or mouse.

## DualSense Mode

![DualSense Mode](docs/images/dualsense.png)

Turn it on and Windows sees a wired DualSense. Games with DualSense support use it as they would the real one:

- **Adaptive triggers** become the closest effect the Apex 5 triggers can do, calibrated side by side with a real DualSense.
- **Haptics** become vibration in the grips.
- **Motion and battery level** go to the game, and your remapped buttons, turbo and macros keep working.

It only turns on when you ask, and quitting the app turns it off.

**What you need**

1. The open-source driver [usbip-win2](https://github.com/vadimgrn/usbip-win2), which creates the virtual USB port the DualSense is
   plugged into. It comes inside FlyPad: click **Install driver** on the DualSense Mode page and restart Windows, only once. During the
   installation, all USB devices stop for a few seconds.
2. For Steam games, turn off **Steam Input** for PlayStation controllers in that game. Otherwise Steam converts the DualSense and
   the trigger effects never arrive.
3. Turn on DualSense Mode **before** starting the game.

It works with games that support a DualSense connected by USB. So far it has been checked in depth with *Resident Evil Requiem*;
reports about other games are welcome.

## Supported controllers

| Device | Status |
|---|---|
| **Apex 5** | ✅ Made for it and tested on one edition, on firmware 7.0.4.5 |
| **CD2 dock** | ✅ Tested, on firmware 0.0.3.9 |
| Apex 3, Apex 4, Apex 6 | 🔎 Recognized by name, never tested |
| Vader 3, Vader 3 Pro, Vader 4, Vader 5 | 🔎 Recognized by name, never tested |
| Direwolf 4 | 🔎 Recognized by name, never tested |

> [!NOTE]
> On a controller that isn't tested, FlyPad **shows its name, firmware and battery and nothing else**. It doesn't save settings
> or turn on DualSense Mode, because the profile format may be different and saving could damage a profile.

## Getting started

Download **`FlyPad-Setup.exe`** from [Releases](../../releases) and open it. It installs FlyPad for your Windows user, without asking for an
administrator. To update, open the new version's installer.

It isn't signed, so Windows may say it doesn't recognize it. Each version is built by GitHub from the code published here, and the
release page shows the file's SHA-256.

To remove FlyPad, use Windows' Installed apps. Your profiles stay, because they are in the controller. The driver, if you installed it, has its
own entry there (*USBip*).

If Flydigi Space Station is installed, stop its service first, or both apps will talk to the controller at the same time. In a
Command Prompt opened as administrator:

```bat
sc stop "Flydigi Space Station Service"
sc config "Flydigi Space Station Service" start= demand
```

To go back to how it was, run `sc config "Flydigi Space Station Service" start= auto` and then
`sc start "Flydigi Space Station Service"`.

Closing the window leaves FlyPad in the tray; right-click its icon to quit. Preferences and profile copies are kept in
`%LOCALAPPDATA%\FlyPad`.

### Building from the source code

You need Windows, [Rust](https://rustup.rs) (MSVC) and the Visual Studio Build Tools, with the C++ x64 tools and the Windows SDK.

```powershell
cd fdspace
cargo build --release
.\target\release\flypad.exe
```

A copy built this way doesn't have the driver inside: install [usbip-win2 0.9.8.1](https://github.com/vadimgrn/usbip-win2/releases) yourself,
or give the path of its installer in `FLYPAD_DRIVER_SETUP` when building. Avoid version 0.9.7.8.

## Contributing

FlyPad was built around one person's Apex 5, so **the most useful contribution is another controller**. If you own one:

1. Open an issue with the model and firmware version, and whether you can run tests on it.
2. Follow [Adding a controller](docs/15-adding-a-controller.md). It starts with commands that only read, and shows what to compare,
   which files to write and how to test.
3. Send a pull request with real captured packets as tests. Blank out your controller's MAC and UID, and never include
   Flydigi's own files or decompiled code.

Want to take it somewhere else? Fork it. The license lets you, as long as the versions you distribute stay open too.

The code is a set of small Rust crates, described in [ARCHITECTURE.md](fdspace/ARCHITECTURE.md), and everything learned about
the hardware is in [docs/](docs/README.md).

## Privacy

FlyPad has no code that connects to the internet. DualSense Mode uses a network connection that never leaves your own PC, because
that is how the usbip-win2 driver works.

## License and credits

[GPL-3.0](LICENSE) or later.

- [DSZ](https://github.com/MaximumFreak/dsz) (MIT): the virtual DualSense is based on it.
- [usbip-win2](https://github.com/vadimgrn/usbip-win2): the driver behind DualSense Mode.
- [OpenFlydigi](https://github.com/mkaliaha/openflydigi): independent notes that confirmed how the screen upload works.
- [GPUI](https://www.gpui.rs), the interface framework, and the [Geist](https://vercel.com/font) font (OFL).

FlyPad is an independent project, not affiliated with or endorsed by Flydigi or Sony. DualSense and PlayStation are trademarks of
Sony Interactive Entertainment.
