//! Tolerances of a model, and what a design does with them

use feruscad::{Answer, Basis, Exceptions, Subject, Verdict};
use feruscad_lang::source::Source;

use crate::model::{around, errors, printed, run_with};

const PARTS: &str = "fn tray() -> Result<Part> { part(\"tray\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?) }
fn lid() -> Result<Part> { part(\"lid\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 15.3mm))?) }
";

fn model(lines: &str) -> Source {
    Source::new("example.fcad", around(&format!("{PARTS}{lines}")))
}

/// The answers about stacks in a design with these requirements
fn answers(lines: &str) -> Vec<Answer> {
    let source = model(&format!(
        "fn build() -> Result<Design> {{\nlet tray = tray()?\nlet lid = lid()?\n{lines}\n}}"
    ));
    let outcome = run_with(&source, &[]);
    let problems: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let design = outcome.design.expect("a design");
    let answers = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().answers.to_vec(),
        Err(refused) => refused.report.answers.to_vec(),
    };
    let is_stack = |own: &Answer| own.subject == Subject::ToleranceStack;
    answers.into_iter().filter(is_stack).collect()
}

/// The code and the text of the only error
fn refusal(lines: &str) -> String {
    let source = model(&format!(
        "fn build() -> Result<Design> {{\nlet tray = tray()?\nlet lid = lid()?\n{lines}\ndesign(parts: [tray, lid])\n}}"
    ));
    let outcome = run_with(&source, &[]);
    let all = errors(&outcome);
    let texts: Vec<String> = all.iter().map(|own| own.render(&source)).collect();
    assert_eq!(all.len(), 1, "{lines}\n{}", texts.join("\n"));
    texts.join("\n")
}

#[test]
fn a_chain_tells_its_worst_case_its_estimate_and_who_is_to_blame() {
    let lines = "
let chain = tolerance_chain(\"end-gap\", [
    tolerance_contributor(\"room\", 20.5mm, 0.2mm)?,
    tolerance_contributor(\"block\", 20mm, .Unilateral(plus: 0mm, minus: 0.1mm), times: -1)?,
])?
let found = check_tolerance_stack(chain, .Between(least: 0.1mm, most: 0.9mm))?
dbg(found.holds)
dbg(found.nominal)
dbg(found.worst_min)
dbg(found.worst_max)
dbg(found.contributors[0].name)
dbg(found.contributors[0].share)
match found.evidence {
    .Proven(method, ..) => dbg(method)
    .Sampled(..) => dbg(0)
    .NotProven(reason) => dbg(reason)
}";
    let told = printed(lines);
    let values: Vec<&str> = told
        .iter()
        .map(|own| own.rsplit(" = ").next().unwrap())
        .collect();
    assert_eq!(
        values,
        [
            "true",
            "Some(0.5mm)",
            "Some(0.3mm)",
            "Some(0.8mm)",
            "room",
            "0.8",
            "IntervalSum"
        ]
    );
}

#[test]
fn a_design_judges_chains_and_solids() {
    let found = answers(
        "let gap = clearance_stack(\"lid-gap\", tray, lid, .AtLeast(0.1mm), tolerances: [part_tolerance(\"lid-size\", lid, 0.1mm)])?
let far = clearance_stack(\"lid-far\", tray, lid, .AtLeast(0.25mm), tolerances: [part_tolerance(\"lid-size\", lid, 0.1mm)])?
let class = clearance_stack(\"lid-class\", tray, lid, .Fit(.Loose), tolerances: [part_tolerance(\"lid-size\", lid, 0.1mm)])?
let step = step_stack(\"top\", tray, lid, .Between(least: 10mm, most: 10.6mm), along: Z, tolerances: [part_tolerance(\"lid-up\", lid, .Shifted(along: Z, plus: 0.1mm, minus: 0.1mm))])?
let chain = tolerance_chain(\"sum\", [tolerance_contributor(\"tray\", 10mm, 0.1mm, of: tray, along: Z, times: 2)?], along: Z)?
design(parts: [tray, lid], requirements: [
    tolerance_stack(gap), tolerance_stack(far), tolerance_stack(class), tolerance_stack(step), tolerance_stack(chain, .AtMost(20.2mm))?,
])",
    );
    let told: Vec<(String, Verdict)> = found.iter().map(|own| (own.id(), own.verdict)).collect();
    let id = |name: &str| format!("tolerance-stack:{name}");
    assert_eq!(
        told,
        [
            (id("tray+lid/lid-gap"), Verdict::Holds(Basis::Proof)),
            (id("tray+lid/lid-far"), Verdict::Fails(Basis::Sampled)),
            (id("tray+lid/lid-class"), Verdict::Fails(Basis::Sampled)),
            (id("tray+lid/top"), Verdict::Holds(Basis::Proof)),
            (id("tray/sum"), Verdict::Holds(Basis::Proof)),
        ]
    );
}

#[test]
fn an_axis_stays_near_the_other_one() {
    let source = Source::new(
        "example.fcad",
        around(
            "fn build() -> Result<Design> {
    let hole = cylinder(radius: 6mm, height: 10mm, at: (0mm, 0mm, 0mm))?
    let base = part(\"base\", box(width: 30mm, depth: 30mm, height: 10mm, center: (0mm, 0mm, 5mm))?.cut(hole)?)?
    let pin = part(\"pin\", cylinder(radius: 5mm, height: 10mm, at: (0mm, 0mm, 0mm))?)?
    design(parts: [base, pin], requirements: [near(\"near\", base, pin, 0.15mm)?, near(\"nearer\", base, pin, 0.05mm)?])
}
fn near(name: Text, base: Part, pin: Part, most: Length) -> Result<Requirement> {
    let place = part_tolerance(\"pin-place\", pin, .Position(0.1mm, around: Z))
    tolerance_stack(coaxial_stack(name, base, pin, axis: Z, most, tolerances: [place])?)
}",
        ),
    );
    let outcome = run_with(&source, &[]);
    let texts: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    assert!(texts.is_empty(), "{}", texts.join("\n"));
    let refused = outcome
        .design
        .expect("a design")
        .verify(&Exceptions::none())
        .expect_err("one of them does not hold");
    let verdicts: Vec<Verdict> = refused
        .report
        .answers
        .iter()
        .filter(|own| own.subject == Subject::ToleranceStack)
        .map(|own| own.verdict)
        .collect();
    assert_eq!(
        verdicts,
        [Verdict::Holds(Basis::Proof), Verdict::Fails(Basis::Sampled)]
    );
}

#[test]
fn a_tolerance_or_a_limit_that_is_no_size_is_refused_where_it_is_taken() {
    for (lines, words) in [
        (
            "let _own = tolerance_contributor(\"room\", 20mm, -0.1mm)?",
            "tolerance_contributor",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .AtLeast(0mm), tolerances: [part_tolerance(\"lid\", lid, .Unilateral(plus: -1mm, minus: 0mm))])?",
            "bad_tolerance",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .Between(least: 2mm, most: 1mm), tolerances: [])?",
            "clearance_stack",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .AtLeast(0mm), tolerances: [part_tolerance(\"lid\", lid, 0.1mm)], samples: 10001)?",
            "bad_count",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .AtLeast(0mm), tolerances: [part_tolerance(\"lid\", lid, 0.1mm)], seed: -1)?",
            "seed",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .AtLeast(0mm), tolerances: [])?",
            "from 1 to 100 tolerances, and this one has 0",
        ),
        (
            "let _own = step_stack(\"top\", tray, lid, .AtLeast(0mm), along: Z, tolerances: [])?",
            "bad_count",
        ),
        (
            "let _own = clearance_stack(\"gap\", tray, lid, .Fit(.Press), tolerances: [part_tolerance(\"lid\", lid, 0.1mm)])?",
            "press into each other",
        ),
    ] {
        let text = refusal(lines);
        assert!(text.contains(words), "no {words} in\n{text}");
    }
}

/// Two stacks about the same parts do not stand for each other
#[test]
fn a_stack_that_no_design_has_is_refused() {
    let source = model(
        "fn ask(name: Text) -> Result<Requirement> {
    tolerance_stack(clearance_stack(name, tray()?, lid()?, .AtLeast(0mm), tolerances: [part_tolerance(\"lid\", lid()?, 0.1mm)])?)
}
fn build() -> Result<Design> {
    let all = [ask(\"one\")?, ask(\"two\")?]
    design(parts: [tray()?, lid()?], requirements: [all[0]])
}",
    );
    let outcome = run_with(&source, &[]);
    let texts: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(&source))
        .collect();
    let text = texts.join("\n");
    assert!(outcome.design.is_none());
    assert!(
        text.contains("lacks the tolerance stack two, so nothing would check it"),
        "{text}"
    );
}

/// The design of a model, or the problems that it was refused for
fn designed(source: &Source) -> std::result::Result<Vec<Answer>, String> {
    let outcome = run_with(source, &[]);
    let texts: Vec<String> = errors(&outcome)
        .iter()
        .map(|own| own.render(source))
        .collect();
    let Some(design) = outcome.design else {
        return Err(texts.join("\n"));
    };
    let verified = design.verify(&Exceptions::none()).expect("it holds");
    let answers = verified.report().answers.iter();
    let is_stack = |own: &&Answer| own.subject == Subject::ToleranceStack;
    Ok(answers.filter(is_stack).cloned().collect())
}

/// A step from the tray to the lid is not one from the lid to the tray, so the one does not answer for
/// the other after the lid got another shape
#[test]
fn a_stack_the_other_way_around_does_not_stand_for_the_first() {
    let of = |last: &str| {
        model(&format!(
            "fn ask(first: Part, second: Part) -> Result<Requirement> {{
    let off = part_tolerance(\"off\", first, 0.1mm)
    tolerance_stack(step_stack(\"top\", first, second, .AtLeast(-20mm), along: Z, tolerances: [off])?)
}}
fn build() -> Result<Design> {{
    let early = part(\"lid\", box(width: 20mm, depth: 20mm, height: 8mm, center: (0mm, 0mm, 15mm))?)?
    let all = [ask(first: tray()?, second: early)?, ask({last})?]
    design(parts: [tray()?, lid()?], requirements: [all[1]])
}}"
        ))
    };
    let same = designed(&of("first: tray()?, second: lid()?"));
    assert_eq!(same.expect("a design").len(), 1);
    let text = designed(&of("first: lid()?, second: tray()?")).expect_err("one is lost");
    let words = "lacks the tolerance stack top, which was made for an earlier shape";
    assert!(text.contains(words), "{text}");
}

/// Several lengths can be about one part, which the chain then names once. So a chain with fewer of them
/// still answers for it after the part got another shape
#[test]
fn a_chain_with_two_lengths_of_one_part_is_about_it_once() {
    let source = model(
        "fn sum(tray: Part, links: List<ToleranceContributor>) -> Result<Requirement> {
    let low = tolerance_contributor(\"low\", 5mm, 0.1mm, of: tray)?
    tolerance_stack(tolerance_chain(\"sum\", [low].concat(links))?, .AtMost(16mm))
}
fn build() -> Result<Design> {
    let early = part(\"tray\", box(width: 20mm, depth: 20mm, height: 8mm, center: (0mm, 0mm, 4mm))?)?
    let high = tolerance_contributor(\"high\", 5mm, 0.1mm, of: early)?
    let all = [sum(early, [high])?, sum(tray()?, [])?]
    design(parts: [tray()?], requirements: [all[1]])
}",
    );
    let found = designed(&source).unwrap_or_else(|text| panic!("{text}"));
    let ids: Vec<String> = found.iter().map(Answer::id).collect();
    assert_eq!(ids, ["tolerance-stack:tray/sum"]);
}
