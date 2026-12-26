//! Tolerance stacks: what is proven, what was only tried, and that the two never mix

use std::time::Duration;

use feruscad::{
    Answer, Axis, Basis, BoundMethod, Budget, Contributor, Design, Detail, Direction, Exceptions,
    Fault, FaultCode, Fit, GeometricStack, Length, ManufacturingTolerance, NotProvenReason, Part,
    PartTolerance, Point3, PrintEffect, Printer, Requirement, Solid, StackEvidence, StackLimits,
    StackReport, StackTolerance, Subject, ToleranceChain, ToleranceOrigin, ToleranceStack,
    ToleranceValue, Verdict, degrees, mm,
};
use feruscad_kernel as kernel;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn near(found: Length, wanted: f64) {
    assert!(
        (found.in_mm() - wanted).abs() < 1e-9,
        "{} instead of {wanted}",
        found.in_mm()
    );
}

/// Right within a nanometer, as the kernel rounds the corners of a solid
fn close(found: Length, wanted: f64) {
    assert!(
        (found.in_mm() - wanted).abs() < 1e-6,
        "{} instead of {wanted}",
        found.in_mm()
    );
}

fn plus_minus(by: f64) -> PartTolerance {
    PartTolerance::bilateral(mm(by)).unwrap()
}

fn length(name: &str, nominal: f64, by: f64) -> Contributor {
    Contributor::new(name, mm(nominal), plus_minus(by)).unwrap()
}

fn at_least(least: f64) -> StackLimits {
    StackLimits::at_least(mm(least)).unwrap()
}

fn between(least: f64, most: f64) -> StackLimits {
    StackLimits::between(mm(least), mm(most)).unwrap()
}

fn bound(report: &StackReport) -> [Length; 2] {
    let bound = report.bound().expect("a bound");
    [bound.min, bound.max]
}

/// A cube of 10 mm with its low corner at x, on the bed
fn cube(name: &str, x: f64) -> Part {
    let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), at(x + 5.0, 0.0, 5.0)).unwrap();
    Part::new(name, &solid).unwrap()
}

/// Two cubes with this gap along x
fn cubes(gap: f64) -> [Part; 2] {
    [cube("tray", 0.0), cube("lid", 10.0 + gap)]
}

/// A round peg of 10 mm in a round hole with this gap on each side
fn peg_in_hole(gap: f64) -> [Part; 2] {
    let peg = Solid::cylinder(mm(5.0), mm(20.0), Point3::ORIGIN).unwrap();
    let hole = Solid::cylinder(mm(5.0 + gap), mm(20.0), Point3::ORIGIN).unwrap();
    let block = Solid::block(mm(30.0), mm(30.0), mm(10.0), at(0.0, 0.0, 10.0)).unwrap();
    [
        Part::new("block", &block.cut(&hole).unwrap()).unwrap(),
        Part::new("peg", &peg).unwrap(),
    ]
}

fn judged(stack: impl Into<ToleranceStack>, parts: &[Part]) -> StackReport {
    let report = stack.into().judged(parts, &Printer::unmeasured()).unwrap();
    let is_proven = matches!(report.evidence(), StackEvidence::Proven { .. });
    // this is what the whole feature is for
    assert!(is_proven || !report.verdict().is_holds(), "{report:?}");
    report
}

fn answer(parts: &[Part], stack: impl Into<Requirement>) -> Answer {
    let printer = Printer::unmeasured();
    let design = Design::new(&printer, parts.to_vec(), vec![], vec![stack.into()]).unwrap();
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report.clone(),
    };
    let mut found = report
        .answers
        .iter()
        .filter(|a| a.subject == Subject::ToleranceStack);
    let own = found.next().expect("an answer").clone();
    assert_eq!(found.next(), None);
    own
}

// chains

#[test]
fn a_chain_adds_up_its_worst_case_and_estimates_the_usual_one() {
    let chain = ToleranceChain::new(
        "end-gap",
        vec![
            length("housing", 50.0, 0.3),
            length("bearing", 20.0, 0.1).times(-1.0).unwrap(),
            length("spacer", 29.0, 0.2).times(-1.0).unwrap(),
        ],
    )
    .unwrap();
    let report = chain.judged(at_least(0.4), &Printer::unmeasured());
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    let StackEvidence::Proven {
        worst_min,
        worst_max,
        method,
        ..
    } = report.evidence()
    else {
        panic!("{report:?}");
    };
    near(report.nominal().unwrap(), 1.0);
    near(worst_min, 0.4);
    near(worst_max, 1.6);
    assert_eq!(method, BoundMethod::IntervalSum);
    // each is a third of its half range, and the squares add up
    let statistics = report.statistics().unwrap();
    near(statistics.mean, 1.0);
    near(statistics.three_sigma, 0.14_f64.sqrt());
    near(statistics.sigma, 0.14_f64.sqrt() / 3.0);
    // the housing has 0.3 of 0.6 mm, and 9 of 14 parts of the variance
    let shares: Vec<_> = report
        .shares()
        .iter()
        .map(|s| (s.name.as_str(), s.share, s.variance_share))
        .collect();
    let wanted = [
        ("housing", 1.0 / 2.0, 9.0 / 14.0),
        ("spacer", 1.0 / 3.0, 4.0 / 14.0),
        ("bearing", 1.0 / 6.0, 1.0 / 14.0),
    ];
    for ((name, share, variance), (own, wanted_share, wanted_variance)) in
        shares.into_iter().zip(wanted)
    {
        assert_eq!(name, own);
        assert!((share - wanted_share).abs() < 1e-12, "{name}: {share}");
        assert!(
            (variance - wanted_variance).abs() < 1e-12,
            "{name}: {variance}"
        );
    }
}

#[test]
fn a_chain_that_cancels_leaves_exactly_nothing() {
    let none = PartTolerance::bilateral(Length::ZERO).unwrap();
    let own = |name: &str, x: f64| Contributor::new(name, mm(x), none).unwrap();
    let chain = ToleranceChain::new(
        "loop",
        vec![
            own("out", 12.7),
            own("back", 12.7).times(-1.0).unwrap(),
            own("up", 0.1),
            own("down", -0.1),
        ],
    )
    .unwrap();
    let limits = StackLimits::between(Length::ZERO, Length::ZERO).unwrap();
    let report = chain.judged(limits, &Printer::unmeasured());
    assert_eq!(bound(&report), [Length::ZERO; 2]);
    assert_eq!(report.nominal(), Some(Length::ZERO));
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    assert!(report.shares().iter().all(|s| s.share == 0.0));
}

#[test]
fn a_chain_that_fails_names_the_combination_at_its_end() {
    let slot = length("slot", 10.3, 0.1);
    let tab = Contributor::new(
        "tab",
        mm(10.0),
        PartTolerance::unilateral(mm(0.25), mm(0.05)).unwrap(),
    )
    .unwrap()
    .times(-1.0)
    .unwrap();
    let chain = ToleranceChain::new("slot-gap", vec![slot, tab]).unwrap();
    let low = chain.judged(at_least(0.0), &Printer::unmeasured());
    assert_eq!(low.verdict(), Verdict::Fails(Basis::Proof));
    assert_eq!(low.evidence().as_str(), "proven");
    let witness = low.witness().unwrap();
    near(witness.length, -0.05);
    let told: Vec<_> = witness
        .values
        .iter()
        .map(|(n, v)| (n.as_str(), *v))
        .collect();
    let size = |x: f64| ToleranceValue::Size(mm(x));
    assert_eq!(told, [("slot", size(-0.1)), ("tab", size(0.25))]);

    let most = StackLimits::at_most(mm(0.4)).unwrap();
    let high = chain.judged(most, &Printer::unmeasured());
    let witness = high.witness().unwrap();
    near(witness.length, 0.45);
    assert_eq!(witness.values[0].1, size(0.1));
    assert_eq!(witness.values[1].1, size(-0.05));
    // a limit that is just reached is kept, however a computer rounds its decimals
    let just = chain.judged(between(-0.05, 0.45), &Printer::unmeasured());
    assert_eq!(just.verdict(), Verdict::Holds(Basis::Proof));
}

