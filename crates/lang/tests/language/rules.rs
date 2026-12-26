//! Rules between inputs: which ones can be written, and that no size which breaks one gets as far as the model

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};

use feruscad::Printer;
use feruscad_lang::diagnostic::{Code, Diagnostic};
use feruscad_lang::source::Source;
use feruscad_lang::{
    BuildOutcome, Checked, Job, Limits, Outcome, check_only, check_sizes, format, run,
};

use crate::model::{errors, run_with};

/// A tube with these lines behind its inputs. All of its inputs are in use
fn tube(lines: &str) -> String {
    format!(
        "//! A tube

enum Style {{ Plain, Ribbed }}

/// Outside
input diameter: Length = 20mm in 1mm..=90mm
/// Of the tube
input wall: Length = 2mm in 0.5mm..=40mm
/// Along the tube
input count: Int = 3 in 0..=9
/// Of the thread
input lean: Angle = 30deg in 0deg..=90deg
/// Whether it has one
input lid: Bool = true
/// Of the outside
input style: Style = .Plain
/// On the outside
input label: Text = \"A\" in 0..=9

{lines}

fn build() -> Result<Design> {{
    dbg(\"the model runs\")
    dbg((wall, count, lean, lid, style, label))
    design(parts: [part(\"tube\", cylinder(radius: diameter / 2, height: 9mm, at: (0mm, 0mm, 0mm))?)?])
}}
"
    )
}

fn source(lines: &str) -> Source {
    Source::new("tube.fcad", tube(lines))
}

fn of(lines: &str, sizes: &[&str]) -> (Source, Outcome) {
    let source = source(lines);
    let outcome = run_with(&source, sizes);
    (source, outcome)
}

/// The only problem of a tube that is only checked
#[track_caller]
fn refusal(lines: &str) -> (Source, Diagnostic) {
    let source = source(lines);
    let Checked {
        problems,
        rules,
        inputs,
        ..
    } = check_only(&source);
    let [problem] = problems.as_slice() else {
        panic!("{lines} has the problems {problems:#?}");
    };
    assert!(problem.is_error() && rules.is_empty() && inputs.is_empty());
    (source.clone(), problem.clone())
}

#[test]
fn sizes_that_keep_to_a_rule_are_built() {
    let lines = "require diameter > 2 * wall, \"the walls leave no hole\"";
    for sizes in [&[][..], &["diameter=5mm"], &["wall=4mm", "diameter=9mm"]] {
        let (source, outcome) = of(lines, sizes);
        let told = outcome.checked.problems.iter();
        let told: Vec<_> = told.map(|own| own.render(&source)).collect();
        assert!(told.is_empty(), "{told:#?}");
        assert!(outcome.design.is_some() && outcome.violations.is_empty());
        assert!(matches!(outcome.result(), BuildOutcome::Design(d) if d.parts().len() == 1));
        assert!(outcome.log[0].1.contains("the model runs"));
    }
}

#[test]
fn a_broken_rule_tells_the_condition_the_sizes_and_the_place() {
    let lines = "require diameter > 2 * wall, \"the walls leave no hole\"";
    let (source, outcome) = of(lines, &["wall=1cm", "count=5"]);
    let [problem] = outcome.checked.problems.as_slice() else {
        panic!("{:#?}", outcome.checked.problems);
    };
    assert_eq!(
        problem.render(&source),
        "error[broken_rule]: these sizes break the rule `diameter > 2 * wall`: the walls leave no hole
  --> tube.fcad:20:9
  20 | require diameter > 2 * wall, \"the walls leave no hole\"
     |         ^^^^^^^^^^^^^^^^^^^
  found: diameter=20mm, wall=10mm
  hint: change `diameter` or `wall`, or the rule in the model
"
    );
    let [violation] = outcome.violations.as_slice() else {
        panic!("{:#?}", outcome.violations);
    };
    assert_eq!(violation.rule, outcome.checked.rules[0]);
    assert!(matches!(outcome.result(), BuildOutcome::BrokenRules([broken]) if broken == violation));
    let value = |name: &str, value: &str| (name.to_string(), value.to_string());
    assert_eq!(
        violation.values,
        [value("diameter", "20mm"), value("wall", "10mm")]
    );
    let json = problem.to_json(&source).to_string();
    for part in [
        r#""code":"broken_rule""#,
        r#""source":"diameter > 2 * wall""#,
        r#""found":"diameter=20mm, wall=10mm""#,
    ] {
        assert!(json.contains(part), "{json}");
    }
}

#[test]
fn nothing_of_the_model_runs_when_a_rule_is_broken() {
    // the value at the outermost level divides by zero, and the loop would use up every step that a run has
    let source = Source::new(
        "share.fcad",
        "/// How many
input count: Int = 3 in 0..=9
/// The letters
input font: Font = \"letters.ttf\"

require count > 0

let share = 9mm / count

fn build() -> Result<Design> {
    dbg(\"the model runs\")
    let sum = for i in 0..9000000 with sum = 0mm { sum + share }
    let sign = font.draw(\"A\", size: sum)?
    design(parts: [part(\"sign\", sign.extrude(2mm)?)?])
}
",
    );
    let files = AtomicUsize::new(0);
    let read = |_: feruscad_lang::FileName<'_>| {
        files.fetch_add(1, Ordering::Relaxed);
        Err(io::Error::other("no such file"))
    };
    let run_at = |count: &str| {
        run(&Job {
            source: &source,
            sizes: &[("count".into(), count.into())],
            printer: Printer::unmeasured(),
            limits: Limits::default(),
            read: &read,
        })
    };
    let outcome = run_at("0");
    let codes: Vec<_> = errors(&outcome).iter().map(|own| own.code).collect();
    assert_eq!(codes, [Code::BrokenRule], "{:#?}", outcome.checked.problems);
    assert!(outcome.design.is_none() && outcome.log.is_empty());
    assert_eq!(files.load(Ordering::Relaxed), 0, "a file was read");
    // sizes that go together get further, so this looked at something
    let missing = run_at("1");
    assert!(
        matches!(missing.result(), BuildOutcome::Incomplete(problems)
            if problems.iter().any(|problem| problem.code == Code::MissingFile))
    );
    let codes: Vec<_> = errors(&missing).iter().map(|own| own.code).collect();
    assert_eq!(codes, [Code::MissingFile]);
    assert_eq!(files.load(Ordering::Relaxed), 1);
}

#[test]
fn every_broken_rule_is_told_at_once() {
    let lines = "require diameter > 2 * wall
require count > 0, \"a tube has threads\"
require lean < 80deg";
    let (_, outcome) = of(lines, &["wall=10mm", "count=0"]);
    let broken = outcome.violations.iter();
    let broken: Vec<_> = broken.map(|own| own.rule.text.as_str()).collect();
    assert_eq!(broken, ["diameter > 2 * wall", "count > 0"]);
    assert_eq!(errors(&outcome).len(), 2);
}

#[test]
fn a_wrong_size_is_told_before_any_rule() {
    let lines = "require diameter > 2 * wall";
    let (_, outcome) = of(lines, &["wall=39mm", "count=many"]);
    let codes: Vec<_> = errors(&outcome).iter().map(|own| own.code).collect();
    assert_eq!(codes, [Code::UnreadableSize]);
    assert!(outcome.violations.is_empty());
}

#[test]
fn a_rule_can_compare_everything_that_a_caller_writes() {
    for (rule, bad) in [
        ("require lean <= 45deg || !lid", "lean=60deg"),
        ("require lean.sin() * diameter >= 5mm", "diameter=9mm"),
        ("require diameter * wall < 1cm2", "wall=6mm"),
        ("require count % 2 == 1", "count=4"),
        ("require div(count, 2) <= 2", "count=6"),
        (
            "require style != .Ribbed || wall > 2mm, \"ribs are cut into it\"",
            "style=Ribbed",
        ),
        ("require style != Style.Ribbed", "style=Ribbed"),
        ("require label != \"B\"", "label=B"),
        ("require label.len() < 3", "label=ABC"),
        ("require lid", "lid=false"),
        ("require max(wall, 4mm) == 4mm", "wall=5mm"),
        ("require (diameter - 18mm).abs() < 1cm", "diameter=5mm"),
        ("require (diameter / count) >= 5mm", "count=5"),
        (
            "require wall.clamp(low: 1mm, high: 3mm) == wall",
            "wall=4mm",
        ),
        ("require round(diameter / 1mm) < 50", "diameter=60mm"),
        ("require -wall < 0mm && wall < 3mm", "wall=4mm"),
        ("require hypot(diameter, wall) < 30mm", "diameter=40mm"),
    ] {
        let (source, good) = of(rule, &[]);
        let told = good.checked.problems.iter();
        let told: Vec<_> = told.map(|own| own.render(&source)).collect();
        assert!(told.is_empty(), "{rule}\n{}", told.join("\n"));
        let (_, outcome) = of(rule, &[bad]);
        assert_eq!(outcome.violations.len(), 1, "{rule} with {bad}");
        assert!(outcome.log.is_empty() && outcome.design.is_none());
    }
}

#[test]
fn a_rule_has_only_what_is_known_before_the_model_runs() {
    let items = "let inner = diameter - 2 * wall
fn fits(size: Length) -> Bool { size > 1mm }
fn min(a: Length, b: Length) -> Length { a }
struct Pair { a: Length, b: Length }
";
    let used = "fn all() -> Length { let pair = Pair(a: 1mm, b: 2mm)
 if fits(1mm) { min(a: inner, b: pair.a + pair.b) } else { 1mm } }";
    for (rule, place, what) in [
        ("inner > 1mm", "inner", "the `let` `inner`"),
        ("wall > 1mm && inner > 1mm", "inner", "the `let` `inner`"),
        ("fits(wall)", "fits", "`fits(..)`"),
        ("wall.fits()", "fits", "`fits(..)`"),
        ("min(wall, 1mm) > 0mm", "min", "`min(..)`"),
        ("printer.nozzle < wall", "printer.nozzle", "a field"),
        ("printer == wall", "printer", "`printer`"),
        ("GROUND == wall", "GROUND", "`GROUND`"),
        (
            "box(wall, depth: wall, height: wall, center: (0mm, 0mm, 0mm))?.volume() > 1cm3",
            "box",
            "`box(..)`",
        ),
        (
            "wall > cylinder(radius: wall, height: 9mm, at: (0mm, 0mm, 0mm))",
            "cylinder",
            "`cylinder(..)`",
        ),
        ("ensure(wall > 1mm, \"thin\")", "ensure", "`ensure(..)`"),
        ("dbg(wall) > 1mm", "dbg", "`dbg(..)`"),
        ("wall.dbg() > 1mm", "dbg", "`dbg(..)`"),
        ("[wall].len() > 0", "[wall]", "a list"),
        ("(wall, wall).x > 0mm", "(wall, wall).x", "a field"),
        ("{ wall > 1mm }", "{ wall > 1mm }", "a block"),
        (
            "label == \"{count}\"",
            "\"{count}\"",
            "a text with values inside",
        ),
        (
            "if lid { wall > 1mm } else { true }",
            "if lid { wall > 1mm } else { true }",
            "an `if`",
        ),
        (
            "match style { .Plain => true, .Ribbed => false }",
            "match style { .Plain => true, .Ribbed => false }",
            "a `match`",
        ),
    ] {
        let lines = format!("{items}{used}\nrequire {rule}");
        let source = source(&lines);
        let problems = check_only(&source).problems;
        let [problem] = problems.as_slice() else {
            panic!("{rule} has the problems {problems:#?}");
        };
        assert_eq!(problem.code, Code::BadRule, "{rule}: {}", problem.message);
        assert_eq!(source.slice(problem.span), place, "{rule}");
        let message = format!("a rule is known before the model runs, and cannot have {what}");
        assert_eq!(problem.message, message);
        assert!(problem.hint.is_some());
    }
}

#[test]
fn a_file_has_no_size_that_a_rule_could_read() {
    let lines = "/// The letters\ninput font: Font = \"a.ttf\"\nrequire font == label";
    let source = source(lines);
    let problems = check_only(&source).problems;
    let bad = problems.iter().find(|own| own.is_error()).expect("a file");
    assert_eq!((bad.code, source.slice(bad.span)), (Code::BadRule, "font"));
}

#[test]
fn a_rule_is_a_condition_with_units_that_fit() {
    for (rule, code, place) in [
        ("diameter", Code::TypeMismatch, "diameter"),
        ("diameter - wall", Code::TypeMismatch, "diameter - wall"),
        ("count", Code::TypeMismatch, "count"),
        ("diameter > 2", Code::MissingUnit, "2"),
        ("diameter > lean", Code::UnitMismatch, "diameter > lean"),
        (
            "diameter * wall > 5mm",
            Code::UnitMismatch,
            "diameter * wall > 5mm",
        ),
        ("lid > true", Code::TypeMismatch, "lid > true"),
        ("diametre > 2mm", Code::UnknownName, "diametre"),
        ("mni(wall, 1mm) > 0mm", Code::UnknownCall, "mni"),
        ("wall && lid", Code::TypeMismatch, "wall"),
        ("2mm > 1mm", Code::BadRule, "2mm > 1mm"),
        ("true", Code::BadRule, "true"),
    ] {
        let (source, problem) = refusal(&format!("require {rule}"));
        assert_eq!(problem.code, code, "{rule}: {}", problem.message);
        assert_eq!(source.slice(problem.span), place, "{rule}");
        assert_eq!(
            problem.hint.is_some(),
            code != Code::TypeMismatch || rule == "lid > true",
            "{rule}"
        );
    }
}

#[test]
fn the_defaults_keep_to_the_rules() {
    let (source, problem) = refusal("require diameter > 20 * wall, \"it has to be thin\"");
    assert_eq!(
        problem.render(&source),
        "error[bad_rule]: the defaults break the rule `diameter > 20 * wall`: it has to be thin
  --> tube.fcad:20:9
  20 | require diameter > 20 * wall, \"it has to be thin\"
     |         ^^^^^^^^^^^^^^^^^^^^
  found: diameter=20mm, wall=2mm
  hint: change the default of `diameter` or `wall`, or the rule
"
    );
    // other sizes do not make up for that
    let outcome = run_with(&source, &["diameter=90mm"]);
    assert_eq!(errors(&outcome)[0].code, Code::BadRule);
    assert!(outcome.design.is_none() && outcome.log.is_empty());
}

#[test]
fn a_rule_without_an_answer_is_a_mistake_in_the_model() {
    let (source, outcome) = of("require diameter / count > 1mm", &["count=0"]);
    let [problem] = outcome.checked.problems.as_slice() else {
        panic!("{:#?}", outcome.checked.problems);
    };
    assert_eq!(problem.code, Code::NotFinite);
    let text = problem.render(&source);
    assert!(
        text.contains("in this rule, with diameter=20mm, count=0"),
        "{text}"
    );
    assert!(outcome.violations.is_empty() && outcome.log.is_empty());
    // another rule can stand guard over it, in any order
    let (_, outcome) = of(
        "require diameter / count > 1mm\nrequire count > 0",
        &["count=0"],
    );
    let codes: Vec<_> = errors(&outcome).iter().map(|own| own.code).collect();
    assert_eq!(codes, [Code::BrokenRule]);
    // and so can the same one
    let (_, outcome) = of("require count == 0 || diameter / count > 1mm", &["count=0"]);
    assert!(outcome.design.is_some());
}

#[test]
fn the_rules_stand_beside_the_inputs_for_a_caller() {
    let lines = "require diameter // outside
    > 2 * wall, // and a hole
    \"the walls leave no hole\"
require !lid || (count > 0
    && lean < 80deg)";
    let source = source(lines);
    let checked = check_only(&source);
    assert!(checked.problems.is_empty(), "{:#?}", checked.problems);
    let [hole, lid] = checked.rules.as_slice() else {
        panic!("{:#?}", checked.rules);
    };
    assert_eq!(hole.text, "diameter > 2 * wall");
    assert_eq!(hole.reason.as_deref(), Some("the walls leave no hole"));
    assert_eq!(hole.inputs, ["diameter", "wall"]);
    assert!(source.slice(hole.span).starts_with("diameter //"));
    assert_eq!(lid.text, "!lid || (count > 0 && lean < 80deg)");
    assert_eq!(lid.reason, None);
    assert_eq!(lid.inputs, ["lid", "count", "lean"]);
}

#[test]
fn some_of_the_sizes_say_nothing_about_a_rule() {
    // these may come from a file, and the others from the command line
    let source = source("require diameter > 2 * wall");
    let sizes = [("wall".to_string(), "30mm".to_string())];
    let read = |_: feruscad_lang::FileName<'_>| Err(io::Error::other("no such file"));
    let checked = check_sizes(&source, &sizes, &read);
    assert!(checked.problems.is_empty(), "{:#?}", checked.problems);
}

#[test]
fn an_input_for_a_rule_alone_changes_nothing_that_is_built() {
    let source = Source::new(
        "example.fcad",
        "/// Outside
input width: Length = 20mm in 1mm..=90mm
/// The room for it
input room: Length = 50mm in 1mm..=90mm
require width < room
fn build() -> Result<Design> {
    design(parts: [part(\"block\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}
",
    );
    let problems = check_only(&source).problems;
    let told: Vec<_> = problems.iter().map(|own| own.message.as_str()).collect();
    assert_eq!(told, ["nothing but a rule reads the input `room`"]);
    assert!(!problems[0].is_error());
}

#[test]
fn what_is_no_rule_gets_a_hint() {
    for (lines, message, hint) in [
        (
            "require(diameter > 2 * wall, \"no hole\")",
            "a rule is no call, so its condition and its reason stand in no brackets",
            "write `require diameter > 2 * wall, \"the walls leave no hole\"`",
        ),
        (
            "require wall > 1mm, \"a wall of {wall}\"",
            "the reason of a rule has no values inside of its text",
            "leave them out. Whoever breaks the rule sees the sizes beside it",
        ),
        (
            "require wall > 1mm, thin",
            "expected a text with the reason, found `thin`",
            "write `require diameter > 2 * wall, \"the walls leave no hole\"`",
        ),
        (
            "fn all() -> Result<()> {\n    require(wall > 1mm, \"thin\")\n}",
            "a rule between inputs stands beside them, and not inside of a function",
            "write `ensure(condition, \"reason\")?` here, or `require` in a line of its own at the outermost level",
        ),
    ] {
        let source = source(lines);
        let problems = check_only(&source).problems;
        let first = problems.first().expect("a problem");
        assert_eq!(first.message, message, "{lines}");
        assert_eq!(first.hint.as_deref(), Some(hint), "{lines}");
        assert_eq!(problems.len(), 1, "{lines} {problems:#?}");
    }
}

#[test]
fn a_broken_line_above_or_below_a_rule_is_the_only_one_told() {
    for lines in [
        "require diameter >\nrequire count > 0",
        "let x = (1mm + 2mm\nrequire count > 0",
        "require (count > 0\nrequire lid",
    ] {
        let problems = check_only(&source(lines)).problems;
        assert_eq!(problems.len(), 1, "{lines} {problems:#?}");
    }
}

#[test]
fn rules_have_one_look() {
    let neat = |text: &str| format(&Source::new("tube.fcad", text)).expect("it can be read");
    let ugly = "require   diameter>2*wall ,\"no hole\"
require(count>0)
require -wall<0mm&&!lid
require ! lid||
count >0
require diameter // outside
>2*wall ,
\"the walls leave no hole\"
require lid
,\"why\"
let x = 1mm;require lid
";
    let expected = "require diameter > 2 * wall, \"no hole\"
require (count > 0)
require -wall < 0mm && !lid
require !lid ||
    count > 0
require diameter // outside
    > 2 * wall,
    \"the walls leave no hole\"
require lid
    , \"why\"
let x = 1mm
require lid
";
    assert_eq!(neat(ugly), expected);
    assert_eq!(neat(expected), expected);
    // the look changes nothing of what it says
    let rules = |lines: &str| {
        let checked = check_only(&source(lines));
        let rules = checked.rules.into_iter();
        rules
            .map(|own| (own.reason, own.inputs))
            .collect::<Vec<_>>()
    };
    let without = |text: &str| text.replace("let x = 1mm", "").replace(';', "");
    let lines = without(expected)
        .replace("&& !lid", "&& lid")
        .replace("!lid ||", "lid ||");
    let before = without(ugly)
        .replace("&&!lid", "&&lid")
        .replace("! lid||", "lid||");
    let all = rules(&lines);
    assert_eq!(all.len(), 7);
    assert_eq!(rules(&before.replace("\n\n", "\n")), all);
}

#[test]
fn a_model_refusal_and_a_stopped_run_have_different_outcomes() {
    let source = Source::new(
        "stop.fcad",
        "fn build() -> Result<Design> { Err(fault(\"no room\")) }",
    );
    let attempt = |steps| {
        run(&Job {
            source: &source,
            sizes: &[],
            printer: Printer::unmeasured(),
            limits: Limits {
                steps,
                ..Limits::default()
            },
            read: &|_| unreachable!(),
        })
    };
    let refused = attempt(100);
    assert!(
        matches!(refused.result(), BuildOutcome::Refused(problem) if problem.message == "no room"),
        "{refused:?}"
    );
    let stopped = attempt(0);
    assert!(
        matches!(stopped.result(), BuildOutcome::Incomplete([problem]) if problem.code == Code::TooManySteps),
        "{stopped:?}"
    );
}
