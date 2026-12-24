//! How parts of the finished object sit against each other

use std::time::Duration;

use bloodcad_kernel::{
    self as kernel, Affine, Limit, ORIGIN, RoundOptions, ShapeErrorKind, V3, cylinder, v3,
};
use bloodcad_units::Clearance;

use super::super::Outcome::{Failed, Passed};
use super::super::fits::{Wanted, judge_overlap};
use super::super::relation::Relation;
use super::*;
use crate::Fit;
use crate::require::FitRule;

/// A block and a second one beside it. Below zero, they overlap
fn pair(gap: f64) -> [Part; 2] {
    let at = |x: f64| cube(10.0, 10.0, 10.0, v3(x, 0.0, 5.0));
    [part("left", &at(0.0)), part("right", &at(10.0 + gap))]
}

fn exact(gap: f64) -> Clearance {
    Clearance::new(mm(gap)).unwrap()
}

fn judged(parts: [Part; 2], ask: impl FnOnce(&Part, &Part) -> PartFit) -> Vec<Answer> {
    let fit = ask(&parts[0], &parts[1]);
    answers_with(&Printer::unmeasured(), parts.to_vec(), vec![fit])
}

/// The answers when the parts have to be so far from each other
fn apart(gap: f64, wanted: f64) -> Vec<Answer> {
    judged(pair(gap), |a, b| {
        PartFit::clearance(a, b, exact(wanted)).unwrap()
    })
}

#[test]
fn parts_of_the_finished_object_may_touch_but_not_overlap() {
    assert_eq!(found(answers(pair(0.0).to_vec())), []);
    assert_eq!(found(answers(pair(0.05).to_vec())), []);
    let all = found(answers(pair(-0.05).to_vec()));
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].id(), "overlap:left+right");
    assert_is(&all[0], Subject::Overlap, Failed, 5.0);
    assert_says(&all[0], "inside 0.05 x 10 x 10 mm around (4.975, 0, 5)");

    // a peg that fills its hole touches on every side, and nothing proves that it is not too large
    let ring = without(
        &cube(20.0, 20.0, 10.0, ORIGIN),
        &cube(8.0, 8.0, 12.0, ORIGIN),
    );
    let peg = cube(8.0, 8.0, 10.0, ORIGIN);
    let all = found(answers(vec![part("ring", &ring), part("peg", &peg)]));
    assert_eq!(all.len(), 1);
    assert_eq!(
        (all[0].subject, all[0].verdict, number(&all[0])),
        (Subject::Overlap, Verdict::NotClear, None)
    );
}

#[test]
fn a_clearance_is_measured_against_the_wanted_one() {
    let good = of(Subject::Clearance, apart(0.2, 0.2));
    assert_is(&good[0], Subject::Clearance, Passed, 0.2);
    // 0.05 mm too tight and 0.05 mm too loose
    for wanted in [0.25, 0.15] {
        let all = found(apart(0.2, wanted));
        assert_eq!(all.len(), 1);
        assert_is(&all[0], Subject::Clearance, Failed, 0.2);
        // on the face of the left part, 5 mm from its middle
        assert_says(&all[0], ". The parts are closest at (5, ");
        assert!((least(&all[0]).unwrap() - wanted + 0.02).abs() < 1e-9);
        assert!((most(&all[0]).unwrap() - wanted - 0.02).abs() < 1e-9);
    }
    // files round 5.2 to 5.19999981, and a narrow limit tells the difference
    for (wanted, came) in [(0.2, Passed), (0.20004, Failed)] {
        let all = judged(pair(0.2), |a, b| {
            let fit = PartFit::clearance(a, b, exact(wanted)).unwrap();
            fit.within(exact(0.000_01)).unwrap()
        });
        assert_eq!(outcome(&of(Subject::Clearance, all)[0]), Some(came));
    }
    // parts that rest on each other have no gap until one is pulled away
    let all = found(apart(0.0, 0.2));
    assert_is(&all[0], Subject::Clearance, Failed, 0.0);
    assert_says(&all[0], "`pulled` measures the gap after a move");
    let all = judged(pair(0.0), |a, b| {
        let fit = PartFit::clearance(a, b, exact(0.2)).unwrap();
        fit.pulled((mm(0.2), mm(0.0), mm(0.0))).unwrap()
    });
    assert_eq!(found(all), []);
    // an overlap has no clearance
    let all = found(apart(-0.05, 0.2));
    assert_eq!((all.len(), all[0].subject), (2, Subject::Overlap));
    assert_is(&all[1], Subject::Clearance, Failed, 0.0);
    assert_says(
        &all[1],
        "They overlap there, inside 0.05 x 10 x 10 mm around (4.975, 0, 5)",
    );
}

