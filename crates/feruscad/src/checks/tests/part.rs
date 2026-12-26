//! What is wrong with a single part

use feruscad_kernel::{
    Affine, Id, Mesh, ORIGIN, RoundOptions, ShapeErrorKind, Solid, V3, cone, cylinder, trig, v3,
};
use feruscad_units::Area;

use super::super::OVERHANG_DEGREES;
use super::super::Outcome::{Failed, Passed, Warned};
use super::*;
use crate::part::{Brim, Supports};
use crate::text::settled;

#[test]
fn two_pieces_are_a_fault_until_they_are_wanted() {
    let two = joined(
        &cube(10.0, 10.0, 10.0, ORIGIN),
        &cube(10.0, 10.0, 8.0, v3(30.0, 0.0, -1.0)),
    );
    let apart = fault(thing(&two));
    assert_is(&apart, Subject::Bodies, Failed, 2.0);
    assert_says(
        &apart,
        "The smallest body lies inside 10 x 10 x 8 mm around (30, 0, 4)",
    );
    let all = answers(vec![thing(&two).with_pieces(2).unwrap()]);
    assert_eq!(all.len(), 14);
    assert_eq!(found(all), []);
    // and one more than there are is as wrong as one less
    for (solid, wanted, has) in [(&two, 3, 2.0), (&post(10.0, 10.0), 2, 1.0)] {
        let short = fault(thing(solid).with_pieces(wanted).unwrap());
        assert_is(&short, Subject::Bodies, Failed, has);
        assert_eq!(
            (least(&short), most(&short)),
            (Some(wanted as f64), Some(wanted as f64))
        );
    }
    let none = thing(&two).with_pieces(0).unwrap_err();
    assert_eq!(none.code, crate::FaultCode::BadCount);
}

#[test]
fn everything_that_is_wrong_with_a_part_is_told_at_once() {
    // a thin plate with a post, a wide top on that, and a cube that hangs in the air beside them
    let lid = joined(
        &joined(&span((0.0, 40.0), (0.0, 30.0), (0.0, 0.4)), &post(1.0, 9.0)),
        &span((-8.0, 12.0), (0.0, 20.0), (9.0, 11.0)),
    );
    let bad = joined(&lid, &span((60.0, 62.0), (0.0, 2.0), (5.0, 7.0)));
    let small = mm(60.0);
    let bed = crate::Bed {
        width: small,
        depth: small,
        height: small,
    };
    let printer = Printer::unmeasured().with_bed(bed).unwrap();
    let bad = thing(&bad)
        .with_least_contact(Area::mm2(1201.0))
        .and_then(|p| p.with_most_overhang(Area::mm2(402.0)))
        .and_then(|p| p.with_least_width(mm(1.1)))
        .unwrap();
    let all = found(answers_with(&printer, vec![bad], vec![]));
    let told: Vec<_> = all.iter().map(|a| (a.subject, outcome(a))).collect();
    let wanted = [
        (Subject::Bodies, 2.0),
        (Subject::Contact, 1200.0),
        (Subject::Overhang, 403.0),
        (Subject::BodyWidth, 1.0),
        (Subject::Bed, 5.0),
    ];
    assert_eq!(told, wanted.map(|(subject, _)| (subject, Some(Failed))));
    for (a, (subject, number)) in all.iter().zip(wanted) {
        assert_is(a, subject, Failed, number);
    }
}

#[test]
fn sealed_hollows_say_where_they_are_the_largest_first() {
    let once = without(
        &cube(40.0, 20.0, 20.0, v3(0.0, 0.0, 10.0)),
        &cube(2.0, 4.0, 5.0, v3(-10.0, 0.0, 10.0)),
    );
    let twice = without(&once, &cube(10.0, 10.0, 10.0, v3(10.0, 0.0, 10.0)));
    let all = found(answers(vec![thing(&twice)]));
    assert_eq!(
        all[0].text,
        "warning: sealed, so nobody sees them and no support can leave. They have 1000 mm3 inside 10 x 10 x 10 mm around (10, 0, 10); 40 mm3 inside 2 x 4 x 5 mm around (-10, 0, 10), with the part turned the way it prints"
    );

    // a hollow only warns, and its ceiling is too wide for a bridge
    let shell = without(
        &cube(40.0, 40.0, 40.0, ORIGIN),
        &cube(24.0, 24.0, 24.0, ORIGIN),
    );
    let all = answers(vec![thing(&shell)]);
    assert_eq!(all.len(), 11);
    let all = found(all);
    assert_eq!(all.len(), 2);
    assert_is(&all[0], Subject::Hollows, Warned, 1.0);
    assert_is(&all[1], Subject::Overhang, Warned, 576.0);
}

