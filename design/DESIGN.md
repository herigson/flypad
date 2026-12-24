---
name: FlyPad
description: Windows app that sets up the Flydigi Apex 5 controller and the CD2 dock
target: GPUI (Rust)
colors:
  dark:
    side: "#0F1012"
    bg: "#141518"
    panel: "#1D1F24"
    control: "#2B2E36"
    control-hover: "#353942"
    active: "#353942"
    line: "#2C2F36"
    rail: "#40454F"
    knob: "#F2F3F5"
    text: "#F2F3F5"
    text-muted: "#A6ABB6"
    text-faint: "#8A909C"
    accent: "#8AD8E8"
    on-accent: "#062028"
    warn: "#F2B65A"
    error: "#FF7F73"
    pad: { body: "#24272E", plate: "#2E323A", part: "#3A3F49", line: "#C9CDD6" }
  light:
    side: "#E0E3E8"
    bg: "#EBEDF0"
    panel: "#FFFFFF"
    control: "#E8EAEE"
    control-hover: "#DBDEE4"
    active: "#FFFFFF"
    line: "#D9DCE2"
    rail: "#BEC3CC"
    knob: "#FFFFFF"
    text: "#15171A"
    text-muted: "#4E545E"
    text-faint: "#5F6570"
    accent: "#0B6E85"
    on-accent: "#FFFFFF"
    warn: "#855000"
    error: "#B3261E"
    pad: { body: "#DDE1E6", plate: "#CBD0D8", part: "#F4F5F7", line: "#2E3238" }
typography:
  title:   { size: 24, line: 32, weight: 600 }
  section: { size: 18, line: 24, weight: 600 }
  heading: { size: 14, line: 20, weight: 600 }
  body:    { size: 14, line: 20, weight: 400 }
  note:    { size: 13, line: 18, weight: 400 }
radii: { segment: 6, control: 8, menu: 10, panel: 12 }
window: { min: [960, 640], default: [1200, 760] }
---

# FlyPad: design

Sizes are in logical pixels. If this document and the code disagree, one of them is wrong: fix it.

## 1. Principles

1. **The controller is the center.** On the pages that change a profile, the front and the back show at the same size, and clicking a part chooses it.
2. **The profile is always in sight**, at the top right, in the same place on every page.
3. **Blue says what is chosen, on or in use**, and marks the only main action. It isn't decoration.
4. **Tone separates things.** Menu, background, panel and control are four tones, from the farthest to the closest. Panels have no border; a thin line only goes between settings in a list.
5. **What shows is what was read from the device.** Without a reading, it shows "–" or a notice, never a made-up value.
6. **What hasn't been confirmed on the device says so**, with the word "provisional" in `warn`. The list is in section 10.
7. **DualSense Mode never turns on by itself.** It is for when you are about to play a game that supports it.
8. **Short, technical text**, in English (default) or Brazilian Portuguese. No marketing.

## 2. Colors

| Token | Use |
|---|---|
| `side` | Side menu and title bar |
| `bg` | Background of the content; inside a panel, the background of tracks, of the curve and of the segmented control |
| `panel` | Panels, the profiles at the top, the chosen menu item |
| `control`, `control-hover` | Button, field and open list on a panel; the same with the pointer over it |
| `active` | The option in use in a segmented control |
| `line` | Thin line between settings |
| `rail`, `knob` | Slider track, switch that is off and macro bars; the knob of a switch that is off |
| `text`, `text-muted`, `text-faint` | Main text and values; labels and inactive menu items; notes and unavailable items |
| `accent`, `on-accent` | Active profile, chosen part, slider, switch that is on, battery, main action; the text on top of it |
| `warn`, `error` | Warning, provisional, low battery; failure, and the dot for recording a macro |
| `pad` | Body, plates, parts and lines of the controller's drawing |

