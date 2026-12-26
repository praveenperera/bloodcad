//! Walls and strokes that are too narrow

use feruscad_kernel::{
    Affine, Affine2, BoxPosition, Direction, Loop, ORIGIN, Profile, RectanglePosition, RingOptions,
    RoundOptions, Section, Solid, Tolerance, block, cone, cylinder, loft, sphere, v3,
};

use super::super::Outcome::{Failed, Passed, Warned};
use super::super::width::{Least, narrowest};
use super::*;
use crate::{Color, Filament};

/// The answer about the widths of a part with a single body
pub(super) fn part_width(s: &Solid) -> Answer {
    look(Subject::BodyWidth, thing(s))
}

/// The width answer for a part with an explicit limit in mm
pub(super) fn at_least(s: &Solid, width: f64) -> Answer {
    let p = thing(s).with_least_width(mm(width)).unwrap();
    look(Subject::BodyWidth, p)
}

/// The narrowest place of a body beside others, and whether the check warns
fn width_of(s: &Solid) -> (f64, bool) {
    // no part is wider than this, so every width counts
    let all = Least {
        above: 1e4,
        on_bed: 1e4,
    };
    let usual = Least::of(&Printer::unmeasured());
    let width = narrowest(s, all)
        .unwrap()
        .narrow
        .expect("the large limit includes this wall")
        .stroke
        .size;
    (width, checked_width(s, usual).is_some())
}

/// The narrowest place of a body if that is narrower than a limit, without the ends of what closes
/// quickly
fn thinnest_below(s: &Solid, above: f64) -> Option<f64> {
    let least = Least {
        above,
        on_bed: above,
    };
    checked_width(s, least)
}

#[track_caller]
fn checked_width(s: &Solid, least: Least) -> Option<f64> {
    let looked = narrowest(s, least).unwrap();
    if looked.narrow.is_none() {
        assert_eq!(looked.left_out, None);
    }
    looked.narrow.map(|n| n.stroke.size)
}

/// A plate with a bar in it that is so wide, each in a filament of its own
fn inlaid(width: f64, turn: Affine) -> Part {
    let stroke = cube(width, 10.0, 0.4, v3(0.0, 0.0, 2.8));
    let room = cube(width, 10.0, 1.0, v3(0.0, 0.0, 3.1));
    let plate = without(&cube(40.0, 20.0, 3.0, v3(0.0, 0.0, 1.5)), &room);
    let ink = |slot, name| Filament::new(slot, name, Color::rgb(1, 2, 3)).unwrap();
    let bodies = vec![
        body("plate", &plate, Some(&ink(1, "white"))),
        body("letters", &stroke, Some(&ink(2, "red"))),
    ];
    turned(&Part::of_bodies("sign", bodies).unwrap(), turn)
}

fn narrow(p: Part) -> Vec<Answer> {
    let all = of(Subject::BodyWidth, answers(vec![p]));
    assert_eq!(all.len(), 2);
    found(all)
}

#[test]
fn a_stroke_that_is_hardly_wider_than_a_line_warns_with_its_body() {
    for (width, warns) in [(0.3, true), (0.45, true), (0.5, false), (4.0, false)] {
        // the way it prints does not matter for what is narrow from above
        let told = narrow(inlaid(width, Affine::turn_z(30.0)));
        assert_eq!(told.len(), usize::from(warns));
        for a in told {
            assert_is(&a, Subject::BodyWidth, Warned, width);
            assert_says(&a, "body \"letters\"");
            assert_eq!(least(&a), Some(0.5));
        }
    }
}

#[test]
fn a_stroke_on_the_bed_has_to_be_wider_since_lines_of_the_first_layer_often_are() {
    for (width, warns) in [(0.5, true), (0.55, false)] {
        // face down
        let told = narrow(inlaid(width, Affine::turn_x(180.0)));
        assert_eq!(told.len(), usize::from(warns));
        for a in told {
            assert_is(&a, Subject::BodyWidth, Warned, width);
            assert_eq!(least(&a), Some(0.55));
        }
    }
}