#[test]
fn a_part_that_is_larger_than_the_bed_says_by_how_much_and_what_helps() {
    // 300 mm wide, so 22 mm hang over each side. 300 mm high, so 44 mm are over the top
    let wide = fault(thing(&cube(300.0, 10.0, 10.0, ORIGIN)));
    assert_is(&wide, Subject::Bed, Failed, 22.0);
    assert_eq!(
        wide.text,
        "over the edge. The part is 300 x 10 x 10 mm on plate 1, and the bed 256 x 256 mm, 256 mm high. It has no room along the sides of the bed, whichever side is down. A `split` part is cut into pieces"
    );
    let tall = thing(&cube(10.0, 10.0, 300.0, ORIGIN))
        .with_brim(Brim::Auto)
        .unwrap();
    let tall = fault(tall);
    assert_is(&tall, Subject::Bed, Failed, 44.0);
    assert!(tall.text.ends_with("A `split` part is cut into pieces"));

    // 180 mm wide, 170 mm deep and 160 mm high, so this part only has to lie down
    let low = Printer::unmeasured()
        .with_bed(crate::Bed {
            width: mm(180.0),
            depth: mm(170.0),
            height: mm(160.0),
        })
        .unwrap();
    let upright = thing(&cube(10.0, 10.0, 175.0, ORIGIN))
        .with_brim(Brim::Auto)
        .unwrap();
    let all = found(answers_with(&low, vec![upright], vec![]));
    assert_eq!(all.len(), 1);
    assert_is(&all[0], Subject::Bed, Failed, 15.0);
    assert!(
        all[0]
            .text
            .ends_with("It has room another way up, which `print` gives it")
    );
}

#[test]
fn a_part_needs_a_foot_on_the_bed() {
    // stands on 2 x 2 mm
    let pin = thing(&cube(2.0, 2.0, 5.0, ORIGIN));
    assert_is(&fault(pin.clone()), Subject::Contact, Failed, 4.0);
    let small = pin.with_least_contact(Area::mm2(4.0)).unwrap();
    assert_eq!(found(answers(vec![small])), []);

    // a rod on its side has a line on the bed, and the message says how to accept that
    let rod = cylinder(5.0, 40.0, RoundOptions::default()).unwrap();
    let rod = turned(&thing(&rod), Affine::turn_y(90.0));
    let rolls = look(Subject::Contact, rod.clone());
    assert_eq!(outcome(&rolls), Some(Failed));
    assert_says(&rolls, "a `least_contact` of 0 accepts it");
    let accepted = rod.with_least_contact(Area::ZERO).unwrap();
    assert_eq!(outcome(&look(Subject::Contact, accepted)), Some(Passed));

    // 2 x 5 mm is exactly enough, also when a turn has made the numbers uneven
    for degrees in [10.0, 33.0, 77.0] {
        let pad = turned(
            &thing(&cube(2.0, 5.0, 5.0, ORIGIN)),
            Affine::turn_z(degrees),
        );
        assert_eq!(found(answers(vec![pad])), [], "{degrees}");
    }
}