#[test]
fn a_chain_in_space_counts_what_runs_along_its_direction() {
    // a corner of 3 by 4 mm, seen along its long side of 5 mm
    let along = Direction::toward(at(3.0, 4.0, 0.0)).unwrap();
    let right = length("right", 3.0, 0.1).along(Direction::X);
    let up = length("up", 4.0, 0.1).along(Direction::Y);
    let beside = length("beside", 7.0, 0.5).along(Direction::Z);
    let hole = Contributor::new(
        "hole",
        Length::ZERO,
        PartTolerance::position(mm(0.2), Direction::Z).unwrap(),
    )
    .unwrap();
    let across = Contributor::new(
        "across",
        Length::ZERO,
        PartTolerance::position(mm(0.2), along).unwrap(),
    )
    .unwrap();
    let chain = ToleranceChain::new("diagonal", vec![right, up, beside, hole, across])
        .unwrap()
        .measured_along(along);
    let report = chain.judged(between(4.0, 6.0), &Printer::unmeasured());
    near(report.nominal().unwrap(), 5.0);
    // 0.6 and 0.8 of each side, all of the circle that the way lies in, nothing of the other one
    let [low, high] = bound(&report);
    near(low, 5.0 - 0.14 - 0.2);
    near(high, 5.0 + 0.14 + 0.2);
    let share = |name: &str| {
        let own = report.shares().iter().find(|s| s.name.as_str() == name);
        own.unwrap().share
    };
    assert!((share("hole") - 0.2 / 0.34).abs() < 1e-9);
    assert_eq!(share("beside"), 0.0);
    assert!(share("across") < 1e-9);
}

#[test]
fn an_angle_of_a_chain_is_exact_at_its_ends_and_in_between() {
    let lean = |way: Direction, measured: Direction, by: f64| {
        let tolerance = PartTolerance::angular(Direction::Z, degrees(by)).unwrap();
        let arm = Contributor::new("arm", mm(100.0), tolerance)
            .unwrap()
            .along(way);
        let chain = ToleranceChain::new("tip", vec![arm]).unwrap();
        let limits = between(-200.0, 200.0);
        bound(
            &chain
                .measured_along(measured)
                .judged(limits, &Printer::unmeasured()),
        )
    };
    // beside the arm its tip swings by the sine
    let sine = 100.0 * 0.5;
    let [low, high] = lean(Direction::X, Direction::Y, 30.0);
    near(low, -sine);
    near(high, sine);
    // along the arm it only gets shorter, and is longest where it does not lean
    let [low, high] = lean(Direction::X, Direction::X, 30.0);
    near(low, 100.0 * 0.75_f64.sqrt());
    near(high, 100.0);
    // the longest is reached in between, where the arm points along the way
    let tilted = Direction::toward((mm(1.0), mm(1.0), mm(0.0))).unwrap();
    let tilted_back = Direction::toward((mm(3.0), mm(1.0), mm(0.0))).unwrap();
    let [_, high] = lean(tilted, tilted_back, 40.0);
    near(high, 100.0);
}

