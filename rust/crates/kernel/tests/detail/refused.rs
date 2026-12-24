use bloodcad_kernel::{
    DetailErrorKind::{
        self, AreasMeet, BadDepth, Blocked, OffFace, OverlapsItself, Skin as OnSkin, ThroughWall,
        TooDeep,
    },
    Direction, Loop, Profile, RingOptions, Section, SkinErrorKind, Solid, Tolerance, V3, loft,
    torus, v3,
};

use super::made::{
    ball, bar, bar_at, drill, engrave_fault, pointed, post, raise_fault, standing, upright,
};
use crate::support::{assert_near, stood};

const PLAIN: Tolerance = Tolerance::STANDARD;

#[track_caller]
fn assert_raises(s: &Solid, area: Profile, on: &bloodcad_kernel::Skin, height: f64) {
    let made = s.raised(&[area], on, height, PLAIN).unwrap();
    assert!(made.volume() > s.volume());
}

#[track_caller]
fn assert_engraves(s: &Solid, area: Profile, on: &bloodcad_kernel::Skin, depth: f64) {
    let made = s.engraved(&[area], on, depth, None, PLAIN).unwrap();
    assert!(made.volume() < s.volume());
}

#[test]
fn drawings_that_do_not_fit_the_surface_are_refused_with_the_reason() {
    let part = upright(10.0, 20.0);
    let on = standing(&part, v3(10.0, 0.0, 10.0));
    // one turn is 62.83 long
    assert_raises(&part, bar(62.7, 2.0), &on, 0.5);
    for long in [62.9, 200.0] {
        let found = raise_fault(&part, bar(long, 2.0), &on, 0.5);
        assert_eq!(found.0, OverlapsItself);
    }
    for depth in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(raise_fault(&part, bar(4.0, 2.0), &on, depth).0, BadDepth);
        assert_eq!(engrave_fault(&part, bar(4.0, 2.0), &on, depth).0, BadDepth);
    }
    assert_eq!(engrave_fault(&part, bar(4.0, 2.0), &on, 10.0).0, TooDeep);
    // letters that stick out over the end of the part, and a groove that runs out of it
    assert_eq!(raise_fault(&part, bar(4.0, 20.2), &on, 0.5).0, OffFace);
    assert_eq!(engrave_fault(&part, bar(4.0, 20.2), &on, 0.5).0, OffFace);
    // the middle of a side of this block comes closer to the tip than its corners
    let tip = pointed(20.0, 0.0, 20.0, PLAIN);
    let slope = standing(&tip, v3(10.0, 0.0, 10.0));
    for gap in [0.2, 0.5] {
        let area = bar_at(12.0, 8.0, (0.0, 200.0_f64.sqrt() - gap - 4.0));
        assert_eq!(engrave_fault(&tip, area, &slope, 0.6).0, TooDeep);
    }
    // a wall of 2 mm, named and not
    let tube = part.cut(&post(8.0, 30.0, -5.0, PLAIN)).unwrap();
    let named = |depth: f64| tube.engraved(&[bar(4.0, 2.0)], &on, depth, Some(2.0), PLAIN);
    assert!(named(1.9).unwrap().volume() < tube.volume());
    assert_eq!(named(2.0).unwrap_err().kind, ThroughWall);
    assert_eq!(engrave_fault(&tube, bar(4.0, 2.0), &on, 2.1).0, OffFace);
    // a hole under the drawing
    let bore = drill(0.5, v3(0.0, 0.0, 10.0), Direction::X);
    let drilled = part.cut(&bore).unwrap();
    assert_eq!(raise_fault(&drilled, bar(4.0, 2.0), &on, 0.5).0, OffFace);
    // a collar that starts 0.005 mm over the drawing
    let collar = post(14.0, 4.0, 8.0, PLAIN)
        .cut(&upright(10.005, 30.0))
        .unwrap();
    let under = part.union(&collar).unwrap();
    assert_eq!(engrave_fault(&under, bar(4.0, 2.0), &on, 0.5).0, Blocked);
}