- Color is never the only sign: a switch has "on" or "off" beside it, and a change has the word "changed".
- LED colors are the person's content. They only show in the color picker and in the preview, never in the interface.
- Light preview: the drawing's row of LEDs lit, with a faint glow around it; off, it goes back to a line. The window of the Super Saiyan edition is dark in both themes, and only the model that has it shows it.
- Theme: dark, light or the same as Windows. It changes right away.

## 3. Typography

| Style | Size/line | Weight | Use |
|---|---|---|---|
| `title` | 24/32 | 600 | Name of the page, one per page |
| `section` | 18/24 | 600 | What the panel shows or edits: "M1", "Left stick" |
| `heading` | 14/20 | 600 | Title of a smaller block |
| `body` | 14/20 | 400 | Text, label, value, button |
| `note` | 13/18 | 400 | Help and secondary readings |

The font is Geist (SIL OFL), inside the program (`assets/fonts`).

Direction arrows (↗ ↙) stay at weight 400: at 600, Windows takes the diagonals from another font.

Format: the language's decimal separator (`1.0` or `1,0`), `%` next to the number, a space before a unit (`80 ms`).

## 4. Space and window size

| Measure | Value |
|---|---|
| Title bar | 36 |
| Side menu | 212, padding 12, items of 38 |
| Content | padding of 28 at the sides and 24 at the top; at most 1160, centered |
| Between panels | 16 |
| Panel | padding 20 × 16 |
| Button, field, segmented control | 36 high |
| Data row | 30 |
| Setting | at least 52 |
| Status bar | 62, only when there is something to say |

**The controller's drawing:** each view is 270 to 520 wide. The page says how much height the rest needs (`BELOW`), and `Page::view_width` works out the size. The status bar's room is always counted, so that the drawing doesn't change size when it shows up.

**Columns:** Home, DualSense Mode, Dock and Settings use two columns from 800 of content up; below that, one under the other (`Page::columns`).

**Window:** at least 960 × 640, 1200 × 760 by default. Always check both, in English and Portuguese, dark and light.

- A value never wraps. The label or the note gives way.
- The content scrolls vertically; menu, title bar and status bar stay in place.

## 5. Structure

```
Window
├─ Title bar (36)        name and the window's buttons
├─ Menu (212)            sections with an icon; at the bottom, Settings, device and battery
└─ Content
   ├─ Title              on the right, the 4 profiles and the "…" menu (Rename, Restore)
   ├─ Panels             scroll
   └─ Status bar (62)    what is going on, Discard and Save
```

| Section | Content |
|---|---|
| Home | Device with its drawing, DualSense Mode, what the active profile does |
| DualSense Mode | Switch and state; live values; Steam |
| Sticks & triggers | Drawing; chosen stick or trigger; grip vibration |
| Buttons & macros | Drawing; function of the chosen button, turbo or macro |
| Gyroscope | Drawing; what it is used as, how it turns on, settings; movement now |
| Lights | Preview on the drawing; the profile's light (effect, colors, brightness, cycle); options |
| Screen | Preview; picture (file, framing, time per frame); sending; options |
| Dock | Light; options |
| Settings | Device; app; shortcuts; licenses |

**Profiles at the top.** Clicking a profile activates it on the controller. With unsaved changes, the others are dimmed, and resting the pointer on them says why.

**Shortcuts** don't show next to actions or in the menu, where they got in the way. The list is in Settings.

## 6. Components

In `ui/components.rs`, unless it says otherwise.

