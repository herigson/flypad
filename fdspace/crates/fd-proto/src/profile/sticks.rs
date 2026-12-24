//! Sticks in the profile: 7 bytes per stick in the main area and 12 in the extra area.
//!
//! Main: `[curve, center, p1x, p1y, p2x, p2y, end]`.
//! Extra: `[curve, 9 points, circularity, edge]`.
//!
//! Center, end and edge are **bipolar**: a byte > 127 becomes `127 - byte` (negative). In the
//! Apex 5's protocol 0x0301 the values are already in % (older ones went up to 127).

/// The firmware's bipolar byte → −100..100. Negatives are read as `127 − byte`
/// (−1 = 128, −100 = 227), but Space Station also writes them in two's complement (−1 = 255, −28 = 228).
/// Above 227 it can only be the second form.
pub fn bipolar(b: u8) -> i16 {
    match b {
        0..=127 => b as i16,
        128..=227 => 127 - b as i16,
        _ => b as i8 as i16,
    }
}

/// The opposite of [`bipolar`], in the first form.
pub fn to_bipolar(v: i16) -> u8 {
    let v = v.clamp(-100, 100);
    if v < 0 { (127 - v) as u8 } else { v as u8 }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stick {
    /// 0 default, 1 quick, 2 slow, 3 custom.
    pub curve: u8,
    /// Positive = dead zone at the center; negative = compensation.
    pub center: i16,
    /// The curve's control points (x, y).
    pub point1: (u8, u8),
    pub point2: (u8, u8),
    /// End of the travel in the old curve. In protocol ≥ 0x0301 the firmware sends 127 (unused)
    /// and `edge`, from the extra area, takes its place.
    pub end: i16,
    /// Extra area (protocol ≥ 0x0301): 9 points sampled from the curve.
    pub curve_points: Option<[u8; 9]>,
    /// 0 square, 1 circular.
    pub circularity: Option<u8>,
    /// Positive = outer dead zone; negative = scale.
    pub edge: Option<i16>,
}

pub fn parse_stick(main: &[u8], extra: Option<&[u8]>) -> Stick {
    let mut points = None;
    let (mut circularity, mut edge) = (None, None);
    if let Some(x) = extra.filter(|x| x.len() >= 12) {
        let mut p = [0u8; 9];
        p.copy_from_slice(&x[1..10]);
        points = Some(p);
        circularity = Some(x[10]);
        edge = Some(bipolar(x[11]));
    }
    Stick {
        curve: main[0],
        center: bipolar(main[1]),
        point1: (main[2], main[3]),
        point2: (main[4], main[5]),
        end: bipolar(main[6]),
        curve_points: points,
        circularity,
        edge,
    }
}

pub fn curve_name(curve: u8) -> &'static str {
    match curve {
        0 => "default",
        1 => "quick",
        2 => "slow",
        3 => "custom",
        _ => "?",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bipolar_values() {
        assert_eq!(bipolar(0), 0);
        assert_eq!(bipolar(100), 100);
        assert_eq!(bipolar(137), -10);
        assert_eq!(bipolar(227), -100);
        assert_eq!(bipolar(246), -10, "written by the original app");
        assert!((-100..=100).all(|v| bipolar(to_bipolar(v)) == v));
    }

    #[test]
    fn stick_with_extra() {
        let s = parse_stick(&[0, 5, 63, 63, 127, 127, 127], Some(&[0, 50, 62, 75, 87, 100, 112, 125, 137, 150, 1, 137]));
        assert_eq!((s.center, s.end, s.circularity, s.edge), (5, 127, Some(1), Some(-10)));
        assert_eq!(s.curve_points.unwrap()[8], 150);
    }
}
