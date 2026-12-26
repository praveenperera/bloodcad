//! Parts on one plate

use crate::report::Basis;

use feruscad_kernel::{Affine, ORIGIN, v2, v3};

use super::super::Outcome::{Failed, Passed, Warned};
use super::super::{TOUCH, check_layout};
use super::*;
use crate::part::{Brim, Supports};
use crate::plates::{Laid, Spot, Turn};

/// The answers about two parts whose origins are so far from each other
fn beside(first: Part, second: Part, x: f64) -> Vec<Answer> {
    on_one_plate(vec![first, second], &[0.0, x])
}

/// The answers about parts on one plate, each with the place of its origin along x
fn on_plate(all: Vec<(Part, f64)>) -> Vec<Answer> {
    let (parts, along): (Vec<Part>, Vec<f64>) = all.into_iter().unzip();
    on_one_plate(parts, &along)
}

/// The answers about parts on one plate, each this far along x
fn on_one_plate(parts: Vec<Part>, along: &[f64]) -> Vec<Answer> {
    on_a_plate_of(&Printer::unmeasured(), parts, along)
}

/// The same for a printer
fn on_a_plate_of(printer: &Printer, parts: Vec<Part>, along: &[f64]) -> Vec<Answer> {
    let design = Design::new(printer, parts, vec![], vec![]);
    let design = design.unwrap();
    let set = design.piece_set();
    let filed = set.filed();
    let at = |piece: usize, x: f64| Laid {
        piece,
        spot: Spot {
            plate: 1,
            turn: Turn::None,
            to: v2(x, 0.0),
        },
    };
    let plate: Vec<Laid> = along.iter().enumerate().map(|(i, &x)| at(i, x)).collect();
    check_layout(&filed, [plate.as_slice()].into_iter(), printer.area())
}

fn cube_named(name: &str) -> Part {
    part(name, &cube(10.0, 10.0, 10.0, ORIGIN))
}