| Component | Look and rules |
|---|---|
| `button` | Radius 8. **Normal**: `control` background. **Primary**: `accent` background, one per page. **Quiet**: text only, the way out next to the main action. Unavailable: dimmed, doesn't react |
| `icon_button` | 36 × 36, icon only, with its name on the pointer |
| `toggle` | 40 × 24; `accent` when on. Always with `switch_with_word`, except when the title is already the state |
| `segmented` | `bg` background, gap 3; the option in use in `active` and weight 600. 2 to 6 short options |
| `select` (`ui/select.rs`) | `control` field with an arrow; list in `control`, radius 10, with a shadow and a mark on the current item |
| `slider` (`ui/slider.rs`) | Track of 4, used part in `accent`, round knob of 14. The bipolar one fills from zero; the range one has two knobs that don't cross |
| `curve_editor` (`ui/curve.rs`) | Square in `bg`, line in `accent`, two hollow points; the bands in the background are the dead zones |
| `color` (`ui/color.rs`) | Ready-made colors, code and three tracks painted with what they go through |
| `panel` (`ui/page.rs`) | Radius 12, no border |
| `setting_row` | Name and explanation on the left, control on the right, thin line above |
| `data_row` | Label and value, no line |
| `battery_icon` | 5 bars; a bolt before them when charging; `warn` with 1 or less. No "4 of 5" in writing |
| `notice`, `empty_state` | Warning at the top; what is missing, what to do and an action |
| `icon` (`ui/icon.rs`) | Lines of 1.5 on 18 × 18, in `assets/icons`; the color comes from whoever uses it |

### Macro (`ui/macro_editor.rs`)

- One track per button or stick, in the order they appear, with a ruler below. The bar carries the button's letter or the stick's arrow, if it fits.
- Clicking a bar chooses it (`accent`); below are the button, the start, the duration and the bin. The ‹ › arrows go through all of them, because a short press is hard to hit with the pointer.
- While recording, the tracks grow live, and only the stop button is available, in place of the record one and on the status bar.

## 7. The controller's drawing

- Filled parts, front and back at the same size. The back is seen from behind: the controller's right side is on the left.
- The chosen part is all in `accent`; with the pointer over it, it gets lighter.
- Live: a pressed button lights up; on a stick, the hollow dot is the physical position and the full one is what the game gets; on a trigger, a bar shows the travel.
- The SVGs are in `assets/pad-*.svg`, with markers in place of the colors (`{{ body }}`, `{{ f.a }}`). `ui/pad.rs` fills them in and puts the click areas on top.

## 8. States

### Connection

| State | What changes |
|---|---|
| Connected | Battery in 5 bars; charging, a bolt and "Charging" |
| Reading | Said on the status bar; values as "–" |
| Low battery | Bars and word in `warn`, on Home and in the side menu |
| Disconnected | The last reading stays, dimmed, with a notice; actions are locked. Without any reading, `empty_state` with the ways to connect. The app finds the controller on its own; F5 looks again |
| Untested model | Name, connection, firmware and battery only, and why |

### Editing and saving

The draft and what is saved in the controller are two copies; the difference between them decides the status bar.

| State | When | What it says and offers |
|---|---|---|
| Hidden | Nothing to say | |
| Pending | There is a difference | "N unsaved changes"; Save, Discard |
| Saving | Being sent | "Saving to the controller. Don't turn it off." |
| Saved | It worked, or was undone | "Saved to the controller"; goes away in a few seconds |
| Failed | Something went wrong | How the controller ended up: "The profile on the controller is unchanged" (only if that was checked) or "may have part of the change". Try again, Discard (or Undo, when it isn't certain) |

- Nothing is saved without the person asking. Switching profiles takes effect right away.
- Removing something from the draft doesn't ask first: Discard brings it back.
- The device's options, the dock's options and the app's settings take effect right away.

### DualSense Mode

| State | Behavior |
|---|---|
| Driver needed | In place of the switch, the button that installs it, and a warning about the USB devices and the restart. Then "Restart Windows", with its button |
| Off | Always, when the app opens |
| Turning on, turning off | Says so; the switch waits |
| On | "on" in `accent` in the menu; the page shows the readings and what was sent to the game |
| Failed | The reason, and what to do |

Quitting from the tray turns it off; closing the window doesn't.

### Shared light (Dock)

With "Same light on the controller" on, **the controller copies the dock**. The dock's light can still be edited, and turning it off gives the controller its profile's light back.

### The screen's picture

Flydigi's default (or empty, if its app isn't installed) → a chosen file, framed → sending → the controller restarts → done. The preview is on black in both themes. Without the cable or with DualSense Mode on, the button is dimmed, with the reason below. While sending, there is a bar with the percentage, and the rest of the app doesn't talk to the controller. If it fails, it says why and offers "Try again", without losing the framing.