#[test]
fn a_tolerance_of_the_printer_says_who_measured_it() {
    let none = Printer::unmeasured();
    let own =
        Printer::parse(r#"{ "format": "kit-printer", "version": 1, "hole_allowance_mm": 0.3 }"#)
            .unwrap();
    let hole = |printer: &Printer| ManufacturingTolerance::of(PrintEffect::Hole, printer);
    let setting = "hole_allowance_mm";
    assert_eq!(hole(&none).origin(), ToleranceOrigin::Default { setting });
    assert_eq!(hole(&own).origin(), ToleranceOrigin::Measured { setting });
    // a hole comes out smaller by all of that, and never larger
    assert_eq!([hole(&own).plus(), hole(&own).minus()], [mm(0.0), mm(0.3)]);
    let of = |effect| {
        let own = ManufacturingTolerance::of(effect, &none);
        [own.plus(), own.minus()]
    };
    assert_eq!(of(PrintEffect::Outline), [mm(0.05); 2]);
    assert_eq!(of(PrintEffect::Layers), [mm(0.1); 2]);
    assert_eq!(of(PrintEffect::FirstLayer), [mm(0.15), mm(0.0)]);
    let given = ManufacturingTolerance::given(PrintEffect::Outline, mm(0.02), mm(0.03)).unwrap();
    assert_eq!(given.origin(), ToleranceOrigin::Design);

    // the answer of a design says it too
    let chain = |tolerance: ManufacturingTolerance| {
        let bore = Contributor::new("bore", mm(5.4), tolerance).unwrap();
        let rod = length("rod", 5.0, 0.05).times(-1.0).unwrap();
        let chain = ToleranceChain::new("bore-gap", vec![bore, rod]).unwrap();
        answer(&cubes(5.0), ToleranceStack::of_chain(chain, at_least(0.0)))
    };
    let told = chain(hole(&none)).assumptions.join("\n");
    assert!(
        told.contains("bore is made from hole_allowance_mm, which nobody measured"),
        "{told}"
    );
    let told = chain(hole(&own)).assumptions.join("\n");
    assert!(
        told.contains("bore is made from the measured hole_allowance_mm"),
        "{told}"
    );
    let told = chain(given).assumptions.join("\n");
    assert!(!told.contains("bore"), "{told}");
}

// solids

fn lid_gap([tray, lid]: &[Part; 2], limits: StackLimits, by: f64) -> GeometricStack {
    let printed = ManufacturingTolerance::of(PrintEffect::Outline, &Printer::unmeasured());
    GeometricStack::clearance("lid-gap", tray, lid, limits)
        .unwrap()
        .tolerance("tray-size", tray, plus_minus(by))
        .unwrap()
        .tolerance("lid-size", lid, plus_minus(by))
        .unwrap()
        .tolerance("tray-print", tray, printed)
        .unwrap()
        .tolerance("lid-print", lid, printed)
        .unwrap()
}

#[test]
fn a_gap_with_enough_room_is_proven() {
    let parts = cubes(0.5);
    let report = judged(lid_gap(&parts, at_least(0.2), 0.1), &parts);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    // 0.1 mm and 0.05 mm on each of the two
    let [low, high] = bound(&report);
    close(low, 0.2);
    close(high, 0.8);
    assert_eq!(report.samples(), None);
    let own = answer(&parts, lid_gap(&parts, at_least(0.2), 0.1));
    assert_eq!(own.id(), "tolerance-stack:tray+lid/lid-gap");
    assert_eq!(own.verdict, Verdict::Holds(Basis::Proof));
    assert!(
        own.text
            .starts_with("[PROVEN] the gap between tray and lid stays"),
        "{own}"
    );
    assert_eq!(own.stack.as_deref(), Some(&report));
}

#[test]
fn a_gap_that_only_holds_as_modeled_fails_with_its_corner() {
    let parts = cubes(0.3);
    // without tolerances it has 0.3 mm, but 0.2 and 0.05 mm of each side close it
    let report = judged(lid_gap(&parts, at_least(0.1), 0.2), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    close(report.nominal().unwrap(), 0.3);
    let witness = report.witness().expect("a combination that fails");
    close(witness.length, 0.0);
    for (name, wanted) in [
        ("tray-size", 0.2),
        ("lid-size", 0.2),
        ("tray-print", 0.05),
        ("lid-print", 0.05),
    ] {
        let (_, value) = witness
            .values
            .iter()
            .find(|(n, _)| n.as_str() == name)
            .unwrap();
        assert_eq!(*value, ToleranceValue::Size(mm(wanted)), "{name}");
    }
    let place = witness.place.expect("a place");
    assert!((10.0..=10.3).contains(&place.x.in_mm()), "{place}");

    let own = answer(&parts, lid_gap(&parts, at_least(0.1), 0.2));
    assert_eq!(own.verdict, Verdict::Fails(Basis::Sampled));
    assert!(
        own.text.contains("it is 0 mm with tray-size = +0.2 mm"),
        "{own}"
    );
}

#[test]
fn a_gap_that_gets_too_wide_fails_with_the_other_corner() {
    let parts = cubes(0.3);
    let report = judged(lid_gap(&parts, between(0.0, 0.5), 0.1), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let witness = report.witness().expect("a combination that fails");
    close(witness.length, 0.6);
    let own = answer(&parts, lid_gap(&parts, between(0.0, 0.5), 0.1));
    assert!(own.text.contains("tray-size = -0.1 mm"), "{own}");
}

/// Layers go along with a part that leans, so they count beside it too
#[test]
fn a_part_that_leans_takes_its_layers_along() {
    let parts = cubes(1.0);
    let [tray, lid] = &parts;
    let layers = ManufacturingTolerance::given(PrintEffect::Layers, mm(0.4), mm(0.4)).unwrap();
    let stack = GeometricStack::clearance("lid-gap", tray, lid, at_least(0.0))
        .unwrap()
        .tolerance("lid-layers", lid, layers)
        .unwrap()
        .tolerance(
            "lid-lean",
            lid,
            PartTolerance::angular(Direction::Y, degrees(0.0)).unwrap(),
        )
        .unwrap();
    close(bound(&judged(stack, &parts))[0], 0.6);
}

/// The witness is not a guess: a design with the same sizes breaks a plain clearance
#[test]
fn the_corner_that_fails_also_fails_when_it_is_modeled() {
    let parts = cubes(0.3);
    let shift = PartTolerance::shift(Direction::X, mm(0.1), mm(0.25)).unwrap();
    let [tray, lid] = &parts;
    let stack = GeometricStack::clearance("lid-gap", tray, lid, at_least(0.1))
        .unwrap()
        .tolerance("lid-place", lid, shift)
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let witness = report.witness().unwrap();
    close(witness.length, 0.05);
    let ToleranceValue::Shift(by) = witness.values[0].1 else {
        panic!("{witness:?}");
    };
    let moved = lid.with_place(feruscad::Move::shift(by)).unwrap();
    let fit =
        feruscad::PartFit::clearance(tray, &moved, feruscad::Clearance::new(mm(0.1)).unwrap())
            .unwrap();
    let design = Design::new(
        &Printer::unmeasured(),
        vec![tray.clone(), moved],
        vec![fit],
        vec![],
    );
    let refused = design
        .unwrap()
        .verify(&Exceptions::none())
        .expect_err("the gap is too small");
    let answers = &refused.report.answers;
    let own = answers
        .iter()
        .find(|a| a.subject == Subject::Clearance)
        .unwrap();
    assert_eq!(own.verdict, Verdict::Fails(Basis::Bounded));
    let gap = own.measured.expect("a gap").typed::<Length>().unwrap();
    close(gap, witness.length.in_mm());
}

#[test]
fn a_curved_gap_that_no_corner_breaks_is_not_called_proven() {
    let parts = peg_in_hole(0.5);
    let [block, peg] = &parts;
    // each shift alone leaves 0.2 mm, and the two of a corner leave 0.076 mm
    let stack = |least: f64| {
        let shift = |way| PartTolerance::shift(way, mm(0.3), mm(0.3)).unwrap();
        GeometricStack::clearance("peg-gap", block, peg, at_least(least))
            .unwrap()
            .tolerance("peg-x", peg, shift(Direction::X))
            .unwrap()
            .tolerance("peg-y", peg, shift(Direction::Y))
            .unwrap()
    };
    let report = judged(stack(0.02), &parts);
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
    let StackEvidence::Sampled {
        observed_min,
        observed_max,
        corners_checked,
        random_samples,
        ..
    } = report.evidence()
    else {
        panic!("{report:?}");
    };
    assert_eq!((corners_checked, random_samples), (4, 64));
    let wanted = 0.5 - 0.3 * 2.0_f64.sqrt();
    assert!(
        (observed_min.in_mm() - wanted).abs() < 0.02,
        "{observed_min}"
    );
    assert!(
        observed_max > mm(0.45) && observed_max < mm(0.51),
        "{observed_max}"
    );
    // proven is less than nothing, so what is missing shows
    let [low, _] = bound(&report);
    assert!(low < mm(-0.09) && low < observed_min, "{low}");
    let own = answer(&parts, stack(0.02));
    assert_eq!(own.verdict, Verdict::NotClear);
    assert!(
        own.text.starts_with("[SAMPLED] 4 corners and 64 random"),
        "{own}"
    );
    assert!(own.text.contains("proves nothing"), "{own}");
    // and a corner that is too close fails
    let report = judged(stack(0.15), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    assert_eq!(report.evidence().as_str(), "sampled");
}

#[test]
fn the_facets_of_a_curve_count_against_a_proof() {
    let parts = peg_in_hole(0.3);
    let [block, peg] = &parts;
    let stack = |least: f64| {
        GeometricStack::clearance("peg-gap", block, peg, at_least(least))
            .unwrap()
            .tolerance(
                "peg-size",
                peg,
                PartTolerance::shaft(mm(0.2), mm(0.2)).unwrap(),
            )
            .unwrap()
    };
    // 0.1 mm of the radius leaves 0.2 mm, but the facets may lie 0.01 mm off on each side
    let report = judged(stack(0.19), &parts);
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
    let report = judged(stack(0.17), &parts);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof), "{report:?}");
}

/// A peg that lies wholly inside of a solid has a distance to its surface, but no gap
#[test]
fn a_part_inside_of_another_one_has_no_gap() {
    let block = Solid::block(mm(30.0), mm(30.0), mm(30.0), Point3::ORIGIN).unwrap();
    let ball = Solid::block(mm(5.0), mm(5.0), mm(5.0), Point3::ORIGIN).unwrap();
    let parts = [
        Part::new("block", &block).unwrap(),
        Part::new("ball", &ball).unwrap(),
    ];
    let stack = |least: f64| {
        GeometricStack::clearance("ball-gap", &parts[0], &parts[1], at_least(least))
            .unwrap()
            .tolerance("ball-size", &parts[1], plus_minus(0.1))
            .unwrap()
    };
    let report = judged(stack(0.5), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let reason = NotProvenReason::PartsMeet;
    assert!(
        matches!(report.evidence(), StackEvidence::NotProven { reason: own, .. } if own == reason)
    );
    assert_eq!(
        judged(stack(0.0), &parts).verdict(),
        Verdict::Fails(Basis::Sampled)
    );
}

#[test]
fn a_move_beside_the_gap_does_not_count_against_flat_walls() {
    let parts = cubes(0.5);
    let [tray, lid] = &parts;
    let stack = GeometricStack::clearance("lid-gap", tray, lid, at_least(0.4))
        .unwrap()
        .tolerance(
            "lid-side",
            lid,
            PartTolerance::shift(Direction::Y, mm(2.0), mm(2.0)).unwrap(),
        )
        .unwrap()
        .tolerance(
            "lid-layers",
            lid,
            ManufacturingTolerance::of(PrintEffect::Layers, &Printer::unmeasured()),
        )
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    assert_eq!(report.bound().unwrap().method, BoundMethod::SeparatingPlane);
    close(bound(&report)[0], 0.5);
}

#[test]
fn a_part_that_prints_on_its_side_has_its_layers_along_the_gap() {
    let [tray, lid] = cubes(0.5);
    let layers = ManufacturingTolerance::given(PrintEffect::Layers, mm(0.1), mm(0.1)).unwrap();
    let low = |lid: &Part| {
        let parts = [tray.clone(), lid.clone()];
        let stack = GeometricStack::clearance("lid-gap", &tray, lid, at_least(0.1))
            .unwrap()
            .tolerance("lid-layers", lid, layers)
            .unwrap();
        bound(&judged(stack, &parts))[0]
    };
    close(low(&lid), 0.5);
    close(low(&lid.as_reference().unwrap()), 0.4);
    let turn = feruscad::Move::turn(degrees(90.0), Direction::Y);
    close(low(&lid.with_print(turn).unwrap()), 0.4);
}

#[test]
fn a_hole_and_a_shaft_count_with_half_of_their_diameter() {
    let parts = peg_in_hole(0.3);
    let [block, peg] = &parts;
    let stack = |block_by: StackTolerance, peg_by: StackTolerance| {
        let own = GeometricStack::clearance("peg-gap", block, peg, at_least(0.0))
            .unwrap()
            .tolerance("hole", block, block_by)
            .unwrap()
            .tolerance("peg", peg, peg_by)
            .unwrap();
        let report = judged(own, &parts);
        let find = |name: &str| {
            let own = report.shares().iter().find(|s| s.name.as_str() == name);
            [own.unwrap().least, own.unwrap().most]
        };
        [find("hole"), find("peg")]
    };
    let [hole, peg] = stack(
        PartTolerance::hole(mm(0.2), mm(0.1)).unwrap().into(),
        PartTolerance::shaft(mm(0.06), mm(0.02)).unwrap().into(),
    );
    // a hole that is larger adds to the gap, and a peg that is larger takes from it
    near(hole[0], -0.05);
    near(hole[1], 0.1);
    near(peg[0], -0.03);
    near(peg[1], 0.01);
}

#[test]
fn a_fit_takes_its_limits_from_the_printer() {
    // the default gaps are 0, 0.1, 0.2 and 0.3 mm, so sliding ends at 0.15 and 0.25 mm
    let parts = cubes(0.2);
    let [tray, lid] = &parts;
    let stack = |fit: Fit, by: f64| {
        let own = GeometricStack::clearance("lid-gap", tray, lid, fit)
            .unwrap()
            .tolerance("lid-size", lid, plus_minus(by))
            .unwrap();
        judged(own, &parts).verdict()
    };
    assert_eq!(stack(Fit::Sliding, 0.04), Verdict::Holds(Basis::Proof));
    assert_eq!(stack(Fit::Sliding, 0.06), Verdict::Fails(Basis::Sampled));
    // the entire range from 0.16 to 0.24 mm misses both fit classes
    assert_eq!(stack(Fit::Snug, 0.04), Verdict::Fails(Basis::Proof));
    assert_eq!(stack(Fit::Loose, 0.04), Verdict::Fails(Basis::Proof));
}

// alignment

#[test]
fn an_axis_stays_near_another_one_or_shows_where_it_leaves() {
    let parts = peg_in_hole(0.5);
    let [block, peg] = &parts;
    let axis = Axis::from(Direction::Z);
    let circle = PartTolerance::position(mm(0.1), Direction::Z).unwrap();
    let stack = |most: f64| {
        GeometricStack::coaxial("peg-axis", (block, axis), (peg, axis), mm(most))
            .unwrap()
            .tolerance("hole-place", block, circle)
            .unwrap()
            .tolerance("peg-place", peg, circle)
            .unwrap()
            // a size moves no axis
            .tolerance("peg-size", peg, plus_minus(0.5))
            .unwrap()
    };
    let report = judged(stack(0.2), &parts);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    close(bound(&report)[1], 0.2);
    let report = judged(stack(0.15), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    // the two go to opposite sides
    let witness = report.witness().unwrap();
    close(witness.length, 0.2);
    let shift = |row: usize| match witness.values[row].1 {
        ToleranceValue::Shift(by) => by,
        _ => panic!("{witness:?}"),
    };
    close((shift(0) - shift(1)).distance_to(Point3::ORIGIN), 0.2);
}

#[test]
fn an_axis_that_leans_leaves_the_other_one_at_its_far_end() {
    let parts = peg_in_hole(0.5);
    let [block, peg] = &parts;
    let axis = Axis::from(Direction::Z);
    let lean = PartTolerance::angular(Direction::X, degrees(1.0)).unwrap();
    let stack = |most: f64| {
        GeometricStack::coaxial("peg-axis", (block, axis), (peg, axis), mm(most))
            .unwrap()
            .tolerance("peg-lean", peg, lean)
            .unwrap()
    };
    // 20 mm times the sine of a degree
    let report = judged(stack(0.3), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let witness = report.witness().unwrap();
    assert!(
        (witness.length.in_mm() - 0.349_048).abs() < 1e-6,
        "{}",
        witness.length
    );
    assert!((witness.place.unwrap().z.in_mm() - 20.0).abs() < 0.01);
    assert_eq!(
        judged(stack(0.36), &parts).verdict(),
        Verdict::Holds(Basis::Proof)
    );
}

#[test]
fn an_axis_without_a_round_face_is_no_axis() {
    let parts = cubes(0.5);
    let [tray, lid] = &parts;
    let axis = Axis::from(Direction::Z);
    let circle = PartTolerance::position(mm(0.1), Direction::Z).unwrap();
    let stack = GeometricStack::coaxial("axis", (tray, axis), (lid, axis), mm(1.0))
        .unwrap()
        .tolerance("lid-place", lid, circle)
        .unwrap();
    let own = answer(&parts, stack);
    assert_eq!(own.verdict, Verdict::NotSupported);
    assert!(own.text.starts_with("[NOT PROVEN]"), "{own}");
    assert!(
        own.text.contains("tray has no round face around the axis"),
        "{own}"
    );
}

#[test]
fn a_step_adds_up_what_runs_along_it() {
    let tray = cube("tray", 0.0);
    let solid = Solid::block(mm(10.0), mm(10.0), mm(11.0), at(20.0, 0.0, 5.5)).unwrap();
    let lid = Part::new("lid", &solid).unwrap();
    let parts = [tray, lid];
    let [tray, lid] = &parts;
    let layers = ManufacturingTolerance::of(PrintEffect::Layers, &Printer::unmeasured());
    let stack = |limits: StackLimits| {
        GeometricStack::step("top-step", tray, lid, Direction::Z, limits)
            .unwrap()
            .tolerance("tray-layers", tray, layers)
            .unwrap()
            .tolerance("lid-layers", lid, layers)
            .unwrap()
            .tolerance(
                "lid-place",
                lid,
                PartTolerance::shift(Direction::Z, mm(0.3), mm(0.0)).unwrap(),
            )
            .unwrap()
    };
    let report = judged(stack(between(0.8, 1.5)), &parts);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof));
    close(report.nominal().unwrap(), 1.0);
    let [low, high] = bound(&report);
    close(low, 0.8);
    close(high, 1.5);
    let report = judged(stack(between(0.8, 1.4)), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    close(report.witness().unwrap().length, 1.5);
}

// what is refused, and what never passes

fn code<T: std::fmt::Debug>(found: Result<T, Fault>) -> FaultCode {
    found.expect_err("it has to be refused").code
}

#[test]
fn a_tolerance_that_is_no_size_is_refused() {
    let bad = FaultCode::BadTolerance;
    for x in [-0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1001.0] {
        assert_eq!(code(PartTolerance::bilateral(mm(x))), bad, "{x}");
        assert_eq!(code(PartTolerance::unilateral(mm(0.1), mm(x))), bad, "{x}");
        assert_eq!(code(PartTolerance::unilateral(mm(x), mm(0.1))), bad, "{x}");
        assert_eq!(code(PartTolerance::hole(mm(x), mm(0.1))), bad, "{x}");
        assert_eq!(code(PartTolerance::shaft(mm(0.1), mm(x))), bad, "{x}");
        assert_eq!(
            code(PartTolerance::shift(Direction::X, mm(x), mm(0.0))),
            bad,
            "{x}"
        );
        assert_eq!(
            code(PartTolerance::position(mm(x), Direction::Z)),
            bad,
            "{x}"
        );
        let axis = Direction::Z;
        assert_eq!(code(PartTolerance::angular(axis, degrees(x))), bad, "{x}");
        let given = ManufacturingTolerance::given(PrintEffect::Hole, mm(0.0), mm(x));
        assert_eq!(code(given), bad, "{x}");
    }
    for x in [f64::NAN, f64::INFINITY] {
        assert_eq!(code(StackLimits::at_least(mm(x))), FaultCode::OutOfReach);
        assert_eq!(
            code(Contributor::new("a", mm(x), plus_minus(0.1))),
            FaultCode::OutOfReach
        );
        assert_eq!(code(length("a", 1.0, 0.1).times(x)), FaultCode::OutOfRange);
    }
    assert_eq!(
        code(StackLimits::between(mm(1.0), mm(0.5))),
        FaultCode::OutOfRange
    );
}

#[test]
fn a_stack_that_says_nothing_is_refused() {
    let parts = cubes(0.5);
    let [tray, lid] = &parts;
    assert_eq!(
        code(ToleranceChain::new("empty", vec![])),
        FaultCode::BadCount
    );
    let twice = vec![length("a", 1.0, 0.1), length("a", 2.0, 0.1)];
    assert_eq!(
        code(ToleranceChain::new("twice", twice)),
        FaultCode::NameTaken
    );
    let lean = PartTolerance::angular(Direction::Z, degrees(1.0)).unwrap();
    let no_arm = Contributor::new("arm", Length::ZERO, lean).unwrap();
    assert_eq!(
        code(ToleranceChain::new("lean", vec![no_arm])),
        FaultCode::BadOptions
    );
    let own = GeometricStack::clearance("self", tray, tray, at_least(0.1));
    assert_eq!(code(own), FaultCode::BadOptions);
    let bare = GeometricStack::clearance("bare", tray, lid, at_least(0.1)).unwrap();
    let design = Design::new(
        &Printer::unmeasured(),
        parts.to_vec(),
        vec![],
        vec![bare.clone().into()],
    );
    assert_eq!(code(design), FaultCode::BadCount);
    assert_eq!(code(bare.samples(10_001, 0)), FaultCode::BadCount);
}

#[test]
fn a_stack_about_a_part_that_is_not_there_is_refused() {
    let parts = cubes(0.5);
    let [tray, lid] = &parts;
    let other = cube("drawer", 50.0);
    let bare = || GeometricStack::clearance("gap", tray, lid, at_least(0.1)).unwrap();
    let own = bare().tolerance("drawer-size", &other, plus_minus(0.1));
    assert_eq!(code(own), FaultCode::UnknownPart);

    let printer = Printer::unmeasured();
    let asked = |rule: Requirement| Design::new(&printer, parts.to_vec(), vec![], vec![rule]);
    let stack = GeometricStack::clearance("gap", tray, &other, at_least(0.1))
        .unwrap()
        .tolerance("tray-size", tray, plus_minus(0.1))
        .unwrap();
    assert_eq!(code(asked(stack.clone().into())), FaultCode::UnknownPart);
    assert_eq!(
        code(ToleranceStack::from(stack).judged(&parts, &printer)),
        FaultCode::UnknownPart
    );
    let chain = ToleranceChain::new("sum", vec![length("a", 1.0, 0.1).of(&other)]).unwrap();
    let chain = ToleranceStack::of_chain(chain, at_least(0.0));
    assert_eq!(code(asked(chain.into())), FaultCode::UnknownPart);
}

#[test]
fn a_design_asks_each_stack_once() {
    let parts = cubes(0.5);
    let printer = Printer::unmeasured();
    let asked = |rules: Vec<Requirement>| Design::new(&printer, parts.to_vec(), vec![], rules);
    let one = || Requirement::from(lid_gap(&parts, at_least(0.1), 0.1));
    assert_eq!(code(asked(vec![one(), one()])), FaultCode::AskedTwice);
    let [tray, lid] = &parts;
    let other = GeometricStack::clearance("other-gap", tray, lid, at_least(0.1))
        .unwrap()
        .tolerance("lid-size", lid, plus_minus(0.1))
        .unwrap();
    asked(vec![one(), other.into()]).unwrap();
}

#[test]
fn a_budget_that_is_used_up_proves_nothing() {
    let parts = cubes(5.0);
    let stack = ToleranceStack::from(lid_gap(&parts, at_least(0.1), 0.1));
    let printer = Printer::unmeasured();
    assert_eq!(
        stack.judged(&parts, &printer).unwrap().verdict(),
        Verdict::Holds(Basis::Proof)
    );
    // the run ends with a fault, so the report is taken out of it on the way
    let mut found = None;
    let run = Budget::new().time(Duration::ZERO).run(|| {
        found = Some(stack.judged(&parts, &printer)?);
        Ok(())
    });
    assert_eq!(code(run), FaultCode::OverBudget);
    let report = found.expect("a report without a proof");
    assert_eq!(report.verdict(), Verdict::NotClear);
    let StackEvidence::NotProven { reason, .. } = report.evidence() else {
        panic!("{report:?}");
    };
    assert!(
        matches!(reason, NotProvenReason::OverBudget(_)),
        "{reason:?}"
    );
    assert_eq!(report.bound(), None);
}

#[test]
fn the_same_stack_gives_the_same_report_every_time() {
    let parts = peg_in_hole(0.5);
    let [block, peg] = &parts;
    let stack = |seed: u32| {
        let place = PartTolerance::position(mm(0.4), Direction::Z).unwrap();
        let lean = PartTolerance::angular(Direction::X, degrees(0.2)).unwrap();
        let own = GeometricStack::clearance("peg-gap", block, peg, at_least(0.01))
            .unwrap()
            .tolerance("peg-place", peg, place)
            .unwrap()
            .tolerance("peg-lean", peg, lean)
            .unwrap()
            .samples(40, seed)
            .unwrap();
        judged(own, &parts)
    };
    let first = stack(1);
    assert_eq!(first.samples().unwrap().random_samples, 40);
    assert_eq!(first, stack(1));
    assert_ne!(first.samples(), None);
}

/// Every combination that is tried lies within what is proven
#[test]
fn no_sample_leaves_the_bound() {
    let parts = peg_in_hole(0.6);
    let [block, peg] = &parts;
    let printer = Printer::unmeasured();
    let effects = PrintEffect::ALL.map(|e| ManufacturingTolerance::of(e, &printer));
    for seed in 0..4 {
        let mut stack = GeometricStack::clearance("peg-gap", block, peg, between(0.25, 0.6))
            .unwrap()
            .samples(60, seed)
            .unwrap()
            .tolerance(
                "peg-lean",
                peg,
                PartTolerance::angular(Direction::Y, degrees(0.3)).unwrap(),
            )
            .unwrap()
            .tolerance(
                "hole-place",
                block,
                PartTolerance::position(mm(0.05), Direction::Z).unwrap(),
            )
            .unwrap();
        for own in effects {
            for part in [block, peg] {
                let name = format!("{}-{}", part.name(), own.effect().as_str());
                stack = stack.tolerance(&name, part, own).unwrap();
            }
        }
        let report = judged(stack, &parts);
        let samples = report.samples().expect("it crosses its limits");
        let [low, high] = bound(&report);
        assert!(
            low <= samples.observed_min,
            "{low} {}",
            samples.observed_min
        );
        assert!(
            samples.observed_max <= high,
            "{} {high}",
            samples.observed_max
        );
        assert!(samples.observed_min < samples.observed_max);
    }
}

#[test]
fn the_name_of_a_stack_ends_the_id_of_its_answer() {
    let chain = ToleranceChain::new("sum", vec![length("a", 1.0, 0.1)]).unwrap();
    let own = answer(&cubes(1.0), ToleranceStack::of_chain(chain, at_least(0.5)));
    assert_eq!(own.id(), "tolerance-stack/sum");
    assert!(matches!(own.detail, Some(Detail::Stack(ref name)) if name.as_str() == "sum"));
}

// what the facets of a curve hide

/// A wall of 1 mm that ends at x = 20, far enough away to leave the other part alone
fn wall() -> Part {
    let solid = Solid::block(mm(1.0), mm(1.0), mm(40.0), at(19.5, 100.0, 0.0)).unwrap();
    Part::new("wall", &solid).unwrap()
}

/// How far a solid of the kernel reaches along x from the wall, asked with these limits and a
/// tolerance that changes nothing
fn reach_of(solid: &kernel::Solid, limits: StackLimits) -> StackReport {
    let parts = [
        wall(),
        Part::new("shape", &Solid::from(solid.clone())).unwrap(),
    ];
    let [wall, shape] = &parts;
    let stack = GeometricStack::step("reach", wall, shape, Direction::X, limits)
        .unwrap()
        .tolerance("shape-size", shape, plus_minus(0.0))
        .unwrap();
    judged(stack, &parts)
}

/// What is left of a solid between two heights in a strip of `wide` around the plane y = 0, on the
/// side of positive x
fn strip(solid: &kernel::Solid, wide: f64, [low, high]: [f64; 2]) -> kernel::Solid {
    let size = kernel::v3(500.0, wide, high - low);
    let corner = kernel::v3(0.1, -0.5 * wide, low);
    let bar = kernel::block(size, kernel::BoxPosition::Corner(corner)).unwrap();
    solid.intersect(&bar).unwrap()
}

/// Turns eight facets around z so that the middle of one is where x is largest
fn turned_to_a_facet(solid: &kernel::Solid) -> kernel::Solid {
    let z = kernel::Axis {
        through: kernel::ORIGIN,
        direction: kernel::Direction::Z,
    };
    solid.moved(kernel::Affine::turn(22.5, z)).unwrap()
}

fn cut_needs_a_curvature_bound(solid: &kernel::Solid) {
    let report = reach_of(solid, between(-500.0, 500.0));
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
    assert!(matches!(
        report.evidence(),
        StackEvidence::NotProven {
            reason: NotProvenReason::UnknownCurve(_),
            ..
        }
    ));
}

/// One flat facet of a cone has no neighbor that would tell how far it bends.
#[test]
fn a_strip_of_a_coarse_cone_requires_a_crossing_bound() {
    let options = kernel::RoundOptions {
        tolerance: kernel::Tolerance::new(10.0, 45.0).unwrap(),
        ..kernel::RoundOptions::default()
    };
    let cone = turned_to_a_facet(&kernel::cone(30.0, 25.0, 10.0, options).unwrap());
    cut_needs_a_curvature_bound(&strip(&cone, 2.0, [-1.0, 11.0]));
}

#[test]
fn a_strip_of_a_coarse_ring_requires_a_crossing_bound() {
    let options = kernel::RingOptions {
        tolerance: kernel::Tolerance::new(10.0, 45.0).unwrap(),
        ..kernel::RingOptions::default()
    };
    let ring = turned_to_a_facet(&kernel::torus(40.0, 5.0, options).unwrap());
    cut_needs_a_curvature_bound(&strip(&ring, 2.0, [1.0, 2.0]));
}

/// An outline with a free curve on its right, which reaches 22.5 mm at y = 0
fn bulge() -> kernel::Profile {
    let mut path = kernel::Path::start(kernel::v2(0.0, -10.0)).unwrap();
    path.line_to(kernel::v2(15.0, -10.0)).unwrap();
    path.cubic_to(
        kernel::v2(25.0, -5.0),
        kernel::v2(25.0, 5.0),
        kernel::v2(15.0, 10.0),
    )
    .unwrap();
    path.line_to(kernel::v2(0.0, 10.0)).unwrap();
    kernel::Profile::new(path.close().unwrap()).unwrap()
}

/// Where a slanted cut ends a round wall, the edge of the true shape is farther up than that of the
/// facets, although the facets of a cylinder are exact along its axis
#[test]
fn a_slanted_cut_through_a_round_wall_counts_how_far_its_edge_moves() {
    let options = kernel::RoundOptions {
        tolerance: kernel::Tolerance::new(10.0, 45.0).unwrap(),
        ..kernel::RoundOptions::default()
    };
    let round = turned_to_a_facet(&kernel::cylinder(10.0, 50.0, options).unwrap());
    // z rises with x, so the true edge ends at z = 30 mm and that of the facets at 29.24 mm
    let up = kernel::Direction::new(kernel::v3(-1.0, 0.0, 1.0)).unwrap();
    let cut = kernel::Plane::facing(kernel::v3(0.0, 0.0, 20.0), up).unwrap();
    let shape = round.halved(cut).unwrap().back.unwrap();
    let parts = [wall(), Part::new("shape", &Solid::from(shape)).unwrap()];
    let [wall, shape] = &parts;
    let verdict = |most: f64| {
        let limits = StackLimits::at_most(mm(most)).unwrap();
        let stack = GeometricStack::step("height", wall, shape, Direction::Z, limits)
            .unwrap()
            .tolerance("shape-size", shape, plus_minus(0.0))
            .unwrap();
        judged(stack, &parts).verdict()
    };
    // the wall ends at z = 20 mm
    assert!(!verdict(9.9).is_holds());
    assert_eq!(verdict(10.01), Verdict::Holds(Basis::Proof));
}

/// The scaled chord bound describes the wall interior. A trimmed edge needs its own bound.
#[test]
fn a_scaled_free_wall_requires_a_crossing_bound() {
    let large = kernel::Affine::scale(10.0, 10.0, 10.0, kernel::ORIGIN);
    let free = kernel::extrude(&bulge(), 1.0, kernel::Tolerance::STANDARD).unwrap();
    let free = strip(&free.moved(large).unwrap(), 0.5, [-1.0, 11.0]);
    cut_needs_a_curvature_bound(&free);
}

#[test]
fn a_strip_of_a_coarse_vase_requires_a_crossing_bound() {
    let coarse = kernel::Tolerance::new(0.2, 45.0).unwrap();
    let vase = kernel::revolve(&bulge(), 360.0, coarse).unwrap();
    let own = strip(&vase, 0.2, [0.4, 0.5]);
    cut_needs_a_curvature_bound(&own);
}

/// A narrow cut can leave a wall with no reliable edge normal even when its chord bound is known.
#[test]
fn slivers_on_free_and_turned_walls_prove_nothing() {
    let profile = bulge();
    let coarse = kernel::Tolerance::new(0.2, 45.0).unwrap();
    let free = kernel::extrude(&profile, 1.0, coarse).unwrap();
    let turned = kernel::revolve(&profile, 360.0, coarse).unwrap();
    for solid in [free, turned] {
        let sliver = strip(&solid, 0.001, [0.4, 0.5]);
        let report = reach_of(&sliver, between(-500.0, 500.0));
        assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
        assert!(
            matches!(
                report.evidence(),
                StackEvidence::NotProven {
                    reason: NotProvenReason::UnknownCurve(_),
                    ..
                }
            ),
            "{report:?}"
        );
        assert!(report.to_string().starts_with("[NOT PROVEN]"));
    }
}

/// A stretch pulls the facets of a wall apart, so what they were made with says nothing any more
#[test]
fn a_face_without_a_known_facet_error_proves_nothing() {
    let wave = kernel::extrude(&bulge(), 10.0, kernel::Tolerance::STANDARD).unwrap();
    let middle = kernel::Plane::facing(kernel::ORIGIN, kernel::Direction::Y).unwrap();
    let wave = wave.stretched(middle, 5.0).unwrap();
    let block = Solid::block(mm(2.0), mm(2.0), mm(5.0), at(30.0, 0.0, 5.0)).unwrap();
    let parts = [
        Part::new("wave", &Solid::from(wave)).unwrap(),
        Part::new("block", &block).unwrap(),
    ];
    let stack = GeometricStack::clearance("gap", &parts[0], &parts[1], at_least(1.0))
        .unwrap()
        .tolerance("block-size", &parts[1], plus_minus(0.1))
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
    let told = report.to_string();
    assert!(told.starts_with("[NOT PROVEN]"), "{told}");
    assert!(told.contains("some facets of wave"), "{told}");
}

/// Nobody can tell what a file was made from, so its triangles are the shape, and the answer says so
#[test]
fn a_mesh_from_a_file_counts_as_its_triangles_and_the_answer_says_so() {
    let told = |peg: Part| {
        let parts = [cube("tray", 0.0), peg];
        let own = answer(&parts, lid_gap(&parts, at_least(0.2), 0.1));
        assert_eq!(own.verdict, Verdict::Holds(Basis::Proof), "{own}");
        own.assumptions.join("\n")
    };
    let round = Solid::cylinder(mm(5.0), mm(10.0), at(15.6, 0.0, 0.0)).unwrap();
    let read = round.kernel().to_mesh().to_solid().unwrap();
    let known = told(Part::new("lid", &round).unwrap());
    assert!(!known.contains("the triangles of"), "{known}");
    let from_file = told(Part::new("lid", &Solid::from(read)).unwrap());
    assert!(
        from_file.contains("the triangles of lid are its exact shape"),
        "{from_file}"
    );
    assert!(!from_file.contains("the triangles of tray"), "{from_file}");
}

// the first layer

fn first_layer(plus: f64, minus: f64) -> ManufacturingTolerance {
    ManufacturingTolerance::given(PrintEffect::FirstLayer, mm(plus), mm(minus)).unwrap()
}

/// A bound is available even when the triangle budget would refuse splitting the first layer.
#[test]
fn a_decisive_bound_needs_no_first_layer_split() {
    let parts = cubes(0.3);
    let [tray, lid] = &parts;
    let step = |limit| {
        GeometricStack::step("side", tray, lid, Direction::X, at_least(limit))
            .unwrap()
            .tolerance("lid-foot", lid, first_layer(0.2, 0.2))
            .unwrap()
    };
    let budget = kernel::Budget {
        triangles: Some(12),
        ..kernel::Budget::default()
    };
    let report = budget.run(|| judged(step(10.0), &parts)).unwrap();
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof), "{report:?}");
    assert!(matches!(report.evidence(), StackEvidence::Proven { .. }));
    assert_eq!(
        budget.run(|| judged(step(10.3), &parts)).unwrap_err(),
        kernel::Limit::Triangles
    );
}

/// What only the lowest 0.2 mm lose leaves the rest of a wall where it was
#[test]
fn a_first_layer_that_stands_back_moves_no_wall_above_it() {
    let parts = cubes(0.3);
    let [tray, lid] = &parts;
    let step = GeometricStack::step("side", tray, lid, Direction::X, at_least(10.2))
        .unwrap()
        .tolerance("lid-foot", lid, first_layer(0.0, 0.2))
        .unwrap();
    let report = judged(step, &parts);
    assert!(!matches!(report.verdict(), Verdict::Fails(_)), "{report:?}");
    if let Some(samples) = report.samples() {
        close(samples.observed_min, 10.3);
        close(samples.observed_max, 10.3);
    }
    let gap = GeometricStack::clearance("gap", tray, lid, between(0.2, 0.4))
        .unwrap()
        .tolerance("lid-foot", lid, first_layer(0.0, 0.2))
        .unwrap();
    let report = judged(gap, &parts);
    assert!(!matches!(report.verdict(), Verdict::Fails(_)), "{report:?}");
    if let Some(samples) = report.samples() {
        close(samples.observed_min, 0.3);
        close(samples.observed_max, 0.3);
    }
}

/// The nearest places can be high up as modeled, and at the bed once the first layer spreads
#[test]
fn a_first_layer_that_spreads_closes_a_gap_below_the_nearest_place() {
    let [tray, _] = cubes(0.3);
    let foot = Solid::block(mm(10.0), mm(10.0), mm(10.0), at(15.3, 0.0, 5.0)).unwrap();
    // a nose at half the height, which alone comes 0.05 mm closer
    let nose = Solid::block(mm(1.0), mm(2.0), mm(2.0), at(10.75, 0.0, 5.0)).unwrap();
    let lid = Part::new("lid", &foot.join(&nose).unwrap()).unwrap();
    let parts = [tray, lid];
    let [tray, lid] = &parts;
    let stack = GeometricStack::clearance("gap", tray, lid, at_least(0.1))
        .unwrap()
        .tolerance("tray-foot", tray, first_layer(0.15, 0.0))
        .unwrap()
        .tolerance("lid-foot", lid, first_layer(0.15, 0.0))
        .unwrap();
    let report = judged(stack, &parts);
    close(report.nominal().unwrap(), 0.25);
    assert_eq!(
        report.verdict(),
        Verdict::Fails(Basis::Sampled),
        "{report:?}"
    );
    let witness = report.witness().unwrap();
    close(witness.length, 0.0);
    assert!(
        witness.place.unwrap().z <= mm(0.2 + 1e-6),
        "{:?}",
        witness.place
    );
}

// what limits mean for a gap

/// A gap is never below zero, so parts that overlap as wanted would fail
#[test]
fn a_clearance_that_would_have_to_be_negative_is_refused() {
    let parts = cubes(-0.1);
    let [tray, lid] = &parts;
    let clearance =
        |limits: StackLimits| GeometricStack::clearance("press", tray, lid, limits).map(drop);
    assert_eq!(code(clearance(Fit::Press.into())), FaultCode::BadOptions);
    let below = StackLimits::at_most(mm(-0.075)).unwrap();
    assert_eq!(code(clearance(below)), FaultCode::BadOptions);
    assert_eq!(code(clearance(between(-0.3, -0.1))), FaultCode::BadOptions);
    assert_eq!(code(clearance(at_least(-0.1))), FaultCode::BadOptions);
    assert_eq!(code(clearance(between(-0.1, 0.2))), FaultCode::BadOptions);
    clearance(Fit::Snug.into()).unwrap();
    let axis = Axis::from(Direction::Z);
    let coaxial = GeometricStack::coaxial("axis", (tray, axis), (lid, axis), mm(-0.1));
    assert_eq!(code(coaxial), FaultCode::BadOptions);
}

// what each tolerance adds

/// A move beside the gap takes nothing from it, but can make it longer
#[test]
fn a_tolerance_that_only_widens_a_gap_has_a_share_of_it() {
    let parts = cubes(0.5);
    let [tray, lid] = &parts;
    let aside = PartTolerance::shift(Direction::Y, mm(15.0), mm(15.0)).unwrap();
    let stack = GeometricStack::clearance("gap", tray, lid, StackLimits::at_most(mm(1.0)).unwrap())
        .unwrap()
        .tolerance("lid-y", lid, aside)
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let [low, high] = bound(&report);
    close(low, 0.5);
    assert!(high > mm(14.0), "{high}");
    let share = &report.shares()[0];
    close(share.least, 0.0);
    assert!(share.most > mm(14.0), "{share:?}");
    assert!((share.share - 1.0).abs() < 1e-9, "{share:?}");
    assert!(report.statistics().unwrap().sigma > mm(1.0));
}

/// A surface that moves out by 0.5 mm keeps a sharp corner round. Planes that move out as far meet
/// farther away, and the answer says which of the two is proven
#[test]
fn the_answer_says_that_a_size_is_about_each_point_of_a_surface() {
    let tray = cube("tray", 0.0);
    let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), at(16.0, 11.0, 16.0)).unwrap();
    let parts = [tray, Part::new("lid", &solid).unwrap()];
    let [tray, lid] = &parts;
    let stack = |by: PartTolerance| {
        GeometricStack::clearance("corner", tray, lid, at_least(0.6))
            .unwrap()
            .tolerance("lid-size", lid, by)
            .unwrap()
    };
    let report = judged(stack(plus_minus(0.5)), &parts);
    close(report.nominal().unwrap(), 3.0_f64.sqrt());
    close(bound(&report)[0], 3.0_f64.sqrt() - 0.5);
    let told = answer(&parts, stack(plus_minus(0.5)))
        .assumptions
        .join("\n");
    assert!(told.contains("sharp corner"), "{told}");
    // a move has no such question
    let shift = PartTolerance::shift(Direction::X, mm(0.1), mm(0.1)).unwrap();
    let told = answer(&parts, stack(shift)).assumptions.join("\n");
    assert!(!told.contains("sharp corner"), "{told}");
}

