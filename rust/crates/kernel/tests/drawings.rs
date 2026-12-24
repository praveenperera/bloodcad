//! Booleans and offsets of flat drawings, measured against what arithmetic says

use std::collections::HashSet;
use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine2, CornerCut, CornerJoin, Drawing, FillRule, Loop, Path, Place, Plane, PlaneName,
    PointSide, RectanglePosition, ShapeError, ShapeErrorKind, Solid, Tolerance, V2, toward, trig,
    v2,
};

mod drawings {
    mod booleans;
    mod loops;
    mod offsets;
    mod smooth;
    mod thin;
    mod widths;
}

type Made = Result<Drawing, ShapeError>;

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
fn assert_refused(made: Made, kind: ShapeErrorKind) {
    assert_eq!(made.map(|d| d.area()).map_err(|e| e.kind), Err(kind));
}

/// The place in the plane that a refusal names
#[track_caller]
fn refused_at(made: Made, kind: ShapeErrorKind) -> V2 {
    let e = made.expect_err("this has to be refused");
    assert_eq!(e.kind, kind);
    match e.place {
        Some(Place::Sketch(at)) => at,
        other => panic!("{other:?} is no place in the plane"),
    }
}

/// Every edge has one triangle on each side, and the surface does not cross itself
#[track_caller]
fn assert_sound(s: &Solid) {
    let mut seen = HashSet::new();
    for h in s.pair().ids() {
        let (from, to) = (s.corners()[h], s.corners()[h.after()]);
        let g = s.pair()[h];
        assert_eq!((s.corners()[g], s.corners()[g.after()]), (to, from));
        assert!(seen.insert((from, to)), "an edge comes twice");
    }
    assert_eq!(s.self_crossing().unwrap(), None);
}

fn circle(radius: f64) -> Loop {
    Loop::circle(radius).unwrap()
}

fn disc(radius: f64, x: f64, y: f64) -> Drawing {
    let made = circle(radius).moved(Affine2::shift(x, y)).unwrap();
    Drawing::from_loops(&[made], FillRule::EvenOdd).unwrap()
}

/// A rectangle around a point
fn plate_at(x: f64, y: f64, width: f64, height: f64) -> Drawing {
    let middle = RectanglePosition::Center(v2(x, y));
    drawn(Loop::rectangle(width, height, middle).unwrap())
}

fn plate(width: f64, height: f64) -> Drawing {
    plate_at(0.0, 0.0, width, height)
}

fn drawn(l: Loop) -> Drawing {
    Drawing::from_loops(&[l], FillRule::EvenOdd).unwrap()
}

fn polygon(points: &[(f64, f64)]) -> Drawing {
    let points: Vec<V2> = points.iter().map(|&(x, y)| v2(x, y)).collect();
    drawn(Loop::polygon(&points).unwrap())
}

fn raised(d: &Drawing, height: f64) -> Solid {
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let on_ground = d.clone().on(ground);
    on_ground.extrude(height, Tolerance::STANDARD).unwrap()
}

/// The area that two circles share, by their radii and distance
fn lens(r: f64, q: f64, d: f64) -> f64 {
    let a = trig::acos((d * d + r * r - q * q) / (2.0 * d * r));
    let b = trig::acos((d * d + q * q - r * r) / (2.0 * d * q));
    r * r * (a - trig::sin(2.0 * a) / 2.0) + q * q * (b - trig::sin(2.0 * b) / 2.0)
}
