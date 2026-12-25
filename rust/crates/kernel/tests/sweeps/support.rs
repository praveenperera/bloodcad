//! Outlines that several tests work on, and what they compare

use bloodcad_kernel::{
    Affine2, BoxPosition, Drawing, Loop, ORIGIN, Plane, PlaneName, Profile, RectanglePosition,
    Section, Sheet, Solid, SweepError, SweepStop, Tolerance, TurnOptions, V2, V3, Wire, block, v2,
    v3,
};

pub(crate) const STANDARD: Tolerance = Tolerance::STANDARD;

pub(crate) fn tolerance(chord: f64, degrees: f64) -> Tolerance {
    Tolerance::new(chord, degrees).unwrap()
}

/// A box from its lowest corner
pub(crate) fn cornered(size: V3, at: V3) -> Solid {
    block(size, BoxPosition::Corner(at)).unwrap()
}

pub(crate) fn rectangle(width: f64, height: f64) -> Loop {
    Loop::rectangle(width, height, RectanglePosition::default()).unwrap()
}

pub(crate) fn circle(radius: f64) -> Loop {
    Loop::circle(radius).unwrap()
}

pub(crate) fn polygon(points: &[V2]) -> Loop {
    Loop::polygon(points).unwrap()
}

pub(crate) fn filled(outline: Loop) -> Profile {
    Profile::new(outline).unwrap()
}

pub(crate) fn holed(outline: Loop, hole: Loop) -> Profile {
    Profile::with_holes(outline, vec![hole]).unwrap()
}

pub(crate) fn plate(width: f64, height: f64) -> Drawing {
    filled(rectangle(width, height)).into()
}

pub(crate) fn disc(radius: f64) -> Drawing {
    filled(circle(radius)).into()
}

pub(crate) fn shifted(d: &Drawing, x: f64, y: f64) -> Drawing {
    d.moved(Affine2::shift(x, y)).unwrap()
}

pub(crate) fn turned(d: &Drawing, degrees: f64) -> Drawing {
    d.moved(Affine2::turn(degrees)).unwrap()
}

pub(crate) fn together(all: &[Drawing]) -> Drawing {
    Drawing::join_all(&all.iter().collect::<Vec<_>>()).unwrap()
}

/// A drawing on a level plane
pub(crate) fn level(d: &Drawing, z: f64) -> Sheet {
    d.clone().on(Plane::named(PlaneName::Xy, z).unwrap())
}

pub(crate) fn at_height(p: &Profile, z: f64) -> Section {
    Section::at_height(p.clone(), z)
}

/// A place on a circle around the origin
pub(crate) fn on_circle(radius: f64, degrees: f64) -> V2 {
    Affine2::turn(degrees).point(v2(radius, 0.0))
}

#[track_caller]
pub(crate) fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() <= slack, "{is} and not {should}");
}

/// The solid of a result, which has to be closed and free of crossings, also as a file has it
#[track_caller]
pub(crate) fn sound(made: Result<Solid, SweepError>) -> Solid {
    let s = made.unwrap();
    assert_eq!(s.self_crossing(), Ok(None));
    assert!(s.to_mesh().to_solid().is_ok(), "not closed");
    s
}

/// The reason of a refusal
#[track_caller]
pub(crate) fn refused<T>(made: Result<T, SweepError>) -> SweepError {
    match made {
        Ok(_) => panic!("made what has to be refused"),
        Err(e) => e,
    }
}

/// Whether a refusal comes from the core for this reason
#[track_caller]
pub(crate) fn assert_shape(e: SweepError, kind: bloodcad_kernel::ShapeErrorKind) {
    match e {
        SweepError::Shape(e) => assert_eq!(e.kind, kind),
        _ => panic!("{e:?} and not {kind:?}"),
    }
}

pub(crate) fn bar(x: f64, y: f64) -> Profile {
    filled(rectangle(x, y))
}

/// A line from the origin straight up
pub(crate) fn up(height: f64) -> Wire {
    Wire::line(ORIGIN, v3(0.0, 0.0, height)).unwrap()
}

/// Part of a circle around the z axis
pub(crate) fn arc(radius: f64, from: f64, to: f64) -> Wire {
    Wire::ellipse_arc(radius, radius, from, to, TurnOptions::default()).unwrap()
}

/// 20 mm along z, a quarter turn towards x, and 20 mm along x
pub(crate) fn elbow(radius: f64) -> Wire {
    let q = radius * 0.5f64.sqrt();
    let (from, to) = (v3(0.0, 0.0, 20.0), v3(radius, 0.0, 20.0 + radius));
    let middle = v3(radius - q, 0.0, 20.0 + q);
    Wire::joined(&[
        Wire::line(ORIGIN, from).unwrap(),
        Wire::arc_through(from, middle, to).unwrap(),
        Wire::line(to, to + v3(20.0, 0.0, 0.0)).unwrap(),
    ])
    .unwrap()
}

/// The farthest that points of an exact surface lie from the triangles of a solid
pub(crate) fn farthest_off(s: &Solid, points: &[V3]) -> f64 {
    let near = s.nearby();
    points
        .iter()
        .map(|&p| near.nearest(p).distance_to(p))
        .fold(0.0, f64::max)
}

pub(crate) fn rounded(width: f64, height: f64, radius: f64) -> Loop {
    Loop::rounded_rectangle(width, height, radius, RectanglePosition::default()).unwrap()
}

pub(crate) fn stop(profile: &Profile, at: f64) -> SweepStop {
    SweepStop {
        profile: profile.clone(),
        at,
    }
}

/// The same refusal with its sizes to a hundredth
pub(crate) fn in_hundredths(e: SweepError) -> SweepError {
    let short = |x: f64| (x * 100.0).round() / 100.0;
    match e {
        SweepError::TightBend {
            along,
            radius,
            least,
        } => SweepError::TightBend {
            along,
            radius: short(radius),
            least: short(least),
        },
        SweepError::ShortPiece {
            along,
            length,
            least,
        } => SweepError::ShortPiece {
            along,
            length: short(length),
            least: short(least),
        },
        SweepError::CoilsTouch { pitch, least } => SweepError::CoilsTouch {
            pitch: short(pitch),
            least: short(least),
        },
        e => e,
    }
}