#[test]
fn gaps_are_measured_between_the_parts_as_the_files_hold_them() {
    // near 65536 a file only holds every 0.0078 mm, so 0.03 mm become 0.03125 mm
    let block = |x: f64| span((x, x + 10.0), (0.0, 10.0), (0.0, 10.0));
    let parts = [
        part("left", &block(65526.0)),
        part("right", &block(65536.03)),
    ];
    let all = found(judged(parts, |a, b| {
        let fit = PartFit::clearance(a, b, exact(0.03)).unwrap();
        fit.within(exact(0.0001)).unwrap()
    }));
    assert_eq!(all.len(), 1);
    assert_is(&all[0], Subject::Clearance, Failed, 0.03125);
}

/// The reason why there is no such fit or design
#[track_caller]
fn no_gap<T: std::fmt::Debug>(made: crate::Result<T>) -> String {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, crate::FaultCode::NoGap);
    fault.to_string()
}

#[test]
fn no_clearance_holds_for_parts_that_touch() {
    let [a, b] = pair(0.0);
    let ask = |gap: f64| PartFit::clearance(&a, &b, exact(gap));
    // a measured gap may be 0.02 mm off, and a report rounds to a millionth
    for gap in [0.000_01, 0.01, 0.02, 0.020_000_1] {
        let text = no_gap(ask(gap));
        assert!(text.contains("parts that touch would pass"), "{text}");
    }
    let least = ask(0.020_001).unwrap();
    let judge = |fit: PartFit| {
        let all = answers_with(
            &Printer::unmeasured(),
            vec![a.clone(), b.clone()],
            vec![fit],
        );
        of(Subject::Clearance, all).remove(0)
    };
    assert_is(&judge(least.clone()), Subject::Clearance, Failed, 0.0);
    for within in [0.020_001, 0.03, 5.0] {
        no_gap(least.clone().within(exact(within)));
    }
    let narrow = least.within(exact(0.02)).unwrap();
    assert_is(&judge(narrow), Subject::Clearance, Failed, 0.0);

    // only the design knows how wide a class is on its printer
    let design = |gap: f64, within: f64| {
        let printer = Printer::unmeasured();
        let printer = printer.with_gap(Fit::Snug, mm(gap)).unwrap();
        let fit = PartFit::clearance(&a, &b, Fit::Snug).unwrap();
        let fit = fit.within(exact(within)).unwrap();
        Design::new(&printer, vec![a.clone(), b.clone()], vec![fit], vec![])
    };
    for (gap, within) in [(0.1, 0.1), (0.1, 0.15), (0.03, 0.03)] {
        assert_eq!(
            no_gap(design(gap, within)),
            format!(
                "left, right: the gap of {gap}mm may be off by {within}mm, so parts that touch \
                 would pass [no_gap]. Hint: ask for more than {within}mm"
            )
        );
    }
    let refused = design(0.1, 0.099).unwrap().verify(&Exceptions::none());
    let answers = of(Subject::Clearance, refused.unwrap_err().report.answers);
    assert_is(&answers[0], Subject::Clearance, Failed, 0.0);
}

