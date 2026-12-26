//! How parts of the finished object sit against each other

use crate::report::Basis;

use std::time::Duration;

use feruscad_kernel::{
    self as kernel, Affine, Limit, ORIGIN, RoundOptions, ShapeErrorKind, V3, cylinder, v3,
};
use feruscad_units::Clearance;

use super::super::Filed;
use super::super::Outcome::{Failed, Passed};
use super::super::fits::{Wanted, judge_overlap};
use super::super::relation::Relation;
use super::*;
use crate::require::{FitRule, GAP_WITHIN, GapLimits};
use crate::{Exceptions, Fit, FitSide, RestOptions, Sides};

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
fn a_zero_gap_without_bias_has_the_usual_clearance_diagnostic() {
    let fault = GapLimits::new(0.0, 0.0, GAP_WITHIN).unwrap_err();
    assert_eq!(fault.code, crate::FaultCode::NoGap);
    assert_eq!(
        fault.reason,
        "the gap of 0mm may be off by 0.02mm, so parts that touch would pass"
    );
    assert_eq!(fault.hints, ["ask for more than 0.02mm"]);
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
    let answers = of(
        Subject::Clearance,
        refused.unwrap_err().report.answers.to_vec(),
    );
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
fn a_pin_presses_into_a_round_hole_that_prints_too_small() {
    let shop = Printer::parse(SHOP).unwrap();
    let parts = pinned(&shop, Fit::Press);
    let fit = PartFit::press(&parts[0], &parts[1]).unwrap();
    let fit = fit.in_round_hole().unwrap();
    let all = answers_with(&shop, parts.to_vec(), vec![fit]);
    let told = &of(Subject::Clearance, all.clone())[0];
    // an overlap of 0.05 mm, and half of the 0.3 mm that a hole shrinks
    assert!((number(told).unwrap() - 0.1).abs() < 0.02, "{told}");
    assert_eq!((least(told), most(told)), (Some(0.08), Some(0.12)));
    assert_eq!(
        told.text,
        "wanted an overlap of 0.05 mm for a press fit, and 0.15 mm for a hole that prints too small, so a gap of 0.1 mm in the model"
    );
    assert_eq!(found(all), []);
}

#[test]
fn a_press_fit_in_a_round_hole_fails_when_the_model_has_the_overlap_of_the_print() {
    let shop = Printer::parse(SHOP).unwrap();
    let pin = part("pin", &round(4.0, 10.0));
    let judge = |radius: f64| {
        let hole = round(radius, 12.0);
        let plate = part("plate", &without(&cube(20.0, 30.0, 10.0, ORIGIN), &hole));
        let fit = PartFit::press(&plate, &pin).unwrap();
        let fit = fit.in_round_hole().unwrap();
        let open = found(answers_with(&shop, vec![plate, pin.clone()], vec![fit]));
        open.iter()
            .map(|a| (a.subject, a.verdict))
            .collect::<Vec<_>>()
    };
    let fails = |subject| (subject, Verdict::Fails(Basis::Bounded));
    assert_eq!(judge(4.1), []);
    // too loose, too tight, touching on every side, and as tight as a hole that prints true would need
    assert_eq!(judge(4.2), [fails(Subject::Clearance)]);
    assert_eq!(judge(4.05), [fails(Subject::Clearance)]);
    assert_eq!(
        judge(4.0),
        [
            (Subject::Overlap, Verdict::NotClear),
            fails(Subject::Clearance),
        ]
    );
    assert_eq!(
        judge(3.95),
        [fails(Subject::Overlap), fails(Subject::Clearance)]
    );
    let seat = PartFit::rests_on(&pin, &part("seat", &round(9.0, 1.0))).unwrap();
    assert_says_fault(
        &seat.in_round_hole().unwrap_err(),
        "`in_round_hole` is only for a clearance or a press fit",
    );
}

#[test]
fn pressed_pins_of_a_seam_take_the_allowance_of_upright_holes() {
    // the model has an overlap, a gap that a check cannot tell from none, and one that it can
    for (press, gap) in [(-0.3, -0.2), (-0.09, 0.01), (0.0, 0.1)] {
        let printer = Printer::unmeasured();
        let printer = printer.with_gap(Fit::Press, mm(press)).unwrap();
        for fixed in [false, true] {
            let pins = crate::Joint::Pins(crate::Pins {
                gap: Fit::Press.into(),
                upright_holes: true,
                fixed,
                ..crate::Pins::default()
            });
            let whole = sdk(&span((-50.0, 50.0), (-30.0, 30.0), (0.0, 40.0)));
            let cut = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
            let seams = vec![crate::Seam::new(cut, pins).unwrap()];
            let long = Part::split("long", &whole, seams);
            let all = answers_with(&printer, vec![long.unwrap()], vec![]);
            let fits = of(Subject::Clearance, all.clone());
            assert!(!fits.is_empty());
            for told in &fits {
                assert_eq!(outcome(told), Some(Passed), "{told}");
                // tight enough that 0.0 from touching cut faces cannot pass at 0.01 or 0.02 mm
                assert!((number(told).unwrap() - gap).abs() < 0.002, "{told}");
                if fixed && gap >= -0.02 {
                    assert_says(told, ", with the second part moved by ");
                }
            }
            assert_eq!(of(Subject::Overlap, found(all)), []);
        }
    }

    // short overlapping fixed press pins must not pull into their tip chamfer
    for (press, gap) in [(-0.15, -0.05), (-0.3, -0.2)] {
        let printer = Printer::unmeasured()
            .with_gap(Fit::Press, mm(press))
            .unwrap();
        let pins = crate::Joint::Pins(crate::Pins {
            diameter: mm(6.0),
            depth: mm(1.0),
            gap: Fit::Press.into(),
            upright_holes: true,
            fixed: true,
            ..crate::Pins::default()
        });
        let whole = sdk(&span((-50.0, 50.0), (-30.0, 30.0), (0.0, 40.0)));
        let cut = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
        let long = Part::split("long", &whole, vec![crate::Seam::new(cut, pins).unwrap()]).unwrap();
        let all = answers_with(&printer, vec![long], vec![]);
        let fits = of(Subject::Clearance, all.clone());
        assert_eq!(fits.len(), 1);
        assert_eq!(outcome(&fits[0]), Some(Passed), "{}", fits[0]);
        assert!(
            (number(&fits[0]).unwrap() - gap).abs() < 0.005,
            "{}",
            fits[0]
        );
        assert!(!fits[0].text.contains(", with the second part moved by "));
        assert_eq!(of(Subject::Overlap, found(all)), []);
    }
}

#[test]
fn a_seam_whose_hole_allowance_leaves_no_gap_is_refused_unless_its_pins_press() {
    // the holes print 0.2 mm wider across, which is more than a snug pin has for both sides
    let printer = Printer::unmeasured();
    let printer = printer.with_hole_allowance(mm(-0.2)).unwrap();
    let cut = |class: Fit| {
        let pins = crate::Joint::Pins(crate::Pins {
            gap: class.into(),
            upright_holes: true,
            ..crate::Pins::default()
        });
        let whole = sdk(&span((-50.0, 50.0), (-30.0, 30.0), (0.0, 40.0)));
        let middle = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
        let seams = vec![crate::Seam::new(middle, pins).unwrap()];
        let long = Part::split("long", &whole, seams).unwrap();
        found(answers_with(&printer, vec![long], vec![]))
    };
    assert_eq!(printer.gap(Fit::Snug), mm(0.1));
    let open = cut(Fit::Snug);
    assert_eq!(open[0].subject, Subject::Pieces);
    assert_says(&open[0], "leaves nothing of the gap");
    assert_eq!(cut(Fit::Press), []);
}

#[test]

fn a_point_in_what_a_relief_takes_away_names_no_body() {
    let (hinge, [left, right]) = hinge(0.3);
    let hinge = hinge.with_relief(crate::Relief::By(mm(0.15))).unwrap();
    let judge = |right: &FitSide| {
        let fit = PartFit::clearance(&left, right, exact(0.3)).unwrap();
        let all = answers_with(&Printer::unmeasured(), vec![hinge.clone()], vec![fit]);
        of(Subject::Clearance, all).remove(0)
    };
    // the first layer is narrower, and the gap above it is the same
    assert_is(&judge(&right), Subject::Clearance, Passed, 0.3);
    let in_the_step = hinge.body_at(spot(19.95, 5.0, 0.1)).unwrap();
    let told = judge(&in_the_step);
    assert_eq!((told.verdict, number(&told)), (Verdict::NotClear, None));
    assert_says(
        &told,
        "0 bodies of hinge have the point (19.95, 5, 0.1) in them",
    );
}

#[test]
fn a_design_may_choose_how_far_pressed_parts_overlap() {
    let press = |gap: f64| judged(pair(gap), |a, b| PartFit::press_by(a, b, mm(0.05)).unwrap());
    for gap in [-0.05, -0.069, -0.031] {
        let all = press(gap);
        assert_eq!(found(all.clone()), [], "{gap}");
        let told = of(Subject::Clearance, all).remove(0);
        assert_is(&told, Subject::Clearance, Passed, gap);
        assert_eq!(told.text, "wanted an overlap of 0.05 mm");
    }
    let loose = found(press(-0.02));
    assert_eq!(loose.len(), 1);
    assert_is(&loose[0], Subject::Clearance, Failed, -0.02);
    assert_says(
        &loose[0],
        "They overlap inside 0.02 x 10 x 10 mm around (4.99, 0, 5)",
    );
    let place = loose[0].place.unwrap();
    assert!((place.x.in_mm() - 4.99).abs() < 1e-6 && place.z == mm(5.0));
    let tight = found(press(-0.1));
    assert_eq!(tight.len(), 2);
    assert_is(&tight[0], Subject::Overlap, Failed, 0.1);
    assert_eq!(most(&tight[0]), Some(0.07));
    assert_is(&tight[1], Subject::Clearance, Failed, -0.1);
    // parts that touch, or are apart, do not press
    for gap in [0.0, 0.01] {
        let apart = found(press(gap));
        assert_eq!(apart.len(), 1);
        assert_is(&apart[0], Subject::Clearance, Failed, gap);
        assert_says(&apart[0], "The parts are closest at (");
        assert!(apart[0].place.is_some());
    }

    // a closer limit, in which the same overlap is too shallow
    let close = |a: &Part, b: &Part| {
        let fit = PartFit::press_by(a, b, mm(0.05)).unwrap();
        fit.within(exact(0.005)).unwrap()
    };
    assert_eq!(found(judged(pair(-0.046), close)), []);
    assert_eq!(found(judged(pair(-0.044), close)).len(), 1);
}

#[test]
fn a_chosen_overlap_in_a_round_hole_is_the_one_after_printing() {
    let plate = |radius: f64| {
        let hole = kernel::cylinder(radius, 12.0, kernel::RoundOptions::default()).unwrap();
        let hole = hole.moved(Affine::shift(v3(0.0, 0.0, -6.0))).unwrap();
        part("plate", &without(&cube(30.0, 30.0, 10.0, ORIGIN), &hole))
    };
    let pin = |radius: f64| {
        let pin = kernel::cylinder(radius, 10.0, kernel::RoundOptions::default()).unwrap();
        part(
            "pin",
            &pin.moved(Affine::shift(v3(0.0, 0.0, -5.0))).unwrap(),
        )
    };
    let judge = |radius: f64, overlap: f64, hole: bool| {
        judged([plate(5.0), pin(radius)], |a, b| {
            let fit = PartFit::press_by(a, b, mm(overlap)).unwrap();
            if hole {
                fit.in_round_hole().unwrap()
            } else {
                fit
            }
        })
    };
    // the facets count too
    assert_eq!(found(judge(5.1, 0.1, false)), []);
    // the hole prints 0.1 mm smaller on each side, so the model has less of the overlap, none, or a gap
    for (radius, overlap, model) in [
        (5.1, 0.2, "an overlap of 0.1 mm"),
        (5.0, 0.1, "the two only touch"),
        (4.95, 0.05, "a gap of 0.05 mm"),
    ] {
        let all = judge(radius, overlap, true);
        assert_eq!(found(all.clone()), [], "{radius}");
        let told = of(Subject::Clearance, all).remove(0);
        let wanted = format!(
            "wanted an overlap of {overlap} mm, and 0.1 mm for a hole that prints too small, so {model} in the model"
        );
        assert_eq!(told.text, wanted);
    }
    // a pin that overlaps in the model is no better for it when the model should have a gap
    let deep = found(judge(5.05, 0.05, true));
    let subjects: Vec<_> = deep.iter().map(|a| (a.subject, outcome(a))).collect();
    let failed = |subject| (subject, Some(Failed));
    assert_eq!(
        subjects,
        [failed(Subject::Overlap), failed(Subject::Clearance)]
    );
}

#[test]
fn an_overlap_that_parts_without_one_would_have_is_refused() {
    let [a, b] = pair(-0.05);
    let press = |overlap: f64| PartFit::press_by(&a, &b, mm(overlap));
    for size in [0.0, -0.05, f64::NAN, f64::INFINITY] {
        assert!(press(size).is_err(), "{size}");
    }
    let far = press(1e9).unwrap_err();
    assert_eq!(far.code, crate::FaultCode::OutOfRange);
    assert_says_fault(&far, "it is out of reach");
    for size in [0.01, 0.02] {
        assert_says_fault(
            &press(size).unwrap_err(),
            "parts that only touch would pass",
        );
    }
    let wide = press(0.05).unwrap().within(exact(0.05)).unwrap_err();
    assert_says_fault(&wide, "the overlap of 0.05mm may be off by 0.05mm");
    let sides = press(0.05).unwrap().on_sides(UPRIGHT).unwrap_err();
    assert_eq!(sides.code, crate::FaultCode::NoGap);
    assert!(press(0.05).unwrap().pulled(spot(1.0, 0.0, 0.0)).is_err());
    // the overlap that the printer needs has no number of its own
    let class = PartFit::press(&a, &b).unwrap();
    assert!(class.within(exact(0.05)).is_err());
    assert!(PartFit::press_by(&a, &a, mm(0.05)).is_err());
}

fn assert_says_fault(fault: &crate::Fault, part: &str) {
    assert!(fault.to_string().contains(part), "{fault}");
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
        let is_press = matches!(fit.rule, FitRule::Press { .. });
        assert_eq!(is_press, class == Fit::Press, "{class:?}");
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
fn a_part_may_rest_on_another_one_to_the_side_and_less_closely() {
    let parts = covered(0.0);
    let ask = |down: crate::Direction, within: f64| {
        let within = mm(within);
        let fit = PartFit::rests_on_with(&parts[1], &parts[0], RestOptions { down, within });
        let all = answers_with(&Printer::unmeasured(), parts.to_vec(), vec![fit.unwrap()]);
        of(Subject::RestsOn, all).remove(0)
    };
    // the wall of the box is 0.2 mm from the lip of the lid
    let to_the_right = crate::Direction::X;
    let told = ask(to_the_right, 0.25).to_string();
    let line =
        "rests-on:lid+box/+x: 0.2mm (should be at most 0.25mm) towards +x until the two meet at (";
    assert!(
        told.starts_with(line) && !told.contains("would drop"),
        "{told}"
    );
    let told = ask(to_the_right, 0.05);
    assert_is(&told, Subject::RestsOn, Failed, 0.2);
    assert_says(&told, "so the part would drop");
    assert_eq!(told.place.unwrap().x.in_mm().round(), 38.0);
    // up to the limit, and not behind it
    assert_eq!(outcome(&ask(to_the_right, 0.2)), Some(Passed));
    assert_eq!(outcome(&ask(to_the_right, 0.199)), Some(Failed));
    assert_eq!(outcome(&ask(-crate::Direction::Z, 0.0)), Some(Passed));
    // nothing holds it above
    let up = ask(crate::Direction::Z, 5.0);
    assert_eq!((outcome(&up), number(&up)), (Some(Failed), None));
    assert_says(&up, "towards +z, it meets no more than 0.02 mm of box");
}

#[test]
fn a_rest_that_nothing_is_known_about_does_not_pass() {
    // the way from one to the other is longer than 1 km
    let at = |x: f64| cube(10.0, 10.0, 10.0, v3(x, 0.0, 5.0));
    let [left, right] = [part("left", &at(-600_000.0)), part("right", &at(600_000.0))];
    let options = RestOptions {
        down: crate::Direction::X,
        within: mm(1e6),
    };
    let fit = PartFit::rests_on_with(&left, &right, options).unwrap();
    let all = answers_with(&Printer::unmeasured(), vec![left, right], vec![fit]);
    let told = of(Subject::RestsOn, all).remove(0);
    assert_eq!((told.verdict, number(&told)), (Verdict::NotClear, None));
    assert_eq!(told.text, "towards +x, it would leave the reach");
}

#[test]
fn how_far_a_part_may_still_go_down_is_a_size() {
    let [a, b] = pair(0.0);
    let rest = |within: f64| {
        let options = RestOptions {
            within: mm(within),
            ..RestOptions::default()
        };
        PartFit::rests_on_with(&a, &b, options)
    };
    for size in [-1.0, -1e-9, 1e9, f64::NAN, f64::INFINITY] {
        let fault = rest(size).unwrap_err();
        assert_eq!(fault.code, crate::FaultCode::OutOfRange);
        assert_says_fault(
            &fault,
            "how far it may still go down is 0 or more, and in reach",
        );
    }
    assert_eq!(rest(0.05), PartFit::rests_on(&a, &b));
    assert!(rest(0.0).is_ok());
    let itself = PartFit::rests_on_with(&a, &a, RestOptions::default());
    assert_says_fault(&itself.unwrap_err(), "between two different parts");
}

/// A long block with a seam in its middle
fn cut_in_two() -> Part {
    let at: V3 = v3(0.0, 0.0, 5.0);
    let long = sdk(&cube(100.0, 20.0, 10.0, at));
    let middle = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
    let pins = crate::Joint::Pins(crate::Pins::default());
    let seam = crate::Seam::new(middle, pins).unwrap();
    Part::split("long", &long, vec![seam]).unwrap()
}

#[test]
fn a_fit_with_a_part_that_is_cut_into_pieces_is_not_supported() {
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(0.0, 0.0, 15.0)));
    let told = rests(&[long.clone(), block.clone()], &block, &long);
    assert_eq!(told.verdict, Verdict::NotSupported);
    assert_says(&told, "long is no single part of the finished object");
}

