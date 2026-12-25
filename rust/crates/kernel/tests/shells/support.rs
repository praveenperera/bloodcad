//! Parts that several tests work on, and what they compare

use std::f64::consts::PI;

use feruscad_kernel::{
    BoxPosition, ChosenFaces, Direction, FaceReach, Loop, ORIGIN, OffsetError, Profile,
    RoundOptions, Solid, Tolerance, V2, V3, block, cylinder, extrude, v3,
};

pub(crate) const STANDARD: Tolerance = Tolerance::STANDARD;

pub(crate) const UP: V3 = v3(0.0, 0.0, 1.0);

/// Facets that no comparison here can see
pub(crate) fn fine() -> Tolerance {
    Tolerance::new(0.001, 3.0).unwrap()
}

/// A box from the origin
pub(crate) fn stood(x: f64, y: f64, z: f64) -> Solid {
    cornered(x, y, z, ORIGIN)
}

/// A box from its lowest corner
pub(crate) fn cornered(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

/// A box around the origin
pub(crate) fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

/// An upright rod from the middle of its foot
pub(crate) fn rod(radius: f64, height: f64, at: V3, tolerance: Tolerance) -> Solid {
    let options = RoundOptions {
        at,
        tolerance,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// A rod around the origin
pub(crate) fn bar(radius: f64, length: f64, axis: Direction) -> Solid {
    let options = RoundOptions {
        axis,
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, length, options).unwrap()
}

/// The prism of a polygon
pub(crate) fn raised(corners: &[V2], height: f64) -> Solid {
    let outline = Profile::new(Loop::polygon(corners).unwrap()).unwrap();
    extrude(&outline, height, STANDARD).unwrap()
}

/// A block with a step: 20 mm long and 6 mm high, and 14 mm high over the first 8 mm
pub(crate) fn step() -> Solid {
    stood(20.0, 10.0, 6.0)
        .union(&stood(8.0, 10.0, 14.0))
        .unwrap()
}

/// All triangles that face a direction as asked
pub(crate) fn faces_where(s: &Solid, wanted: impl Fn(V3) -> bool) -> ChosenFaces {
    let row: Vec<_> = s
        .triangles()
        .filter(|&t| wanted(s.normal(t).unit()))
        .collect();
    s.choose_faces(&row).unwrap()
}

/// All triangles that face a direction within 20 degrees
pub(crate) fn sides_facing(s: &Solid, way: V3) -> ChosenFaces {
    faces_where(s, |n| n.dot(way) > 0.94)
}

/// The faces at some places, as far as they go on smoothly
pub(crate) fn faces_at(s: &Solid, places: &[V3]) -> ChosenFaces {
    s.faces_at(places, FaceReach::Smooth).unwrap()
}

/// The volume of a block whose edges and corners all have the same round
pub(crate) fn round_block([x, y, z]: [f64; 3], r: f64) -> f64 {
    let [a, b, c] = [x, y, z].map(|size| size - 2.0 * r);
    a * b * c
        + 2.0 * r * (a * b + b * c + c * a)
        + PI * r * r * (a + b + c)
        + 4.0 / 3.0 * PI * r * r * r
}

#[track_caller]
pub(crate) fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() <= slack, "{is} and not {should}");
}

/// The solid of a result, which has to be closed, also as a file has it
#[track_caller]
pub(crate) fn sound(made: Result<Solid, OffsetError>) -> Solid {
    let s = made.unwrap();
    assert!(s.to_mesh().to_solid().is_ok(), "not closed");
    s
}

/// The solid of a result, with so many shells and that many corners, edges and faces less than
/// each other
#[track_caller]
pub(crate) fn shaped(made: Result<Solid, OffsetError>, shells: usize, euler: i64) -> Solid {
    let s = sound(made);
    assert_eq!((s.shell_count(), s.euler()), (shells, euler));
    s
}

/// The reason of a refusal
#[track_caller]
pub(crate) fn refused(made: Result<Solid, OffsetError>) -> OffsetError {
    match made {
        Ok(s) => panic!("made with {} mm³", s.volume()),
        Err(e) => e,
    }
}
