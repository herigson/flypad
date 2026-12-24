//! Stick response: dead zone, edge and curve. This is what the "Sticks & triggers" page edits.
//!
//! A profile stores what the person chose (main area) **and** the curve already computed at
//! 9 points (extra area, protocol ≥ 0x0301); the 9 points are what the firmware uses. The math below
//! gives the same points Space Station stores (docs/12-profile-format.md).
//!
//! Everything here is in % of the travel: x = how far the stick left the center, y = how much the game gets.

use super::sticks::{bipolar, to_bipolar};
use super::Hand;

/// The 9 points are at x = 0, 12.5, 25 … 100, stored with 50 added: 50 = 0%, 150 = 100%.
/// Negative values (down to −50) are the part of the line that would be inside the dead zone.
const SAMPLES: usize = 9;
const SAMPLE_ZERO: f32 = 50.;
/// The control points go from 0 to 127 between the start and the end of the curve.
pub const POINT_MAX: u8 = 127;
/// Center and edge, to each side.
pub const LIMIT: i16 = 100;

type Point = (f32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Default = 0,
    Quick = 1,
    Slow = 2,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Default, Preset::Quick, Preset::Slow];

    fn points(self) -> [(u8, u8); 2] {
        let first = match self {
            Preset::Default => (63, 63),
            Preset::Quick => (64, 96),
            Preset::Slow => (64, 32),
        };
        [first, (POINT_MAX, POINT_MAX)]
    }
}

/// "Custom" curve in the profile.
const CUSTOM: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StickResponse {
    /// Positive: dead zone at the center. Negative: the game starts at this much right away.
    pub center: i16,
    /// Positive: reaches 100% before the end of the travel. Negative: the maximum stays below 100%.
    pub edge: i16,
    /// The curve's control points, relative to the stretch between center and edge.
    pub points: [(u8, u8); 2],
    pub circular: bool,
}

impl Default for StickResponse {
    fn default() -> Self {
        StickResponse { center: 0, edge: 0, points: Preset::Default.points(), circular: false }
    }
}

fn main_at(hand: Hand) -> usize {
    109 + 7 * hand as usize
}

fn extra_at(hand: Hand) -> usize {
    790 + 12 * hand as usize
}

impl StickResponse {
    pub fn read(block: &[u8], hand: Hand) -> StickResponse {
        let (m, x) = (&block[main_at(hand)..][..7], &block[extra_at(hand)..][..12]);
        let limit = |v: i16| v.clamp(-LIMIT, LIMIT);
        let point = |i: usize| (m[i].min(POINT_MAX), m[i + 1].min(POINT_MAX));
        StickResponse { center: limit(bipolar(m[1])), edge: limit(bipolar(x[11])), points: [point(2), point(4)], circular: x[10] == 1 }
    }

    /// Writes to both areas of the profile. The old area's "end" byte stays as it was.
    pub fn write(&self, block: &mut [u8], hand: Hand) {
        let kind = self.kind();
        let [p1, p2] = self.points;
        block[main_at(hand)..][..6].copy_from_slice(&[kind, to_bipolar(self.center), p1.0, p1.1, p2.0, p2.1]);
        let extra = &mut block[extra_at(hand)..][..12];
        extra[0] = kind;
        extra[1..1 + SAMPLES].copy_from_slice(&self.samples());
        extra[10] = self.circular as u8;
        extra[11] = to_bipolar(self.edge);
    }

    /// Bytes that [`write`](Self::write) may change.
    pub fn areas(hand: Hand) -> [std::ops::Range<usize>; 2] {
        [main_at(hand)..main_at(hand) + 7, extra_at(hand)..extra_at(hand) + 12]
    }

