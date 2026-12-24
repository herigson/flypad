# The code

A Rust workspace with the app (`flypad.exe`) and two command-line programs (`fdctl` and `fdd`). How it is organized:
[ARCHITECTURE.md](ARCHITECTURE.md). What is known about the hardware: [docs](../docs/README.md). The folder still has the project's first name.

## Build

You need Rust (MSVC) and the Visual Studio Build Tools, with the C++ x64 tools and the Windows SDK.

```bash
cargo build --release      # target/release/flypad.exe, fdctl.exe and fdd.exe
cargo test                 # no controller needed: uses packets captured from the hardware
```

Before using any of them, stop Flydigi's service, or both will talk to the controller at the same time (in an administrator's terminal):

```
sc stop "Flydigi Space Station Service"
```

## fdctl: diagnostics

```bash
fdctl list | info | reset
fdctl raw --secs 5
fdctl watch --secs 30                                    # buttons, sticks, triggers and gyro, live
fdctl trigger race --side right --stroke 60 --resistance 200   # off|race|sniper|recoil|lock|vibration
fdctl compare weapon --start 4 --end 8 --strength 1      # a real DualSense (USB) and the Apex, side by side
fdctl ds5-features                                       # feature reports of each DualSense, real or virtual
fdctl light                                              # the active profile's light
fdctl profiles [--profile 2] [--out FOLDER]              # device settings and the 4 profiles
fdctl activate --profile 1                               # lights and buttons change with it
fdctl rename --profile 4 --name Test [--dry-run|--save]
fdctl restore --profile 4 --file copy.bin [--dry-run|--save]
fdctl dock info
fdctl dock set led-sync on                               # sleep-when-charging|led-sync|close-with-system|animation
fdctl dock led breath --color 00AAFF --brightness 80
```

`rename` and `restore` only change the active profile and keep a copy first, in the same folder as the app. Without `--save`, the change isn't
stored in the controller's memory. `-v` shows the bytes sent and received.

## fdd: DualSense Mode in the terminal

The same engine as the app's, with more options for testing:

```bash
fdd                          # the game sees a DualSense
fdd -v                       # shows each trigger effect the game sends and the mode applied
fdd --rear-left touchpad --rear-right touchpad   # extra buttons as touchpad, mute, l3, r3 or ps
fdd --no-profile             # doesn't apply the active profile's remapping
fdd --shot-kick 0            # no kick when shooting (default 60)
fdd --haptics-gain 0.5       # weaker haptics (default 1.0); --no-haptics turns them off
fdd --backend flydigi        # Flydigi's own virtual driver: no battery level, no haptics
```

With the **usbip-win2 0.9.8.1** driver, the DualSense is complete. Without it, `fdd` tries the driver that comes with Flydigi's app, which then
has to stay installed.

While it runs, type a setting and Enter:

```text
h 0.8     strength of the haptics (0 = off)
c 60      strength of the shot kick, 0 to 255 (0 = off)
cm 100    how long the kick lasts, in ms
?         shows the current values
```

`Ctrl+C` ends it and puts everything back. If something stops halfway: `fdctl reset`.
