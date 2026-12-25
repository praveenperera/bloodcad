//! Smooth curves close by points that are a little off

use std::f64::consts::PI;

use bloodcad_kernel::trig::{pow, sin, sin_cos};
use bloodcad_kernel::{
    Curve, Drawing, Loop, ORIGIN, Path, Plane, PlaneName, Profile, RectanglePosition, SPECK,
    ShapeErrorKind, Tolerance, V2, V3, Wire, toward, v2, v3,
};

use crate::assert_near;

/// The same numbers on each run
struct Rolls(u64);

impl Rolls {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^= mixed >> 31;
        low + (high - low) * (mixed >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number around zero that is mostly within `spread`, as the sum of many small errors
    fn error(&mut self, spread: f64) -> f64 {
        (0..12).map(|_| self.between(-0.5, 0.5)).sum::<f64>() * spread
    }
}

/// The root of the mean square distance from the points to the nearest place of any curve
fn stray(curves: &[Curve], points: &[V2]) -> f64 {
    let square = |p: V2| {
        let each = curves.iter().map(|c| c.nearest(p).distance);
        let near = each.fold(f64::INFINITY, f64::min);
        near * near
    };
    (points.iter().copied().map(square).sum::<f64>() / points.len() as f64).sqrt()
}

/// Places all along the curves
fn along(curves: &[Curve]) -> impl Iterator<Item = V2> {
    curves
        .iter()
        .flat_map(|c| (0..=20).map(|k| c.at(f64::from(k) / 20.0)))
}

#[test]
fn a_scanned_circle_comes_back_round() {
    for seed in 0..8 {
        a_scanned_circle_comes_back_round_with(seed);
    }
}

fn a_scanned_circle_comes_back_round_with(seed: u64) {
    let mut rolls = Rolls(seed * 911 + 5);
    for (count, noise, most) in [(60, 0.05, 1.5), (400, 0.1, 0.8), (3000, 0.1, 0.4)] {
        let points: Vec<V2> = (0..count)
            .map(|i| toward(360.0 * f64::from(i) / f64::from(count)) * (20.0 + rolls.error(noise)))
            .collect();
        let l = Loop::near_points(&points, noise).unwrap();
        let far = along(l.curves()).map(|p| (p.len() - 20.0).abs());
        let far = far.fold(0.0, f64::max);
        // the curve is closer to the truth than the worst points are, and more so the more there are
        assert!(far < most * noise, "{count}: {far}");
        assert_near(stray(l.curves(), &points), noise, 0.05 * noise);
        assert!(l.curves().len() <= 40, "{}", l.curves().len());
    }
}

#[test]
fn a_scanned_outline_keeps_its_shape_and_makes_a_clean_solid() {
    for seed in 0..8 {
        a_scanned_outline_keeps_its_shape_and_makes_a_clean_solid_with(seed);
    }
}

fn a_scanned_outline_keeps_its_shape_and_makes_a_clean_solid_with(seed: u64) {
    let mut rolls = Rolls(seed * 77 + 3);
    let truth = Loop::rounded_rectangle(60.0, 40.0, 8.0, RectanglePosition::default()).unwrap();
    // 0.3 mm apart, with errors in all directions, so some points lie behind the one before
    let mut points: Vec<V2> = Vec::new();
    for p in truth.points(Tolerance::new(0.0001, 1.0).unwrap()).unwrap() {
        if let Some(&last) = points.last() {
            let count = ((p - last).len() / 0.3).ceil();
            let between = (1..count as u32).map(|k| last + (p - last) * (f64::from(k) / count));
            points.extend(between);
        }
        points.push(p);
    }
    for p in &mut points {
        *p = *p + v2(rolls.error(0.1), rolls.error(0.1));
    }
    let l = Loop::near_points(&points, 0.1).unwrap();
    let far = along(l.curves()).map(|p| truth.nearest(p).distance);
    let far = far.fold(0.0, f64::max);
    assert!(far < 0.3, "{far}");
    assert!((l.area() / truth.area() - 1.0).abs() < 0.002);
    // all joints are smooth
    let curves = l.curves();
    for (i, c) in curves.iter().enumerate() {
        let next = curves[(i + 1) % curves.len()];
        assert!(c.heading(1.0).dot(next.heading(0.0)) > 1.0 - 1e-9);
    }
    let area = l.area();
    let plate = Drawing::from(Profile::new(l).unwrap());
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let plate = plate.on(ground).extrude(3.0, Tolerance::STANDARD).unwrap();
    assert!(plate.self_crossing().unwrap().is_none());
    assert_near(plate.volume(), 3.0 * area, 6.0);
}

/// Half a wave, 40 mm long and 5 mm high
fn wave(x: f64) -> f64 {
    5.0 * sin(x * PI / 40.0)
}

#[test]
fn open_rows_of_points_keep_their_ends() {
    for seed in 0..8 {
        open_rows_of_points_keep_their_ends_with(seed);
    }
}

fn open_rows_of_points_keep_their_ends_with(seed: u64) {
    let mut rolls = Rolls(seed * 1201 + 11);
    let points: Vec<V2> = (1..=200)
        .map(|i| {
            let x = 0.2 * f64::from(i);
            let off = if i == 200 { 0.0 } else { rolls.error(0.05) };
            v2(x, wave(x) + off)
        })
        .collect();
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.near_points(&points, 0.05).unwrap();
    assert_eq!(
        (p.curves()[0].from_point(), p.place()),
        (v2(0.0, 0.0), points[199])
    );
    for at in along(p.curves()) {
        assert_near(at.y, wave(at.x), 0.07);
    }
    assert!(p.curves().len() <= 12, "{}", p.curves().len());
    // a row that is straight up to the noise becomes nearly straight
    let row: Vec<V2> = (1..=100)
        .map(|i| {
            let off = if i == 100 { 0.0 } else { rolls.error(0.02) };
            v2(0.5 * f64::from(i), off)
        })
        .collect();
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.near_points(&row, 0.04).unwrap();
    for at in along(p.curves()) {
        assert_near(at.y, 0.0, 0.02);
    }
    // two points leave only a line
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.near_points(&[v2(3.0, 4.0)], 0.01).unwrap();
    assert_near(p.curves()[0].length(), 5.0, 1e-9);
}

#[test]
fn a_measured_helix_comes_back_in_space() {
    for seed in 0..8 {
        a_measured_helix_comes_back_in_space_with(seed);
    }
}

fn a_measured_helix_comes_back_in_space_with(seed: u64) {
    let mut rolls = Rolls(seed * 313 + 7);
    let points: Vec<V3> = (0..=300)
        .map(|i| {
            let (sin, cos) = sin_cos(0.04 * f64::from(i));
            let off = [(); 3].map(|()| rolls.error(0.05));
            v3(10.0 * cos, 10.0 * sin, 0.08 * f64::from(i)) + v3(off[0], off[1], off[2])
        })
        .collect();
    let w = Wire::near_points(&points, 0.07).unwrap();
    assert_eq!((w.first_place(), w.last_place()), (points[0], points[300]));
    assert_near(w.length(), 12.0 * 104f64.sqrt(), 0.3);
    for k in 5..=95 {
        let p = w.at(f64::from(k) / 100.0).unwrap();
        assert_near(v2(p.x, p.y).len(), 10.0, 0.06);
    }
    let round: Vec<V3> = (0..72)
        .map(|i| toward(5.0 * f64::from(i)) * 8.0)
        .map(|p| v3(p.x, 0.0, p.y))
        .collect();
    let ring = Wire::ring_near_points(&round, 0.001).unwrap();
    assert!(ring.is_closed());
    assert_near(ring.length(), 16.0 * PI, 0.02);
}

#[test]
fn the_curve_stays_as_close_as_the_noise_allows() {
    // a row that turns back, few points far apart, and a sharp zigzag
    let rows: [(&[V2], f64); 4] = [
        (
            &[
                v2(1.0, 0.0),
                v2(2.0, 0.0),
                v2(3.0, 0.0),
                v2(2.0, 0.0),
                v2(1.0, 0.0),
                v2(0.5, 0.0),
            ],
            0.01,
        ),
        (
            &[
                v2(1.0, 0.0),
                v2(2.0, 0.1),
                v2(3.0, 0.0),
                v2(2.0, -0.1),
                v2(1.0, 0.0),
                v2(0.5, 0.5),
            ],
            0.02,
        ),
        (&[v2(500.0, 500.0), v2(1000.0, 0.0)], 0.00002),
        (
            &[
                v2(1.0, 2.0),
                v2(2.0, 0.0),
                v2(3.0, 2.0),
                v2(4.0, 0.0),
                v2(5.0, 2.0),
            ],
            0.05,
        ),
    ];
    for (points, noise) in rows {
        let mut p = Path::start(v2(0.0, 0.0)).unwrap();
        p.near_points(points, noise).unwrap();
        // the start counts as a point without an error
        let all: Vec<V2> = std::iter::once(v2(0.0, 0.0))
            .chain(points.iter().copied())
            .collect();
        let off = stray(p.curves(), &all);
        assert!(off <= 1.1 * noise, "{off} for {noise}");
        assert_eq!(p.place(), points[points.len() - 1]);
    }
}

#[test]
fn no_random_row_strays_further_than_its_noise() {
    for seed in 0..8 {
        no_random_row_strays_further_than_its_noise_with(seed);
    }
}

fn no_random_row_strays_further_than_its_noise_with(seed: u64) {
    let mut rolls = Rolls(seed * 509 + 1);
    for count in 3..27 {
        let size = pow(10.0, rolls.between(-1.0, 3.0));
        let noise = (size * pow(10.0, rolls.between(-6.0, -1.5))).max(SPECK);
        let points: Vec<V2> = (0..count)
            .map(|_| v2(rolls.between(0.0, size), rolls.between(0.0, size)))
            .collect();
        let mut p = Path::start(points[0]).unwrap();
        p.near_points(&points[1..], noise).unwrap();
        assert!(stray(p.curves(), &points) <= 1.1 * noise, "{count}");
        assert_eq!(p.place(), points[count - 1]);
        if count >= 6 {
            let l = Loop::near_points(&points, noise).unwrap();
            assert!(stray(l.curves(), &points) <= 1.1 * noise, "{count}");
        }
    }
}

#[test]
fn the_last_points_may_lie_close_together() {
    let near = v2(2.000_01, 0.0);
    let rows: [&[V2]; 2] = [
        &[v2(1.0, 1.0), v2(2.0, 0.0), near],
        &[v2(1.0, 1.0), v2(2.0, 0.0), near, v2(2.0, 0.0)],
    ];
    for points in rows {
        let end = points[points.len() - 1];
        let mut p = Path::start(v2(0.0, 0.0)).unwrap();
        p.near_points(points, 0.01).unwrap();
        assert_eq!(p.place(), end);
        let all: Vec<V3> = std::iter::once(ORIGIN)
            .chain(points.iter().map(|q| v3(q.x, q.y, 1.0)))
            .collect();
        let w = Wire::near_points(&all, 0.01).unwrap();
        assert_eq!(w.last_place(), v3(end.x, end.y, 1.0));
    }
    // a row that comes back to its start by less than a point has no direction
    let still = Wire::near_points(&[ORIGIN, v3(1e-5, 0.0, 0.0)], 0.01);
    assert_eq!(still.unwrap_err().kind, ShapeErrorKind::Degenerate);
}

#[test]
fn a_scanner_that_stands_still_changes_nothing() {
    let points: Vec<V2> = (0..60)
        .map(|i| toward(6.0 * f64::from(i)) * if i % 2 == 0 { 20.0 } else { 20.05 })
        .collect();
    let still: Vec<V2> = points
        .iter()
        .enumerate()
        .flat_map(|(i, &p)| std::iter::repeat_n(p, if i == 15 { 10_100 } else { 1 }))
        .collect();
    let l = Loop::near_points(&points, 0.03).unwrap();
    assert_eq!(Loop::near_points(&still, 0.03).unwrap(), l);
    assert!(stray(l.curves(), &points) <= 0.033);
}

#[test]
fn points_that_cannot_be_smoothed_are_refused() {
    let ring: Vec<V2> = (0..18).map(|i| toward(20.0 * f64::from(i)) * 5.0).collect();
    let kind = |points: &[V2], noise| Loop::near_points(points, noise).unwrap_err().kind;
    for bad in [0.0, -1.0, f64::NAN, 1.5] {
        assert_eq!(kind(&ring, bad), ShapeErrorKind::BadTolerance);
    }
    let few = [ring[0], ring[4], ring[8], ring[12], ring[12]];
    assert_eq!(kind(&few, 0.01), ShapeErrorKind::Degenerate);
    let far = [ring[0], v2(f64::INFINITY, 0.0)];
    assert_eq!(kind(&far, 0.01), ShapeErrorKind::OutOfReach);
    let many: Vec<V2> = (0..10_001)
        .map(|i| toward(0.01 * f64::from(i)) * 500.0)
        .collect();
    assert_eq!(kind(&many, 0.01), ShapeErrorKind::TooFine);
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    let none = p.near_points(&[], 0.01).unwrap_err().kind;
    assert_eq!(none, ShapeErrorKind::Degenerate);
    let lone = Wire::near_points(&[ORIGIN], 0.01).unwrap_err().kind;
    assert_eq!(lone, ShapeErrorKind::Degenerate);
}