/// Where parts meet as modeled and a surface stands back, only the most that is left is known. Such a
/// combination was still tried
#[test]
fn a_combination_that_meets_counts_among_those_that_were_tried() {
    let parts = cubes(0.1);
    let [tray, lid] = &parts;
    let stack = |least: f64| {
        GeometricStack::clearance("gap", tray, lid, at_least(least))
            .unwrap()
            .tolerance(
                "lid-place",
                lid,
                PartTolerance::shift(Direction::X, mm(0.3), mm(0.3)).unwrap(),
            )
            .unwrap()
            .tolerance("lid-size", lid, plus_minus(0.05))
            .unwrap()
            .samples(10, 0)
            .unwrap()
    };
    let report = judged(stack(0.05), &parts);
    assert_eq!(report.verdict(), Verdict::Fails(Basis::Sampled));
    let samples = report.samples().unwrap();
    assert_eq!((samples.corners_checked, samples.random_samples), (4, 10));
    let witness = report.witness().unwrap();
    assert!(
        witness.length >= samples.observed_min && witness.length <= samples.observed_max,
        "{report:?}"
    );
}

/// A minus runs a length backward and leaves its tolerance as it is. To count one backward turns both
#[test]
fn only_a_length_that_counts_backward_turns_its_tolerance_around() {
    let by = PartTolerance::unilateral(mm(0.2), mm(0.0)).unwrap();
    let range = |own: Contributor| {
        let chain = ToleranceChain::new("sum", vec![own]).unwrap();
        bound(&chain.judged(at_least(-20.0), &Printer::unmeasured()))
    };
    let [low, high] = range(Contributor::new("tab", mm(-10.0), by).unwrap());
    near(low, -10.0);
    near(high, -9.8);
    let taken = Contributor::new("tab", mm(10.0), by).unwrap();
    let [low, high] = range(taken.times(-1.0).unwrap());
    near(low, -10.2);
    near(high, -10.0);
}