#[test]
fn areas_of_one_drawing_may_not_meet() {
    let round = upright(15.0, 20.0);
    let side = standing(&round, v3(0.0, -15.0, 10.0));
    let plate = stood(40.0, 40.0, 5.0);
    let top = plate.skin_at(v3(20.0, 20.0, 5.0), Direction::Y).unwrap();
    for (part, on) in [(round, side), (plate, top)] {
        let beside = [bar(4.0, 4.0), bar_at(4.0, 4.0, (4.3, 0.0))];
        assert!(part.raised(&beside, &on, 0.6, PLAIN).is_ok());
        // over each other, one within the other, and the same twice
        for other in [bar_at(4.0, 4.0, (3.7, 1.0)), bar(2.0, 2.0), bar(4.0, 4.0)] {
            let e = part
                .raised(&[bar(4.0, 4.0), other], &on, 0.6, PLAIN)
                .unwrap_err();
            assert_eq!(e.kind, AreasMeet);
        }
    }
}

#[test]
fn areas_that_only_close_the_circle_together_are_refused() {
    let part = upright(10.0, 20.0);
    let on = standing(&part, v3(10.0, 0.0, 10.0));
    // each goes a little more than half around, at another height
    let areas = [
        bar_at(32.0, 2.0, (-15.5, 3.0)),
        bar_at(32.0, 2.0, (15.5, -3.0)),
    ];
    let e = part.raised(&areas, &on, 0.5, PLAIN).unwrap_err();
    assert_eq!(e.kind, OverlapsItself);
    assert!(e.spot().unwrap().x < -9.9);
}

/// A plate with a step of 1 mm over its right half
fn step() -> Solid {
    let half = stood(10.0, 20.0, 1.0);
    stood(20.0, 20.0, 5.0)
        .union(&crate::support::shifted(&half, 10.0, 0.0, 5.0))
        .unwrap()
}

#[test]
fn a_step_or_a_cavity_in_the_way_of_a_drawing_is_refused() {
    // the step hides a quarter of the drawing, also when the drawing is higher
    let step = step();
    let low = step.skin_at(v3(9.0, 10.0, 5.0), Direction::Y).unwrap();
    for height in [0.5, 1.0, 1.5] {
        assert_eq!(raise_fault(&step, bar(4.0, 4.0), &low, height).0, OffFace);
    }
    assert_raises(&step, bar(1.0, 4.0), &low, 0.5);
    // a cavity from 2 to 4 mm above the ground, which the cut ends in, goes through and does not
    // reach
    let cavity = crate::support::shifted(&stood(10.0, 10.0, 2.0), 5.0, 5.0, 2.0);
    let hollow = stood(20.0, 20.0, 6.0).cut(&cavity).unwrap();
    let top = hollow.skin_at(v3(10.0, 10.0, 6.0), Direction::Y).unwrap();
    for depth in [3.0, 5.0] {
        assert_eq!(
            engrave_fault(&hollow, bar(2.0, 2.0), &top, depth).0,
            OffFace
        );
    }
    assert_engraves(&hollow, bar(2.0, 2.0), &top, 1.0);
    // the same around a part with a hole along its axis
    let core = post(8.0, 30.0, -5.0, PLAIN)
        .cut(&post(6.0, 40.0, -10.0, PLAIN))
        .unwrap();
    let tube = upright(10.0, 20.0).cut(&core).unwrap();
    let side = standing(&tube, v3(10.0, 0.0, 10.0));
    assert_eq!(engrave_fault(&tube, bar(3.0, 3.0), &side, 5.0).0, OffFace);
    assert_engraves(&tube, bar(3.0, 3.0), &side, 1.5);
}

