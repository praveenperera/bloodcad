//! Paths and loops of a drawing as wires on a face

use std::f64::consts::{PI, TAU};

use bloodcad_kernel::{
    Affine2, BoxPosition, DetailError,
    DetailErrorKind::{self, OverlapsItself, Shape, TooDeep, TooSteep},
    Direction, Loop, Path, Profile, RectanglePosition, RingOptions, ShapeErrorKind, Skin, Solid,
    SpaceCurve, SweepOptions, Tolerance, V2, V3, Wire, block, revolve, sweep, torus,
    trig::{atan2, cos, hypot, sin, sin_cos, sin_cos_degrees},
    v2, v3,
};

use super::made::{assert_one_body, assert_sound, ball, pointed, radius_of, upright};
use super::turned::barrel;
use crate::support::{assert_at, assert_near};

const PLAIN: Tolerance = Tolerance::STANDARD;

fn on(part: &Solid, at: V3) -> Skin {
    part.skin_at(at, Direction::Z).unwrap()
}

fn line(from: V2, to: V2) -> Path {
    let mut path = Path::start(from).unwrap();
    path.line_to(to).unwrap();
    path
}

fn cubic([from, a, b, to]: [V2; 4]) -> Path {
    let mut path = Path::start(from).unwrap();
    path.cubic_to(a, b, to).unwrap();
    path
}

fn arc(from: V2, middle: V2, to: V2) -> Path {
    let mut path = Path::start(from).unwrap();
    path.arc_through(middle, to).unwrap();
    path
}

/// Places on a wire at equal shares of its length
fn places(w: &Wire, count: u32) -> impl Iterator<Item = (f64, V3)> {
    (0..=count).map(move |i| {
        let share = f64::from(i) / f64::from(count);
        (share, w.at(share).unwrap())
    })
}

/// Why a path does not go on a skin, and where
#[track_caller]
fn fault(made: Result<Wire, DetailError>) -> (DetailErrorKind, V3) {
    let e = made.unwrap_err();
    (e.kind, e.spot().expect("a place"))
}

/// A cone of 45 degrees with its tip at 20 mm
fn tent() -> (Skin, f64) {
    let part = pointed(20.0, 0.0, 20.0, PLAIN);
    (on(&part, v3(0.0, -10.0, 10.0)), 200.0_f64.sqrt())
}

#[test]
fn a_straight_line_on_a_cylinder_becomes_a_helix_or_a_circle() {
    let skin = on(&upright(10.0, 40.0), v3(0.0, -10.0, 5.0));
    // one and a half turns that rise by 30 mm
    let turns = 1.5 * TAU;
    let helix = line(v2(0.0, 0.0), v2(10.0 * turns, 30.0))
        .on_skin(&skin)
        .unwrap();
    assert_near(helix.length(), hypot(10.0 * turns, 30.0), 1e-3);
    for (share, p) in places(&helix, 100) {
        let (s, c) = sin_cos(turns * share);
        let wanted = v3(10.0 * s, -10.0 * c, 5.0 + 30.0 * share);
        // the wire may run a little faster or slower than the line
        assert_at(p, wanted, 2e-4);
        assert_near(radius_of(p), 10.0, 2e-5);
    }
    let frame = Loop::rectangle(20.0, 4.0, RectanglePosition::default())
        .unwrap()
        .on_skin(&skin)
        .unwrap();
    assert!(frame.is_closed());
    assert_near(frame.length(), 48.0, 1e-3);
    for (_, p) in places(&frame, 48) {
        assert_near(radius_of(p), 10.0, 2e-5);
        assert_near((p.z - 5.0).abs(), 1.0, 1.0 + 1e-9);
    }
}

#[test]
fn a_wire_on_a_cone_and_on_a_ball_lies_on_the_face() {
    let circle = Loop::circle(4.0).unwrap();
    let slope = on(&pointed(20.0, 10.0, 24.0, PLAIN), v3(0.0, -15.0, 12.0));
    let ring = circle.on_skin(&slope).unwrap();
    // the tip lies 48 above the base, and the side leans by 5 to 12
    for (_, p) in places(&ring, 24) {
        assert_near(radius_of(p), (48.0 - p.z) * 5.0 / 12.0, 2e-5);
    }
    assert_near(ring.length(), 8.0 * PI, 1e-3);
    // a circle around the place is one of the ball, a little shorter than that of the drawing
    let round = on(&ball(10.0, PLAIN), v3(0.0, -10.0, 0.0));
    let ring = circle.on_skin(&round).unwrap();
    assert!(ring.is_closed());
    assert_near(ring.length(), TAU * 10.0 * sin(0.4), 1e-3);
    for (_, p) in places(&ring, 24) {
        assert_near(p.y, -10.0 * cos(0.4), 2e-5);
        assert_near(p.len(), 10.0, 2e-5);
    }
}