#[test]
fn snug_clearance_fails_with_a_witness_for_each_collision() {
    let printer = Printer::unmeasured()
        .with_gap(Fit::Press, mm(-0.4))
        .unwrap()
        .with_gap(Fit::Snug, mm(0.05))
        .unwrap()
        .with_gap(Fit::Sliding, mm(0.2))
        .unwrap();
    for (gap, shift) in [(0.10, 0.50), (-0.40, 0.0), (0.05, 0.20)] {
        let parts = cubes(gap);
        let [tray, lid] = &parts;
        let stack = GeometricStack::clearance("snug", tray, lid, Fit::Snug)
            .unwrap()
            .tolerance(
                "lid-place",
                lid,
                PartTolerance::shift(Direction::X, mm(shift), mm(shift)).unwrap(),
            )
            .unwrap()
            .samples(0, 0)
            .unwrap();
        let report = ToleranceStack::from(stack)
            .judged(&parts, &printer)
            .unwrap();
        assert_eq!(
            report.verdict(),
            Verdict::Fails(Basis::Sampled),
            "{gap}, {shift}: {report:?}"
        );
        let witness = report.witness().expect("a collision witness");
        assert!(witness.place.is_some());
        if shift != 0.0 {
            assert!(matches!(witness.values[0].1, ToleranceValue::Shift(by) if by.x == mm(-shift)));
        }
    }
}

