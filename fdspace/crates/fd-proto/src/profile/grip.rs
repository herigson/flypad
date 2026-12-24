//! Grip vibration in the profile, 9 bytes:
//! `[on (0 = yes), left: on, a, b, scale, right: on, a, b, scale]`; min/max = the smaller/larger of a, b.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GripMotor {
    pub enabled: bool,
    pub min: u8,
    pub max: u8,
    pub scale: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GripVibration {
    pub enabled: bool,
    pub left: GripMotor,
    pub right: GripMotor,
}

pub fn parse_grip(b: &[u8]) -> GripVibration {
    let motor = |o: usize| GripMotor { enabled: b[o] == 0, min: b[o + 1].min(b[o + 2]), max: b[o + 1].max(b[o + 2]), scale: b[o + 3] };
    GripVibration { enabled: b[0] == 0, left: motor(1), right: motor(5) }
}

/// The grip vibration in the block.
pub const GRIP: std::ops::Range<usize> = 145..154;

/// The opposite of [`parse_grip`]. On is stored as 0 and off as 255.
pub fn write_grip(block: &mut [u8], g: &GripVibration) {
    let off = |enabled: bool| if enabled { 0 } else { 255 };
    let (l, r) = (&g.left, &g.right);
    block[GRIP].copy_from_slice(&[off(g.enabled), off(l.enabled), l.min, l.max, l.scale, off(r.enabled), r.min, r.max, r.scale]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grip_round_trips() {
        // The Apex 5's factory profile.
        let factory = [0, 0, 60, 255, 50, 0, 80, 255, 50];
        let mut g = parse_grip(&factory);
        let mut block = vec![0u8; 840];
        write_grip(&mut block, &g);
        assert_eq!(block[GRIP], factory);
        g.enabled = false;
        write_grip(&mut block, &g);
        assert_eq!((block[145], parse_grip(&block[GRIP])), (255, g));
    }
}