#[test]
fn a_pressed_part_overlaps_as_much_as_the_printer_needs_and_no_more() {
    let tight = Printer::unmeasured()
        .with_gap(Fit::Press, mm(-0.1))
        .unwrap();
    let press = |gap: f64| {
        let [a, b] = pair(gap);
        let fit = PartFit::press(&a, &b).unwrap();
        answers_with(&tight, vec![a, b], vec![fit])
    };
    // the clearance may be off by 0.02 mm, and the overlap is no fault up to there
    for (gap, is_good) in [
        (-0.1, true),
        (-0.119, true),
        (-0.081, true),
        (-0.079, false),
    ] {
        assert_eq!(found(press(gap)).is_empty(), is_good, "{gap}");
    }
    let deep = found(press(-0.121));
    assert_eq!(deep.len(), 2);
    assert_is(&deep[0], Subject::Overlap, Failed, 0.121);
    assert_eq!(most(&deep[0]), Some(0.12));
    assert_says(&deep[0], "more than these pressed parts may overlap");
    assert_is(&deep[1], Subject::Clearance, Failed, -0.121);
    assert_says(&deep[1], "wanted an overlap of 0.1 mm for a press fit");
}

/// A plate around the origin with a square hole for a peg that is wider by `over` on each side, on a
/// printer whose pressed parts leave `gap`. Every answer about the two
fn pressed_peg(over: f64, gap: f64) -> Vec<Answer> {
    let plate = without(
        &cube(30.0, 30.0, 10.0, ORIGIN),
        &cube(10.0, 10.0, 12.0, ORIGIN),
    );
    let side = 10.0 + 2.0 * over;
    pressed(gap, &plate, &cube(side, side, 10.0, ORIGIN))
}

/// Two parts that press, on a printer whose pressed parts leave `gap`
fn pressed(gap: f64, first: &Solid, second: &Solid) -> Vec<Answer> {
    let printer = Printer::unmeasured();
    let printer = printer.with_gap(Fit::Press, mm(gap)).unwrap();
    let (a, b) = (part("plate", first), part("peg", second));
    let fit = PartFit::press(&a, &b).unwrap();
    answers_with(&printer, vec![a, b], vec![fit])
}

fn round(radius: f64, height: f64) -> Solid {
    let options = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

#[test]
fn a_peg_presses_into_its_hole_as_far_as_the_printer_says() {
    // 0 for the class, and 0.02 mm to either side
    for (over, gap) in [(0.0, 0.0), (0.015, 0.0), (0.05, -0.05)] {
        let all = pressed_peg(over, gap);
        let clearance = &of(Subject::Clearance, all.clone())[0];
        assert_is(clearance, Subject::Clearance, Passed, -over);
        assert_eq!(found(all), [], "{over} for {gap}");
    }
    let loose = found(pressed_peg(0.02, -0.05));
    assert_eq!(loose.len(), 1);
    assert_is(&loose[0], Subject::Clearance, Failed, -0.02);
    assert_says(&loose[0], "wanted an overlap of 0.05 mm");
    let tight = found(pressed_peg(0.1, -0.05));
    assert_eq!(tight.len(), 2);
    assert_is(&tight[0], Subject::Overlap, Failed, 0.1);
    assert_eq!(tight[0].measured.unwrap().to_string(), "0.1mm");
    assert_eq!(most(&tight[0]), Some(0.07));
    assert_is(&tight[1], Subject::Clearance, Failed, -0.1);
}

#[test]
fn a_round_pin_presses_into_its_hole_with_all_of_its_facets() {
    let plate = without(&cube(30.0, 30.0, 10.0, ORIGIN), &round(5.0, 12.0));
    let all = pressed(-0.1, &plate, &round(5.1, 10.0));
    let clearance = &of(Subject::Clearance, all.clone())[0];
    let depth = number(clearance).unwrap();
    assert!((depth + 0.1).abs() < 0.02, "{clearance}");
    assert_eq!(found(all), []);
}

#[test]
fn pressed_parts_in_one_place_are_deep_everywhere_and_two_corners_only_there() {
    let block = cube(10.0, 10.0, 10.0, ORIGIN);
    for (at, deep) in [(ORIGIN, 10.0), (v3(9.9, 9.9, 9.9), 0.1)] {
        let all = found(pressed(-0.05, &block, &cube(10.0, 10.0, 10.0, at)));
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!(
            (all[0].subject, outcome(&all[0])),
            (Subject::Overlap, Some(Failed))
        );
        assert!((number(&all[0]).unwrap() - deep).abs() < 1e-5, "{}", all[0]);
    }
}

#[test]
fn the_smallest_gap_of_a_profile_can_be_checked() {
    let text = r#"{"format": "kit-printer", "version": 1, "fits_mm": {"snug": 0.03}}"#;
    let printer = Printer::parse(text).unwrap();
    let [a, b] = pair(0.03);
    let fit = PartFit::clearance(&a, &b, Fit::Snug).unwrap();
    let all = answers_with(&printer, vec![a, b], vec![fit]);
    let clearance = &of(Subject::Clearance, all.clone())[0];
    assert_is(clearance, Subject::Clearance, Passed, 0.03);
    assert_eq!(found(all), []);
}

/// A printer that somebody measured
const SHOP: &str = r#"{"format": "kit-printer", "version": 1,
    "fits_mm": {"press": -0.05, "snug": 0.05, "sliding": 0.15, "loose": 0.4},
    "hole_allowance_mm": 0.3}"#;

