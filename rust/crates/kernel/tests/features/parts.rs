//! What the tests of features are made with

use bloodcad_kernel::{
    Affine, Affine2, Direction, Feature, FeatureFinder, Loop, Profile, RoundOptions, RoundRow,
    RowEnd, Solid, Tolerance, V3, cone, cylinder, revolve, v2, v3,
};

use super::super::support::raised;

pub(super) const UP: Direction = Direction::Z;

/// A box from its lowest corner
pub(super) fn cube(size: [f64; 3], at: [f64; 3]) -> Solid {
    let [[x, y, z], [a, b, c]] = [size, at];
    super::super::support::shifted(&super::super::support::stood(x, y, z), a, b, c)
}

/// A rod that starts at a place
pub(super) fn rod(radius: f64, height: f64, at: V3, axis: Direction) -> Solid {
    let options = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// An upright one
pub(super) fn pin(radius: f64, height: f64, at: V3) -> Solid {
    rod(radius, height, at, UP)
}

/// An upright cone from its lower radius to its upper one
pub(super) fn funnel(low: f64, high: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(low, high, height, options).unwrap()
}

/// A solid of revolution from its half outline of radii and heights
pub(super) fn turned(points: &[[f64; 2]]) -> Solid {
    let points: Vec<_> = points.iter().map(|&[r, z]| v2(r, z)).collect();
    let profile = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
    revolve(&profile, 360.0, Tolerance::default()).unwrap()
}

/// An outline that rises from a place, turned by some degrees
pub(super) fn prism(outline: Loop, degrees: f64, height: f64, at: V3) -> Solid {
    let turned = outline.moved(Affine2::turn(degrees)).unwrap();
    let s = raised(turned, height, Tolerance::default());
    s.moved(Affine::shift(at)).unwrap()
}

/// A bar with two half circles as ends, along x
pub(super) fn bar(length: f64, width: f64, height: f64, at: V3) -> Solid {
    let r = width / 2.0;
    let outline = Loop::soft_rectangle(length, width, r, r).unwrap();
    prism(outline, 0.0, height, at)
}

pub(super) fn joined(parts: &[Solid]) -> Solid {
    let mut parts = parts.iter();
    let first = parts.next().unwrap().clone();
    parts.fold(first, |s, p| s.union(p).unwrap())
}

pub(super) fn without(base: &Solid, tools: &[Solid]) -> Solid {
    tools.iter().fold(base.clone(), |s, t| s.cut(t).unwrap())
}

/// Cuts a round hole straight down from a place, through everything without a depth
pub(super) fn drilled(s: &Solid, at: V3, radius: f64, depth: Option<f64>) -> Solid {
    let deep = depth.unwrap_or(at.z - s.bounds().low.z + 1.0);
    let tool = pin(radius, deep + 1.0, v3(at.x, at.y, at.z - deep));
    s.cut(&tool).unwrap()
}

/// Each feature in a line
pub(super) fn told(s: &Solid) -> Vec<String> {
    let t = s.topology().unwrap();
    t.features().iter().map(ToString::to_string).collect()
}

/// The only feature that fits
pub(super) fn only(s: &Solid, finder: FeatureFinder) -> Feature {
    let t = s.topology().unwrap();
    t.features().one(&finder).unwrap().clone()
}

/// The row of the only feature that fits
pub(super) fn row_of(s: &Solid, finder: FeatureFinder) -> RoundRow {
    only(s, finder).row().unwrap().clone()
}

pub(super) fn any() -> FeatureFinder {
    FeatureFinder::new()
}

pub(super) const LEVEL: [RowEnd; 2] = [RowEnd::Level; 2];
pub(super) const SLOPED: [RowEnd; 2] = [RowEnd::Sloped; 2];
pub(super) const UNEVEN: [RowEnd; 2] = [RowEnd::Uneven; 2];