#[test]
fn an_overhang_is_told_with_its_places() {
    let stem = cube(10.0, 10.0, 10.0, v3(0.0, 0.0, 5.0));
    // a wide head on a narrow foot, right way up and upside down
    let mushroom = joined(&stem, &cube(20.0, 20.0, 5.0, v3(0.0, 0.0, 11.0)));
    let over = fault(thing(&mushroom));
    assert_is(&over, Subject::Overhang, Warned, 300.0);
    assert_says(
        &over,
        "Those faces lie inside 20 x 20 x 0 mm around (0, 0, 8.5)",
    );
    let limited = thing(&mushroom)
        .with_most_overhang(Area::mm2(299.0))
        .unwrap();
    assert_is(&fault(limited), Subject::Overhang, Failed, 300.0);
    let upside_down = turned(&thing(&mushroom), Affine::turn_x(180.0));
    assert_eq!(found(answers(vec![upside_down])), []);

    // ledges of 10 x 2 and 10 x 4 mm on two sides of a block
    let wings = joined(&stem, &cube(16.0, 10.0, 5.0, v3(1.0, 0.0, 11.0)));
    let two = fault(thing(&wings));
    assert_is(&two, Subject::Overhang, Warned, 60.0);
    assert_says(
        &two,
        "Those faces are in 2 places. The largest has 40 mm2 and lies inside 4 x 10 x 0 mm around (7, 0, 8.5)",
    );

    // 0.04 mm on each side is a speck that no slicer supports
    let ledge = joined(&stem, &cube(10.04, 10.04, 5.0, v3(0.0, 0.0, 11.0)));
    assert_eq!(found(answers(vec![thing(&ledge)])), []);
    // a part that allows none is told where even a speck is
    let nib = joined(&stem, &cube(1.08, 0.08, 1.0, v3(4.54, 0.0, 5.5)));
    let strict = thing(&nib)
        .with_most_overhang(Area::ZERO)
        .and_then(|p| p.with_least_width(mm(0.0)))
        .unwrap();
    assert_says(
        &fault(strict),
        "Those faces lie inside 0.08 x 0.08 x 0 mm around (5.04, 0, 5)",
    );
}

#[test]
fn an_arm_that_rises_at_the_limit_does_not_hang_however_it_is_turned() {
    let (sin, cos) = trig::sin_cos_degrees(OVERHANG_DEGREES);
    for reach in [11.0, 17.0, 26.0, 33.0] {
        let rise = reach * sin / cos;
        let side = [
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (10.0 + reach, 10.0 + rise),
            (10.0 + reach, 60.0),
            (-4.0, 60.0),
            (-4.0, 20.0),
            (0.0, 20.0),
        ];
        let arm = prism(&side, 10.0).moved(Affine::turn_x(90.0)).unwrap();
        let arm = turned(&thing(&arm), Affine::turn_z(7.0))
            .with_brim(Brim::Width(mm(20.0)))
            .unwrap();
        // only the ledge on the other side does
        let ledge = fault(arm);
        assert_eq!(ledge.subject, Subject::Overhang);
        assert_eq!(number(&ledge).map(settled), Some(40.0));
        assert_says(&ledge, "Those faces lie inside");
    }
}

/// A wall with a roof-shaped bar along it, whose lowest edge is 12 mm long and has sides of 45
/// degrees
pub(super) fn edge_in_the_air(high: f64) -> Solid {
    let side = [
        (0.0, high),
        (5.0, high + 5.0),
        (5.0, high + 8.0),
        (-5.0, high + 8.0),
        (-5.0, high + 5.0),
    ];
    let upright = Affine {
        x: v3(0.0, 1.0, 0.0),
        y: v3(0.0, 0.0, 1.0),
        z: v3(1.0, 0.0, 0.0),
        origin: v3(-6.0, 0.0, 0.0),
    };
    let bar = prism(&side, 12.0).moved(upright).unwrap();
    joined(&bar, &span((-6.0, 6.0), (4.0, 16.0), (0.0, 30.0)))
}

#[test]
fn an_edge_that_starts_in_the_air_between_steep_sides_is_named() {
    let s = thing(&edge_in_the_air(10.3));
    let edge = fault(s.clone());
    assert_is(&edge, Subject::MidAir, Warned, 1.0);
    assert!(edge.text.ends_with(
        ": an edge of 12 mm at (0, 0, 10.3) with 10.3 mm of air below, with the part turned the way it prints"
    ));
    // the model may allow it, or allow none at all
    assert_eq!(found(answers(vec![s.with_most_mid_air(1).unwrap()])), []);
    assert_is(
        &fault(s.with_most_mid_air(0).unwrap()),
        Subject::MidAir,
        Failed,
        1.0,
    );
    // the supports of a slicer skip some edges, so these are still named
    let held = look(
        Subject::MidAir,
        s.with_supports(Supports::Everywhere).unwrap(),
    );
    assert_is(&held, Subject::MidAir, Warned, 1.0);
    assert_says(
        &held,
        "may leave them out, so look below them in the preview",
    );
    // on the back of the wall nothing starts in the air
    let back = turned(&s, Affine::turn_x(-90.0));
    let back = back.with_supports(Supports::Everywhere).unwrap();
    assert_is(&look(Subject::MidAir, back), Subject::MidAir, Passed, 0.0);
}