#[test]
fn a_fit_may_be_about_a_piece_or_a_pin_of_a_split_part() {
    // the first piece ends at x = 0, where the second one begins
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(25.0, 0.0, 15.0)));
    let judge = |other: &Part, fit: PartFit| {
        let parts = vec![long.clone(), other.clone()];
        answers_with(&Printer::unmeasured(), parts, vec![fit])
    };
    for (number, came) in [(2, Passed), (1, Failed)] {
        let fit = PartFit::rests_on(&block, long.piece(number).unwrap()).unwrap();
        let told = of(Subject::RestsOn, judge(&block, fit)).remove(0);
        assert_eq!(outcome(&told), Some(came), "{told}");
        assert_eq!(told.id(), format!("rests-on:block+long-{number}"));
    }

    let wall = |gap: f64| {
        part(
            "wall",
            &span((50.0 + gap, 60.0), (-10.0, 10.0), (0.0, 10.0)),
        )
    };
    for (number, came, gap) in [(2, Passed, 0.2), (1, Failed, 50.2)] {
        let piece = long.piece(number).unwrap();
        let fit = PartFit::clearance(&piece, &wall(0.2), exact(0.2)).unwrap();
        let all = of(Subject::Clearance, judge(&wall(0.2), fit));
        let own = |a: &&Answer| a.id() == format!("clearance:long-{number}+wall");
        let told = all.iter().find(own).unwrap();
        assert_eq!(outcome(told), Some(came), "{told}");
        // a cut and the way to the bed and back round the corners a little
        assert!((told.measured.unwrap().value - gap).abs() < 1e-5, "{told}");
    }

    // only the piece that is pressed may overlap
    for (number, wanted) in [
        (2, vec![]),
        (1, vec!["overlap:long-2+wall", "clearance:long-1+wall"]),
    ] {
        let piece = long.piece(number).unwrap();
        let fit = PartFit::press_by(piece, &wall(-0.05), mm(0.05)).unwrap();
        let open = found(judge(&wall(-0.05), fit));
        let open: Vec<String> = open.iter().map(Answer::id).collect();
        assert_eq!(open, wanted);
    }

    // the pin of the seam has the gap that the seam gave it, and a design may ask for another one
    let (piece, pin) = (long.piece(1).unwrap(), long.pin(1).unwrap());
    for (class, count) in [(Fit::Snug, 0), (Fit::Loose, 1)] {
        let fit = PartFit::clearance(&piece, &pin, class).unwrap();
        let open = found(judge(&block, fit));
        assert_eq!(open.len(), count, "{open:?}");
        assert!(open.iter().all(|a| a.id() == "clearance:long-1+long-pin-1"));
    }
}