## 9. Ranges and options

| Item | Values | Default |
|---|---|---|
| Haptics strength | 0 to 4 | 1.0 |
| Shot kick, strength | 0 to 255 | 60 |
| Shot kick, duration | 10 to 1000 ms | 80 |
| Stick, center and edge | −100 to +100 | 0 |
| Profiles | 4, fixed | Fn + A, B, X, Y switches on the controller |
| Macros | up to 5 per profile, 65 s each | – |
| Controller light, colors | 1 for the solid color, 1 to 5 for breathing, 2 to 5 in sequence | – |
| Controller light, brightness and cycle | 1 to 100 | 50 and 15 |

The dock's effects and their ranges are in [the dock's document](../docs/08-dock.md).

**What each setting reaches**
- The profile: buttons, macros, curves, triggers, vibration, gyroscope, lights.
- The controller, for all profiles: the screen's picture, animation and status bar; quick switch.
- The dock doesn't say how charged the controller is or whether there is one on it. That comes from the controller.

## 10. Provisional items

Keep the mark until it is confirmed on the device; then remove it, and its line here.

| Page | Item |
|---|---|
| Buttons | Which paddle is M3 and which is M4 |
| Lights | Which LEDs are the window |

## 11. Keyboard

| Key | Action |
|---|---|
| Ctrl+1 to 9 | Goes to a section |
| Ctrl+D | Turns DualSense Mode on or off |
| Ctrl+S | Saves |
| Ctrl+R | Records a macro, or stops |
| F5 | Reads the controller or the dock again |
| Esc | Closes what is open |

They only work with the window in focus. The list is in Settings.

**Not done yet:** using everything without a mouse (Tab in reading order, arrows on sliders and options) and names for screen readers.

## 12. Tray

- Closing the window leaves the app in the tray, with DualSense Mode and the unsaved changes as they were. Quitting is in the icon's menu.
- The icon is the controller's outline: gray, or in the accent color with DualSense Mode on.
- A click opens the window. Right button: controller and active profile (only to read), DualSense Mode, open, quit.
- If DualSense Mode doesn't turn on from the menu, the window opens on its page, with the reason. If it stops by itself later, the window doesn't jump to the front: there may be a game open.
- "Start with Windows" is off by default and starts in the tray, without a window. Opening the app again shows the copy that is already open.

## 13. Motion

- Only what represents live data moves: the drawing, meters, points, and the previews of the light and the screen.
- No page transitions, no sliding, no blinking. Switches and choices change at once.
- With "Animation effects" off in Windows, the previews stay on one frame. The position of sticks and triggers goes on, because it is a reading.

## 14. Notes about GPUI

- No loose colors in the components: everything comes from `Theme`.
- Our own title bar (`appears_transparent`): dragging, snapping and the three buttons are Windows areas (`window_control_area`), not clicks of ours.
- gpui's gradient has only two ends: the hue uses six, side by side.
- `overflow_hidden` doesn't cut the children to the radius: round the child.
- Slider: the click area is 20 high, although the track is 4.
- Curves: monotone cubic interpolation (Fritsch–Carlson), so that the line never goes past a point.

## 15. Don't

- Blue as decoration, or two main actions on the same page.
- A border around a panel, glow, gradients in the interface, the look of a gamer launcher.
- Key labels on the pages or in the menu.
- Turn DualSense Mode on by itself, or remember that it was on.
- A value without a source, or hiding that something is provisional.
- A confirmation question where it can be undone.
- Account, cloud, telemetry or automatic updates.