fn gap(first: Part, second: Part, x: f64) -> Answer {
    let mut all = of(Subject::PlateGap, beside(first, second, x));
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn parts_on_one_plate_need_room_between_them() {
    // 0.5 mm warns, contact and overlap fail
    for (x, came, measured) in [
        (10.5, Warned, 0.5),
        (10.0, Failed, 0.0),
        (9.0, Failed, 100.0),
    ] {
        let told = gap(cube_named("a"), cube_named("b"), x);
        assert_is(&told, Subject::PlateGap, came, measured);
        assert_eq!(told.id(), "plate-gap:a+b");
    }
    assert_says(
        &gap(cube_named("a"), cube_named("b"), 9.0),
        "of shared material on plate 1. Without `plate` or a spot, a part goes where there is room, inside 1 x 10 x 10 mm",
    );
    // files round 10.2 mm, which leaves a gap that nobody can print
    let wide = |name| part(name, &cube(10.2, 10.0, 10.0, ORIGIN));
    let told = gap(wide("a"), wide("b"), 10.2);
    assert_is(&told, Subject::PlateGap, Failed, 0.0);
}

#[test]
fn a_part_beside_the_bed_is_told_by_how_much() {
    let all = beside(cube_named("a"), cube_named("b"), 125.0);
    let bed = of(Subject::Bed, all);
    assert_is(&bed[0], Subject::Bed, Passed, 0.0);
    assert_is(&bed[1], Subject::Bed, Failed, 2.0);
    // another place is enough, so there is no advice
    assert!(bed[1].text.ends_with("256 mm high"));
}

#[test]
fn supports_and_brims_need_more_room() {
    let (a, b) = (cube_named("a"), cube_named("b"));
    // supports of two parts need more, and those of one do not
    for (second, came, wanted) in [
        (Supports::FromBed, Warned, 6.0),
        (Supports::Off, Passed, 1.0),
    ] {
        let first = a.with_supports(Supports::Everywhere).unwrap();
        let told = gap(first, b.with_supports(second).unwrap(), 15.0);
        assert_is(&told, Subject::PlateGap, came, 5.0);
        assert_eq!(least(&told), Some(wanted));
    }
    // two brims need room for both, and one next to a part without any needs its own
    let wide = Brim::Width(mm(20.0));
    for (second, x, came, wanted) in [
        (b.with_brim(wide).unwrap(), 18.0, Warned, 25.0),
        (b.with_brim(wide).unwrap(), 35.0, Passed, 25.0),
        (b.clone(), 14.0, Warned, 5.0),
        (b.with_brim(Brim::Auto).unwrap(), 15.0, Passed, 5.0),
    ] {
        let told = gap(a.with_brim(Brim::Width(mm(5.0))).unwrap(), second, x);
        assert_is(&told, Subject::PlateGap, came, x - 10.0);
        assert_eq!(least(&told), Some(wanted));
        assert_says(&told, "The brims that they ask for need that much");
    }
}

#[test]
fn the_layout_that_the_design_gets_leaves_room() {
    let row = |i: i32| {
        let at = v3(50.0 * f64::from(i), 7.0, 3.0);
        part(&format!("block-{i}"), &cube(40.0, 30.0, 5.0, at))
    };
    let all = answers((0..20).map(row).collect());
    let gaps = of(Subject::PlateGap, all.clone());
    assert_eq!(gaps.len(), 1);
    assert_is(&gaps[0], Subject::PlateGap, Passed, 5.0);
    assert!(gaps[0].holds_with(crate::Evidence::Bounded));
    assert_eq!(found(all), []);

    // also for brims of every width
    let wide = |name: &str, brim| {
        let flat = cube(40.0, 40.0, 2.0, v3(20.0, 20.0, 1.0));
        part(name, &flat).with_brim(brim).unwrap()
    };
    let brims = [
        wide("a", Brim::Width(mm(5.0))),
        wide("b", Brim::Width(mm(20.0))),
        wide("c", Brim::Auto),
        wide("d", Brim::Width(mm(2.0))),
    ];
    let gaps = of(Subject::PlateGap, answers(brims.to_vec()));
    assert_eq!(gaps.len(), 1);
    assert_eq!(outcome(&gaps[0]), Some(Passed), "{}", gaps[0]);
    assert!(number(&gaps[0]) >= least(&gaps[0]), "{}", gaps[0]);
}

#[test]
fn a_design_without_a_layout_still_has_its_parts_looked_at() {
    // it fits on the bed after a quarter turn
    let bed = crate::Bed {
        width: mm(100.0),
        depth: mm(200.0),
        height: mm(100.0),
    };
    let printer = Printer::unmeasured().with_bed(bed).unwrap();
    let long = part("long", &cube(150.0, 10.0, 10.0, ORIGIN));
    let far = cube_named("far").with_place(Move(Affine::shift(v3(0.0, 50.0, 0.0))));
    // no part is on plate 2
    let far = far.unwrap().with_plate(3).unwrap();
    let all = answers_with(&printer, vec![long, far], vec![]);
    let beds = of(Subject::Bed, all.clone());
    assert_eq!(beds.len(), 2);
    for told in &beds {
        assert_is(told, Subject::Bed, Passed, 0.0);
    }
    assert_says(&beds[0], "The part is 10 x 150 x 10 mm, and the bed");
    let plates = of(Subject::Plates, all);
    assert_eq!(plates[0].verdict, Verdict::Fails(Basis::Exhaustive));
}

/// Two angles whose arms reach beside each other, so that their boxes overlap
fn angles(apart: f64) -> Vec<Answer> {
    let arms = [
        span((0.0, 60.0), (0.0, 10.0), (0.0, 5.0)),
        span((0.0, 10.0), (0.0, 60.0), (0.0, 5.0)),
    ];
    let angle = part("a", &joined(&arms[0], &arms[1]));
    let half = Move(Affine::turn_z(180.0));
    let far = Move(Affine::shift(v3(200.0, 0.0, 0.0)));
    let other = part("b", &joined(&arms[0], &arms[1]));
    let other = other.with_print(half).unwrap().with_place(far).unwrap();
    // the ends of its arms lie so far from the arms of the first one
    answers(vec![
        angle.with_spot(1, (mm(-35.0), mm(-35.0))).unwrap(),
        other.with_spot(1, (mm(35.0 + apart), mm(30.0))).unwrap(),
    ])
}

#[test]
fn parts_with_a_spot_are_judged_by_their_shapes_and_not_by_their_boxes() {
    for (apart, came, measured) in [
        (2.2, Passed, 2.2),
        (1.0, Passed, 1.0),
        (0.5, Warned, 0.5),
        (0.0, Failed, 0.0),
    ] {
        let all = angles(apart);
        let gaps = of(Subject::PlateGap, all.clone());
        assert_eq!(gaps.len(), 1);
        assert_is(&gaps[0], Subject::PlateGap, came, measured);
        let plates = of(Subject::Plates, all);
        assert_says(&plates[0], "the parts take 1 plate");
    }
}

#[test]
fn a_spot_that_leaves_a_part_over_the_edge_fails_and_stays() {
    let aside = cube_named("a").with_spot(1, (mm(0.0), mm(-125.0)));
    let bed = of(Subject::Bed, answers(vec![aside.unwrap()]));
    assert_is(&bed[0], Subject::Bed, Failed, 2.0);
    assert!(bed[0].text.ends_with("256 mm high"));
}

#[test]
fn parts_that_overlap_are_told_beside_others_that_only_stand_too_close() {
    let brim = |name: &str| {
        let part = cube_named(name).with_brim(Brim::Width(mm(5.0)));
        part.unwrap()
    };
    let all = [brim("a"), brim("b"), cube_named("c"), cube_named("d")];
    // `a` and `b` have 4 mm between them and need 10, and `c` and `d` go 3 mm into each other
    let told = on_one_plate(all.to_vec(), &[-60.0, -46.0, 50.0, 57.0]);
    let failed: Vec<String> = of(Subject::PlateGap, told)
        .iter()
        .filter(|a| matches!(a.verdict, Verdict::Fails(_)))
        .map(Answer::id)
        .collect();
    assert_eq!(failed, ["plate-gap:c+d"]);
}

#[test]
fn parts_that_meet_are_told_also_beside_two_that_have_too_little_room() {
    // the brims of the first two need 10 mm and get 4, so they lack more room than two parts that go
    // 3 mm into each other
    let wide = |name| cube_named(name).with_brim(Brim::Width(mm(5.0))).unwrap();
    for (x, measured) in [(57.0, 300.0), (60.0, 0.0)] {
        let brims = [(wide("a"), 0.0), (wide("b"), 14.0)];
        let met = [(cube_named("c"), 50.0), (cube_named("d"), x)];
        let turned = met.iter().chain(&brims).cloned().collect();
        for all in [brims.iter().chain(&met).cloned().collect(), turned] {
            let told = of(Subject::PlateGap, on_plate(all));
            assert_eq!(told.len(), 1, "{told:#?}");
            assert_is(&told[0], Subject::PlateGap, Failed, measured);
            assert_eq!(told[0].id(), "plate-gap:c+d");
        }
    }
    // parts whose boxes are in each other may still have room, and are no reason to forget others
    let hook = joined(
        &span((0.0, 30.0), (0.0, 5.0), (0.0, 10.0)),
        &span((0.0, 5.0), (0.0, 30.0), (0.0, 10.0)),
    );
    let inner = part("inner", &span((10.0, 20.0), (10.0, 20.0), (0.0, 10.0)));
    let told = of(
        Subject::PlateGap,
        on_plate(vec![
            (wide("a"), -60.0),
            (wide("b"), -46.0),
            (part("hook", &hook), 0.0),
            (inner, 0.0),
        ]),
    );
    assert_eq!(told.len(), 1);
    assert_is(&told[0], Subject::PlateGap, Warned, 4.0);
    assert_eq!(told[0].id(), "plate-gap:a+b");
}

#[test]
fn parts_that_meet_are_told_in_every_order() {
    // the last two go into each other by a hair less than what counts as contact, which is too much
    // to be sure of it
    let deep = TOUCH - 5e-7;
    let touch = [(cube_named("a"), 0.0), (cube_named("b"), 10.0)];
    let met = [(cube_named("c"), 50.0), (cube_named("d"), 60.0 - deep)];
    let told = |all: Vec<(Part, f64)>| {
        let told = of(Subject::PlateGap, on_plate(all));
        told.iter().map(Answer::id).collect::<Vec<_>>()
    };
    let first = told(touch.iter().chain(&met).cloned().collect());
    assert_eq!(first, ["plate-gap:c+d"]);
    assert_eq!(told(met.iter().chain(&touch).cloned().collect()), first);
}

/// A printer that keeps so much free on the left, right, front and back
fn with_margins(margins: [f64; 4]) -> Printer {
    let [left, right, front, back] = margins.map(mm);
    let edges = crate::BedEdges {
        left,
        right,
        front,
        back,
    };
    let margin = crate::BedMargin::edges(edges).unwrap();
    Printer::unmeasured().with_bed_margin(margin).unwrap()
}

/// The answer about the bed for a part with its left side at `low` and its front at -5 mm
fn bed_of(printer: &Printer, wide: f64, low: f64) -> Answer {
    let part = part("a", &cube(wide, 10.0, 10.0, ORIGIN));
    let mut all = of(
        Subject::Bed,
        on_a_plate_of(printer, vec![part], &[low + wide / 2.0]),
    );
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn a_part_in_the_margin_is_told_apart_from_one_that_hangs_over_the_bed() {
    let p = with_margins([15.0; 4]);
    let told = bed_of(&p, 20.0, -120.0);
    // the margin ends at -113
    assert_is(&told, Subject::Bed, Failed, 7.0);
    assert_says(
        &told,
        "into the margin of 15 mm along the left edge of the bed. The part is 20 x 10 x 10 mm on plate 1, and the bed 256 x 256 mm, which keeps 15 mm along each edge free",
    );
    assert!(!told.text.contains("over the edge"), "{}", told.text);
    assert_is(&bed_of(&p, 20.0, -113.0), Subject::Bed, Passed, 0.0);
    let told = bed_of(&p, 20.0, 100.0);
    assert_is(&told, Subject::Bed, Failed, 7.0);
    assert_says(&told, "along the right edge");
    // the edge of the bed comes before its margin
    let told = bed_of(&p, 20.0, -130.0);
    assert_is(&told, Subject::Bed, Failed, 2.0);
    assert_says(&told, "over the edge");
    // it fits on the bed and between no margins, so only another way up helps
    let told = bed_of(&p, 230.0, -115.0);
    assert_is(&told, Subject::Bed, Failed, 2.0);
    assert_says(&told, "It has room another way up");
    // without a margin nothing of it is told
    let told = bed_of(&Printer::unmeasured(), 20.0, -120.0);
    assert_is(&told, Subject::Bed, Passed, 0.0);
    assert!(!told.text.contains("free"), "{}", told.text);
}

#[test]
fn each_edge_has_its_own_margin() {
    let p = with_margins([20.0, 10.0, 25.0, 10.0]);
    for (low, came, by) in [
        (-108.0, Passed, 0.0),
        (-110.0, Failed, 2.0),
        (98.0, Passed, 0.0),
        (101.0, Failed, 3.0),
    ] {
        let told = bed_of(&p, 20.0, low);
        assert_is(&told, Subject::Bed, came, by);
        assert_says(
            &told,
            "20 mm on the left, 10 mm on the right, 25 mm in front and 10 mm behind",
        );
    }
}

#[test]
fn a_brim_that_reaches_into_the_margin_warns() {
    let brim = |printer: &Printer, x: f64| {
        let part = cube_named("a").with_brim(Brim::Width(mm(5.0))).unwrap();
        let all = on_a_plate_of(printer, vec![part], &[x]);
        of(Subject::Bed, all).remove(0)
    };
    let p = with_margins([15.0; 4]);
    assert_is(&brim(&p, -103.0), Subject::Bed, Passed, 0.0);
    let told = brim(&p, -106.0);
    assert_is(&told, Subject::Bed, Warned, 3.0);
    assert_says(&told, "with the brim that the part asks for");
    let told = brim(&Printer::unmeasured(), -122.0);
    assert_is(&told, Subject::Bed, Passed, 0.0);
}

#[test]
fn a_brim_over_an_edge_without_a_margin_is_in_no_margin_and_hides_no_other() {
    let front = with_margins([0.0, 0.0, 20.0, 0.0]);
    let brim = |printer: &Printer, x: f64, y: f64| {
        let part = part("a", &cube(10.0, 10.0, 10.0, v3(x, y, 5.0)));
        let part = part.with_brim(Brim::Width(mm(5.0))).unwrap();
        of(Subject::Bed, on_a_plate_of(printer, vec![part], &[0.0])).remove(0)
    };
    // 4 mm of it hang over the left edge, which passes on a bed without margins too
    for printer in [&Printer::unmeasured(), &front] {
        let told = brim(printer, -122.0, 0.0);
        assert_is(&told, Subject::Bed, Passed, 0.0);
        assert!(!told.text.contains("into the margin"), "{}", told.text);
    }
    // the 2 mm in the margin in front count, however far it hangs over the left edge
    for x in [0.0, -122.0] {
        let told = brim(&front, x, -100.0);
        assert_is(&told, Subject::Bed, Warned, 2.0);
        assert_says(&told, "into the margin along the front edge of the bed");
    }
}