#[test]
fn a_piece_or_a_pin_that_is_not_there_never_holds() {
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(25.0, 0.0, 15.0)));
    let told = |long: &Part, item: crate::PartItem| {
        let fit = PartFit::rests_on(&block, item).unwrap();
        let parts = vec![long.clone(), block.clone()];
        let all = answers_with(&Printer::unmeasured(), parts, vec![fit]);
        of(Subject::RestsOn, all).remove(0)
    };
    for (item, text, name) in [
        (
            long.piece(3),
            "long is cut into 2 pieces, and there is no piece 3",
            "long-3",
        ),
        (
            long.pin(3),
            "long has 2 loose pins, and there is no pin 3",
            "long-pin-3",
        ),
        (
            long.piece(usize::MAX),
            "long is cut into 2 pieces, and there is no piece 18446744073709551615",
            "long-18446744073709551615",
        ),
    ] {
        let own = told(&long, item.unwrap());
        assert_eq!(
            (own.verdict, number(&own)),
            (Verdict::Fails(Basis::Exhaustive), None)
        );
        assert_says(&own, text);
        assert_eq!(own.id(), format!("rests-on:block+{name}"));
    }
    let whole = rests(&[long.clone(), block.clone()], &block, &long);
    assert_says(
        &whole,
        "It is cut into 2 pieces, and no check looks at a fit with all of them",
    );

    // nobody can compare a piece of a part that cannot be cut
    let middle = crate::Plane::facing(crate::Point3::ORIGIN, crate::Direction::X).unwrap();
    let thick = crate::Joint::Pins(crate::Pins {
        diameter: mm(30.0),
        ..crate::Pins::default()
    });
    let whole = sdk(&cube(100.0, 20.0, 10.0, v3(0.0, 0.0, 5.0)));
    let seam = crate::Seam::new(middle, thick).unwrap();
    let uncut = Part::split("long", &whole, vec![seam]).unwrap();
    let own = told(&uncut, uncut.piece(1).unwrap());
    assert_eq!((own.verdict, number(&own)), (Verdict::NotSupported, None));
    assert_says(&own, "It could not be made");

    // a piece or pin whose numbered name would exceed the 60-byte limit is refused up front so
    // it can never fall back to the bare part name
    let name_55 = "a".repeat(55);
    let seam = crate::Seam::new(middle, crate::Joint::Flat).unwrap();
    let long_name = Part::split(&name_55, &whole, vec![seam]).unwrap();
    let own = told(&long_name, long_name.piece(3).unwrap());
    assert_eq!(own.id(), format!("rests-on:block+{name_55}-3"));
    assert_eq!(
        long_name.pin(1).unwrap_err().code,
        crate::fault::FaultCode::BadName
    );
    assert_eq!(
        long_name.piece(usize::MAX).unwrap_err().code,
        crate::fault::FaultCode::BadName
    );
}

