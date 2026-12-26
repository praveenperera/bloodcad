//! Tips of a report about parts that print better another way up

use feruscad::{Basis, Evidence};

use std::time::Duration;

use feruscad::{
    Angle, Area, Axis, Budget, Design, Direction, Exceptions, FaultCode, Loop, Move, Note, Part,
    Point2, Point3, Printer, Relief, Report, Solid, Subject, Verdict, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A block from the corner with the lowest coordinates
fn block(size: [f64; 3], corner: [f64; 3]) -> Solid {
    let ([x, y, z], [left, front, low]) = (size, corner);
    let middle = at(left + x / 2.0, front + y / 2.0, low + z / 2.0);
    Solid::block(mm(x), mm(y), mm(z), middle).unwrap()
}

/// A block with its middle over the origin that starts at z = 0
fn stick(x: f64, y: f64, z: f64) -> Solid {
    Solid::block(mm(x), mm(y), mm(z), at(0.0, 0.0, z / 2.0)).unwrap()
}

fn turn(angle: Angle, around: Direction) -> Move {
    Move::turn(angle, Axis::from(around))
}

/// A top of 60 x 40 mm on four legs
fn table() -> Solid {
    let mut all = vec![block([60.0, 40.0, 4.0], [0.0, 0.0, 30.0])];
    for x in [3.0, 51.0] {
        all.extend([2.0, 32.0].map(|y| block([6.0, 6.0, 31.0], [x, y, 0.0])));
    }
    Solid::join_all(&all).unwrap()
}

fn verified(printer: &Printer, parts: Vec<Part>) -> (Report, bool) {
    let design = Design::new(printer, parts, vec![], vec![]).unwrap();
    match design.verify(&Exceptions::none()) {
        Ok(good) => (good.report().clone(), true),
        Err(refused) => (refused.report, false),
    }
}

/// The notes about parts, which are the tips
fn tips(report: &Report) -> Vec<&Note> {
    report.notes.iter().filter(|n| n.part.is_some()).collect()
}

/// What the design is told about one part
fn told(printer: &Printer, part: Part) -> Option<String> {
    let (report, _) = verified(printer, vec![part]);
    let tips = tips(&report);
    assert!(tips.len() < 2, "{tips:?}");
    tips.first().map(|n| n.text.clone())
}

fn part(solid: &Solid) -> Part {
    Part::new("part", solid).unwrap()
}

/// Does what a tip says, read from its text
fn following(tip: &str) -> (Move, String) {
    if let Some(gain) = tip.strip_prefix("without `print` it ") {
        return (Move::shift(Point3::ORIGIN), gain.into());
    }
    let (code, gain) = tip
        .strip_prefix("with `print: ")
        .and_then(|rest| rest.split_once("` it "))
        .unwrap();
    let mut all = Move::shift(Point3::ORIGIN);
    for word in code.split("turn(").skip(1) {
        let (angle, rest) = word.split_once("deg, around: ").unwrap();
        let around = match &rest[..1] {
            "X" => Direction::X,
            "Y" => Direction::Y,
            "Z" => Direction::Z,
            other => panic!("no axis {other} in {tip}"),
        };
        all = all.then(turn(degrees(angle.parse().unwrap()), around));
    }
    (all, gain.into())
}

/// The turns that a table is told that was modeled turned by `map` and prints on its legs
#[track_caller]
fn table_tip(map: Move, back: Move) -> String {
    let model = table().moved(map).unwrap();
    let printer = Printer::unmeasured();
    let tip = told(&printer, part(&model).with_print(back).unwrap()).unwrap();
    let (print, gain) = following(&tip);
    assert_eq!(gain, "needs no support, instead of support for 67680 mm3");

    let again = part(&model).with_print(print).unwrap();
    let (report, is_good) = verified(&printer, vec![again]);
    assert!(is_good && tips(&report).is_empty(), "{report}");
    let mut open = report.answers.iter().filter(|a| a.is_warning);
    assert!(open.next().is_none(), "{report}");
    tip.split("` it ").next().unwrap().into()
}

#[test]
fn a_table_is_told_to_print_on_its_top() {
    let still = Move::shift(Point3::ORIGIN);
    let x = |angle| turn(degrees(angle), Direction::X);
    let y = |angle| turn(degrees(angle), Direction::Y);
    assert_eq!(
        table_tip(still, still),
        "with `print: turn(180deg, around: X)"
    );
    assert_eq!(
        table_tip(x(90.0), x(-90.0)),
        "with `print: turn(90deg, around: X)"
    );
    assert_eq!(
        table_tip(y(90.0), y(-90.0)),
        "with `print: turn(90deg, around: Y)"
    );
    assert_eq!(
        table_tip(y(-30.0), y(30.0)),
        "with `print: turn(-150deg, around: Y)"
    );
    assert_eq!(table_tip(x(180.0), x(180.0)), "without `print");
}

#[test]
fn a_table_that_was_modeled_askew_is_told_two_turns() {
    let (x, y, z) = (Direction::X, Direction::Y, Direction::Z);
    for [first, second] in [[(40.0, x), (70.0, y)], [(33.3, y), (12.3, z)]] {
        let there = |(angle, around)| turn(degrees(angle), around);
        let back = |(angle, around): (f64, _)| turn(degrees(-angle), around);
        let tip = table_tip(
            there(first).then(there(second)),
            back(second).then(back(first)),
        );
        assert!(tip.contains("around: X).then(turn("), "{tip}");
        assert!(tip.ends_with("around: Y))"), "{tip}");
    }
}

#[test]
fn a_tip_says_what_is_better() {
    let printer = Printer::unmeasured();
    // 300 mm fit the bed only lying down, from corner to corner
    let tall = stick(10.0, 10.0, 300.0);
    let tip = told(&printer, part(&tall)).unwrap();
    let (print, gain) = following(&tip);
    assert_eq!(gain, "fits the bed");
    let (_, is_good) = verified(&printer, vec![part(&tall).with_print(print).unwrap()]);
    assert!(is_good);

    let needle = told(&printer, part(&stick(2.0, 6.0, 100.0))).unwrap();
    assert!(
        needle.ends_with("it stands until it leans by 71.6 degrees, instead of 1.1"),
        "{needle}"
    );
    assert_eq!(told(&printer, part(&stick(20.0, 20.0, 20.0))), None);
}

#[test]
fn a_tip_changes_no_answer_and_not_whether_a_design_passes() {
    let printer = Printer::unmeasured();
    let cube = || Part::new("cube", &block([20.0; 3], [100.0, 0.0, 0.0])).unwrap();
    let with = |table: Part| verified(&printer, vec![cube(), table]);
    let (report, is_good) = with(Part::new("table", &table()).unwrap());
    let said = tips(&report);
    assert_eq!(said.len(), 1);
    assert_eq!(said[0].part.as_ref().unwrap().as_str(), "table");
    assert_eq!(
        said[0].text,
        "with `print: turn(180deg, around: X)` it needs no support, instead of support for 67680 mm3"
    );
    assert!(is_good);
    assert_eq!(report.answers.iter().filter(|a| a.is_warning).count(), 1);
    assert!(report.to_string().contains("note table: with `print: "));

    let flipped = Part::new("table", &table()).unwrap();
    let flipped = flipped.with_print(turn(degrees(180.0), Direction::X));
    let (report, is_good) = with(flipped.unwrap());
    assert!(is_good && tips(&report).is_empty(), "{report}");
}

#[test]
fn a_design_that_fails_still_fails_beside_a_tip() {
    let (report, is_good) = verified(
        &Printer::unmeasured(),
        vec![part(&stick(10.0, 10.0, 300.0))],
    );
    assert!(!is_good);
    assert_eq!(tips(&report).len(), 1);
    let bed = report.answers.iter().find(|a| a.subject == Subject::Bed);
    assert_eq!(bed.unwrap().verdict, Verdict::Fails(Basis::Bounded));
}

#[test]
fn a_part_that_only_just_fits_stays_on_the_bed() {
    // a square top of the size of the bed on four legs, modeled askew
    let mut all = vec![block([256.0, 256.0, 4.0], [-128.0, -128.0, 30.0])];
    for x in [-103.0, 97.0] {
        all.extend([-103.0, 97.0].map(|y| block([6.0, 6.0, 31.0], [x, y, 0.0])));
    }
    let (x, y, z) = (Direction::X, Direction::Y, Direction::Z);
    let map = turn(degrees(20.0), x)
        .then(turn(degrees(-25.0), y))
        .then(turn(degrees(17.0), z));
    let back = turn(degrees(-17.0), z)
        .then(turn(degrees(25.0), y))
        .then(turn(degrees(-20.0), x));
    let model = Solid::join_all(&all).unwrap().moved(map).unwrap();
    let printer = Printer::unmeasured();
    let tip = told(&printer, part(&model).with_print(back).unwrap()).unwrap();
    assert!(tip.contains("deg, around: Z)"), "{tip}");
    let again = part(&model).with_print(following(&tip).0).unwrap();
    let (report, _) = verified(&printer, vec![again]);
    let bed = report.answers.iter().find(|a| a.subject == Subject::Bed);
    assert_eq!(
        bed.unwrap().verdict,
        Verdict::Holds(Basis::Bounded),
        "{report}"
    );
    let mut overhang = report.answers.iter();
    assert!(!overhang.any(|a| a.subject == Subject::Overhang && a.is_warning));
}

#[test]
fn a_part_that_fits_across_the_bed_is_told_that_turn_alone() {
    let long = stick(300.0, 10.0, 10.0);
    let printer = Printer::unmeasured();
    let tip = told(&printer, part(&long)).unwrap();
    let (print, gain) = following(&tip);
    assert_eq!(gain, "fits the bed");
    assert!(tip.ends_with("deg, around: Z)` it fits the bed"), "{tip}");
    assert_eq!(tip.matches("turn(").count(), 1);
    let (_, is_good) = verified(&printer, vec![part(&long).with_print(print).unwrap()]);
    assert!(is_good);
}

#[test]
fn a_tip_counts_the_contact_that_a_relief_leaves() {
    let printer = Printer::unmeasured();
    let relieved = |s: &Solid| part(s).with_relief(Relief::By(mm(0.15))).unwrap();
    // 1.7 x 4.9 mm are left of its largest side, too little as well
    assert_eq!(told(&printer, relieved(&stick(1.0, 2.0, 5.2))), None);
    // 9.7 x 1.7 mm are left on the largest side of this one, and 9.7 x 0.7 mm where it stands
    let strip = relieved(&stick(1.0, 10.0, 2.0));
    let tip = told(&printer, strip.clone()).unwrap();
    let (print, gain) = following(&tip);
    assert_eq!(gain, "has 16.5 mm2 on the bed, instead of 6.8");
    let (report, _) = verified(&printer, vec![strip.with_print(print).unwrap()]);
    let mut contact = report
        .answers
        .iter()
        .filter(|a| a.subject == Subject::Contact);
    let measured = contact.next().unwrap().measured.unwrap().value;
    assert!((measured - 9.7 * 1.7).abs() < 1e-6, "{measured}");
}

#[test]
fn a_way_without_room_for_the_relief_is_no_tip() {
    let printer = Printer::unmeasured();
    // a fin of 0.25 mm at the edge of the top would be too narrow for the relief on the bed
    let fin = block([0.25, 5.0, 4.0], [30.0, 39.0, 30.0]);
    let narrow = table().join(&fin).unwrap();
    let on_its_top = "with `print: turn(180deg, around: X)`";
    let tip = told(&printer, part(&narrow)).unwrap();
    assert!(tip.starts_with(on_its_top), "{tip}");
    let relief = Relief::By(mm(0.15));
    let narrow = part(&narrow).with_relief(relief).unwrap();
    let turned = narrow
        .clone()
        .with_print(turn(degrees(180.0), Direction::X));
    let (_, is_good) = verified(&printer, vec![turned.unwrap()]);
    assert!(!is_good);
    let tip = told(&printer, narrow);
    assert!(!tip.is_some_and(|t| t.starts_with(on_its_top)));
    // with room for it, the relief changes nothing
    let wide = part(&table()).with_relief(relief).unwrap();
    assert!(told(&printer, wide).unwrap().starts_with(on_its_top));
}

#[test]
fn the_plates_turn_a_part_by_a_quarter_without_a_tip() {
    let oblong = Printer::parse(
        r#"{"format": "kit-printer", "version": 1, "bed_mm": {"width": 250, "depth": 210, "height": 250}}"#,
    )
    .unwrap();
    // a plate of 200 x 230 mm with a ledge of 20 mm²
    let plate = block([200.0, 228.0, 10.0], [0.0; 3]);
    let plate = plate
        .join(&block([10.0, 230.0, 4.0], [0.0, 0.0, 6.0]))
        .unwrap();
    assert_eq!(told(&oblong, part(&plate)), None);
    // at a spot of its own it never turns, and sticks out
    let fixed = part(&plate).with_spot(1, (mm(-100.0), mm(-115.0))).unwrap();
    assert_eq!(
        told(&oblong, fixed).as_deref(),
        Some("with `print: turn(90deg, around: Z)` it fits the bed")
    );
    // a table of that size is told what it gains, and the plates turn it there too
    let table = block([200.0, 230.0, 4.0], [0.0, 0.0, 20.0]);
    let table = table
        .join(&block([60.0, 60.0, 21.0], [70.0, 85.0, 0.0]))
        .unwrap();
    let tip = told(&oblong, part(&table)).unwrap();
    assert!(
        tip.starts_with("with `print: turn(180deg, around: X)` it needs no support, instead of "),
        "{tip}"
    );
}

#[test]
fn a_part_at_the_limit_of_its_contact_holds_on_wherever_it_was_modeled() {
    for by in (0..7).map(|i| f64::from(i) / 10.0) {
        // 2 x 5 mm is just enough, and turning the part saves little
        let top = block([8.0, 8.0, 8.0], [-4.0 + by, -4.0 + by, 0.5]);
        let foot = block([2.0, 5.0, 1.0], [-1.0 + by, -2.5 + by, 0.0]);
        let foot = part(&top.join(&foot).unwrap());
        assert_eq!(told(&Printer::unmeasured(), foot), None, "moved by {by}");
    }
}

/// A wall with a roof-shaped bar along it, whose lowest edge is 12 mm long and has sides of 45
/// degrees
fn edge_in_the_air(high: f64) -> Solid {
    let corners = [(0.0, 0.0), (5.0, 5.0), (5.0, 8.0), (-5.0, 8.0), (-5.0, 5.0)];
    let corners = corners.map(|(x, y)| Point2::new(mm(x), mm(high + y)));
    let bar = Loop::polygon(&corners).unwrap().extrude(mm(12.0)).unwrap();
    // from along z to along x
    let map = turn(degrees(90.0), Direction::X)
        .then(turn(degrees(90.0), Direction::Z))
        .then(Move::shift(at(-6.0, 0.0, 0.0)));
    let wall = block([12.0, 12.0, 30.0], [-6.0, 4.0, 0.0]);
    bar.moved(map).unwrap().join(&wall).unwrap()
}

const NO_STARTS: &str = "starts nothing in the air, instead of at 1 place";

#[test]
fn a_part_that_starts_in_the_air_is_told_how_it_does_not() {
    let (printer, bar) = (Printer::unmeasured(), edge_in_the_air(10.3));
    let tip = told(&printer, part(&bar)).unwrap();
    let (print, gain) = following(&tip);
    assert_eq!(gain, NO_STARTS);
    let (report, _) = verified(&printer, vec![part(&bar).with_print(print).unwrap()]);
    let mut starts = report.answers.iter();
    assert!(!starts.any(|a| a.subject == Subject::MidAir && a.is_warning));
    // a model that allows the place needs no tip
    assert_eq!(
        told(&printer, part(&bar).with_most_mid_air(1).unwrap()),
        None
    );
}

#[test]
fn a_tip_names_what_decided_and_no_number_twice() {
    for deep in [0.01, 0.05] {
        // a ledge on the back of the wall needs a trace of support, which decides nothing
        let ledge = block([12.0, 1.0, 5.0], [-6.0, 15.0 + deep, 10.0]);
        let bar = edge_in_the_air(10.3).join(&ledge).unwrap();
        let tip = told(&Printer::unmeasured(), part(&bar)).unwrap();
        assert!(tip.contains(NO_STARTS), "{tip}");
        assert!(!tip.contains("support for 0 mm3, instead of 0"), "{tip}");
    }
}

#[test]
fn a_printer_with_thinner_layers_sees_lower_starts() {
    let bar = edge_in_the_air(0.15);
    let with_layer = |height: &str| {
        let first = format!(r#""first_layer": {{"height_mm": {height}}}"#);
        Printer::parse(&format!(
            r#"{{"format": "kit-printer", "version": 1, {first}}}"#
        ))
    };
    let thin = told(&with_layer("0.1").unwrap(), part(&bar)).unwrap();
    assert!(thin.ends_with(NO_STARTS), "{thin}");
    assert_eq!(told(&with_layer("0.3").unwrap(), part(&bar)), None);
    assert_eq!(told(&Printer::unmeasured(), part(&bar)), None);
}

#[test]
fn a_part_with_a_failure_that_no_turn_helps_gets_no_tip() {
    // too large for the bed in every way
    let slab = stick(400.0, 400.0, 10.0);
    let (report, is_good) = verified(&Printer::unmeasured(), vec![part(&slab)]);
    assert!(!is_good && tips(&report).is_empty(), "{report}");
}

#[test]
fn a_check_whose_time_is_over_gives_no_report_and_no_tip() {
    let design = Design::new(&Printer::unmeasured(), vec![part(&table())], vec![], vec![]);
    let design = design.unwrap();
    let late = Budget::new().time(Duration::ZERO);
    let mut inside = None;
    let ended = late.run(|| {
        inside = Some(design.verify(&Exceptions::none()));
        Ok(())
    });
    assert_eq!(ended.unwrap_err().code, FaultCode::OverBudget);
    // what a caller keeps from inside is refused, and says nothing about a better way up
    let refused = inside.unwrap().unwrap_err();
    assert!(tips(&refused.report).is_empty(), "{}", refused.report);
    let [only] = &refused.report.answers[..] else {
        panic!("{}", refused.report);
    };
    assert_eq!(
        (only.subject, only.verdict),
        (Subject::Bodies, Verdict::NotClear)
    );
    assert_eq!(only.evidence(), Evidence::None);
    assert!(!only.verdict.is_holds());
    assert!(!only.holds_with(Evidence::Sampled));
    assert!(!only.is_proven());
}

#[test]
fn a_tip_with_relief_never_recommends_a_stepped_or_sheared_way_that_fails_contact() {
    let printer = Printer::unmeasured();

    // stepped bottom: two 2.5x5 feet at z in [0, 0.05] straddling the center (25 mm2 total),
    // bridged at z in [0.02, 0.05] to a 5x5 column at z in [0.02, 3.5] (25 mm2 at z = 0.1), with a
    // 2x2 cap on top. Upside down it has 4 mm2 (< 20 mm2); flipped onto the stepped bottom it
    // stands solidly, yet relief cuts away the feet and leaves 0 mm2
    let stepped = Solid::join_all(&[
        block([2.5, 5.0, 0.05], [-10.0, -2.5, 0.0]),
        block([2.5, 5.0, 0.05], [7.5, -2.5, 0.0]),
        block([16.0, 5.0, 0.03], [-8.0, -2.5, 0.02]),
        block([5.0, 5.0, 3.48], [-2.5, -2.5, 0.02]),
        block([2.0, 2.0, 0.6], [-1.0, -1.0, 3.4]),
    ])
    .unwrap();
    // without relief the stepped bottom has 25 mm2 and stands, so the tip recommends flipping
    let without_relief = part(&stepped)
        .with_print(turn(degrees(180.0), Direction::X))
        .unwrap()
        .with_least_contact(Area::mm2(20.0))
        .unwrap();
    assert!(told(&printer, without_relief.clone()).is_some());
    // with relief, the stepped bottom leaves 0 mm2 and must not be recommended
    let stepped_part = without_relief.with_relief(Relief::By(mm(0.15))).unwrap();
    assert_eq!(told(&printer, stepped_part), None);

    // 1.0 x 12.0 mm rib sheared 60 degrees along +X: raw contact is 12 mm2, outline area is 12 mm2,
    // kept area is 10.71 mm2 (> 10 mm2), but real relief cut leaves 9.24 mm2 (< 10 mm2)
    let shift = 0.2 * 3.0_f64.sqrt();
    let corners = [
        (0.0, 0.0),
        (1.0, 0.0),
        (1.0 + shift, 0.2),
        (0.7, 0.55),
        (0.5, 0.7),
        (0.15, 0.45),
        (shift, 0.2),
    ]
    .map(|(x, y)| Point2::new(mm(x), mm(y)));
    let sheared = Loop::polygon(&corners)
        .unwrap()
        .extrude(mm(12.0))
        .unwrap()
        .moved(turn(degrees(90.0), Direction::X))
        .unwrap();
    let sheared_without_relief = part(&sheared)
        .with_print(turn(degrees(180.0), Direction::X))
        .unwrap();
    assert!(told(&printer, sheared_without_relief.clone()).is_some());
    let sheared_part = sheared_without_relief
        .with_relief(Relief::By(mm(0.05)))
        .unwrap();
    assert_eq!(told(&printer, sheared_part), None);
}