/// A plate of 40 x 20 x 3 mm with a rib of 30 mm along its middle, 4 mm high
fn ribbed(width: f64) -> Solid {
    joined(
        &cube(40.0, 20.0, 3.0, v3(0.0, 0.0, 1.5)),
        &cube(30.0, width, 5.0, v3(0.0, 0.0, 4.5)),
    )
}

#[test]
fn a_thin_rib_of_a_part_in_one_body_warns_once_with_its_place() {
    let thin = part_width(&ribbed(0.4));
    assert_is(&thin, Subject::BodyWidth, Warned, 0.4);
    assert_eq!(least(&thin), Some(0.5));
    assert!(!thin.text.contains("body"));
    // halfway up the rib
    assert_says(&thin, ", 5) with the part turned the way it prints");
    for degrees in [7.0, 33.0, 61.0] {
        let p = turned(&thing(&ribbed(0.5)), Affine::turn_z(degrees));
        assert_eq!(outcome(&look(Subject::BodyWidth, p)), Some(Passed));
    }
    let wide = part_width(&ribbed(0.5));
    assert_eq!(
        (outcome(&wide), number(&wide), least(&wide)),
        (Some(Passed), None, Some(0.5))
    );
    // a wall that starts on the bed needs more, and one on its side is a thin plate
    let wall = cube(60.0, 0.52, 20.0, ORIGIN);
    let on_bed = part_width(&wall);
    assert_is(&on_bed, Subject::BodyWidth, Warned, 0.52);
    assert_eq!(least(&on_bed), Some(0.55));
    let lying = turned(&thing(&wall), Affine::turn_x(90.0));
    assert_eq!(outcome(&look(Subject::BodyWidth, lying)), Some(Passed));
}

#[test]
fn a_thin_wall_that_is_meant_has_a_limit_of_its_own_and_less_than_that_fails() {
    // a lamp shade whose wall is one line
    let below = RoundOptions {
        at: v3(0.0, 0.0, -5.0),
        ..RoundOptions::default()
    };
    let shade = without(
        &cylinder(20.0, 30.0, RoundOptions::default()).unwrap(),
        &cylinder(19.58, 40.0, below).unwrap(),
    );
    assert_eq!(outcome(&part_width(&shade)), Some(Warned));
    let waived = at_least(&shade, 0.0);
    assert_eq!(waived.verdict, Verdict::Skipped);
    assert_eq!(waived.evidence(), crate::Evidence::None);
    assert!(!waived.verdict.is_open());
    assert!(!waived.verdict.is_holds());
    assert_eq!(least(&waived), Some(0.0));
    for (width, came) in [(0.4, Passed), (0.45, Failed)] {
        let told = at_least(&shade, width);
        assert_eq!((outcome(&told), least(&told)), (Some(came), Some(width)));
    }
    for bad in [-0.1, f64::NAN] {
        let refused = thing(&shade).with_least_width(mm(bad)).unwrap_err();
        assert!(refused.reason.contains("below zero"));
    }
}

fn along(axis: Direction, at: V3) -> RoundOptions {
    RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    }
}

#[test]
fn thin_walls_below_a_round_top_and_where_hollows_touch_are_found() {
    // a rib with a round top on a plate, so no level face is above it
    let rib = cube(30.0, 0.4, 12.0, ORIGIN);
    let disc = cylinder(20.0, 1.0, along(Direction::Y, v3(0.0, -0.5, -10.0))).unwrap();
    let round = rib.intersect(&disc).unwrap();
    let part = joined(&cube(40.0, 20.0, 3.0, v3(0.0, 0.0, -1.5)), &round);
    assert!((width_of(&part).0 - 0.4).abs() < 1e-4);
    // two crossing bores of one size touch in two points halfway up, and the wall beside them has
    // 0.3 mm
    let mut block = cube(20.0, 20.0, 10.0, ORIGIN);
    for axis in [Direction::X, Direction::Y] {
        let bore = cylinder(3.0, 40.0, along(axis, axis.vector() * -20.0)).unwrap();
        block = without(&block, &bore);
    }
    let (width, warns) = width_of(&joined(&block, &cube(30.0, 0.3, 10.0, v3(0.0, 9.0, 0.0))));
    assert!((width - 0.3).abs() < 1e-4 && warns, "{width}");
}