#[test]
fn a_wire_on_a_flat_face_keeps_its_exact_curves() {
    let plate = block(
        v3(20.0, 20.0, 3.0),
        BoxPosition::Corner(v3(-10.0, -10.0, 0.0)),
    )
    .unwrap();
    let place = v3(4.0, 2.0, 3.0);
    let skin = plate.skin_at(place, Direction::Y).unwrap();
    let ring = Loop::circle(4.0).unwrap().on_skin(&skin).unwrap();
    assert_near(ring.length(), 8.0 * PI, 1e-9);
    assert_at(ring.first_place(), place + v3(4.0, 0.0, 0.0), 1e-9);
    assert!(matches!(ring.curves()[0], SpaceCurve::Turn { .. }));
}

#[test]
fn a_wire_over_the_tip_of_a_cone_or_too_far_around_a_ball_is_refused() {
    let (slope, to_tip) = tent();
    let (why, tip) = fault(line(v2(0.0, 0.0), v2(0.0, to_tip)).on_skin(&slope));
    assert_eq!(why, TooDeep);
    assert_near(tip.z, 20.0, 0.01);
    let behind = to_tip + 3.0;
    let across = line(v2(-5.0, behind), v2(5.0, behind)).on_skin(&slope);
    assert_eq!(fault(across).0, OverlapsItself);
    let round = on(&ball(10.0, PLAIN), v3(0.0, -10.0, 0.0));
    let far = line(v2(0.0, 0.0), v2(12.0, 0.0)).on_skin(&round);
    assert_eq!(fault(far).0, TooSteep);
}

#[test]
fn a_curve_that_ends_above_its_start_keeps_its_turns() {
    // every place at a fifth, half or 0.7 of this cubic lies above its start
    let rod = on(&upright(1.0, 20.0), v3(1.0, 0.0, 1.0));
    let (start, end) = (v2(0.0, 0.0), v2(250.0 * TAU, 10.0));
    let climb = cubic([start, start, end, end]).on_skin(&rod).unwrap();
    assert_near(climb.length(), hypot(end.x, end.y), 1e-2);
    // one cubic that comes back to where it began, on a cone
    let leaf = cubic([start, v2(2.0, 2.0), v2(-2.0, 2.0), start]);
    let slope = on(&pointed(20.0, 10.0, 24.0, PLAIN), v3(0.0, -15.0, 12.0));
    let ring = leaf.on_skin(&slope).unwrap();
    assert!(ring.is_closed());
    assert_near(ring.length(), leaf.curves()[0].length(), 1e-3);
    // half a circle around the tip, where the line between its ends passes the tip on the other side
    let below = cubic([v2(-6.0, 12.0), v2(-12.0, 0.0), v2(12.0, 0.0), v2(6.0, 12.0)]);
    let around = below.on_skin(&tent().0).unwrap();
    assert_near(around.length(), below.curves()[0].length(), 1e-3);
}

#[test]
fn a_straight_wire_is_one_piece_however_long_it_is() {
    let up = |long: f64| line(v2(0.0, 0.0), v2(0.0, long));
    let rod = on(&upright(1.0, 10_000.0), v3(1.0, 0.0, 1.0));
    let along = up(9998.0).on_skin(&rod).unwrap();
    assert_eq!(along.curves().len(), 1);
    assert_near(along.length(), 9998.0, 1e-6);
    // up the side of a cone with a slope of 45 degrees
    let slope = on(&pointed(500.0, 1.0, 499.0, PLAIN), v3(0.0, -499.0, 1.0));
    let side = up(700.0).on_skin(&slope).unwrap();
    assert_eq!(side.curves().len(), 1);
    assert_near(side.length(), 700.0, 1e-6);
}

#[test]
fn an_arc_along_a_rod_is_split_by_its_turn_and_not_by_its_length() {
    // long arcs whose middle is still within the reach
    for (radius, long, aside, most) in [
        (1.0, 1998.0, 0.6, 16),
        (0.1, 298.0, 0.1, 32),
        (10.0, 1998.0, 0.6, 8),
    ] {
        let skin = on(&upright(radius, long + 2.0), v3(radius, 0.0, 1.0));
        let bow = arc(v2(0.0, 0.0), v2(aside, long / 2.0), v2(0.0, long));
        let w = bow.on_skin(&skin).unwrap();
        assert!(w.curves().len() <= most, "{} pieces", w.curves().len());
        assert_near(w.length(), bow.curves()[0].length(), 1e-3);
    }
    // 250 turns
    let around = arc(v2(0.0, 0.0), v2(785.4, 5.0), v2(1570.8, 0.0));
    let rod = on(&upright(1.0, 20.0), v3(1.0, 0.0, 1.0));
    let w = around.on_skin(&rod).unwrap();
    assert_near(w.length(), around.curves()[0].length(), 0.01);
}