    /// The preset the curve follows (`None` = custom).
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.points() == self.points)
    }

    /// A preset only counts with center and edge at 0.
    fn kind(&self) -> u8 {
        self.preset().filter(|_| self.center == 0 && self.edge == 0).map_or(CUSTOM, |p| p as u8)
    }

    pub fn set_preset(&mut self, preset: Preset) {
        self.points = preset.points();
    }

    /// The two dead zones (or the two compensations) can't meet.
    pub fn set_center(&mut self, center: i16) {
        self.center = meet(center, self.edge);
    }

    pub fn set_edge(&mut self, edge: i16) {
        self.edge = meet(edge, self.center);
    }

    /// Takes point `index` to `(x, y)` in % of the graph. The points don't swap places.
    pub fn move_point(&mut self, index: usize, (x, y): Point) {
        let (from, to) = self.ends();
        let relative = |v: f32, a: f32, b: f32| if b > a { ((v - a) / (b - a) * POINT_MAX as f32).round().clamp(0., POINT_MAX as f32) as u8 } else { 0 };
        let new = (relative(x, from.0, to.0), relative(y, from.1, to.1));
        let [p1, p2] = self.points;
        self.points = match index {
            0 => [(new.0.min(p2.0), new.1.min(p2.1)), p2],
            _ => [p1, (new.0.max(p1.0), new.1.max(p1.1))],
        };
    }

    /// Start and end of the curve on the graph.
    fn ends(&self) -> (Point, Point) {
        let (c, e) = (self.center as f32, self.edge as f32);
        ((c.max(0.), (-c).max(0.)), (100. - e.max(0.), 100. + e.min(0.)))
    }

    /// The curve on the graph: start, the two control points, end.
    pub fn polyline(&self) -> [Point; 4] {
        let (from, to) = self.ends();
        let place = |p: (u8, u8)| {
            let at = |a: f32, b: f32, v: u8| (a + (b - a) * v as f32 / POINT_MAX as f32).round();
            (at(from.0, to.0, p.0), at(from.1, to.1, p.1))
        };
        [from, place(self.points[0]), place(self.points[1]), to]
    }

    /// The 9 points that go in the profile.
    pub fn samples(&self) -> [u8; SAMPLES] {
        let line = self.polyline();
        std::array::from_fn(|i| {
            let y = height(&line, 100. * i as f32 / (SAMPLES - 1) as f32);
            (y.round().clamp(-SAMPLE_ZERO, 100.) + SAMPLE_ZERO) as u8
        })
    }

    /// How much the game gets with the stick at `travel` (0 to 1), from the 9 points, like the firmware.
    /// Released, always 0: the compensation only comes in when the stick leaves its place.
    pub fn output(&self, travel: f32) -> f32 {
        if travel < REST { 0. } else { output(&self.samples(), travel) }
    }

    /// Changes nothing: the game gets the physical position.
    pub fn is_linear(&self) -> bool {
        self.kind() == Preset::Default as u8
    }

    /// Position of the stick in the game (−1 to 1 on each axis) from the physical one: the direction stays, the
    /// distance to the center changes.
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        let travel = x.hypot(y).min(1.);
        if travel < REST {
            return (0., 0.);
        }
        let scale = self.output(travel) / travel;
        ((x * scale).clamp(-1., 1.), (y * scale).clamp(-1., 1.))
    }
}

/// [`StickResponse::apply`] on the raw packet's values.
pub fn apply_raw(r: &StickResponse, x: i16, y: i16) -> (i16, i16) {
    if r.is_linear() {
        return (x, y);
    }
    const FULL: f32 = i16::MAX as f32;
    let (x, y) = r.apply(x as f32 / FULL, y as f32 / FULL);
    ((x * FULL).round() as i16, (y * FULL).round() as i16)
}

/// Below this the stick is released (an Apex 5 at rest stays at ~0.1%).
const REST: f32 = 0.01;

fn output(samples: &[u8; SAMPLES], travel: f32) -> f32 {
    let at = travel.clamp(0., 1.) * (SAMPLES - 1) as f32;
    let i = (at as usize).min(SAMPLES - 2);
    let (a, b) = (samples[i] as f32, samples[i + 1] as f32);
    ((a + (b - a) * (at - i as f32) - SAMPLE_ZERO) / 100.).clamp(0., 1.)
}

fn meet(v: i16, other: i16) -> i16 {
    let v = v.clamp(-LIMIT, LIMIT);
    match (v >= 0 && other >= 0, v <= 0 && other <= 0) {
        (true, _) => v.min(LIMIT - other),
        (_, true) => v.max(-LIMIT - other),
        _ => v,
    }
}

