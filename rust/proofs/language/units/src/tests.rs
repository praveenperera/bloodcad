//! What the real checker and interpreter say to every case that this crate knows

use crate::places::{PAIRS, Place, SINGLES, place, product};
use crate::rules::types;
use crate::{calls, model, orders, table};

/// The values that steps print, or the codes of what is wrong with them
fn said(items: &str, steps: &str) -> Vec<String> {
    said_with(items, steps, &[])
}

fn said_with(items: &str, steps: &str, sizes: &[(&str, &str)]) -> Vec<String> {
    let answer = model::answer(items, steps, sizes);
    if answer.errors.is_empty() {
        return answer.values;
    }
    let codes = answer.errors.iter();
    codes.map(|error| error.code_text().to_string()).collect()
}

/// Compares the answer to each line of steps
fn all_say(cases: &[(&str, &str)]) {
    for (step, wanted) in cases {
        assert_eq!(said("", &format!("dbg({step})")), [*wanted], "{step}");
    }
}

#[test]
fn the_checker_takes_the_pairs_of_the_rules_and_no_others() {
    let found = table::compare(PAIRS, SINGLES);
    assert_eq!(found.differences, [""; 0]);
    let count = |of: fn(&(usize, usize)) -> usize| found.counts.values().map(of).sum::<usize>();
    assert_eq!((count(|c| c.0), count(|c| c.1)), (2994, 14970));
}

/// A comparison that no difference reaches would say nothing
#[test]
fn a_wrong_rule_does_not_agree_with_the_checker() {
    const WRONG: &[Place] = &[place("a % b", product)];
    let found = table::compare(WRONG, &[]);
    assert!(found.differences.len() > 700, "{}", found.differences.len());
}

#[test]
fn no_call_takes_values_that_could_change_places_without_a_name() {
    let all = bloodcad_lang::calls(None);
    let found = calls::swaps(all.iter().map(|call| call.signature.as_str()));
    assert_eq!(found.taken, [""; 0]);
    assert_eq!(found.unclear, [""; 0]);
    assert!(found.refused >= 67, "{}", found.refused);
}

#[test]
fn a_bare_zero_takes_the_unit_beside_it() {
    all_say(&[
        ("0 < 1K", "true"),
        ("[0, 5K].sum()", "5K"),
        ("0 * 5mm + 1mm", "1mm"),
        ("max(0, 5deg)", "5deg"),
        ("pow(0, 0)", "1"),
        ("if true { 0 } else { 5mm }", "0mm"),
        ("(5mm, 5mm) - (0, 5mm)", "(5mm, 0mm)"),
        ("0.0 == 0mm", "missing_unit"),
        ("0C", "unknown_unit"),
        ("5mm / 0", "not_finite"),
        ("0 / 0", "not_finite"),
        ("5mm % 0", "not_finite"),
    ]);
    assert_eq!(said("", "let x = 0\ndbg(x == 0mm)"), ["missing_unit"]);
    let items =
        "/// A\ninput t: Temperature = 293K in 0..=400K\n/// B\ninput l: Length = 0 in -5mm..=0\n";
    assert_eq!(said(items, "dbg((t, l))"), ["(293K, 0mm)"]);
    assert_eq!(
        said_with(items, "dbg((t, l))", &[("t", "0")]),
        ["(0K, 0mm)"]
    );
    let wrong = "/// A\ninput l: Length = 0 in 0K..=5mm\n";
    assert_eq!(said(wrong, "dbg(l)"), ["unit_mismatch"]);
}

/// The count of kilograms or of grams per cm3 is too large for an `f64`, and its text is still read
#[test]
fn the_largest_values_are_read_as_they_are_shown() {
    for (ty, value, shown) in [
        ("Mass", "1e306t", "1e309kg"),
        ("Density", "1e300t / 1mm3", "1e309g/cm3"),
        ("Length", "1e305m", "1e308mm"),
    ] {
        assert_eq!(said("", &format!("dbg({value})")), [shown]);
        assert_eq!(said("", &format!("dbg({shown} == {value})")), ["true"]);
        let items = format!("/// A\ninput m: {ty} = {value} in {value}..={value}\n");
        assert_eq!(said_with(&items, "dbg(m)", &[("m", shown)]), [shown]);
        assert_eq!(said(&items, "dbg(m)"), [shown]);
    }
}