/// A plate with a hole for a pin of 8 mm, as wide as the printer needs for the class of the fit
fn pinned(printer: &Printer, class: Fit) -> [Part; 2] {
    let wide = printer.hole(mm(8.0) + printer.gap(class) * 2.0).in_mm();
    let plate = without(&cube(20.0, 30.0, 10.0, ORIGIN), &round(wide / 2.0, 12.0));
    [part("plate", &plate), part("pin", &round(4.0, 10.0))]
}

#[test]
fn a_round_hole_takes_its_gap_and_its_allowance_from_the_printer() {
    let judged = |printer: &Printer, class: Fit| {
        let parts = pinned(printer, class);
        let fit = PartFit::clearance(&parts[0], &parts[1], class).unwrap();
        let fit = fit.in_round_hole().unwrap();
        let all = answers_with(printer, parts.to_vec(), vec![fit]);
        assert_eq!(found(all.clone()), [], "{class}");
        of(Subject::Clearance, all).remove(0)
    };
    // 0.2 mm for sliding, and half of the 0.2 mm that a hole shrinks
    let plain = judged(&Printer::unmeasured(), Fit::Sliding);
    assert!((number(&plain).unwrap() - 0.3).abs() < 0.02, "{plain}");
    assert_eq!((least(&plain), most(&plain)), (Some(0.28), Some(0.32)));
    assert_eq!(
        plain.text,
        "wanted 0.2 mm for a sliding fit, and 0.1 mm for a hole that prints too small"
    );
    let shop = Printer::parse(SHOP).unwrap();
    for (class, gap) in [(Fit::Loose, 0.55), (Fit::Sliding, 0.3), (Fit::Snug, 0.2)] {
        let told = judged(&shop, class);
        assert!((number(&told).unwrap() - gap).abs() < 0.02, "{told}");
    }
}

#[test]
#[ignore = "a press fit takes no allowance for a round hole, so one that is modeled for it fails"]
fn a_pin_presses_into_a_round_hole_that_prints_too_small() {
    let shop = Printer::parse(SHOP).unwrap();
    let parts = pinned(&shop, Fit::Press);
    let fit = PartFit::press(&parts[0], &parts[1]).unwrap();
    let fit = fit.in_round_hole().unwrap();
    let all = answers_with(&shop, parts.to_vec(), vec![fit]);
    let told = &of(Subject::Clearance, all.clone())[0];
    // an overlap of 0.05 mm, and half of the 0.3 mm that a hole shrinks
    assert!((number(told).unwrap() - 0.1).abs() < 0.02, "{told}");
    assert_eq!(found(all), []);
}

