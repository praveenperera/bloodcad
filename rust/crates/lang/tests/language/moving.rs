//! Parts that move, and parts that go together one after the other

use feruscad::{Answer, Exceptions, Verdict};
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

/// A crank that turns around z on its base, a post in its way at 25.719 degrees, and a carriage that slides along x until a wall at 30 mm
const MACHINE: &str = "
    let base = part(\"base\", box(width: 120mm, depth: 60mm, height: 4mm, center: (30mm, 0mm, -3mm))?)?
    let crank = part(\"crank\", box(width: 20mm, depth: 4mm, height: 4mm, center: (10mm, 0mm, 2mm))?)?
    let post = part(\"post\", box(width: 4mm, depth: 4mm, height: 8mm, center: (10mm, 10mm, 3mm))?)?
    let carriage = part(\"carriage\", box(width: 20mm, depth: 10mm, height: 6mm, center: (0mm, -20mm, 3mm))?)?
    let wall = part(\"wall\", box(width: 4mm, depth: 10mm, height: 6mm, center: (42mm, -20mm, 3mm))?)?
    let parts = [base, crank, post, carriage, wall]
";

/// A box, a block inside of it and its lid
const ENCLOSURE: &str = "
    let room = box(width: 36mm, depth: 36mm, height: 19mm, center: (0mm, 0mm, 11.5mm))?
    let base = part(\"base\", box(width: 40mm, depth: 40mm, height: 20mm, center: (0mm, 0mm, 10mm))?.cut(room)?)?
    let inner = part(\"inner\", box(width: 35mm, depth: 35mm, height: 10mm, center: (0mm, 0mm, 7mm))?)?
    let lid = part(\"lid\", box(width: 40mm, depth: 40mm, height: 3mm, center: (0mm, 0mm, 21.5mm))?)?
    let parts = [base, inner, lid]
";

fn model(parts: &str, rules: &str) -> String {
    format!(
        "//! An example\n\nfn build() -> Result<Design> {{{parts}    design(parts, requirements: [{rules}])\n}}\n"
    )
}

/// The answers to the requirements of a model
#[track_caller]
fn answers(parts: &str, rules: &str) -> Vec<Answer> {
    let source = Source::new("example.fcad", model(parts, rules));
    let outcome = run_with(&source, &[]);
    let told: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    let design = outcome
        .design
        .unwrap_or_else(|| panic!("{}", told.join("\n")));
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    let is_asked =
        |own: &Answer| ["motion", "rest", "play", "assembly-order"].contains(&own.subject.as_str());
    report.answers.into_iter().filter(is_asked).collect()
}

#[track_caller]
fn answer(parts: &str, rule: &str) -> Answer {
    let mut all = answers(parts, rule);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

/// That two parts meet with the drive at this place. A proof stops up to a hundredth of a mm before two parts touch
#[track_caller]
fn assert_drive(answer: &Answer, unit: &str, wanted: f64) {
    let text = &answer.text;
    let (_, rest) = text.split_once("the drive is at ").expect(text);
    let (number, _) = rest.split_once(unit).expect(text);
    let found: f64 = number.parse().expect(text);
    let off = if wanted > 1000.0 { 0.02 } else { 0.005 };
    assert!((found - wanted).abs() < off, "{found} is not {wanted}");
}

#[track_caller]
fn refusal(parts: &str, rule: &str) -> String {
    let source = Source::new("example.fcad", model(parts, rule));
    let outcome = run_with(&source, &[]);
    let found = errors(&outcome);
    assert!(!found.is_empty(), "it is refused");
    found[0].render(&source)
}

fn crank_to(end: &str) -> String {
    format!(
        "motion(0deg, {end})?.with_part(crank, [turn_around(Z)])?.with_fixed(post)?.with_part(base)?.keeps_clear(0.5mm)?"
    )
}

#[test]
fn a_crank_turns_until_it_meets_a_post() {
    let free = answer(MACHINE, &crank_to("20deg"));
    assert!(matches!(free.verdict, Verdict::Holds(_)), "{free}");
    assert_eq!(free.id(), "motion:base+crank+post");
    let hit = answer(MACHINE, &crank_to("90deg"));
    assert!(matches!(hit.verdict, Verdict::Fails(_)), "{hit}");
    // the corner at (12, 8) is atan(8 / 12) away, less asin(2 / 14.422) for half the width of the crank
    assert!(hit.text.contains("crank and post meet"), "{hit}");
    assert_drive(&hit, "deg", 25.719);
}

#[test]
fn a_carriage_slides_until_it_meets_a_wall() {
    let slide = |end: &str| {
        format!(
            "motion(0mm, {end})?.with_moving(carriage, [pushed_slide(X)])?.with_fixed(wall)?.keeps_clear(0.5mm)?"
        )
    };
    let free = answer(MACHINE, &slide("29mm"));
    assert!(matches!(free.verdict, Verdict::Holds(_)), "{free}");
    let hit = answer(MACHINE, &slide("50mm"));
    assert!(matches!(hit.verdict, Verdict::Fails(_)), "{hit}");
    assert!(hit.text.contains("carriage and wall meet"), "{hit}");
    assert_drive(&hit, "mm", 30.0);
}

#[test]
fn a_part_follows_its_drive_by_a_ratio_or_a_pitch() {
    // 30 mm are 15 turns of a screw with 2 mm for each, and half of 60 mm
    for rule in [
        "motion(0deg, 7200deg)?.with_part(carriage, [slide_along(X, per_turn: 2mm)])?.with_part(wall)?.keeps_clear(0mm)?",
        "motion(0mm, 100mm)?.with_part(carriage, [pushed_slide(X, ratio: 0.5)])?.with_part(wall)?.keeps_clear(0mm)?",
    ] {
        let hit = answer(MACHINE, rule);
        assert!(matches!(hit.verdict, Verdict::Fails(_)), "{hit}");
        if rule.contains("deg") {
            assert_drive(&hit, "deg", 5400.0);
        } else {
            assert_drive(&hit, "mm", 60.0);
        }
    }
    // half as fast the other way around, and one turn for each 36 mm
    for rule in [
        "motion(0deg, -90deg)?.with_part(crank, [turn_around(Z, ratio: -0.5)])?.with_part(post)?.keeps_clear(0mm)?",
        "motion(0mm, 9mm)?.with_part(crank, [pushed_turn(Z, per_turn: 36mm)])?.with_part(post)?.keeps_clear(0mm)?",
    ] {
        let hit = answer(MACHINE, rule);
        assert!(matches!(hit.verdict, Verdict::Fails(_)), "{hit}");
        if rule.contains("deg") {
            assert_drive(&hit, "deg", -51.438);
        } else {
            assert_drive(&hit, "mm", 2.572);
        }
    }
}

#[test]
fn a_part_lies_on_another_one_all_the_way() {
    let sled = "
    let table = part(\"table\", box(width: 100mm, depth: 30mm, height: 4mm, center: (0mm, 0mm, -2mm))?)?
    let sled = part(\"sled\", box(width: 10mm, depth: 10mm, height: 4mm, center: (-40mm, 0mm, 2.2mm))?)?
    let parts = [table, sled]
    let slides = motion(0mm, 80mm)?.with_part(sled, [pushed_slide(X)])?.with_part(table)?
";
    let rests = answer(
        sled,
        "slides.stays_down(held: [table], ways: [way_up(\"standing\", up: Z)], climb: 0.05mm)?",
    );
    assert!(matches!(rests.verdict, Verdict::Holds(_)), "{rests}");
    assert_eq!(rests.id(), "rest:table+sled/standing");
    let rests = answer(sled, "slides.skips_rest(\"it hangs on a string\")?");
    assert!(rests.is_warning, "{rests}");
    let touching = "slides.with_touching(sled, \"table\")?.keeps_clear(0.2mm)?";
    let clear = answer(sled, touching);
    assert!(matches!(clear.verdict, Verdict::Holds(_)), "{clear}");
}

#[test]
fn parts_that_are_joined_move_alike_and_a_bought_one_is_named() {
    let pushed = "
    let screw = not_in_design(\"screw\", cylinder(radius: 2mm, height: 9mm, at: (0mm, -20mm, 2mm))?)
    let moves = [pushed_slide(X)]
    let all = motion(0mm, 20mm)?.with_moving(carriage, moves)?.with_moving(screw, moves)?.with_fixed(wall)?
";
    let clear = answer(
        &format!("{MACHINE}{pushed}"),
        "all.with_joined(carriage, \"screw\")?.keeps_clear(1mm)?",
    );
    assert!(matches!(clear.verdict, Verdict::Holds(_)), "{clear}");
    assert!(
        clear
            .text
            .contains("In the motion and not in the design: screw"),
        "{clear}"
    );
}

#[test]
fn a_part_slides_out_or_stops() {
    let rule = |rule: &str| answer(ENCLOSURE, rule);
    let held = rule("inner.stops_at(8.1mm, along: Z)?");
    assert!(matches!(held.verdict, Verdict::Holds(_)), "{held}");
    assert_eq!(held.id(), "play:inner/+z/at-most");
    let shut = rule("inner.slides_free(Z)?");
    assert!(matches!(shut.verdict, Verdict::Fails(_)), "{shut}");
    assert!(shut.text.contains("until it meets lid"), "{shut}");
    let open = rule("inner.slides_free(Z, without: [lid])?");
    assert!(matches!(open.verdict, Verdict::Holds(_)), "{open}");
    let both = rule("inner.slides_free(Z, together_with: [lid])?");
    assert!(matches!(both.verdict, Verdict::Holds(_)), "{both}");
    let at_least = rule("part_play(inner, along: Z, at_least: 5mm)?");
    assert!(matches!(at_least.verdict, Verdict::Holds(_)), "{at_least}");
    let free = rule("part_play(lid, around: Z)?");
    assert!(matches!(free.verdict, Verdict::Holds(_)), "{free}");
    let turned = rule("inner.stops_at(10deg, around: Z)?");
    assert!(matches!(turned.verdict, Verdict::Holds(_)), "{turned}");
    let sides = answers(ENCLOSURE, "part_play(inner, along: X, locked: 0.6mm)?");
    assert_eq!(sides.len(), 2);
    assert!(sides.iter().all(|own| own.verdict.is_holds()));
}

#[test]
fn a_play_that_makes_no_sense_is_refused() {
    for (rule, text) in [
        ("part_play(inner)?", "a call says which"),
        (
            "part_play(inner, along: Z, around: Z)?",
            "a call says which",
        ),
        (
            "part_play(inner, along: Z, at_most: 1mm, locked: 1mm)?",
            "it takes one of",
        ),
        ("inner.stops_at(1deg, along: Z)?", "a length and no angle"),
        ("inner.stops_at(1mm, around: Z)?", "an angle and no length"),
    ] {
        let told = refusal(ENCLOSURE, rule);
        assert!(
            told.contains("error[bad_options]") && told.contains(text),
            "{told}"
        );
    }
}

#[test]
fn an_enclosure_goes_together_in_one_order_and_not_in_the_other() {
    let order = |first: &str, second: &str| {
        format!(
            "assembly_order(base: [base], steps: [insert_step({first}, -Z, 40mm)?, insert_step({second}, -Z, 40mm)?])?"
        )
    };
    let right = answer(ENCLOSURE, &order("inner", "lid"));
    assert!(matches!(right.verdict, Verdict::Holds(_)), "{right}");
    assert_eq!(right.id(), "assembly-order:base+inner+lid");
    let wrong = answer(ENCLOSURE, &order("lid", "inner"));
    assert!(matches!(wrong.verdict, Verdict::Fails(_)), "{wrong}");
    assert!(
        wrong
            .text
            .contains("step 2 does not work: inner goes toward -z and meets lid"),
        "{wrong}"
    );
    let told = refusal(ENCLOSURE, "assembly_order(base: [base], steps: [])?");
    assert!(told.contains("error[bad_count]"), "{told}");
}

#[test]
fn a_motion_or_an_order_that_gets_lost_ends_the_run() {
    for (parts, line, what) in [
        (
            MACHINE,
            crank_to("20deg"),
            "lacks the requirement on a motion",
        ),
        (
            ENCLOSURE,
            "assembly_order(base: [base], steps: [insert_step(lid, -Z, 9mm)?])?".into(),
            "lacks the assembly order",
        ),
        (
            ENCLOSURE,
            "lid.slides_free(Z)?".into(),
            "lacks the requirement on `lid`",
        ),
    ] {
        let parts = format!("{parts}    let rules = [{line}, volume_at_most(base, 999cm3)?]\n");
        let told = refusal(&parts, "rules[1]");
        assert!(
            told.contains("lost_requirement") && told.contains(what),
            "{told}"
        );
    }
}

#[test]
fn a_drive_that_is_both_or_neither_is_no_motion() {
    for lines in [
        "dbg(motion(0deg, 5mm)?)",
        "dbg(motion(1mm, 2mm)?.with_moving(part(\"a\", box(width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?)?, [turn_around(Z)])?)",
    ] {
        let source = Source::new("example.fcad", around(lines));
        assert!(!errors(&run_with(&source, &[])).is_empty(), "{lines}");
    }
    let lines =
        "let own = part(\"a\", box(width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?)?
dbg(motion(0deg, 90deg)?.with_part(own, [turn_around(Z)])?)
dbg(turn_around(Z, ratio: 2))
dbg(pushed_slide(-X))
dbg(way_up(\"lying\", up: Y))
dbg(own.insert_step(-Z, 5mm)?)
dbg(not_in_design(\"screw\", box(width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?))";
    let shown = printed(lines);
    assert_eq!(shown.len(), 6);
    assert!(
        shown[0].contains("Motion(from 0deg to 90deg, parts: a)"),
        "{}",
        shown[0]
    );
    assert!(
        shown[4].contains("InsertStep(a, -Z by 5mm)"),
        "{}",
        shown[4]
    );
}