#[test]
fn no_step_gives_an_infinite_or_undefined_number() {
    let cases = [
        "b + b",
        "-b - b",
        "b * -2",
        "b / 0.1",
        "b.squared()",
        "b.cubed()",
        "[b, b].sum()",
        "b.hypot(b)",
        "1mm / 1e-320",
        "(b, 0mm) + (b, 0mm)",
        "(b, 0mm) - (-b, 0mm)",
        "(b, 0mm) * 2",
        "(0mm, 0mm) / 0",
        "(b, b).distance_to((-b, -b))",
        "(0mm, 0mm, 0mm) + X * b + X * b",
        "(b, b, b).distance_to((-b, -b, -b))",
        "exp(1000)",
        "ln(0)",
        "ln(-1)",
        "pow(-1, 0.5)",
        "pow(10, 400)",
        "(-1mm2).sqrt()",
        "asin(2)",
        "acos(-1.1)",
        "tan(90deg)",
        "5.div(0)",
        "5 % 0",
    ];
    for case in cases {
        let found = said("", &format!("let b = 1.7e308mm\ndbg(b > 0)\ndbg({case})"));
        assert_eq!(found, ["not_finite"], "{case}");
    }
}

#[test]
fn whole_numbers_stay_within_53_bits() {
    all_say(&[
        ("9007199254740992 - 0", "9007199254740992"),
        ("(-9007199254740992).abs()", "9007199254740992"),
        ("(-9007199254740992).div(-1)", "9007199254740992"),
        ("9007199254740992 + 1", "whole_too_large"),
        ("9007199254740993", "bad_number"),
        ("-9007199254740992 - 1", "whole_too_large"),
        ("3037000500 * 3037000500", "whole_too_large"),
        ("9.1e15.round()", "whole_too_large"),
        ("[9007199254740992, 1].sum()", "whole_too_large"),
    ]);
    let items = "/// A\ninput n: Int = 3 in 0..=9007199254740992\n";
    let with = |n| said_with(items, "dbg(n)", &[("n", n)]);
    assert_eq!(with("9007199254740992"), ["9007199254740992"]);
    assert_eq!(with("9007199254740993"), ["size_out_of_range"]);
}

#[test]
fn brackets_decide_only_past_a_power_of_twelve() {
    let twelve = "let a = (1mm3 * 1mm3) * (1mm3 * 1mm3)";
    assert_eq!(
        said("", &format!("{twelve}\ndbg(a * 1mm / 1mm)")),
        ["unit_mismatch"]
    );
    assert_eq!(
        said("", &format!("{twelve}\ndbg(a * (1mm / 1mm))")),
        ["1 mm^12"]
    );
}

#[test]
fn two_lengths_do_not_change_places_without_a_word() {
    let of = "fn tube(at: Point2, inner: Option<Length>, outer: Length) -> Text { \"{inner.or(0mm)} {outer}\" }";
    assert_eq!(
        said(of, "dbg(tube((0mm, 0mm), 3mm, 5mm))"),
        ["unnamed_argument"]
    );
    let of = "fn tube(name: Text, wall: Number, count: Int) -> Text { \"{wall} {count}\" }";
    assert_eq!(said(of, "dbg(tube(\"a\", 2, 3))"), ["unnamed_argument"]);
    // a bare zero could be either one
    let of = "fn gap(name: Text, gap: Option<Length>, count: Int) -> Text { \"{count}\" }";
    assert_eq!(said(of, "dbg(gap(\"a\", 0))"), ["unnamed_argument"]);
    let of = "struct Tube { name: Text, inner: Option<Length>, outer: Length }";
    assert_eq!(said(of, "dbg(Tube(\"a\", 3mm, 5mm))"), ["unnamed_argument"]);
}

/// The rule for names, on calls that are made up. The checker of before the cure swaps 14 of them
#[test]
fn no_order_of_values_gives_another_call_without_a_word() {
    let found = orders::look(3000, 1);
    assert_eq!(found.swapped, [""; 0]);
    assert_eq!(found.wrong, [""; 0]);
    assert_eq!(found.strict, [""; 0]);
    assert!(found.taken > 500, "{}", found.taken);
    assert!(found.refused > 5000, "{}", found.refused);
}