#[test]
fn an_exception_for_a_missing_piece_leaves_its_answer_a_failing_one() {
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(25.0, 0.0, 15.0)));
    let on =
        |item: crate::Result<crate::PartItem>| PartFit::rests_on(&block, item.unwrap()).unwrap();
    let fits = vec![on(long.piece(3)), on(long.pin(3))];
    let parts = vec![long.clone(), block.clone()];
    let design = crate::Design::new(&Printer::unmeasured(), parts, fits, vec![]).unwrap();
    let verify = |ids: &[&str]| {
        design
            .clone()
            .verify(&Exceptions::named(ids.iter().copied()))
    };

    let ids = ["rests-on:block+long-3", "rests-on:block+long-pin-3"];
    let open = |ids: &[&str]| {
        let refused = verify(ids).unwrap_err();
        refused.report.open().map(Answer::id).collect::<Vec<_>>()
    };
    assert_eq!(open(&[]), ids);
    assert_eq!(open(&ids[..1]), ids[1..]);
    assert_eq!(open(&ids[1..]), ids[..1]);
    // the whole part is something else, so this is about nothing
    assert_eq!(
        verify(&["rests-on:block+long"]).unwrap_err().unknown.len(),
        1
    );

    let verified = verify(&ids).unwrap();
    let report = verified.report();
    assert_eq!(report.exceptions, ids);
    for id in ids {
        let own = report.answers.iter().find(|a| a.id() == id).unwrap();
        assert_eq!(
            (own.verdict, own.measured),
            (Verdict::Fails(Basis::Exhaustive), None)
        );
        assert!(
            report
                .to_string()
                .contains(&format!("fails (excepted) {own}"))
        );
    }
}