#[test]
fn a_pressed_part_that_leans_is_not_deeper_than_it_may_be() {
    let tight = Printer::unmeasured()
        .with_gap(Fit::Press, mm(-0.1))
        .unwrap();
    let ground = cube(20.0, 20.0, 20.0, v3(0.0, 0.0, -10.0));
    let lean = Affine::turn_x(3.0).then(Affine::turn_y(2.0));
    let block = cube(10.0, 10.0, 5.0, v3(0.0, 0.0, 2.5))
        .moved(lean)
        .unwrap();
    // a ball of 0.19 mm fits in at the corner, and pressed parts may overlap by 0.12 mm
    let down = Affine::shift(v3(0.0, 0.0, -0.2 - block.bounds().low.z));
    let (a, b) = (
        part("ground", &ground),
        part("block", &block.moved(down).unwrap()),
    );
    let fit = PartFit::press(&a, &b).unwrap();
    let mut all = answers_with(&tight, vec![a, b], vec![fit]);
    // a block that leans is also told to print badly, which is not asked here
    all.retain(|a| matches!(a.subject, Subject::Clearance | Subject::Overlap));
    assert!(!found(all.clone()).is_empty(), "{all:?}");
}

#[test]
fn each_class_of_a_lid_asks_for_what_the_printer_leaves() {
    let printer = Printer::unmeasured();
    for class in Fit::ALL {
        // it rests on the other one, and leaves the gap of the class once it is pulled off
        let gap = printer.gap(class);
        let [a, b] = pair(0.0);
        let fit = PartFit::of_class(&a, &b, class, (gap, mm(0.0), mm(0.0))).unwrap();
        assert_eq!(fit.rule == FitRule::Press, class == Fit::Press, "{class:?}");
        let design = Design::new(&printer, vec![a, b], vec![fit], vec![]).unwrap();
        let answers = of(Subject::Clearance, answers_of(design));
        // that of a press fit is 0 on this printer
        assert_is(&answers[0], Subject::Clearance, Passed, gap.in_mm());
    }
}

#[test]
fn a_hole_that_prints_too_small_is_modeled_wider() {
    let design = |gap: f64, allowance: f64, wanted: f64| {
        let printer = Printer::unmeasured();
        let printer = printer.with_hole_allowance(mm(allowance)).unwrap();
        let [a, b] = pair(gap);
        let fit = PartFit::clearance(&a, &b, exact(wanted)).unwrap();
        let fit = fit.in_round_hole().unwrap();
        Design::new(&printer, vec![a, b], vec![fit], vec![])
    };
    let hole = |gap: f64, allowance: f64, wanted: f64| {
        let made = design(gap, allowance, wanted).unwrap();
        of(Subject::Clearance, answers_of(made)).remove(0)
    };
    let good = hole(0.3, 0.2, 0.2);
    assert_is(&good, Subject::Clearance, Passed, 0.3);
    assert_eq!(
        good.text,
        "wanted 0.2 mm, and 0.1 mm for a hole that prints too small"
    );
    // a printer whose holes come out too wide leaves nothing, or less than the check can tell
    for wanted in [0.05, 0.1] {
        let refused = no_gap(design(0.05, -0.2, wanted));
        assert!(refused.contains("leaves nothing of the gap"), "{refused}");
    }
    assert_is(&hole(0.05, -0.2, 0.15), Subject::Clearance, Passed, 0.05);
    let close = no_gap(design(0.02, -0.2, 0.12));
    assert!(close.contains("the gap of 0.02mm may be off by 0.02mm"));
}

/// A box of 40 x 30 x 10 mm, a lid that goes 3 mm into it, and a block beside them. The lid hovers
/// by `air` over the rim
fn covered(air: f64) -> [Part; 3] {
    let cup = without(
        &span((0.0, 40.0), (0.0, 30.0), (0.0, 10.0)),
        &span((2.0, 38.0), (2.0, 28.0), (2.0, 11.0)),
    );
    let lid = joined(
        &span((0.0, 40.0), (0.0, 30.0), (10.0, 12.0)),
        &span((2.2, 37.8), (2.2, 27.8), (7.0, 11.0)),
    );
    let lid = part("lid", &shifted(&lid, 0.0, 0.0, air));
    let beside = span((60.0, 70.0), (0.0, 10.0), (0.0, 10.0));
    [
        part("box", &cup),
        turned(&lid, Affine::turn_x(180.0)),
        part("block", &beside),
    ]
}