fn rectangle(wide: f64, aside: f64) -> Profile {
    let shape = Loop::rectangle(60.0, wide, RectanglePosition::default()).unwrap();
    Profile::new(shape.moved(Affine2::shift(0.0, aside)).unwrap()).unwrap()
}

/// A wall 60 mm long that has these widths at these heights
fn wall_of(widths: &[(f64, f64)]) -> Solid {
    let ends: Vec<Section> = widths
        .iter()
        .map(|&(wide, z)| Section::at_height(rectangle(wide, 0.0), z))
        .collect();
    loft(&ends, Tolerance::STANDARD).unwrap()
}

/// A wall 20 mm high, whose width changes evenly from its foot to its top
fn leaning_wall(foot: f64, top: f64) -> Solid {
    wall_of(&[(foot, 0.0), (top, 20.0)])
}

#[test]
fn a_wall_that_leans_is_measured_at_its_first_and_its_last_layer() {
    let warned = |s: &Solid, width: f64| {
        let told = part_width(s);
        assert_is(&told, Subject::BodyWidth, Warned, width);
        told
    };
    // 0.2 mm below the top, where 1 mm has shrunk to 0.307, and in the middle of the first layer
    warned(&leaning_wall(1.0, 0.3), 0.307);
    warned(&leaning_wall(0.3, 1.0), 0.3035);
    // enough for the first layer below and for the others above
    let good = part_width(&leaning_wall(0.56, 0.51));
    assert_eq!(outcome(&good), Some(Passed));
    // too little for the first layer only
    let foot = warned(&leaning_wall(0.52, 0.6), 0.5204);
    assert_eq!(least(&foot), Some(0.55));
    // edges cut off below leave little for the first layer
    warned(&wall_of(&[(0.3, 0.0), (0.8, 0.4), (0.8, 10.0)]), 0.425);
    // the last layer of a rim with its edges cut off is no wall
    let rim = wall_of(&[(0.8, 0.0), (0.8, 9.75), (0.3, 10.0)]);
    assert_eq!(outcome(&part_width(&rim)), Some(Passed));
    // both sides lean the same way, so the middle moves
    for lean in [18.0, -18.0] {
        let ends = [
            Section::at_height(rectangle(0.4, 0.0), 0.0),
            Section::at_height(rectangle(0.4, lean), 20.0),
        ];
        let slant = loft(&ends, Tolerance::STANDARD).unwrap();
        assert_eq!(outcome(&part_width(&slant)), Some(Warned));
        assert_eq!(outcome(&at_least(&slant, 0.5)), Some(Failed));
    }
}

/// A bar of 30 mm on a plate 3 mm high, off to one side
fn with_bar(plate: &Solid, wide: f64, high: f64) -> Solid {
    let at = v3(-10.0, -10.0, 2.5 + 0.5 * high);
    joined(plate, &cube(30.0, wide, high + 1.0, at))
}

#[test]
fn slopes_and_ridges_elsewhere_on_a_part_hide_no_thin_wall() {
    let plate = cube(60.0, 40.0, 3.0, v3(0.0, 0.0, 1.5));
    let spike = cone(5.0, 1.0, 8.0, along(Direction::Z, v3(20.0, 10.0, 2.0))).unwrap();
    let coned = joined(&plate, &spike);
    for wide in [0.02, 0.05, 0.3] {
        let told = part_width(&with_bar(&coned, wide, 10.0));
        assert_is(&told, Subject::BodyWidth, Warned, wide);
    }
    assert_eq!(outcome(&part_width(&coned)), Some(Passed));
    // a ridge of 60 degrees, whose tip is narrower than the bar in every cut
    let wedge = prism(&[(-0.4, -0.2), (0.4, -0.2), (0.0, 0.5)], 30.0);
    let to_plate = Affine::turn_x(90.0).then(Affine::shift(v3(15.0, 15.0, 3.0)));
    let ridged = joined(&plate, &wedge.moved(to_plate).unwrap());
    let told = part_width(&with_bar(&ridged, 0.4, 0.6));
    assert_is(&told, Subject::BodyWidth, Warned, 0.4);
    assert_eq!(outcome(&part_width(&ridged)), Some(Passed));
    // a frame whose top is cut off at 45 degrees has walls of 2 mm everywhere
    let middle = v3(0.0, 0.0, 30.0);
    let frame = without(
        &cube(50.0, 40.0, 60.0, middle),
        &cube(46.0, 36.0, 90.0, middle),
    );
    let lean = Affine::turn_y(-45.0).then(Affine::shift(v3(0.0, 0.0, 32.0)));
    let above = cube(200.0, 200.0, 100.0, v3(0.0, 0.0, 50.0));
    let frame = without(&frame, &above.moved(lean).unwrap());
    assert_eq!(outcome(&part_width(&frame)), Some(Passed));
}

