//! What the tests of edits are made with, and how an edited part is held against a built one

use std::fmt::Display;

use feruscad_kernel::{
    BoxPosition, ChosenEdges, ChosenFaces, Direction, DrillHead, DrillOptions, FaceReach, Feature,
    FeatureFinder, RoundOptions, Solid, Tolerance, V3, block, cylinder, v3,
};

use crate::files::stored;
use crate::support::assert_near;

pub(super) const STANDARD: Tolerance = Tolerance::STANDARD;

/// The part as made, and as a file holds it
pub(super) fn both_ways(s: Solid) -> [Solid; 2] {
    let read = stored(&s);
    [s, read]
}

/// A box from its lowest corner
pub(super) fn cube(size: [f64; 3], at: [f64; 3]) -> Solid {
    let [size, at] = [size, at].map(|[x, y, z]| v3(x, y, z));
    block(size, BoxPosition::Corner(at)).unwrap()
}

/// An upright rod from the middle of its foot
pub(super) fn pin(radius: f64, height: f64, at: [f64; 3]) -> Solid {
    rod(radius, height, at, Direction::Z)
}

pub(super) fn rod(radius: f64, height: f64, [x, y, z]: [f64; 3], axis: Direction) -> Solid {
    let options = RoundOptions {
        at: v3(x, y, z),
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// A hole straight down from a place, through everything without a depth
pub(super) fn drilled(
    s: &Solid,
    at: V3,
    radius: f64,
    depth: Option<f64>,
    head: DrillHead,
) -> Solid {
    let plain = DrillOptions::through(at, Direction::Z.reversed(), radius);
    s.drill(&DrillOptions {
        depth,
        head,
        ..plain
    })
    .unwrap()
}

pub(super) fn holed(s: &Solid, at: V3, radius: f64) -> Solid {
    drilled(s, at, radius, None, DrillHead::Plain)
}

pub(super) fn without(s: &Solid, tool: &Solid) -> Solid {
    s.cut(tool).unwrap()
}

pub(super) fn with(s: &Solid, more: &Solid) -> Solid {
    s.union(more).unwrap()
}

pub(super) fn edges(s: &Solid, places: &[V3]) -> ChosenEdges {
    s.edges_at(places).unwrap()
}

pub(super) fn rounded(s: &Solid, places: &[V3], radius: f64) -> Solid {
    s.fillet(&edges(s, places), radius, STANDARD).unwrap()
}

pub(super) fn beveled(s: &Solid, places: &[V3], size: f64) -> Solid {
    let size = feruscad_kernel::ChamferSize::Even(size);
    s.chamfer(&edges(s, places), size, None).unwrap()
}

/// Whole faces by a place on each, as far as they go on smoothly
pub(super) fn smooth_faces(s: &Solid, places: &[V3]) -> ChosenFaces {
    s.faces_at(places, FaceReach::Smooth).unwrap()
}

/// The same, each until it stops being flat
pub(super) fn flat_faces(s: &Solid, places: &[V3]) -> ChosenFaces {
    s.faces_at(places, FaceReach::Flat).unwrap()
}

pub(super) fn any() -> FeatureFinder {
    FeatureFinder::new()
}

/// The only feature that fits
pub(super) fn only(s: &Solid, finder: &FeatureFinder) -> Feature {
    let t = s.topology().unwrap();
    t.features().one(finder).unwrap().clone()
}

/// The feature that fits and is the closest to a place
pub(super) fn nearest(s: &Solid, finder: &FeatureFinder, place: V3) -> Feature {
    let t = s.topology().unwrap();
    t.features().nearest(finder, place).unwrap().clone()
}

/// Each feature in a line
pub(super) fn told(s: &Solid) -> Vec<String> {
    let t = s.topology().unwrap();
    t.features().iter().map(ToString::to_string).collect()
}

/// Holds an edited part against the one built with the other sizes. Its round walls can have fewer
/// facets
pub(super) fn assert_same_size<E: Display>(
    name: &str,
    edited: Result<Solid, E>,
    want: &Solid,
) -> Solid {
    let made = edited.unwrap_or_else(|e| panic!("{name}: {e}"));
    let share = made.volume() / want.volume() - 1.0;
    assert!(
        share.abs() < 1e-4,
        "{name}: {} and not {}",
        made.volume(),
        want.volume()
    );
    let (a, b) = (made.bounds(), want.bounds());
    let off = (a.low - b.low).len() + (a.high - b.high).len();
    assert!(off < 1e-4, "{name}: {a:?} and not {b:?}");
    made
}

/// The same, where also the features in both have the same words
pub(super) fn assert_same_part<E: Display>(name: &str, edited: Result<Solid, E>, want: &Solid) {
    let made = assert_same_size(name, edited, want);
    assert_eq!(told(&made), told(want), "{name}");
}

/// How much more an edited part has than before, in mm³
pub(super) fn assert_gains(made: &Solid, before: &Solid, gain: f64, off: f64) {
    assert_near(made.volume() - before.volume(), gain, off);
}