fn rests(parts: &[Part], upper: &Part, lower: &Part) -> Answer {
    let fit = PartFit::rests_on(upper, lower).unwrap();
    let all = answers_with(&Printer::unmeasured(), parts.to_vec(), vec![fit]);
    let mut all = of(Subject::RestsOn, all);
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn a_lid_rests_on_its_box_and_one_that_hovers_over_it_does_not() {
    for (air, line) in [
        (
            0.0,
            "rests-on:lid+box: 0mm (should be at most 0.05mm) towards -z until the two meet at (",
        ),
        (
            0.04,
            "rests-on:lid+box: 0.04mm (should be at most 0.05mm) towards -z until the two meet at (",
        ),
        (
            0.3,
            "rests-on:lid+box: 0.3mm (should be at most 0.05mm) towards -z until the two meet at (",
        ),
    ] {
        let parts = covered(air);
        let told = rests(&parts, &parts[1], &parts[0]);
        let text = told.to_string();
        assert!(text.starts_with(line), "{text}");
        let is_good = air <= 0.05;
        assert_eq!(outcome(&told), Some(if is_good { Passed } else { Failed }));
        assert_eq!(text.contains("so the part would drop"), !is_good);
    }
}

#[test]
fn only_the_part_that_is_named_holds_the_other_one() {
    let parts = covered(0.0);
    let told = rests(&parts, &parts[1], &parts[2]);
    assert_eq!((outcome(&told), number(&told)), (Some(Failed), None));
    assert_eq!(
        told.text,
        "towards -z, it meets no more than 0.02 mm of block, so nothing holds it there"
    );
}

#[test]
fn a_thin_sheet_holds_a_part_unless_it_is_as_thin_as_what_play_lets_pass() {
    for (thick, came) in [(0.04, Passed), (0.01, Failed)] {
        let sheet = part("sheet", &span((0.0, 20.0), (0.0, 20.0), (0.0, thick)));
        let block = span((5.0, 15.0), (5.0, 15.0), (thick, thick + 5.0));
        let block = part("block", &block);
        let told = rests(&[sheet.clone(), block.clone()], &block, &sheet);
        assert_eq!(outcome(&told), Some(came));
        assert_eq!(
            told.text.contains("no more than 0.02 mm of sheet"),
            came == Failed
        );
    }
}

#[test]
fn a_fit_with_a_part_that_is_cut_into_pieces_is_not_supported() {
    let at: V3 = v3(0.0, 0.0, 5.0);
    let long = sdk(&cube(100.0, 20.0, 10.0, at));
    let middle = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
    let pins = crate::Joint::Pins(crate::Pins::default());
    let seam = crate::Seam::new(middle, pins).unwrap();
    let long = Part::split("long", &long, vec![seam]).unwrap();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(0.0, 0.0, 15.0)));
    let told = rests(&[long.clone(), block.clone()], &block, &long);
    assert_eq!(told.verdict, Verdict::NotSupported);
    assert_says(&told, "long is no single part of the finished object");
}

#[test]
fn a_comparison_ends_with_the_budget() {
    let [a, b] = pair(-1.0).map(|p| p.bodies()[0].solid().kernel().clone());
    let late = kernel::Budget {
        time: Some(Duration::ZERO),
        ..kernel::Budget::default()
    };
    let mut seen = None;
    let ended = late.run(|| seen = Relation::of(&a, &b).err());
    assert_eq!(ended, Err(Limit::Time));
    assert!(seen.unwrap().is_over_budget());
    assert!(matches!(Relation::of(&a, &b), Ok(Relation::Share(_))));
}

