//! Stick directions in macros: 160 center, 161 up and then clockwise
//! up to 168. Positive Y = up.

pub const CENTER: u8 = 160;
/// The 8 directions, clockwise from up.
pub const ALL: std::ops::RangeInclusive<u8> = 161..=168;

/// How far the stick has to go for a direction to start and, less, for it to end: at the border, a
/// trembling stick doesn't turn into a queue of moves.
const ENTER: f32 = 0.5;
const LEAVE: f32 = 0.35;
/// Each direction takes 45°; the current one holds for this many more degrees on each side.
const EXTRA_DEGREES: f32 = 7.0;

/// Where the direction takes the stick (full travel).
pub fn vector(direction: u8) -> Option<(i16, i16)> {
    const FULL: i16 = i16::MAX;
    const DIAGONAL: i16 = 23170; // FULL / √2
    Some(match direction {
        160 => (0, 0),
        161 => (0, FULL),
        162 => (DIAGONAL, DIAGONAL),
        163 => (FULL, 0),
        164 => (DIAGONAL, -DIAGONAL),
        165 => (0, -FULL),
        166 => (-DIAGONAL, -DIAGONAL),
        167 => (-FULL, 0),
        168 => (-DIAGONAL, DIAGONAL),
        _ => return None,
    })
}

/// The direction of a stick at position `(x, y)`, knowing the one before (`now`).
pub fn of(x: i16, y: i16, now: u8) -> u8 {
    let (x, y) = (x as f32 / i16::MAX as f32, y as f32 / i16::MAX as f32);
    if x.hypot(y) < if now == CENTER { ENTER } else { LEAVE } {
        return CENTER;
    }
    // Degrees from up, clockwise.
    let angle = x.atan2(y).to_degrees().rem_euclid(360.0);
    if now != CENTER {
        let middle = (now - ALL.start()) as f32 * 45.0;
        let away = (angle - middle + 180.0).rem_euclid(360.0) - 180.0;
        if away.abs() <= 22.5 + EXTRA_DEGREES {
            return now;
        }
    }
    ALL.start() + (angle / 45.0).round() as u8 % 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_direction_is_recognized() {
        for d in ALL {
            let (x, y) = vector(d).unwrap();
            assert_eq!(of(x, y, CENTER), d);
        }
        assert_eq!(of(0, 0, 161), CENTER);
    }

    #[test]
    fn small_moves_do_not_flip_the_direction() {
        let at = |degrees: f32, travel: f32| {
            let r = travel * i16::MAX as f32;
            ((degrees.to_radians().sin() * r) as i16, (degrees.to_radians().cos() * r) as i16)
        };
        let of = |(x, y): (i16, i16), now| super::of(x, y, now);
        assert_eq!((of(at(0., 0.4), CENTER), of(at(0., 0.4), 161)), (CENTER, 161));
        // 26°: already the diagonal coming from the center, still "up" for a stick that was up.
        assert_eq!((of(at(26., 1.), CENTER), of(at(26., 1.), 161), of(at(35., 1.), 161)), (162, 161, 162));
        assert_eq!((of(at(335., 1.), 161), of(at(350., 1.), CENTER)), (161, 161));
    }
}