#[test]
fn a_piece_or_a_pin_that_no_split_can_have_is_refused() {
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(25.0, 0.0, 15.0)));
    for (item, reason) in [
        (
            long.piece(0),
            "each piece has a number, and the first one is 1",
        ),
        (long.pin(0), "each pin has a number, and the first one is 1"),
        (
            block.piece(1),
            "it is one piece without a seam, so it has no piece 1",
        ),
        (
            block.pin(2),
            "it is one piece without a seam, so it has no pin 2",
        ),
    ] {
        assert_eq!(item.unwrap_err().reason, reason);
    }
    let (first, second) = (long.piece(1).unwrap(), long.piece(2).unwrap());
    let same = PartFit::press(&first, &first).unwrap_err();
    assert_eq!(same.reason, "both sides are the same piece or pin");
    let whole = PartFit::clearance(&long, &first, exact(0.3)).unwrap_err();
    assert!(whole.reason.contains("`piece` and `pin` name"), "{whole}");
    // the first pin is no first piece
    assert!(PartFit::press(&first, long.pin(1).unwrap()).is_ok());

    // the design has another part of that name, which nobody cuts
    let fit = PartFit::clearance(&first, &second, exact(0.3)).unwrap();
    let whole = part("long", &cube(100.0, 20.0, 10.0, v3(0.0, 0.0, 5.0)));
    let made = Design::new(&Printer::unmeasured(), vec![whole], vec![fit], vec![]);
    assert_eq!(
        made.unwrap_err().reason,
        "it is one piece without a seam, so it has no piece 1"
    );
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
    let wanted = Wanted::of(&[], fit, &printer).unwrap().unwrap();
    let names = [a.name(), b.name()];
    let relation = || Relation::of_shared(&first, &second, shared.clone()).unwrap();
    let press = wanted.may_overlap().then_some(&wanted);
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
    let chosen = PartFit::press_by(ring, plug, mm(0.05)).unwrap();
    // the hole prints 0.1 mm smaller, so the two should only touch in the model
    let in_hole = PartFit::press_by(ring, plug, mm(0.1)).unwrap();
    let in_hole = in_hole.in_round_hole().unwrap();
    let gap = PartFit::clearance(ring, plug, exact(0.2)).unwrap();
    for kind in [ShapeErrorKind::Tangled, ShapeErrorKind::Open] {
        for fit in [&press, &chosen, &in_hole, &gap] {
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
    for fit in [&press, &chosen, &in_hole] {
        let (overlap, gap) = told_of(&parts, shared.clone(), fit);
        assert_eq!(outcome(&overlap.unwrap()), Some(Failed));
        assert_eq!(outcome(&gap), Some(Failed));
    }
    for (more, depth) in [(0.0, 0.0), (0.02, -0.01)] {
        let parts = plugged(more);
        let shared = solid(&parts[0]).intersect(&solid(&parts[1]));
        let (overlap, gap) = told_of(&parts, shared, &in_hole);
        assert!(overlap.is_none(), "{overlap:?}");
        assert_is(&gap, Subject::Clearance, Passed, depth);
    }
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

/// The answer for each side, after the one for the closest place
fn on_sides(parts: [Part; 2], gap: f64, sides: Sides) -> Vec<Answer> {
    let all = judged(parts, |first, second| {
        let fit = PartFit::clearance(first, second, exact(gap)).unwrap();
        let fit = fit.pulled((mm(0.0), mm(0.0), mm(2.0))).unwrap();
        fit.on_sides(sides).unwrap()
    });
    let (closest, sides): (Vec<_>, Vec<_>) = all
        .into_iter()
        .filter(|a| matches!(a.subject, Subject::Clearance | Subject::SideGap))
        .partition(|a| a.subject == Subject::Clearance);
    assert_eq!(closest.len(), 1);
    sides
}

/// A box of 40 x 30 mm outside with walls of 2 mm, and a lid whose rim goes 4 mm into it. The rim is
/// off the middle by `off`
fn boxed(off: f64) -> [Part; 2] {
    let cup = without(
        &cube(40.0, 30.0, 20.0, v3(0.0, 0.0, 10.0)),
        &cube(36.0, 26.0, 20.0, v3(0.0, 0.0, 12.0)),
    );
    let lid = joined(
        &cube(40.0, 30.0, 2.0, v3(0.0, 0.0, 21.0)),
        &cube(35.6, 25.6, 5.0, v3(off, 0.0, 18.5)),
    );
    let lid = turned(&part("lid", &lid), Affine::turn_x(180.0));
    [part("box", &cup), lid]
}

const UPRIGHT: Sides = Sides::Around(crate::Direction::Z);

#[test]
fn a_clearance_tells_the_gap_on_each_side() {
    assert_eq!(on_sides(boxed(0.0), 0.2, Sides::Closest), []);
    let even = on_sides(boxed(0.0), 0.2, UPRIGHT);
    assert_eq!(even.len(), 4);
    let ids: Vec<String> = even.iter().map(Answer::id).collect();
    assert_eq!(
        ids,
        [
            "side-gap:box+lid/0,0,2/-y",
            "side-gap:box+lid/0,0,2/+y",
            "side-gap:box+lid/0,0,2/+x",
            "side-gap:box+lid/0,0,2/-x",
        ]
    );
    for side in &even {
        assert_is(side, Subject::SideGap, Passed, 0.2);
        assert_eq!(side.evidence(), crate::Evidence::Bounded);
        assert_eq!((least(side), most(side)), (Some(0.18), Some(0.22)));
    }
    // 0.05 mm to one side, which the closest place alone would only call too narrow
    let off = on_sides(boxed(0.05), 0.2, UPRIGHT);
    assert_eq!(off.len(), 4);
    for (way, gap, came) in [
        ("+x", 0.15, Failed),
        ("-x", 0.25, Failed),
        ("+y", 0.2, Passed),
        ("-y", 0.2, Passed),
    ] {
        let start = format!("from lid towards {way}, where they would meet at (");
        let found: Vec<_> = off.iter().filter(|a| a.text.starts_with(&start)).collect();
        assert_eq!(found.len(), 1, "{way}");
        assert_is(found[0], Subject::SideGap, came, gap);
        assert_says(found[0], ", with the second part moved by (0, 0, 2)");
    }
    // the wall of the box is where they would meet
    let right = off.iter().find(|a| a.text.contains("+x")).unwrap();
    let place = right.place.unwrap();
    assert!((place.x - mm(18.0)).abs() < mm(0.03), "{place}");
}

#[test]
fn a_clearance_along_a_direction_has_both_ways_and_one_without_an_end_fails() {
    let along = on_sides(boxed(0.0), 0.2, Sides::Along(crate::Direction::Y));
    assert_eq!(along.len(), 2);
    assert_says(&along[0], "from lid towards +y,");
    assert_says(&along[1], "from lid towards -y,");
    // up, the lid never meets the box
    let up = on_sides(boxed(0.0), 0.2, Sides::Along(crate::Direction::Z));
    assert_eq!((outcome(&up[0]), number(&up[0])), (Some(Failed), None));
    assert_eq!(
        up[0].text,
        "from lid towards +z, it meets no more than 0.02 mm of box, so there is no gap on that side, with the second part moved by (0, 0, 2)"
    );
    // and down it goes the 2 mm that it was pulled
    assert_is(&up[1], Subject::SideGap, Failed, 2.0);
}

#[test]
fn a_side_that_nothing_is_known_about_does_not_pass() {
    // the way from one to the other is longer than 1 km
    let at = |x: f64| cube(10.0, 10.0, 10.0, v3(x, 0.0, 5.0));
    let far = [part("left", &at(-600_000.0)), part("right", &at(600_000.0))];
    let sides = on_sides(far, 0.2, Sides::Along(-crate::Direction::X));
    assert_eq!(sides[0].verdict, Verdict::NotClear);
    assert_eq!((number(&sides[0]), most(&sides[0])), (None, Some(0.22)));
    assert_says(
        &sides[0],
        "from right towards -x, with the second part moved by (0, 0, 2), it would leave the reach",
    );
}

#[test]
fn sides_ask_for_a_gap_and_for_no_more_than_can_be_measured() {
    let [a, b] = pair(0.2);
    let fault = |made: crate::Result<PartFit>| made.unwrap_err();
    let press = fault(PartFit::press(&a, &b).unwrap().on_sides(UPRIGHT));
    assert_eq!(press.code, crate::FaultCode::NoGap);
    assert_eq!(
        press.to_string(),
        "left, right: parts of a press fit have no gap on their sides [no_gap]"
    );
    let rest = PartFit::rests_on(&a, &b).unwrap();
    assert_eq!(
        fault(rest.on_sides(UPRIGHT)).reason,
        "`on_sides` is only for a clearance"
    );
    let ask = || PartFit::clearance(&a, &b, exact(0.2004)).unwrap();
    let along = Sides::Along(crate::Direction::X);
    let fine = ask().within(exact(0.0001)).unwrap();
    // whichever of the two comes first
    for made in [
        fine.clone().on_sides(along),
        ask().on_sides(along).unwrap().within(exact(0.0001)),
    ] {
        assert_eq!(
            fault(made).to_string(),
            "left, right: the gap on a side is measured to 0.001mm, so it may not have to be closer than that [out_of_range]. Found 0.0001mm, and 0.001mm works"
        );
    }
    assert!(fine.on_sides(Sides::Closest).is_ok());
    assert!(ask().on_sides(along).unwrap().within(exact(0.001)).is_ok());
}

#[test]
fn a_side_of_a_part_that_is_cut_into_pieces_is_not_supported() {
    let long = cut_in_two();
    let block = part("block", &cube(10.0, 10.0, 10.0, v3(0.0, 0.0, 15.2)));
    let fit = PartFit::clearance(&long, &block, exact(0.2)).unwrap();
    let fit = fit.on_sides(UPRIGHT).unwrap();
    let all = answers_with(&Printer::unmeasured(), vec![long, block], vec![fit]);
    let sides = of(Subject::SideGap, all);
    assert_eq!(sides.len(), 1);
    assert_eq!(sides[0].verdict, Verdict::NotSupported);
    assert_says(&sides[0], "long is no single part of the finished object");
}

/// The answers about fits when no time is left for them
fn too_late(parts: Vec<Part>, fits: Vec<PartFit>) -> Vec<Answer> {
    let design = Design::new(&Printer::unmeasured(), parts, fits, vec![]).unwrap();
    let set = design.piece_set();
    let filed: Vec<Filed<'_>> = set.pieces.iter().map(Filed::of).collect();
    let late = kernel::Budget {
        time: Some(Duration::ZERO),
        ..kernel::Budget::default()
    };
    let mut answers = Vec::new();
    let ended = late.run(|| {
        super::super::fits::check(&filed, design.fits().iter(), &design.printer, &mut answers)
    });
    assert_eq!(ended, Err(Limit::Time));
    answers
}

#[test]
fn no_fit_passes_when_the_budget_ends_before_it_is_measured() {
    let [cup, lid] = boxed(0.0);
    let clearance = PartFit::clearance(&cup, &lid, exact(0.2)).unwrap();
    let up = (mm(0.0), mm(0.0), mm(2.0));
    let aside = RestOptions {
        down: crate::Direction::X,
        within: mm(5.0),
    };
    let fits = vec![
        clearance.pulled(up).unwrap().on_sides(UPRIGHT).unwrap(),
        PartFit::press(&cup, &lid).unwrap(),
        PartFit::rests_on(&lid, &cup).unwrap(),
        PartFit::rests_on_with(&lid, &cup, aside).unwrap(),
    ];
    let answers = too_late(vec![cup.clone(), lid.clone()], fits);
    // the overlap, one for each fit, and one for each side
    assert_eq!(answers.len(), 1 + 4 + 4);
    let pressed = too_late(
        vec![cup.clone(), lid.clone()],
        vec![PartFit::press_by(&cup, &lid, mm(0.05)).unwrap()],
    );
    assert_eq!(pressed.len(), 2);
    let answers = [answers, pressed].concat();
    let (hinge, [left, right]) = hinge(0.3);
    let fit = PartFit::clearance(left, right, exact(0.3)).unwrap();
    let along = Sides::Along(crate::Direction::X);
    let mut bodies = too_late(vec![hinge], vec![fit.on_sides(along).unwrap()]);
    // there is nothing on the other side of the second body, which takes no time to tell
    assert_eq!(outcome(&bodies.remove(1)), Some(Failed));
    assert_eq!(bodies.len(), 2);
    let answers = [answers, bodies].concat();
    for a in &answers {
        assert_eq!((a.verdict, number(a)), (Verdict::NotClear, None), "{a}");
    }
}

fn spot(x: f64, y: f64, z: f64) -> crate::Point3 {
    crate::Point3::new(mm(x), mm(y), mm(z))
}

/// Two plates that print side by side as one part, with a gap in the middle, and a point in each
fn hinge(gap: f64) -> (Part, [FitSide; 2]) {
    let right = span((gap / 2.0, 20.0), (0.0, 10.0), (0.0, 5.0));
    let left = span((-20.0, -gap / 2.0), (0.0, 10.0), (0.0, 5.0));
    let hinge = part("hinge", &joined(&left, &right));
    let hinge = hinge.with_pieces(2).unwrap();
    let bodies = [-10.0, 10.0].map(|x| hinge.body_at(spot(x, 5.0, 2.0)).unwrap());
    (hinge, bodies)
}

#[test]
fn the_gap_between_two_bodies_of_one_part_is_measured() {
    let (hinge, [left, right]) = hinge(0.3);
    let ask = |gap: f64| PartFit::clearance(&left, &right, exact(gap)).unwrap();
    let judge = |fit| answers_with(&Printer::unmeasured(), vec![hinge.clone()], vec![fit]);
    let names = "It is about hinge body 1 around (-10.075, 5, 2.5) and hinge body 2 around (10.075, 5, 2.5)";
    for (wanted, came) in [(0.3, Passed), (0.4, Failed)] {
        let told = of(Subject::Clearance, judge(ask(wanted))).remove(0);
        assert_is(&told, Subject::Clearance, came, 0.3);
        assert_eq!(told.id(), "clearance:hinge+hinge/-10,5,2+10,5,2");
        assert_says(&told, names);
    }
    // the bodies have sides like whole parts
    let along = ask(0.3)
        .on_sides(Sides::Along(crate::Direction::X))
        .unwrap();
    let sides = of(Subject::SideGap, judge(along));
    assert_eq!(
        (outcome(&sides[0]), number(&sides[0])),
        (Some(Failed), None)
    );
    assert_is(&sides[1], Subject::SideGap, Passed, 0.3);
    assert_says(
        &sides[1],
        "from hinge body 2 around (10.075, 5, 2.5) towards -x, where they would meet at (",
    );
}

#[test]
fn a_part_may_meet_one_body_of_another_one() {
    let (hinge, [left, right]) = hinge(0.3);
    let block = part("block", &span((2.0, 8.0), (2.0, 8.0), (5.0, 9.0)));
    let told = |body: &FitSide| {
        let fit = PartFit::rests_on(&block, body).unwrap();
        let parts = vec![hinge.clone(), block.clone()];
        let all = answers_with(&Printer::unmeasured(), parts, vec![fit]);
        of(Subject::RestsOn, all).remove(0)
    };
    let right = told(&right);
    assert_is(&right, Subject::RestsOn, Passed, 0.0);
    assert_eq!(right.evidence(), crate::Evidence::Bounded);
    // the other leaf does not hold it, though the hinge does
    let other = told(&left);
    assert_eq!((outcome(&other), number(&other)), (Some(Failed), None));
    assert_says(&other, "It is about block and hinge body 1 around (");
}

#[test]
fn a_fit_with_bodies_needs_two_of_them_and_a_point_well_inside_of_one() {
    let (hinge, [left, right]) = hinge(0.3);
    let fault = |made: crate::Result<PartFit>| made.unwrap_err();
    let whole = fault(PartFit::clearance(&hinge, &right, exact(0.3)));
    assert_eq!(whole.code, crate::FaultCode::BadOptions);
    assert!(whole.reason.contains("two bodies of one part"), "{whole}");
    let same = hinge.body_at(spot(15.0, 5.0, 2.0)).unwrap();
    let same = fault(PartFit::clearance(&right, same, exact(0.3)));
    assert_eq!(
        same.to_string(),
        "part hinge: both points are in the same body [bad_options]"
    );
    let nowhere = hinge.body_at(spot(0.0, 0.0, 100.0)).unwrap_err();
    assert_eq!(nowhere.code, crate::FaultCode::NotFound);
    assert_eq!(
        nowhere.to_string(),
        "part hinge: 0 of its 2 bodies have the point (0, 0, 100) in them [not_found]. Hint: give a point well inside of one body, where the part goes in the finished object"
    );
    for x in [f64::NAN, f64::INFINITY, 1e300] {
        assert!(hinge.body_at(spot(x, 5.0, 2.0)).is_err(), "{x}");
    }
    assert!(cut_in_two().body_at(spot(0.0, 0.0, 5.0)).is_err());

    // the design has another part of that name, whose bodies lie elsewhere
    let fit = PartFit::clearance(&left, &right, exact(0.3)).unwrap();
    let design = |hinge: Part| {
        Design::new(
            &Printer::unmeasured(),
            vec![hinge],
            vec![fit.clone()],
            vec![],
        )
    };
    assert!(design(hinge.clone()).is_ok());
    let aside = hinge.with_place(Move(Affine::shift(v3(0.0, 50.0, 0.0))));
    let refused = design(aside.unwrap()).unwrap_err();
    assert_eq!(refused.code, crate::FaultCode::NotFound);
    let one = part("hinge", &span((-20.0, 20.0), (0.0, 10.0), (0.0, 5.0)));
    let refused = design(one).unwrap_err();
    assert_eq!(refused.reason, "both points are in the same body");
}

#[test]
fn a_point_names_a_body_only_where_the_numbers_of_a_file_cannot_move_it_out() {
    let pair = joined(
        &span((0.0, 10.123_455_5), (0.0, 10.0), (0.0, 5.0)),
        &span((11.0, 20.0), (0.0, 10.0), (0.0, 5.0)),
    );
    let pair = part("pair", &pair).with_pieces(2).unwrap();
    for x in [10.124_455_3, 10.123_455_5, 10.123] {
        assert!(pair.body_at(spot(x, 5.0, 1.0)).is_err(), "{x}");
    }
    let left = pair.body_at(spot(10.122, 5.0, 1.0)).unwrap();
    let right = pair.body_at(spot(15.0, 5.0, 1.0)).unwrap();
    let fit = PartFit::clearance(&left, &right, exact(0.8765)).unwrap();
    let all = answers_with(&Printer::unmeasured(), vec![pair], vec![fit]);
    assert_eq!(outcome(&of(Subject::Clearance, all)[0]), Some(Passed));

    // near 65536 a file only holds every 0.0078 mm, so the point is in no body there
    let far = joined(
        &span((65_526.0, 65_536.003), (0.0, 10.0), (0.0, 5.0)),
        &span((65_537.0, 65_547.0), (0.0, 10.0), (0.0, 5.0)),
    );
    let far = part("far", &far).with_pieces(2).unwrap();
    let left = far.body_at(spot(65_536.001_5, 5.0, 1.0)).unwrap();
    let right = far.body_at(spot(65_540.0, 5.0, 1.0)).unwrap();
    let fit = PartFit::clearance(&left, &right, exact(1.0)).unwrap();
    let fit = fit.on_sides(Sides::Along(crate::Direction::X)).unwrap();
    let all = answers_with(&Printer::unmeasured(), vec![far], vec![fit]);
    for subject in [Subject::Clearance, Subject::SideGap] {
        let told = of(subject, all.clone());
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].verdict, Verdict::NotClear);
        assert_eq!(told[0].evidence(), crate::Evidence::None);
        assert!(!told[0].holds_with(crate::Evidence::Sampled));
        assert_says(
            &told[0],
            "0 bodies of far have the point (65536.0015, 5, 1) in them",
        );
    }
}