fn solid(p: &Part) -> kernel::Solid {
    p.bodies()[0].solid().kernel().clone()
}

/// A plug and its hole, which it fills when `more` is 0
fn plugged(more: f64) -> [Part; 2] {
    let ring = without(
        &cube(20.0, 20.0, 10.0, ORIGIN),
        &cube(8.0, 8.0, 12.0, ORIGIN),
    );
    let plug = cube(8.0 + more, 8.0 + more, 10.0, ORIGIN);
    [part("ring", &ring), part("plug", &plug)]
}

/// The answers about the overlap and the gap of two parts, when the kernel says this about what
/// they share
fn told_of(
    [a, b]: &[Part; 2],
    shared: Result<kernel::Solid, kernel::ShapeError>,
    fit: &PartFit,
) -> (Option<Answer>, Answer) {
    let printer = Printer::unmeasured();
    let (first, second) = (solid(a), solid(b));
    let wanted = Wanted::of(fit, &printer).unwrap().unwrap();
    let names = [a.name(), b.name()];
    let relation = || Relation::of_shared(&first, &second, shared.clone()).unwrap();
    let press = (fit.rule == FitRule::Press).then_some(&wanted);
    (
        judge_overlap(&relation(), press, names).unwrap().0,
        wanted.judge(names, &first, &second, &relation()).unwrap(),
    )
}

#[test]
fn a_plug_of_the_size_of_its_hole_is_a_press_fit_of_nothing() {
    let [ring, plug] = plugged(0.0);
    assert_eq!(
        solid(&ring).intersect(&solid(&plug)).unwrap_err().kind,
        ShapeErrorKind::Nothing
    );
    let fit = PartFit::press(&ring, &plug).unwrap();
    let all = answers_with(&Printer::unmeasured(), vec![ring, plug], vec![fit]);
    let gap = of(Subject::Clearance, all.clone()).remove(0);
    assert_is(&gap, Subject::Clearance, Passed, 0.0);
    assert_eq!(of(Subject::Overlap, all).len(), 1);
}

#[test]
fn parts_whose_common_part_nobody_can_compute_are_not_clear() {
    // the plug is 1 mm too wide on each side, and no fit may take that
    let parts = plugged(2.0);
    let [ring, plug] = &parts;
    let press = PartFit::press(ring, plug).unwrap();
    let gap = PartFit::clearance(ring, plug, exact(0.2)).unwrap();
    for kind in [ShapeErrorKind::Tangled, ShapeErrorKind::Open] {
        for fit in [&press, &gap] {
            let (overlap, gap) = told_of(&parts, Err(kind.into()), fit);
            let overlap = overlap.unwrap();
            for told in [&overlap, &gap] {
                assert_eq!(told.verdict, Verdict::NotClear, "{told}");
                assert_eq!(number(told), None, "{told}");
                assert_says(told, "cannot be computed");
            }
        }
    }
    // what the kernel does know is told as before
    let shared = solid(ring).intersect(&solid(plug));
    let (overlap, gap) = told_of(&parts, shared, &press);
    assert_eq!(outcome(&overlap.unwrap()), Some(Failed));
    assert_eq!(outcome(&gap), Some(Failed));
}

/// The answers about a press fit of `gap` between a part and what it is pressed into
fn depths_of(gap: f64, first: &kernel::Solid, second: &kernel::Solid) -> [Vec<Answer>; 2] {
    let printer = Printer::unmeasured().with_gap(Fit::Press, mm(gap)).unwrap();
    let (a, b) = (part("first", first), part("second", second));
    let fit = PartFit::press(&a, &b).unwrap();
    let all = answers_with(&printer, vec![a, b], vec![fit]);
    [Subject::Overlap, Subject::Clearance].map(|s| of(s, all.clone()))
}