#[test]
fn the_step_for_a_screw_asks_for_names() {
    let of = "fn step(a: Length, b: Length) -> DrillHead { .Counterbore(a, b) }";
    assert_eq!(said(of, "dbg(1)"), ["unnamed_argument"]);
}

/// The ends of a range, its default, a size of the caller and a literal are read alike
#[test]
fn the_end_of_a_range_is_in_it_in_every_unit() {
    let given = |ty: &str, range: &str, value: &str| {
        let items = format!("/// A\ninput l: {ty} = {range}\n");
        said_with(&items, "dbg(l)", &[("l", value)])
    };
    for (ty, unit, one, same) in [
        ("Length", "mm", "3in", "76.2mm"),
        ("Length", "mm", "1.005m", "1005mm"),
        ("Length", "mm", "12in", "1ft"),
        ("Length", "mm", "3ft", "0.9144m"),
        ("Mass", "kg", "2.1kg", "0.0021t"),
        ("Angle", "deg", "0.1turn", "36deg"),
        ("Time", "s", "1.1h", "66min"),
        ("Density", "g/cm3", "0.7g/cm3", "700kg/m3"),
    ] {
        for (end, value) in [(one, same), (same, one)] {
            let zero = format!("0{unit}");
            let shown = said("", &format!("dbg({end})"));
            // as the upper end, as the lower one, and as the default with both
            for range in [
                format!("{zero} in {zero}..={end}"),
                format!("{end} * 2 in {end}..={end} * 3"),
                format!("{value} in {end}..={end}"),
            ] {
                assert_eq!(given(ty, &range, value), shown, "{range} with {value}");
            }
            assert_eq!(said("", &format!("dbg({end} == {value})")), ["true"]);
        }
    }
    let outside = given("Length", "1mm in 1mm..=3in", "76.20000000000002mm");
    assert_eq!(outside, ["size_out_of_range"]);
}

#[test]
fn a_zero_has_no_sign() {
    all_say(&[
        ("atan2(-0.0mm, -1mm)", "180deg"),
        ("atan2(0mm * -1, -1mm)", "180deg"),
        // the sine of a full turn is not quite 0, and the sine of nothing is
        ("atan2(-sin(0deg) * 1mm, -1mm)", "180deg"),
        ("atan2(max(-5mm, -0.0mm), -1mm)", "180deg"),
        ("atan2(Some(-0.0mm).or(1mm), -1mm)", "180deg"),
    ]);
    let items = "/// A\ninput l: Length = -0.0mm in -0.0mm..=5mm\n";
    let turn = "dbg((l, atan2(l, -1mm)))";
    assert_eq!(said(items, turn), ["(0mm, 180deg)"]);
    for given in ["-0mm", "-0", "-1e-400in"] {
        let found = said_with(items, turn, &[("l", given)]);
        assert_eq!(found, ["(0mm, 180deg)"], "{given}");
    }
}

#[test]
fn a_rest_is_smaller_than_its_divisor() {
    all_say(&[
        ("(-1e-20mm) % 3mm < 3mm", "true"),
        ("(-1e-20) % 1 == 0", "true"),
        ("(-1e-20deg) % 360deg", "0deg"),
        ("(-4mm) % 3mm", "2mm"),
        ("(-4) % 3", "2"),
    ]);
}

/// The ends of `clamp` have no names, so the wrong order has to be told
#[test]
fn the_ends_of_a_clamp_do_not_change_places_without_a_word() {
    all_say(&[
        ("clamp(7mm, 0mm, 5mm)", "5mm"),
        ("clamp(7mm, 5mm, 0mm)", "nothing_between"),
        ("7.clamp(5, 0)", "nothing_between"),
        ("clamp(7mm, 5mm, 5mm)", "5mm"),
    ]);
}

/// A new type has to come into the rules
#[test]
fn the_rules_know_every_type_with_a_name() {
    let known: Vec<&str> = types().iter().map(|(name, _)| *name).collect();
    for name in bloodcad_units::Dimension::names() {
        assert!(known.contains(&name), "{name}");
    }
}
