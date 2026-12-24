# Calibration: DualSense → Apex 5

`fdctl compare` applies the same effect to a real DualSense, on USB, and, translated, to the Apex 5. One controller in each hand, the
`--apex-*` options are adjusted until both feel the same. Done on an Apex 5 with firmware 7.0.4.5, through the dongle.

The result is `Calibration::default()`, in `fd-proto/src/ds5/translate.rs`, and the test `calibrated_points` checks the measured points.

## What we learned

1. **Weapon must become Race, not Recoil.** Recoil shakes a little when passing the point; the DualSense only has a step.
2. **Force is linear**, but not a simple scale: DualSense force 1 ≈ 23 on the Apex, and force 8 ≈ 235.
3. **The Apex's useful travel is shorter:** `apex = dualsense × 0.84 + 11`.
4. **Trigger commands can get lost over the dongle**, so the state is sent again every 500 ms.
5. Near the end of the travel, the DualSense itself bounces when a Weapon effect gives way.

| DualSense force | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|
| Apex 5 | **23** | 53 | 84 | **114** | 144 | 174 | 205 | **235** |

Measured points in bold; the others are interpolated.

| Effect | Start zone | Force | Apex start | Apex force | Result |
|---|---|---|---|---|---|
| Weapon 4→8 | 4 | 1 | 96 | 23 | same |
| Weapon 4→8 | 4 | 4 | 96 | 114 | same |
| Weapon 4→8 | 4 | 8 | 96 | 235 | same (255 a bit too strong) |
| Weapon 7→9 | 7 | 4 | 160 | 114 | same (173 felt too low) |

## Vibration

Adjusted live in *Resident Evil Requiem*, with the virtual DualSense and a real one receiving the same effects:

| Option of `fdd` | Value | What it does |
|---|---|---|
| `--haptics-gain` | 1.0 | the game's haptics become grip vibration, in proportion |
| `--shot-kick` | 60, for 80 ms | an extra pulse when the trigger passes a weapon's wall |

## Not calibrated yet

- Vibration effects (strength and frequency).
- Feedback with a different force in each zone.
- Effects that start in zones 1 and 2.