#[test]
fn a_press_fit_is_no_deeper_than_its_answer_tells() {
    // a block that is set down askew. Its lowest corner is 0.05 mm deep, and the places that the
    // first search looks at are at most 0.025 mm deep
    let lean = Affine::turn_x(0.77).then(Affine::turn_y(0.34));
    let top = cube(10.0, 10.0, 5.0, ORIGIN).moved(lean).unwrap();
    let low = top.bounds().low.z;
    let top = shifted(&top, 0.0, 0.0, 19.95 - low);
    let under = cube(20.0, 20.0, 20.0, v3(0.0, 0.0, 10.0));
    let [overlap, gap] = depths_of(-0.02, &under, &top);
    for told in [&overlap[0], &gap[0]] {
        assert_eq!(outcome(told), Some(Failed), "{told}");
        let deep = number(told).unwrap().abs();
        assert!(deep > 0.04 && deep < 0.0501, "{told}");
    }
    let [overlap, gap] = depths_of(-0.031, &under, &top);
    assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
    assert!(gap[0].text.len() > 10);
}

#[test]
fn a_square_peg_may_be_deeper_in_its_corners_which_is_told() {
    let hole = without(
        &cube(20.0, 20.0, 10.0, ORIGIN),
        &cube(8.0, 8.0, 12.0, ORIGIN),
    );
    let peg = |deep: f64| cube(8.0 + 2.0 * deep, 8.0 + 2.0 * deep, 10.0, ORIGIN);
    // the balls in its corners are 17 percent wider than its skins, and the limit is 0.12 mm
    for (deep, is_told) in [(0.1, false), (0.115, true)] {
        let [overlap, gap] = depths_of(-0.1, &hole, &peg(deep));
        assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
        assert_is(&gap[0], Subject::Clearance, Passed, -deep);
        assert_eq!(
            gap[0].text.contains("In a corner where pressed walls meet"),
            is_told,
            "{}",
            gap[0]
        );
    }
    // a tooth of 0.3 mm in such a corner and one that stands 0.05 mm beside it
    for x in [(3.9, 4.3), (3.55, 4.05)] {
        let peg = joined(&peg(0.1), &span(x, (3.9, 4.3), (-1.0, 1.0)));
        let [overlap, gap] = depths_of(-0.1, &hole, &peg);
        assert_eq!(outcome(&overlap[0]), Some(Failed), "{}", overlap[0]);
        assert_eq!(outcome(&gap[0]), Some(Failed), "{}", gap[0]);
    }
}

/// A round plug that is 0.1 mm too large for its hole all around, on facets of this chord error
fn round_press(chord: f64) -> [kernel::Solid; 2] {
    let options = |z: f64| kernel::RoundOptions {
        at: v3(0.0, 0.0, z),
        tolerance: kernel::Tolerance::new(chord, 30.0).unwrap(),
        ..Default::default()
    };
    let hole = kernel::cylinder(10.0, 14.0, options(-2.0)).unwrap();
    let ring = without(&span((-20.0, 20.0), (-20.0, 20.0), (0.0, 10.0)), &hole);
    [ring, kernel::cylinder(10.1, 8.0, options(1.0)).unwrap()]
}

#[test]
fn a_tooth_in_a_wide_pressed_skin_is_told_on_facets_of_any_size() {
    for chord in [0.05, 0.002] {
        let [ring, plug] = round_press(chord);
        let [overlap, _] = depths_of(-0.1, &ring, &plug);
        assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
        // it goes 0.3 mm deep. A rib that is narrower than the limit counts as deep as it is wide
        for (wide, wanted) in [(0.05, Passed), (0.3, Failed), (1.0, Failed)] {
            let tooth = span((9.0, 10.3), (-wide / 2.0, wide / 2.0), (4.0, 4.0 + wide));
            let plug = joined(&plug, &tooth.moved(Affine::turn_z(13.3)).unwrap());
            let [overlap, gap] = depths_of(-0.1, &ring, &plug);
            for told in [&overlap[0], &gap[0]] {
                assert_eq!(outcome(told), Some(wanted), "chord {chord}, {wide}: {told}");
            }
        }
    }
}