#[test]
fn a_blunt_start_and_a_bead_beside_a_wall_are_told_apart() {
    // a tip with a flat too small for the check of overhangs hangs under an arm
    let arm = joined(
        &cube(4.0, 4.0, 30.0, v3(0.0, 0.0, 15.0)),
        &cube(20.0, 4.0, 4.0, v3(10.0, 0.0, 28.0)),
    );
    let at = RoundOptions {
        at: v3(17.0, 0.0, 18.0),
        ..RoundOptions::default()
    };
    let tip = joined(&arm, &cone(0.5, 1.9, 9.0, at).unwrap());
    let tip = thing(&tip).with_most_overhang(Area::mm2(100.0)).unwrap();
    let said = look(Subject::MidAir, tip);
    assert_eq!(outcome(&said), Some(Warned));
    assert_says(&said, ": a flat spot 1 mm long at (17");
    assert_says(&said, " with 18 mm of air below, with the part");

    // the first layer of this one reaches the wall behind it along all of its length
    let bead = shifted(&edge_in_the_air(10.3), 0.0, 0.1, 0.0);
    assert_is(&fault(thing(&bead)), Subject::MidAir, Warned, 1.0);
    let wall = cube(12.0, 10.0, 40.0, v3(0.0, 5.2, 20.0));
    assert_eq!(found(answers(vec![thing(&joined(&bead, &wall))])), []);
}

fn with_layer(height: f64) -> Printer {
    let text = format!(
        "{{\"format\": \"kit-printer\", \"version\": 1, \"first_layer\": {{\"height_mm\": {height}}}}}"
    );
    Printer::parse(&text).unwrap()
}

#[test]
fn a_printer_with_thinner_layers_sees_lower_starts() {
    let s = thing(&edge_in_the_air(0.15)).with_most_mid_air(1).unwrap();
    for (printer, starts) in [
        (with_layer(0.1), 1.0),
        (with_layer(0.3), 0.0),
        (Printer::unmeasured(), 0.0),
    ] {
        let all = of(
            Subject::MidAir,
            answers_with(&printer, vec![s.clone()], vec![]),
        );
        assert_is(&all[0], Subject::MidAir, Passed, starts);
    }
    // the usual layer counts when only the first one is thick
    let low = thing(&edge_in_the_air(0.25)).with_most_mid_air(0).unwrap();
    let all = answers_with(&with_layer(0.3), vec![low], vec![]);
    assert_is(&of(Subject::MidAir, all)[0], Subject::MidAir, Failed, 1.0);
}

/// Two blocks in one solid that no union has joined, the second one moved
fn loose_pair(by: V3) -> Result<Solid, ShapeErrorKind> {
    let one = cube(10.0, 10.0, 10.0, ORIGIN);
    let other = one.places().map(|t| t.map(|p| p + by));
    let both: Vec<[V3; 3]> = one.places().chain(other).collect();
    let solid = Mesh::from_places(&both).and_then(|m| m.to_solid());
    solid.map_err(|e| e.kind)
}

/// The same with a table of points in which each block has its own
fn touching_pair() -> Solid {
    let one = cube(10.0, 10.0, 10.0, ORIGIN);
    let count = one.points().len() as u32;
    let mut points: Vec<V3> = one.points().iter().copied().collect();
    points.extend(one.points().iter().map(|&p| p + v3(10.0, 10.0, 0.0)));
    let own = one
        .triangles()
        .map(|t| t.sides().map(|h| one.corners()[h].row() as u32));
    let own: Vec<[u32; 3]> = own.collect();
    let other = own.iter().map(|t| t.map(|p| p + count));
    let triangles = own.iter().copied().chain(other).collect();
    Mesh::new(points, triangles).unwrap().to_solid().unwrap()
}

