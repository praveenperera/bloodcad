//! What the tests of surface detail make, and what they look at

use std::collections::HashSet;

use feruscad_kernel::{
    Affine2, DetailErrorKind, Direction, FaceNumber, Id, Loop, PointId, Profile, RectanglePosition,
    RingOptions, RoundOptions, Skin, Solid, Tolerance, V3, cone, cylinder, sphere, trig::hypot, v2,
    v3,
};

/// The place of a fault, or why none was found
pub(super) type Refusal = (DetailErrorKind, Option<V3>);

/// Facets fine enough for exact volumes
pub(super) fn fine() -> Tolerance {
    Tolerance::new(0.001, 0.1_f64.to_degrees()).unwrap()
}

/// The same for a surface that bends both ways
pub(super) fn ball_fine() -> Tolerance {
    Tolerance::new(0.004, 0.1_f64.to_degrees()).unwrap()
}

/// A rectangle around the place
pub(super) fn bar(x: f64, y: f64) -> Profile {
    Profile::new(Loop::rectangle(x, y, RectanglePosition::default()).unwrap()).unwrap()
}

/// A rectangle around another point of the drawing
pub(super) fn bar_at(x: f64, y: f64, at: (f64, f64)) -> Profile {
    bar(x, y).moved(Affine2::shift(at.0, at.1)).unwrap()
}

pub(super) fn disk(radius: f64) -> Profile {
    Profile::new(Loop::circle(radius).unwrap()).unwrap()
}

/// An arrow of 5 mm to the right
pub(super) fn arrow() -> Profile {
    let points = [v2(0.0, -1.0), v2(5.0, 0.0), v2(0.0, 1.0)];
    Profile::new(Loop::polygon(&points).unwrap()).unwrap()
}

/// A rod that stands on a height of the z axis
pub(super) fn post(radius: f64, height: f64, from: f64, tolerance: Tolerance) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, from),
        tolerance,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

pub(super) fn upright(radius: f64, height: f64) -> Solid {
    post(radius, height, 0.0, Tolerance::STANDARD)
}

/// A rod from a place on, as wide as a drill
pub(super) fn drill(radius: f64, at: V3, axis: Direction) -> Solid {
    let options = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, 30.0, options).unwrap()
}

pub(super) fn pointed(low: f64, high: f64, height: f64, tolerance: Tolerance) -> Solid {
    let options = RoundOptions {
        tolerance,
        ..RoundOptions::default()
    };
    cone(low, high, height, options).unwrap()
}

pub(super) fn ball(radius: f64, tolerance: Tolerance) -> Solid {
    let options = RingOptions {
        tolerance,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

/// The skin at a place, with the drawing upright along z
#[track_caller]
pub(super) fn standing(s: &Solid, at: V3) -> Skin {
    s.skin_at(at, Direction::Z).unwrap()
}

/// Distance from the z axis
pub(super) fn radius_of(p: V3) -> f64 {
    hypot(p.x, p.y)
}

/// The corners of all triangles of one face
pub(super) fn corners(s: &Solid, f: FaceNumber) -> Vec<V3> {
    let found: Vec<V3> = s
        .triangles()
        .filter(|&t| s.face_numbers()[t] == f)
        .flat_map(|t| s.triangle(t))
        .collect();
    assert!(!found.is_empty(), "no triangle has the number {f:?}");
    found
}

/// The area of all triangles of one face
pub(super) fn area_of(s: &Solid, f: FaceNumber) -> f64 {
    s.triangles()
        .filter(|&t| s.face_numbers()[t] == f)
        .map(|t| s.normal(t).len() / 2.0)
        .sum()
}

/// Asserts that every side has one partner that runs the other way, and that nothing crosses
#[track_caller]
pub(super) fn assert_sound(s: &Solid) {
    let mut seen: HashSet<[PointId; 2]> = HashSet::new();
    for h in s.pair().ids() {
        let g = s.pair()[h];
        let ends = [s.corners()[h], s.corners()[h.after()]];
        assert_eq!(s.pair()[g], h);
        assert_eq!([s.corners()[g.after()], s.corners()[g]], ends);
        assert!(seen.insert(ends), "two sides run from {}", ends[0].row());
    }
    assert_eq!(s.self_crossing().unwrap(), None);
}

/// Asserts one sound body with as many holes as the part had
#[track_caller]
pub(super) fn assert_one_body(s: &Solid, part: &Solid) {
    assert_sound(s);
    assert_eq!(s.shell_count(), 1);
    assert_eq!(s.euler(), part.euler());
}

/// Why a drawing is not raised, and where
#[track_caller]
pub(super) fn raise_fault(s: &Solid, area: Profile, on: &Skin, height: f64) -> Refusal {
    let e = s
        .raised(&[area], on, height, Tolerance::STANDARD)
        .unwrap_err();
    (e.kind, e.spot())
}

/// Why a drawing is not engraved, and where
#[track_caller]
pub(super) fn engrave_fault(s: &Solid, area: Profile, on: &Skin, depth: f64) -> Refusal {
    let e = s
        .engraved(&[area], on, depth, Tolerance::STANDARD)
        .unwrap_err();
    (e.kind, e.spot())
}

pub(super) fn cube(x: f64) -> f64 {
    x * x * x
}