/// Height of the line at `x`. Before the start, the first line goes on downwards (that is how the
/// dead zone shows up in the 9 points); after the end, it stays at the end.
fn height(line: &[Point; 4], x: f32) -> f32 {
    let end = line[3];
    if x >= end.0 {
        return end.1;
    }
    // First point at height 0: the line that goes up is the second one.
    let first = (line[1].1 == 0.) as usize;
    let segment = (first..3).find(|&i| x < line[i + 1].0).unwrap_or(2);
    let (a, b) = (line[segment], line[segment + 1]);
    if b.0 <= a.0 {
        return a.1;
    }
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINEAR: [u8; 9] = [50, 63, 75, 88, 100, 113, 125, 138, 150];

    #[test]
    fn linear_like_the_original() {
        assert_eq!(StickResponse::default().samples(), LINEAR);
        let quick = StickResponse { points: Preset::Quick.points(), ..Default::default() };
        assert_eq!(quick.samples()[4], 126);
        let slow = StickResponse { points: Preset::Slow.points(), ..Default::default() };
        assert_eq!((slow.samples()[4], slow.samples()[8]), (75, 150));
    }

    #[test]
    fn dead_zones() {
        let mut r = StickResponse::default();
        r.set_center(20);
        assert!(r.samples()[0] < 50, "the line goes on below 0 in the dead zone");
        assert_eq!(r.output(0.1), 0.);
        assert!((r.output(0.6) - 0.5).abs() < 0.02);
        r.set_center(0);
        r.set_edge(50);
        assert_eq!((r.output(0.5), r.output(0.75), r.output(1.)), (1., 1., 1.));
        r.set_edge(-30);
        assert!((r.output(1.) - 0.7).abs() < 0.01);
        r.set_edge(0);
        r.set_center(-25);
        assert_eq!(r.samples()[0], 75);
        assert_eq!((r.output(0.), r.apply(0.001, 0.)), (0., (0., 0.)), "released, it stays still even with compensation");
        assert!(r.output(0.02) > 0.25);
    }

    #[test]
    fn raw_values() {
        let mut r = StickResponse::default();
        assert_eq!(apply_raw(&r, -32768, 123), (-32768, 123), "linear passa intacto");
        // Seen on the controller: dead zone 50%, stick at 22%, the game gets nothing.
        r.set_center(50);
        assert_eq!(apply_raw(&r, 7200, 0), (0, 0));
        assert_eq!(apply_raw(&r, -32768, 0), (-32767, 0));
        let (x, y) = apply_raw(&r, 17000, -17000);
        assert!(x > 0 && x == -y, "the direction is kept");
    }

    #[test]
    fn center_and_edge_never_meet() {
        let mut r = StickResponse::default();
        r.set_edge(40);
        r.set_center(90);
        assert_eq!(r.center, 60);
        r.set_edge(-40);
        assert_eq!(r.edge, -40, "opposite signs don't limit each other");
        r.set_center(-90);
        assert_eq!(r.center, -60);
        for (c, e) in [(60, 40), (100, 0), (-100, 0), (0, 100), (0, -100), (100, -100), (-60, -40)] {
            let r = StickResponse { center: c, edge: e, ..Default::default() };
            assert!((0..=100).all(|i| r.output(i as f32 / 100.).is_finite()));
        }
    }

    #[test]
    fn points_keep_their_order() {
        let mut r = StickResponse::default();
        r.move_point(1, (80., 60.));
        r.move_point(0, (95., 95.));
        assert_eq!(r.points[0], r.points[1]);
        assert_eq!(r.preset(), None);
        r.set_preset(Preset::Slow);
        assert_eq!(r.preset(), Some(Preset::Slow));
        r.set_center(20);
        r.move_point(0, (60., 25.));
        assert_eq!(r.polyline()[1], (60., 25.));
    }

    #[test]
    fn round_trip_in_the_block() {
        let mut block = vec![0xAAu8; 840];
        let r = StickResponse { center: -12, edge: 7, points: [(40, 20), (90, 100)], circular: true };
        r.write(&mut block, Hand::Right);
        assert_eq!(StickResponse::read(&block, Hand::Right), r);
        assert_eq!((block[116], block[122], block[802]), (3, 0xAA, 3));
        let untouched = |i: usize| !StickResponse::areas(Hand::Right).iter().any(|a| a.contains(&i));
        assert!((0..840).filter(|&i| untouched(i)).all(|i| block[i] == 0xAA));
        StickResponse::default().write(&mut block, Hand::Left);
        assert_eq!(&block[109..115], &[0, 0, 63, 63, 127, 127]);
        assert_eq!(&block[790..802], &[&[0], &LINEAR[..], &[0, 0]].concat()[..]);
    }
}