#[test]
fn nearly_touching_blocks_do_not_falsely_fail_clearance() {
    let parts = cubes(8e-6);
    let stack = GeometricStack::clearance("near-gap", &parts[0], &parts[1], at_least(5e-6))
        .unwrap()
        .tolerance("lid-size", &parts[1], plus_minus(0.0))
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
}

#[test]
fn a_sample_inside_the_meeting_band_can_still_have_a_gap() {
    let parts = cubes(16e-6);
    let [tray, lid] = &parts;
    let stack = GeometricStack::clearance("near-gap", tray, lid, between(5e-6, 1e-3))
        .unwrap()
        .tolerance(
            "lid-place",
            lid,
            PartTolerance::shift(Direction::X, mm(8e-6), mm(8e-6)).unwrap(),
        )
        .unwrap()
        // This sideways move makes the global upper bound loose, and the samples settle
        // whether there is a witness. The blocks still face each other at every corner.
        .tolerance(
            "lid-side",
            lid,
            PartTolerance::shift(Direction::Y, mm(1.0), mm(1.0)).unwrap(),
        )
        .unwrap()
        .samples(0, 0)
        .unwrap();
    let report = judged(stack, &parts);
    assert_eq!(report.verdict(), Verdict::NotClear, "{report:?}");
    assert_eq!(report.samples().unwrap().corners_checked, 4);
}