#[test]
fn parts_that_lean_press_by_what_their_deepest_place_tells() {
    let ground = cube(20.0, 20.0, 20.0, v3(0.0, 0.0, -10.0));
    // the first search finds about half of the depth at the corner, which is within the limits
    for (turns, deep) in [((0.5, 0.5), 0.08), ((3.0, 2.0), 0.1)] {
        let lean = Affine::turn_x(turns.0).then(Affine::turn_y(turns.1));
        let block = cube(10.0, 10.0, 5.0, ORIGIN).moved(lean).unwrap();
        let low = block.bounds().low.z;
        let block = shifted(&block, 0.0, 0.0, -deep - low);
        let [overlap, gap] = depths_of(-0.05, &ground, &block);
        let chosen = |by: f64| {
            let (a, b) = (part("ground", &ground), part("block", &block));
            let all = judged([a, b], |a, b| PartFit::press_by(a, b, mm(by)).unwrap());
            [Subject::Overlap, Subject::Clearance].map(|s| of(s, all.clone()))
        };
        let [by_overlap, by_gap] = chosen(0.05);
        for told in [&overlap[0], &gap[0], &by_overlap[0], &by_gap[0]] {
            assert_eq!(outcome(told), Some(Failed), "{told}");
            let found = number(told).unwrap().abs();
            assert!(found > 0.07 && found <= deep, "{told}");
        }
        // as deep as it is, the found half would be too little
        let [overlap, gap] = chosen(deep);
        assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
        assert_eq!(outcome(&gap[0]), Some(Passed), "{}", gap[0]);
    }
}

