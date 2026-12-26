//! Parts that several tests work on, and what they compare

use std::f64::consts::PI;

use feruscad_kernel::{
    BoxPosition, ChamferSize, ChosenEdges, Direction, EdgeError, EdgeRound, Loop, ORIGIN, Profile,
    RoundOptions, Section, Side, Solid, Tolerance, V2, V3, block, cylinder, extrude, loft, v3,
};

pub(crate) const STANDARD: Tolerance = Tolerance::STANDARD;

/// What a round of 1 mm takes from each mm of a square edge, in mm²
pub(crate) const GAP: f64 = 1.0 - PI / 4.0;

/// How far the middle of the area between a square corner and its round lies from the corner, for a
/// radius of 1
pub(crate) const MIDDLE: f64 = (10.0 - 3.0 * PI) / (12.0 - 3.0 * PI);

pub(crate) fn fineness(chord: f64, degrees: f64) -> Tolerance {
    Tolerance::new(chord, degrees).unwrap()
}

/// A box from the origin
pub(crate) fn stood(x: f64, y: f64, z: f64) -> Solid {
    cornered(x, y, z, ORIGIN)
}

/// A box from its lowest corner
pub(crate) fn cornered(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

/// A box around a place
pub(crate) fn around(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

/// An upright rod from the middle of its foot
pub(crate) fn rod(radius: f64, height: f64, at: V3) -> Solid {
    rod_of(radius, height, at, STANDARD)
}

pub(crate) fn rod_of(radius: f64, height: f64, at: V3, tolerance: Tolerance) -> Solid {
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

/// The prism of an outline
pub(crate) fn raised(outline: Loop, height: f64) -> Solid {
    extrude(&Profile::new(outline).unwrap(), height, STANDARD).unwrap()
}

/// A body between two outlines with as many corners each, whose sides are flat
pub(crate) fn slanted(low: &[V2], high: &[V2], [from, to]: [f64; 2]) -> Solid {
    let at = |points: &[V2], z| {
        Section::at_height(Profile::new(Loop::polygon(points).unwrap()).unwrap(), z)
    };
    loft(&[at(low, from), at(high, to)], STANDARD).unwrap()
}

/// How far the surface turns at a side, in radians, and less than 0 in an inward edge
fn bend(s: &Solid, side: Side) -> f64 {
    let pair = s.pair()[side];
    let [one, two] = [side, pair].map(|h| s.normal(h.triangle()).unit());
    let lowest = s
        .triangle(pair.triangle())
        .map(|p| (p - s.points()[s.corners()[side]]).dot(one));
    let is_inward = lowest.iter().sum::<f64>() > 0.0;
    let turn = feruscad_kernel::trig::atan2(one.cross(two).len(), one.dot(two));
    if is_inward { -turn } else { turn }
}

/// The edges that turn as asked
pub(crate) fn edges_where(s: &Solid, wanted: impl Fn(f64) -> bool) -> ChosenEdges {
    let sides: Vec<Side> = s
        .pair()
        .ids()
        .filter(|&h| h < s.pair()[h] && wanted(bend(s, h)))
        .collect();
    s.choose_edges(&sides).unwrap()
}

/// Every edge that is no seam between facets
pub(crate) fn every_edge(s: &Solid) -> ChosenEdges {
    edges_where(s, |turn| turn.abs() > 0.3)
}

/// The middle of each straight piece of an edge that passes a check
pub(crate) fn places_on_edges(s: &Solid, wanted: impl Fn(V3) -> bool) -> Vec<V3> {
    let t = s.topology().unwrap();
    let mut out = Vec::new();
    for e in t.edges() {
        let p = e.points();
        let closing = e.is_closed().then(|| (p[p.len() - 1], p[0]));
        let pieces = p.windows(2).map(|w| (w[0], w[1])).chain(closing);
        out.extend(
            pieces
                .filter(|(a, b)| a.distance_to(*b) > 0.0)
                .map(|(a, b)| (a + b) * 0.5)
                .filter(|&m| wanted(m)),
        );
    }
    out
}

/// Rounds the edges at some places
pub(crate) fn round(s: &Solid, places: &[V3], radius: f64) -> Result<Solid, EdgeError> {
    round_to(s, places, radius, STANDARD)
}

pub(crate) fn round_to(
    s: &Solid,
    places: &[V3],
    radius: f64,
    tolerance: Tolerance,
) -> Result<Solid, EdgeError> {
    s.fillet(&s.edges_at(places).unwrap(), radius, tolerance)
}

/// Cuts the edges at some places evenly
pub(crate) fn flat(s: &Solid, places: &[V3], size: f64) -> Result<Solid, EdgeError> {
    s.chamfer(&s.edges_at(places).unwrap(), ChamferSize::Even(size), None)
}

/// A round for each place
pub(crate) fn rounds_at(s: &Solid, rounds: &[(V3, f64)]) -> Vec<EdgeRound> {
    rounds
        .iter()
        .map(|&(at, radius)| EdgeRound {
            edges: s.edges_at(&[at]).unwrap(),
            radius,
        })
        .collect()
}

#[track_caller]
pub(crate) fn assert_near(is: f64, should: f64, slack: f64) {
    assert!((is - should).abs() <= slack, "{is} and not {should}");
}

/// The solid of a result, which has to be closed
#[track_caller]
pub(crate) fn sound(made: Result<Solid, EdgeError>) -> Solid {
    let s = made.unwrap();
    assert!(s.to_mesh().to_solid().is_ok(), "not closed");
    s
}

/// The solid of a result, which has to be one closed body without a way through it
#[track_caller]
pub(crate) fn one_ball(made: Result<Solid, EdgeError>) -> Solid {
    let s = sound(made);
    assert_eq!((s.shell_count(), s.euler()), (1, 2));
    s
}

/// The size has to be refused, as there is no room for it
#[track_caller]
pub(crate) fn assert_no_room(made: Result<Solid, EdgeError>) {
    let is_refused = matches!(made, Err(EdgeError::NoRoom(_)));
    assert!(is_refused, "{:?}", made.map(|s| s.volume()));
}

/// The reason of a refusal
#[track_caller]
pub(crate) fn refused(made: Result<Solid, EdgeError>) -> EdgeError {
    match made {
        Ok(s) => panic!("made with {} mm³", s.volume()),
        Err(e) => e,
    }
}

/// A slab of 30 mm with a square post of 12 mm, from z = 8 up to z = 20
pub(crate) fn foot_post() -> Solid {
    let post = cornered(12.0, 12.0, 20.0, v3(9.0, 9.0, 0.0));
    stood(30.0, 30.0, 8.0).union(&post).unwrap()
}

/// A part of a disc of radius `r` beyond a line at `x`: its area and its outline
pub(crate) fn disc_piece(r: f64, x: f64) -> (f64, f64) {
    let half = feruscad_kernel::trig::acos(x / r);
    let (sin, cos) = (
        feruscad_kernel::trig::sin(half),
        feruscad_kernel::trig::cos(half),
    );
    (r * r * (half - sin * cos), 2.0 * r * (half + sin))
}

/// The prism over a piece of a disc
pub(crate) fn disc_prism(r: f64, x: f64, height: f64) -> Solid {
    rod(r, height, ORIGIN)
        .intersect(&cornered(50.0, 50.0, 50.0, v3(x, -25.0, -10.0)))
        .unwrap()
}