#[test]
fn an_area_that_a_step_hides_completely_is_refused() {
    // two blocks on the low side of a step of 1 mm, one of them under it
    let step = step();
    let on = step.skin_at(v3(5.0, 10.0, 5.0), Direction::Y).unwrap();
    let seen = step.raised(&[bar(2.0, 2.0)], &on, 0.5, PLAIN).unwrap();
    assert_near(seen.volume() - step.volume(), 2.0, 1e-9);
    for height in [0.5, 1.0] {
        for area in [bar_at(2.0, 2.0, (10.0, 0.0)), bar_at(16.0, 2.0, (5.0, 0.0))] {
            assert_eq!(raise_fault(&step, area, &on, height).0, OffFace);
        }
    }
    let rod = upright(10.0, 30.0)
        .union(&post(12.0, 6.0, 20.0, PLAIN))
        .unwrap();
    let side = standing(&rod, v3(10.0, 0.0, 10.0));
    let under = bar_at(4.0, 2.0, (0.0, 13.0));
    assert_eq!(raise_fault(&rod, under, &side, 0.6).0, OffFace);
    // facets of a coarse hole stand 0.1 mm and more into it
    let coarse = post(15.0, 24.0, -2.0, Tolerance::new(0.2, 90.0).unwrap());
    let hole = upright(20.0, 20.0).cut(&coarse).unwrap();
    let inner = standing(&hole, v3(15.0, 0.0, 10.0));
    assert_eq!(raise_fault(&hole, bar(6.0, 4.0), &inner, 0.05).0, OffFace);
}

#[track_caller]
fn skin_fault(s: &Solid, at: V3, up: Direction) -> SkinErrorKind {
    s.skin_at(at, up).unwrap_err().kind
}

#[test]
fn a_place_for_a_drawing_is_on_one_face_that_is_flat_or_turned() {
    use SkinErrorKind::{CannotUnroll, NoDirection, OffSurface, OnEdge};
    let part = upright(10.0, 20.0);
    for x in [10.0, 10.05] {
        let on = standing(&part, v3(x, 0.0, 10.0));
        assert_near(on.turn_length().unwrap(), 62.831_853_071_795_86, 1e-9);
    }
    for (x, z, up, wanted) in [
        (11.0, 10.0, Direction::Z, OffSurface),
        (f64::NAN, 10.0, Direction::Z, OffSurface),
        (10.0, 20.0, Direction::Z, OnEdge),
        (10.0, 10.0, Direction::X, NoDirection),
        (3.0, 20.0, Direction::Z, NoDirection),
    ] {
        assert_eq!(skin_fault(&part, v3(x, 0.0, z), up), wanted, "{x} {z}");
    }
    let tip = pointed(10.0, 0.0, 20.0, PLAIN);
    let found = skin_fault(&tip, v3(0.0, 0.0, 20.0), Direction::Z);
    assert_eq!(found, NoDirection);
    let round = ball(5.0, PLAIN);
    assert_eq!(standing(&round, v3(5.0, 0.0, 0.0)).turn_length(), None);
    let pole = skin_fault(&round, v3(0.0, 0.0, 5.0), Direction::Z);
    assert_eq!(pole, NoDirection);
    let ring = torus(8.0, 2.0, RingOptions::default()).unwrap();
    let on = standing(&ring, v3(10.0, 0.0, 0.0));
    assert_near(on.turn_length().unwrap(), 62.831_853_071_795_86, 1e-9);
    // a straight wall between an ellipse and a circle runs around no axis
    let outline = |l: Loop, z: f64| Section::at_height(Profile::new(l).unwrap(), z);
    let oval = loft(
        &[
            outline(Loop::ellipse(9.0, 5.0).unwrap(), 0.0),
            outline(Loop::circle(5.0).unwrap(), 10.0),
        ],
        PLAIN,
    )
    .unwrap();
    let wall = skin_fault(&oval, v3(0.0, -5.0, 5.0), Direction::Z);
    assert_eq!(wall, CannotUnroll);
}

#[test]
fn a_reason_from_the_skin_or_the_shape_keeps_its_place() {
    let part = upright(10.0, 20.0);
    let e = part
        .whole_skin_at(v3(11.0, 0.0, 10.0), Direction::Z)
        .unwrap_err();
    assert_eq!(e.kind, OnSkin(SkinErrorKind::OffSurface));
    assert_eq!(e.spot(), Some(v3(11.0, 0.0, 10.0)));
    // a flat face has nothing to go around
    let e = part
        .whole_skin_at(v3(3.0, 0.0, 20.0), Direction::Y)
        .unwrap_err();
    assert_eq!(e.kind, DetailErrorKind::CannotClose);
    let on = standing(&part, v3(10.0, 0.0, 10.0));
    let e = part.raised(&[], &on, 0.5, PLAIN).unwrap_err();
    let nothing = bloodcad_kernel::ShapeErrorKind::Nothing;
    assert_eq!(e.kind, DetailErrorKind::Shape(nothing));
}