#[test]
fn the_overlap_that_a_refusal_names_is_taken() {
    let [a, b] = pair(-0.05);
    let cases = [
        (0.01, None),
        (0.02, None),
        (0.05, Some(0.05)),
        (0.03, Some(0.0304)),
    ];
    for (asked, within) in cases {
        let ask = |overlap: f64| {
            let fit = PartFit::press_by(&a, &b, mm(overlap))?;
            within.map_or(Ok(fit.clone()), |most| fit.within(exact(most)))
        };
        let told = ask(asked).unwrap_err();
        let works = told.required.unwrap().value;
        assert!(works < asked + 0.0121, "{told}");
        ask(works).unwrap_or_else(|e| panic!("{told}, and then {e}"));
    }
}

#[test]
fn a_pressed_corner_is_left_out_wherever_the_first_search_looks() {
    // a shallow step in one side of the peg leaves a narrow flat beside a corner, so that the first
    // search looks right into it, where a ball of 0.13 mm fits. Each wall is at most 0.115 mm deep
    let hole = without(
        &cube(20.0, 20.0, 10.0, ORIGIN),
        &cube(8.0, 8.0, 12.0, ORIGIN),
    );
    let peg = without(
        &cube(8.23, 8.23, 10.0, ORIGIN),
        &span((2.855, 3.855), (4.105, 5.0), (-6.0, 6.0)),
    );
    let common = hole.intersect(&peg).unwrap();
    let ball = common.widest_ball(0.0, f64::INFINITY).unwrap();
    assert!(2.0 * ball.radius > 0.125, "{ball:?}");
    let [overlap, gap] = depths_of(-0.1, &hole, &peg);
    let (a, b) = (part("hole", &hole), part("peg", &peg));
    let chosen = judged([a, b], |a, b| PartFit::press_by(a, b, mm(0.1)).unwrap());
    let by = of(Subject::Clearance, chosen).remove(0);
    assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
    for told in [&gap[0], &by] {
        assert_eq!(outcome(told), Some(Passed), "{told}");
        let deep = -number(told).unwrap();
        assert!(deep > 0.1149 && deep <= 0.12, "{told}");
        assert_says(told, "In a corner where pressed walls meet");
    }
}

#[test]
fn a_press_fit_with_a_gap_in_the_model_overlaps_nowhere() {
    let first = cube(10.0, 10.0, 10.0, ORIGIN);
    let second = shifted(&first, 10.05, 0.0, 0.0);
    let [overlap, gap] = depths_of(0.05, &first, &second);
    assert_eq!(outcome(&overlap[0]), Some(Passed), "{}", overlap[0]);
    assert_is(&gap[0], Subject::Clearance, Passed, 0.05);
}
