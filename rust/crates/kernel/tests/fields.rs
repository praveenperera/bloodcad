//! Shapes on a grid against their exact formulas and the exact Booleans

use bloodcad_kernel::{
    BoxPosition, FieldError, FieldErrorKind, ORIGIN, PointId, Sampling, Solid, ThinSpot, V3, block,
    v3,
};
use std::collections::HashSet;

#[path = "fields/blend.rs"]
mod blend;
#[path = "fields/exact.rs"]
mod exact;
#[path = "fields/implicit.rs"]
mod implicit;
#[path = "fields/lattice.rs"]
mod lattice;
#[path = "fields/repair.rs"]
mod repair;
#[path = "fields/thin.rs"]
mod thin;

/// Fails unless two numbers are close
#[track_caller]
fn assert_near(found: f64, wanted: f64, slack: f64) {
    assert!((found - wanted).abs() <= slack, "{found} is not {wanted}");
}

/// The part of a volume by which a solid misses it
fn miss(s: &Solid, volume: f64) -> f64 {
    (s.volume() - volume).abs() / volume
}

/// Fails unless a solid is closed, with each edge once, and does not pass through itself
#[track_caller]
fn assert_sound(s: &Solid) {
    let ends = |h| (s.corners()[h], s.corners()[bloodcad_kernel::Side::after(h)]);
    let mut seen: HashSet<(PointId, PointId)> = HashSet::new();
    for (h, &g) in s.pair().numbered() {
        let (from, to) = ends(h);
        assert_eq!(s.pair()[g], h);
        assert_eq!(ends(g), (to, from));
        assert!(
            seen.insert((from, to)),
            "an edge has more than two triangles"
        );
    }
    assert_eq!(s.self_crossing().unwrap(), None);
}

/// A box around the origin
fn centered(x: f64, y: f64, z: f64) -> Solid {
    boxed(v3(x, y, z), ORIGIN)
}

/// A box around a place
fn boxed(size: V3, center: V3) -> Solid {
    block(size, BoxPosition::Center(center)).unwrap()
}

/// A box with its lowest corner in a place
fn cornered(size: V3, low: V3) -> Solid {
    block(size, BoxPosition::Corner(low)).unwrap()
}

fn cells(size: f64) -> Sampling {
    Sampling::cell(size).unwrap()
}

#[track_caller]
fn kind_of<T>(tried: Result<T, FieldError>) -> FieldErrorKind {
    match tried {
        Ok(_) => panic!("this works"),
        Err(e) => e.kind,
    }
}

/// Fails unless a shape is refused as too thin for cells of a size
#[track_caller]
fn assert_too_thin<T>(tried: Result<T, FieldError>, size: f64) -> Option<V3> {
    let Err(e) = tried else {
        panic!("nothing is too thin");
    };
    let FieldErrorKind::TooThin(ThinSpot { cell, .. }) = e.kind else {
        panic!("{e}");
    };
    assert_eq!(cell, size);
    e.place
}