#[test]
fn a_curve_behind_the_tip_of_a_cone_is_refused_with_its_place_also_if_it_is_even() {
    let (slope, y) = tent();
    let bow = cubic([
        v2(5.0, y + 3.0),
        v2(2.0, y + 4.0),
        v2(-2.0, y + 4.0),
        v2(-5.0, y + 3.0),
    ]);
    let round = arc(v2(-5.0, y + 3.0), v2(0.0, y + 4.0), v2(5.0, y + 3.0));
    // how far beyond the tip each of them passes
    for (path, past) in [(bow, 3.75), (round, 4.0)] {
        let (why, place) = fault(path.on_skin(&slope));
        assert_eq!(why, OverlapsItself);
        assert_near((20.0 - place.z) * 2.0_f64.sqrt(), past, 0.01);
    }
}

#[test]
fn a_path_that_draws_nothing_is_no_wire() {
    let skin = on(&upright(10.0, 40.0), v3(0.0, -10.0, 5.0));
    let dot = Path::start(v2(0.0, 3.0)).unwrap();
    let (why, place) = fault(dot.on_skin(&skin));
    assert_eq!(why, Shape(ShapeErrorKind::Degenerate));
    assert_at(place, v3(0.0, -10.0, 8.0), 1e-9);
}

#[test]
fn a_path_across_a_bulge_stays_on_it() {
    let part = barrel(-6.0, 39.0, [-40.0, 40.0]);
    let skin = on(&part, v3(0.0, -33.0, 0.0));
    let way = line(v2(-5.0, -8.0), v2(5.0, 8.0)).on_skin(&skin).unwrap();
    for (_, p) in places(&way, 40) {
        assert_near(hypot(radius_of(p) + 6.0, p.z), 39.0, 3e-5);
    }
}

#[test]
fn a_wire_goes_around_the_tube_of_a_ring_as_often_as_its_path_is_long() {
    let skin = on(
        &torus(10.0, 1.0, RingOptions::default()).unwrap(),
        v3(11.0, 0.0, 0.0),
    );
    let up = line(v2(0.0, 0.0), v2(0.0, 4.0)).on_skin(&skin).unwrap();
    let (s, c) = sin_cos(4.0);
    assert_at(up.last_place(), v3(10.0 + c, 0.0, s), 1e-6);
    // three times around the tube while it goes 5 mm along the ring
    let coil = line(v2(0.0, 0.0), v2(5.0, 6.0 * PI))
        .on_skin(&skin)
        .unwrap();
    for (_, p) in places(&coil, 60) {
        assert_near(hypot(radius_of(p) - 10.0, p.z), 1.0, 2e-5);
    }
    let last = coil.last_place();
    assert_near(last.z, 0.0, 1e-5);
    assert_near(radius_of(last), 11.0, 1e-5);
    assert_near(atan2(last.y, last.x), 5.0 / 11.0, 1e-6);
}

#[test]
fn a_rod_follows_a_wire_on_a_face() {
    // a rib along a helix, half sunk into the part
    let part = upright(10.0, 30.0);
    let climb = line(v2(-15.0, -8.0), v2(15.0, 8.0));
    let way = climb.on_skin(&on(&part, v3(0.0, -10.0, 15.0))).unwrap();
    let round = Profile::new(Loop::circle(1.0).unwrap()).unwrap();
    let rod = sweep(&round, &way, &SweepOptions::default()).unwrap();
    assert_sound(&rod);
    // a line of 34 mm, as the sides of the drawing are 30 and 16 mm
    assert_near(rod.volume(), 34.0 * PI, 0.6);
    let ribbed = part.union(&rod).unwrap();
    assert_one_body(&ribbed, &part);
    assert!(ribbed.volume() > part.volume() + 40.0);
    // the middle of the rod runs on the face, so its crest is 1 mm outside of it
    for (_, p) in places(&way, 24).skip(1).take(23) {
        let out = v3(p.x, p.y, 0.0).unit();
        let crest = ribbed.nearest(p + out * 5.0).unwrap();
        assert_near(radius_of(crest), 11.0, 0.02);
    }
}

#[test]
fn a_wire_on_a_sharp_ellipse_stays_on_it() {
    // the radius at the tip is 0.0025 mm
    let outline = Loop::ellipse(100.0, 0.5)
        .unwrap()
        .moved(Affine2::shift(120.0, 0.0))
        .unwrap();
    let part = revolve(&Profile::new(outline).unwrap(), 10.0, PLAIN).unwrap();
    let (s, c) = sin_cos_degrees(5.0);
    let skin = on(&part, v3(220.0 * c, 220.0 * s, 0.0));
    for along in [0.0005, 0.102, 0.8, -0.03] {
        let end = line(v2(0.0, 0.0), v2(0.0, along))
            .on_skin(&skin)
            .unwrap()
            .last_place();
        assert!(end.z * along > 0.0, "{along} ends at {end:?}");
        // the way out of the ellipse at a place next to it, by its formula
        let (x, y) = ((radius_of(end) - 120.0) / 100.0, end.z / 0.5);
        let slope = hypot(x / 100.0, y / 0.5);
        assert_near((x * x + y * y - 1.0) / (2.0 * slope), 0.0, 2e-5);
        // almost all of a longer way is along the flat side
        if along > 0.5 {
            assert_near(220.0 - radius_of(end), along, 0.03);
        }
    }
}