#[test]
fn surfaces_that_fold_or_touch_are_found_in_the_triangles_of_the_file() {
    // surfaces that pass through each other never become a part
    assert_eq!(
        loose_pair(v3(3.0, 4.0, 5.0)).unwrap_err(),
        ShapeErrorKind::Tangled
    );

    // a skin of 0.000015 mm is a solid, but its two sides count as one in a file
    let points = vec![
        v3(0.0, 0.0, 0.0),
        v3(10.0, 0.0, 0.0),
        v3(0.0, 10.0, 0.0),
        v3(3.0, 3.0, 1.5e-5),
    ];
    let triangles = vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]];
    let skin = Mesh::new(points, triangles).unwrap().to_solid().unwrap();
    let folded = look(Subject::Closed, thing(&skin));
    assert_eq!(outcome(&folded), Some(Failed));
    assert_says(&folded, "lie folded onto each other");

    // along one edge, where a file has four triangles
    let all = found(answers(vec![
        thing(&touching_pair()).with_pieces(2).unwrap(),
    ]));
    assert_eq!(all.len(), 3, "{all:#?}");
    assert_eq!(
        (all[0].subject, outcome(&all[0]), number(&all[0])),
        (Subject::Closed, Some(Failed), None)
    );
    assert_says(&all[0], "joins 4 triangles in place of 2");
    assert_is(&all[1], Subject::BodyGap, Failed, 0.0);
    assert_is(&all[2], Subject::FirstLayer, Warned, 0.0);
    for answer in &all[1..=2] {
        assert_eq!(answer.evidence(), crate::Evidence::Bounded);
    }
}

#[test]
fn a_ceiling_without_thickness_is_refused_and_a_thin_one_is_not() {
    for top in [10.0, 9.0] {
        // a hollow from z = 2 up, turned inside out in the same solid, as a cut would refuse to
        // make it
        let outer = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
        let hollow = span((2.0, 8.0), (2.0, 8.0), (2.0, top));
        let count = outer.points().len() as u32;
        let points = outer.points().iter().chain(hollow.points().iter());
        let corners = |s: &Solid| -> Vec<[u32; 3]> {
            let all = s.triangles();
            all.map(|t| t.sides().map(|h| s.corners()[h].row() as u32))
                .collect()
        };
        let mut triangles = corners(&outer);
        triangles.extend(
            corners(&hollow)
                .iter()
                .map(|&[a, b, c]| [c + count, b + count, a + count]),
        );
        let shape = Mesh::new(points.copied().collect(), triangles).unwrap();
        let all = answers(vec![thing(&shape.to_solid().unwrap())]);
        let failed: Vec<&Answer> = all.iter().filter(|a| a.verdict.is_open()).collect();
        if top < 10.0 {
            assert!(failed.is_empty(), "{failed:#?}");
            continue;
        }
        // the file refuses it before anything else can look
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].subject, Subject::Closed);
        assert_says(failed[0], "A wall or gap may be too thin");
    }
}

#[test]
fn a_part_that_touches_itself_along_an_edge_gets_no_file() {
    let near = span((0.0, 10.0), (0.0, 10.0), (0.0, 10.0));
    let beside = |x: f64| span((x, x + 10.0), (10.0, 20.0), (0.0, 10.0));
    // two blocks that share one upright edge, and two that share a strip of a wall
    let all = found(answers(vec![part("edge", &joined(&near, &beside(10.0)))]));
    // they also come apart, as nothing holds them together
    let subjects: Vec<Subject> = all.iter().map(|a| a.subject).collect();
    assert_eq!(subjects, [Subject::Closed, Subject::Bodies]);
    assert!(all.iter().all(|a| outcome(a) == Some(Failed)));
    assert_says(&all[0], "or two surfaces touch along an edge");
    assert_eq!(
        found(answers(vec![part("wall", &joined(&near, &beside(5.0)))])),
        []
    );
}