fn ball(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

#[test]
fn small_flat_faces_count_on_round_parts_and_beside_many_others() {
    let above = cube(80.0, 80.0, 80.0, v3(0.0, 0.0, 40.0));
    let ball = ball(20.0, v3(0.0, 0.0, 19.5)).intersect(&above).unwrap();
    let finned = joined(&ball, &cube(20.0, 0.3, 20.0, v3(0.0, 0.0, 38.0)));
    assert_eq!(outcome(&part_width(&ball)), Some(Passed));
    assert_is(&part_width(&finned), Subject::BodyWidth, Warned, 0.3);
    // 40 steps of 1 mm, with a low rib on the first one
    let mut stairs = span((0.0, 40.0), (0.0, 20.0), (0.0, 1.0));
    for i in 1..40 {
        let i = f64::from(i);
        let step = block(
            v3(40.0 - i, 20.0, 1.5),
            BoxPosition::Corner(v3(i, 0.0, i - 0.5)),
        );
        stairs = joined(&stairs, &step.unwrap());
    }
    let rib = block(v3(0.3, 15.0, 0.9), BoxPosition::Corner(v3(0.35, 2.0, 0.5)));
    assert_eq!(outcome(&part_width(&stairs)), Some(Passed));
    let ribbed = joined(&stairs, &rib.unwrap());
    assert_is(&part_width(&ribbed), Subject::BodyWidth, Warned, 0.3);
    // with nothing to refuse there is nothing to measure
    assert_says(&at_least(&finned, 0.0), "none was measured");
}

#[test]
fn a_ridge_between_two_rooms_is_no_thin_wall() {
    // two bores along a block leave a ridge of 1.8 mm between them, and beside its end is a flat
    // face
    let mut block = cube(30.0, 40.0, 10.0, v3(0.0, 0.0, 5.0));
    for y in [-8.5, 8.5] {
        let bore = cylinder(9.0, 40.0, along(Direction::X, v3(-20.0, y, 0.0)));
        block = without(&block, &bore.unwrap());
    }
    let ridge = f64::sqrt(81.0 - 72.25);
    // the slot ends 0.05 mm above the ridge, so a cut 0.2 mm above the slot is clear of it and one
    // below is not
    let slot = cube(10.0, 60.0, 10.0, v3(0.0, 0.0, ridge - 0.05 + 5.0));
    for up in [0.0, 0.1] {
        let part = without(&block, &shifted(&slot, 0.0, 0.0, up));
        assert!(checked_width(&part, Least::of(&Printer::unmeasured())).is_none());
        assert!(
            checked_width(
                &part.moved(Affine::turn_x(180.0)).unwrap(),
                Least::of(&Printer::unmeasured())
            )
            .is_none()
        );
    }
}

#[test]
fn every_piece_of_a_part_counts_whatever_stands_beside_it() {
    let grain = shifted(&ball(0.15, ORIGIN), 20.0, 0.0, 0.15);
    let both = joined(&cube(10.0, 10.0, 10.0, v3(0.0, 0.0, 5.0)), &grain);
    let told = look(Subject::BodyWidth, thing(&both).with_pieces(2).unwrap());
    assert_eq!(outcome(&told), Some(Warned));
    assert!(number(&told).is_some_and(|w| w > 0.29 && w <= 0.3));
}

#[test]
fn a_mark_without_parallel_sides_is_as_wide_as_the_largest_circle_in_it() {
    for side in [0.3, 3.0] {
        let mark = prism(&[(0.0, 0.0), (side, 0.0), (0.5 * side, 0.8 * side)], 0.4);
        let (width, warns) = width_of(&mark);
        // twice the area over half of the way around it
        let circle = 0.8 * side * side / (0.5 * side * (1.0 + 2.0 * f64::sqrt(0.89)));
        assert!((width - circle).abs() < 0.002 * circle, "{width}");
        assert_eq!(warns, side < 1.0);
    }
}

#[test]
fn strokes_that_meet_in_a_sharp_corner_keep_their_width() {
    // a V whose arms are 3 mm wide and 12 degrees apart, and the plate around it
    let (across, up) = feruscad_kernel::trig::sin_cos_degrees(6.0);
    let (tall, wide) = (30.0, 3.0 / up);
    let high = tall * across / up;
    let letter = [
        (wide / 2.0, 0.0),
        (high + wide / 2.0, tall),
        (high - wide / 2.0, tall),
        (0.0, tall - (high - wide / 2.0) * up / across),
        (-high + wide / 2.0, tall),
        (-high - wide / 2.0, tall),
        (-wide / 2.0, 0.0),
    ];
    let mark = prism(&letter, 0.4);
    let (width, warns) = width_of(&mark);
    assert!((width - 3.0).abs() < 0.03 && !warns, "{width}");
    let plate = without(&cube(40.0, 60.0, 3.0, v3(0.0, 15.0, -1.1)), &mark);
    assert!(checked_width(&plate, Least::of(&Printer::unmeasured())).is_none());
}

#[test]
fn a_tilted_face_makes_neither_the_body_nor_its_inlay_narrow() {
    // a desk sign of 80 x 40 mm whose top leans, with a bar in it
    for (degrees, wide, warns) in [
        (0.0, 6.0, false),
        (2.0, 6.0, false),
        (10.0, 6.0, false),
        (20.0, 6.0, false),
        (44.0, 6.0, false),
        (10.0, 0.3, true),
        (30.0, 0.3, true),
    ] {
        let lean = Affine::turn_x(degrees).then(Affine::shift(v3(0.0, 0.0, 30.0)));
        let leaned = |s: Solid| s.moved(lean).unwrap();
        let block = cube(80.0, 40.0, 100.0, v3(0.0, 0.0, 50.0));
        let above = leaned(cube(300.0, 300.0, 200.0, v3(0.0, 0.0, 100.0)));
        let room = leaned(cube(20.0, wide, 1.0, v3(0.0, 0.0, 0.1)));
        let base = without(&without(&block, &above), &room);
        let bar = leaned(cube(20.0, wide, 0.4, v3(0.0, 0.0, -0.2)));
        let (width, is_narrow) = width_of(&bar);
        assert!((width - wide).abs() < 1e-4, "{width} at {degrees}");
        assert_eq!(is_narrow, warns);
        // the room for a thin bar is no narrow place of the material around it
        assert_eq!(thinnest_below(&base, 5.0), None, "at {degrees}");
        assert!(checked_width(&base, Least::of(&Printer::unmeasured())).is_none());
    }
    // the material between two rooms counts
    let mut ridge = cube(80.0, 40.0, 3.0, v3(0.0, 0.0, -1.5));
    for x in [-5.15, 5.15] {
        ridge = without(&ridge, &cube(10.0, 20.0, 1.0, v3(x, 0.0, 0.1)));
    }
    let (width, warns) = width_of(&ridge.moved(Affine::turn_x(20.0)).unwrap());
    assert!((width - 0.3).abs() < 1e-4 && warns);
}

#[test]
fn round_and_pointed_bodies_are_measured_through_their_middle() {
    let nose = cone(10.0, 0.0, 10.0, RoundOptions::default()).unwrap();
    // above the bed, as the thin end of what stands on it is a foot
    let nose = nose.moved(Affine::shift(v3(0.0, 0.0, 5.0))).unwrap();
    for solid in [ball(5.0, v3(0.0, 0.0, 9.0)), nose] {
        assert_eq!(thinnest_below(&solid, 9.5), None);
        assert!(checked_width(&solid, Least::of(&Printer::unmeasured())).is_none());
        // nothing of it is as wide as this, so its thin ends are no tips of something wider
        assert!(thinnest_below(&solid, 20.1).is_some());
    }
    // no part of a grain of 0.2 mm prints
    assert!(checked_width(&ball(0.1, ORIGIN), Least::of(&Printer::unmeasured())).is_some());
}