fn cylinder_cap_parts(cut_at: f64, block_low_y: f64) -> [Part; 2] {
    let round = kernel::cylinder(10.0, 10.0, kernel::RoundOptions::default()).unwrap();
    let plane = kernel::Plane::facing(kernel::v3(cut_at, 0.0, 0.0), kernel::Direction::X).unwrap();
    let cap = round.halved(plane).unwrap().front.unwrap();
    let block = Solid::block(
        mm(10.0),
        mm(10.0),
        mm(10.0),
        at(9.995, block_low_y + 5.0, 5.0),
    )
    .unwrap();
    [
        Part::new("cap", &Solid::from(cap)).unwrap(),
        Part::new("block", &block).unwrap(),
    ]
}

#[test]
fn a_grazing_cylinder_cut_cannot_prove_clearance() {
    let stack = |parts: &[Part; 2]| {
        let [cap, block] = parts;
        GeometricStack::clearance("cap-gap", cap, block, at_least(0.01))
            .unwrap()
            .tolerance(
                "block-y",
                block,
                PartTolerance::shift(Direction::Y, mm(0.01), mm(0.01)).unwrap(),
            )
            .unwrap()
    };
    let grazing = cylinder_cap_parts(9.995, 0.25);
    let report = judged(stack(&grazing), &grazing);
    assert!(!report.verdict().is_holds(), "{report:?}");

    let transverse = cylinder_cap_parts(2.0, 11.0);
    let report = judged(stack(&transverse), &transverse);
    assert_eq!(report.verdict(), Verdict::Holds(Basis::Proof), "{report:?}");
}

#[test]
fn a_grazing_cylinder_cut_cannot_prove_a_step_past_its_true_edge() {
    let parts = cylinder_cap_parts(9.995, 0.25);
    let [cap, block] = &parts;
    let stack = GeometricStack::step("cap-step", cap, block, Direction::Y, at_least(10.0))
        .unwrap()
        .tolerance(
            "block-y",
            block,
            PartTolerance::shift(Direction::Y, mm(0.01), mm(0.01)).unwrap(),
        )
        .unwrap();
    let report = judged(stack, &parts);
    assert!(!report.verdict().is_holds(), "{report:?}");
}
