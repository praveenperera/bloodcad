//! A fit or a requirement about a part of the design reaches the design, or the model does not pass

use bloodcad_lang::Outcome;
use bloodcad_lang::source::Source;

use crate::model::{errors, run_with};

/// A lid of 4 cm³ with a limit that it does not keep, and a tray under it
const PARTS: &str = "//! A tray with a lid

fn lid() -> Result<Part> { part(\"lid\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 25mm))?) }

fn tray() -> Result<Part> { part(\"tray\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?) }

";

fn made(lines: &str) -> (Source, Outcome) {
    let source = Source::new("lid.bcad", format!("{PARTS}{lines}\n"));
    let outcome = run_with(&source, &[]);
    (source, outcome)
}

/// Code, place and text of the only error
fn refusal(lines: &str) -> (String, String, String) {
    let (source, outcome) = made(lines);
    let all = errors(&outcome);
    let texts: Vec<String> = all.iter().map(|own| own.render(&source)).collect();
    assert_eq!(all.len(), 1, "{lines}\n{}", texts.join("\n"));
    assert!(outcome.design.is_none(), "{lines}");
    let place = source.slice(all[0].span).to_string();
    (all[0].code_text().to_string(), place, texts.join("\n"))
}

#[test]
fn a_requirement_that_nothing_reads_is_refused_before_anything_runs() {
    for (lines, at, words) in [
        // a field, while the model reads another one of the same record
        (
            "struct Lid { part: Part, light: Requirement }
fn make() -> Result<Lid> {
    let own = lid()?
    Lid(part: own, light: volume_at_most(own, 1cm3)?)
}
fn build() -> Result<Design> {
    let lid = make()?
    design(parts: [lid.part])
}",
            "light",
            "write `design(.., requirements: [light])`, or name it `_light` if it does not have to hold",
        ),
        (
            "struct Made { design: Design, limits: List<Requirement> }
fn make() -> Result<Made> {
    let own = lid()?
    Made(design: design(parts: [own])?, limits: [volume_at_most(own, 1cm3)?])
}
fn build() -> Result<Design> { make()?.design }",
            "limits",
            "hand the fits and requirements in it on to `design`, or name it `_limits`",
        ),
        (
            "enum Lid { None, Limited(part: Part, light: Requirement) }
fn make() -> Result<Lid> {
    let own = lid()?
    Lid.Limited(part: own, light: volume_at_most(own, 1cm3)?)
}
fn build() -> Result<Design> {
    match make()? {
        .None => Err(fault(\"no lid\"))
        .Limited(part, ..) => design(parts: [part])
    }
}",
            "light",
            "a `Limited` asks something of its parts here",
        ),
        // a parameter
        (
            "fn finished(own: Part, light: Requirement) -> Result<Design> { design(parts: [own]) }
fn build() -> Result<Design> {
    let own = lid()?
    finished(own, light: volume_at_most(own, 1cm3)?)
}",
            "light",
            "a call can ask something of a part here",
        ),
        (
            "fn finished(lid: Part, tray: Part, gap: PartFit) -> Result<Design> { design(parts: [lid, tray]) }
fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    finished(lid: top, tray: low, gap: clearance(top, low, gap: 1mm)?)
}",
            "gap",
            "write `design(.., fits: [gap])`, or name it `_gap`",
        ),
        (
            "fn finished(lid: Part, tray: Part, gaps: List<PartFit>) -> Result<Design> { design(parts: [lid, tray]) }
fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    finished(lid: top, tray: low, gaps: [clearance(top, low, gap: 1mm)?])
}",
            "gaps",
            "hand the fits and requirements in it on to `design`, or name it `_gaps`",
        ),
        // a name
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let light = volume_at_most(own, 1cm3)?
    design(parts: [own])
}",
            "light",
            "nothing reads `light`, so no design is checked for what it asks",
        ),
        (
            "struct Limits { all: Option<List<Requirement>> }
fn build() -> Result<Design> {
    let own = lid()?
    let limits = Limits(all: [volume_at_most(own, 1cm3)?])
    design(parts: [own])
}",
            "limits",
            "or name it `_limits`",
        ),
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let (kept, light) = (own, volume_at_most(own, 1cm3)?)
    design(parts: [kept])
}",
            "light",
            "or name it `_light`",
        ),
        // a list that is only counted
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let limits = [volume_at_most(own, 1cm3)?]
    ensure(limits.len() == 1, \"there is one limit\")?
    design(parts: [own])
}",
            "limits",
            "`len` hands nothing on to a design",
        ),
        (
            "let own = lid()?
let light = volume_at_most(own, 1cm3)?
fn build() -> Result<Design> { design(parts: [own]) }",
            "light",
            "or name it `_light`",
        ),
    ] {
        let (code, place, text) = refusal(lines);
        assert_eq!((code.as_str(), place.as_str()), ("must_be_used", at), "{text}");
        assert!(text.contains(words), "{text}");
    }

    let (code, _, text) = refusal(
        "fn build() -> Result<Design> {
    let own = lid()?
    volume_at_most(own, 1cm3)?
    design(parts: [own])
}",
    );
    assert_eq!(code, "unused_value");
    assert!(text.contains("requirements: [..]"), "{text}");
    let (code, place, text) = refusal(
        "fn build() -> Result<Design> {
    let own = lid()?
    ensure([volume_at_most(own, 1cm3)?].len() == 1, \"there is one limit\")?
    design(parts: [own])
}",
    );
    let at = ("must_be_used", "[volume_at_most(own, 1cm3)?]");
    assert_eq!((code.as_str(), place.as_str()), at, "{text}");
}

#[test]
fn a_requirement_that_does_not_reach_the_design_ends_the_run() {
    for (lines, at, words) in [
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let limits = [volume_at_most(own, 1cm3)?]
    dbg(limits)
    design(parts: [own])
}",
            "volume_at_most(own, 1cm3)",
            "the design that `build` returns lacks the requirement on `lid`, so nothing would check it",
        ),
        // a loose limit of the same kind on the same part does not stand for a strict one
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let strict = [volume_at_most(own, 1cm3)?]
    dbg(strict)
    design(parts: [own], requirements: [volume_at_most(own, 9cm3)?])
}",
            "volume_at_most(own, 1cm3)",
            "the requirement on `lid`",
        ),
        (
            "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let gaps = [clearance(top, low, gap: 11mm)?, clearance(top, low, gap: 2mm)?]
    design(parts: [top, low], fits: [gaps[1]])
}",
            "clearance(top, low, gap: 11mm)",
            "the fit between `lid` and `tray`",
        ),
        // a strict design is refused, and the model goes on with one that asks for less
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let strict = design(parts: [own], requirements: [volume_at_most(own, 1cm3)?])?
    match verify(strict) {
        Ok(_) => strict
        Err(_) => design(parts: [own], requirements: [volume_at_most(own, 9cm3)?])
    }
}",
            "volume_at_most(own, 1cm3)",
            "one that the model tried before does not count",
        ),
        // an earlier shape of the part, of which the design asks nothing
        (
            "fn build() -> Result<Design> {
    let first = lid()?
    let limits = [volume_at_most(first, 9cm3)?]
    if printer.gap(.Snug) > 5mm { return design(parts: [first], requirements: limits) }
    let own = part(\"lid\", box(width: 20mm, depth: 20mm, height: 9mm, center: (0mm, 0mm, 25mm))?)?
    design(parts: [own])
}",
            "volume_at_most(first, 9cm3)",
            "lacks the requirement on `lid`, which was made for an earlier shape, so nothing would check it",
        ),
        // the design asks something else of the last shape
        (
            "fn build() -> Result<Design> {
    let first = lid()?
    let limits = [volume_at_most(first, 9cm3)?]
    dbg(limits)
    let own = part(\"lid\", box(width: 20mm, depth: 20mm, height: 9mm, center: (0mm, 0mm, 25mm))?)?
    design(parts: [own], requirements: [volume_at_least(own, 1cm3)?])
}",
            "volume_at_most(first, 9cm3)",
            "finish the part first, ask for it then, and hand it on with `design(.., requirements: [..])`",
        ),
        // one of two parts has another shape
        (
            "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let gaps = [clearance(top, low, gap: 1mm)?]
    dbg(gaps)
    let top = part(\"lid\", box(width: 20mm, depth: 20mm, height: 9mm, center: (0mm, 0mm, 24.5mm))?)?
    design(parts: [top, low], fits: [press(top, low)?])
}",
            "clearance(top, low, gap: 1mm)",
            "the fit between `lid` and `tray`, which was made for an earlier shape",
        ),
        // one tuple of a list, and one side of a record in a record
        (
            "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let all = [(top, volume_at_most(top, 1cm3)?), (low, volume_at_most(low, 9cm3)?)]
    let (_, limit) = all[1]
    design(parts: [top, low], requirements: [limit])
}",
            "volume_at_most(top, 1cm3)",
            "the requirement on `lid`",
        ),
        (
            "struct Side { part: Part, limit: Requirement }
struct Both { up: Side, down: Side }
fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let both = Both(up: Side(part: top, limit: volume_at_most(top, 1cm3)?), down: Side(part: low, limit: volume_at_most(low, 9cm3)?))
    design(parts: [both.up.part, both.down.part], requirements: [both.down.limit])
}",
            "volume_at_most(top, 1cm3)",
            "the requirement on `lid`",
        ),
        // one element of a list
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let limits = [volume_at_most(own, 9cm3)?, volume_at_least(own, 5cm3)?]
    design(parts: [own], requirements: [limits[0]])
}",
            "volume_at_least(own, 5cm3)",
            "requirements: [..]",
        ),
        (
            "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let gaps = [clearance(top, low, gap: 10mm)?, clearance(top, low, gap: 1mm)?]
    design(parts: [top, low], fits: for i in 0..1 { gaps[i] })
}",
            "clearance(top, low, gap: 1mm)",
            "lacks the fit between `lid` and `tray`",
        ),
        // a field that is read from one value, and not from another one of its type
        (
            "struct Limited { part: Part, light: Requirement }
fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let top = Limited(part: top, light: volume_at_most(top, 1cm3)?)
    let low = Limited(part: low, light: volume_at_most(low, 9cm3)?)
    design(parts: [top.part, low.part], requirements: [low.light])
}",
            "volume_at_most(top, 1cm3)",
            "the requirement on `lid`",
        ),
        // a `_` for all other cases says nothing about what they hold
        (
            "enum Limit { None, Light(own: Requirement) }
fn of(limit: Limit) -> List<Requirement> { match limit { .None => [], .Light(own) => [own] } }
fn build() -> Result<Design> {
    let own = lid()?
    let limit = Limit.Light(own: volume_at_most(own, 1cm3)?)
    let limits = match limit { .None => [volume_at_most(own, 9cm3)?], _ => [] }
    design(parts: [own], requirements: if 1mm > 2mm { of(limit) } else { limits })
}",
            "volume_at_most(own, 1cm3)",
            "the requirement on `lid`",
        ),
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    dbg(volume_at_most(own, 1cm3)?)
    design(parts: [own])
}",
            "volume_at_most(own, 1cm3)",
            "the requirement on `lid`",
        ),
        // another design has it, and nobody makes files of that one
        (
            "fn limited(own: Part) -> Result<Design> { design(parts: [own], requirements: [volume_at_most(own, 1cm3)?]) }
fn build() -> Result<Design> {
    let own = lid()?
    let first = limited(own)?
    let second = design(parts: [own, tray()?])?
    if 1mm > 2mm { first } else { second }
}",
            "volume_at_most(own, 1cm3)",
            "the requirement on `lid`",
        ),
        // the part has the same shape, though not the same options
        (
            "fn build() -> Result<Design> {
    let own = lid()?
    let limits = [volume_at_most(own, 1cm3)?]
    dbg(limits)
    design(parts: [part(\"lid\", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 25mm))?, supports: .Off)?])
}",
            "volume_at_most(own, 1cm3)",
            "the requirement on `lid`",
        ),
    ] {
        let (code, place, text) = refusal(lines);
        assert_eq!((code.as_str(), place.as_str()), ("lost_requirement", at), "{text}");
        assert!(text.contains(words), "{text}");
    }

    // each place is named once, and every part of it
    let (_, _, text) = refusal(
        "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let limits = for own in [top, low, top] { volume_at_most(own, 1cm3)? }
    let gaps = [rests_on(top, low)?]
    dbg((limits, gaps))
    design(parts: [top, low])
}",
    );
    for once in [
        "lacks the requirement on `lid`",
        "the requirement on `tray` is missing too",
        "the fit between `lid` and `tray` is missing too",
    ] {
        assert_eq!(text.matches(once).count(), 1, "{once}\n{text}");
    }
}

#[test]
fn a_requirement_can_be_given_up_and_a_search_leaves_others_behind() {
    for lines in [
        "fn build() -> Result<Design> {
    let own = lid()?
    let _light = volume_at_most(own, 1cm3)?
    let (own, _small) = (own, [volume_at_most(own, 3.5cm3)?])
    design(parts: [own])
}",
        "let own = lid()?
let _light = volume_at_most(own, 1cm3)?
fn build() -> Result<Design> { design(parts: [own]) }",
        "struct Lid { part: Part, _light: Option<Requirement> }
fn build() -> Result<Design> {
    let own = lid()?
    let lid = Lid(part: own, _light: volume_at_most(own, 1cm3)?)
    design(parts: [lid.part])
}",
        "struct Lid { part: Part, light: Requirement }
fn build() -> Result<Design> {
    let own = lid()?
    let _lids = [[Lid(part: own, light: volume_at_most(own, 1cm3)?)]]
    let lid = Lid(part: own, light: volume_at_most(own, 9cm3)?)
    design(parts: [lid.part], requirements: [lid.light])
}",
        // a name with `_` gives up all that lies in its value, however deep, and wherever the name stands
        "struct Lid { part: Part, limits: Option<List<(Text, Requirement)>> }
enum Try { None, Made(size: Length, lids: List<Lid>) }
struct Kept { part: Part, _tries: List<Try> }
fn tried(own: Part) -> Result<Try> {
    let lid = Lid(part: own, limits: [(\"light\", volume_at_most(own, 1cm3)?), (\"small\", volume_at_most(own, 2cm3)?)])
    Try.Made(size: 1mm, lids: [lid, lid])
}
fn first(own: Part, _tries: List<Try>) -> Part { own }
fn build() -> Result<Design> {
    let own = lid()?
    let _let = [tried(own)?]
    let own = first(own, _tries: [tried(own)?])
    let kept = Kept(part: own, _tries: [.None, tried(own)?])
    let size = match tried(own)? { .None => 0mm, .Made(size: size, lids: _lids) => size }
    dbg(size)
    design(parts: [kept.part])
}",
        "fn finished(own: Part, _light: Requirement) -> Result<Design> { design(parts: [own]) }
fn build() -> Result<Design> {
    let own = lid()?
    finished(own, _light: volume_at_most(own, 1cm3)?)
}",
        "enum Limit { None, Light(own: Requirement), Small(own: Requirement) }
fn build() -> Result<Design> {
    let own = lid()?
    let limits = [Limit.Light(own: volume_at_most(own, 1cm3)?), .None, .Small(own: volume_at_most(own, 2cm3)?)]
    let count = for limit in limits with count = 0 {
        match limit { .None => count, .Light(_light) => count + 1, .Small(_small) => count + 1 }
    }
    let last = match Some(volume_at_most(own, 3cm3)?) { Some(_last) => 1, None => 0 }
    ensure(count + last == 3, \"there are {count} and {last}\")?
    design(parts: [own])
}",
        "fn build() -> Result<Design> {
    let own = lid()?
    let limits = for i in 1..=3 { volume_at_most(own, i * 1cm3)? }
    let count = for _limit in limits with count = 0 { count + 1 }
    ensure(count == 3, \"there are three\")?
    design(parts: [own])
}",
        // an equal one is there
        "fn light(own: Part) -> Result<Requirement> { volume_at_most(own, 9cm3) }
fn build() -> Result<Design> {
    let own = lid()?
    let limits = [light(own)?, light(own)?]
    design(parts: [own], requirements: [limits[1]])
}",
        // a search over sizes with a limit and a fit for each
        "struct Try { lid: Part, limit: Requirement, gap: PartFit }
fn build() -> Result<Design> {
    let low = tray()?
    let tries = for i in 1..=4 {
        let own = part(\"lid\", box(width: 20mm, depth: 20mm, height: i * 2mm, center: (0mm, 0mm, 20mm + i * 1mm))?)?
        Try(lid: own, limit: volume_at_most(own, 2cm3)?, gap: clearance(own, low, gap: 10mm)?)
    }
    let best = tries[1]
    design(parts: [best.lid, low], fits: [best.gap], requirements: [best.limit])
}",
        // the function that made it failed behind it, so the model goes on as if it had not tried
        "fn limits(own: Part) -> Result<List<Requirement>> {
    let light = volume_at_most(own, 1cm3)?
    [light, volume_at_least(own, 0cm3)?]
}
fn build() -> Result<Design> {
    let own = lid()?
    let limits = match limits(own) { Ok(all) => all, Err(_) => [] }
    design(parts: [own], requirements: limits)
}",
        // the first design does not hold, and nobody asks for its gap in the second one
        "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let _wide = clearance(top, low, gap: 12mm)?
    let first = design(parts: [top, low], fits: [_wide])?
    match verify(first) {
        Ok(_) => first
        Err(_) => design(parts: [top, low], fits: [clearance(top, low, gap: 10mm)?])
    }
}",
        // the part got another shape afterwards, and the design asks the same of that one, with whatever limit
        "fn build() -> Result<Design> {
    let first = lid()?
    let limits = [volume_at_most(first, 1cm3)?]
    dbg(limits)
    let own = part(\"lid\", box(width: 20mm, depth: 20mm, height: 9mm, center: (0mm, 0mm, 25mm))?)?
    design(parts: [own], requirements: [volume_at_most(own, 9cm3)?])
}",
        // a gap is the same from both sides
        "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let gaps = [clearance(top, low, gap: 1mm)?]
    dbg(gaps)
    let top = part(\"lid\", box(width: 20mm, depth: 20mm, height: 9mm, center: (0mm, 0mm, 24.5mm))?)?
    design(parts: [top, low], fits: [clearance(low, top, gap: 10mm)?])
}",
        // one of the parts is in no design
        "fn build() -> Result<Design> {
    let (top, low) = (lid()?, tray()?)
    let gaps = [clearance(top, low, gap: 1mm)?]
    dbg(gaps)
    design(parts: [low])
}",
        // the part is in no design
        "fn build() -> Result<Design> {
    let own = lid()?
    let limits = [volume_at_most(own, 1cm3)?]
    dbg(limits)
    design(parts: [tray()?])
}",
    ] {
        let (source, outcome) = made(lines);
        let texts: Vec<String> = errors(&outcome)
            .iter()
            .map(|own| own.render(&source))
            .collect();
        assert!(texts.is_empty(), "{lines}\n{}", texts.join("\n"));
        assert!(outcome.design.is_some(), "{lines}");
    }

    let (_, outcome) = made(
        "fn build() -> Result<Design> {
    let own = lid()?
    design(parts: [own], requirements: [volume_at_most(own, 9cm3)?])
}",
    );
    let design = outcome.design.expect("nothing is wrong with it");
    assert_eq!(design.requirements().len(), 1);
}

/// Two lids of 4 cm³, of which the first may have only 3
const LIDS: &str = "fn lids() -> Result<List<(Part, Requirement)>> {
    for i in 1..=2 {
        let own = part(\"lid-{i}\", box(width: 20mm, depth: 20mm, height: 10mm, center: (i * 30mm, 0mm, 5mm))?)?
        (own, volume_at_most(own, i * 3cm3)?)
    }
}
";

#[test]
fn a_line_that_does_not_need_a_requirement_does_not_give_it_up() {
    let both = |lines: &str| format!("{LIDS}{lines}");
    let one = |lines: &str| {
        format!(
            "struct Side {{ part: Part, limit: Option<Requirement> }}
enum Lid {{ Loose, Held(part: Part, light: Requirement) }}
fn all(own: Lid) -> List<Requirement> {{ match own {{ .Held(light, ..) => [light], .Loose => [] }} }}
fn build() -> Result<Design> {{
    let own = lid()?
    {lines}
}}"
        )
    };
    let first = "volume_at_most(own, i * 3cm3)";
    let light = "volume_at_most(own, 1cm3)";
    for (lines, at) in [
        // a loop, which another one with a name for the limit does not make good
        (
            both(
                "fn build() -> Result<Design> {
    let all = lids()?
    let limits = for (_, limit) in all { limit }
    design(parts: for (own, _) in all { own }, requirements: [limits[1]])
}",
            ),
            first,
        ),
        (
            both(
                "fn build() -> Result<Design> {
    let all = lids()?
    design(parts: for (own, _) in all { own })
}",
            ),
            first,
        ),
        (
            one("let limits = [volume_at_most(own, 1cm3)?]
    let count = for _ in limits with count = 0 { count + 1 }
    ensure(count == 1, \"there is one\")?
    design(parts: [own])"),
            light,
        ),
        // a `let`, also of a tuple
        (
            one("let _ = volume_at_most(own, 1cm3)?
    design(parts: [own])"),
            light,
        ),
        // the failure is given up, and what the step made is not
        (
            one("let _ = volume_at_most(own, 1cm3)
    design(parts: [own])"),
            light,
        ),
        (
            one("let (top, _) = (own, volume_at_most(own, 1cm3)?)
    design(parts: [top])"),
            light,
        ),
        // a parameter
        (
            both(
                "fn finished(own: Part, _: Requirement) -> Result<Design> { design(parts: [own]) }
fn build() -> Result<Design> {
    let own = lid()?
    finished(own, volume_at_most(own, 1cm3)?)
}",
            ),
            light,
        ),
        // a case
        (
            one(
                "let side = Side(part: own, limit: volume_at_most(own, 1cm3)?)
    let words = match side.limit { Some(_) => \"limited\", None => \"free\" }
    dbg(words)
    design(parts: [side.part])",
            ),
            light,
        ),
        // what a pattern leaves out
        (
            one(
                "match Some(volume_at_most(own, 1cm3)?) { Some => design(parts: [own]), None => design(parts: [own]) }",
            ),
            light,
        ),
        (
            one(
                "match volume_at_most(own, 1cm3) { Ok => design(parts: [own]), Err(fault) => Err(fault) }",
            ),
            light,
        ),
        (
            one(
                "match Lid.Held(part: own, light: volume_at_most(own, 1cm3)?) {
        .Held(part, ..) => design(parts: [part])
        .Loose => design(parts: [own])
    }",
            ),
            light,
        ),
    ] {
        let (code, place, text) = refusal(&lines);
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("lost_requirement", at),
            "{text}"
        );
        assert!(
            text.contains("A name such as `_limit` says that it does not have to hold, which `_` alone does not"),
            "{text}"
        );
    }

    // the same lines are fine where the design gets every one, or a name gives up the one that it does not get
    for (lines, count) in [
        (
            both(
                "fn build() -> Result<Design> {
    let all = lids()?
    design(parts: for (own, _) in all { own }, requirements: for (_, limit) in all { limit })
}",
            ),
            2,
        ),
        (
            both(
                "fn build() -> Result<Design> {
    let all = lids()?
    let (_, _limit) = all[0]
    let (_, limit) = all[1]
    design(parts: for (own, _) in all { own }, requirements: [limit])
}",
            ),
            1,
        ),
        (
            one("let light = volume_at_most(own, 9cm3)?
    let _ = light
    let (top, _) = (own, light)
    let side = Side(part: top, limit: light)
    let limited = match side.limit { Some(_) => 1, None => 0 }
    let also = match side.limit { Some => 1, None => 0 }
    let held = Lid.Held(part: top, light: light)
    let last = match held { .Held(part, ..) => part, .Loose => own }
    ensure(limited + also == 2, \"it has a limit\")?
    design(parts: [last], requirements: all(held))"),
            1,
        ),
        (
            one(
                "match Lid.Held(part: own, light: volume_at_most(own, 1cm3)?) {
        .Held(part, light: _light) => design(parts: [part])
        .Loose => design(parts: [own])
    }",
            ),
            0,
        ),
    ] {
        let (source, outcome) = made(&lines);
        let told: Vec<String> = errors(&outcome)
            .iter()
            .map(|own| own.render(&source))
            .collect();
        let Some(design) = outcome.design else {
            panic!("{lines}\n{}", told.join("\n"));
        };
        assert_eq!(design.requirements().len(), count, "{lines}");
    }
}

#[test]
fn a_function_that_failed_takes_only_its_own_requirements_along() {
    // one from before the call, one of an argument, and one from after it
    for (before, argument, after) in [
        ("1cm3", "9cm3", "9cm3"),
        ("9cm3", "1cm3", "9cm3"),
        ("9cm3", "9cm3", "1cm3"),
    ] {
        let lines = format!(
            "fn tried(own: Part, _limits: List<Requirement>) -> Result<Requirement> {{
    let _inside = volume_at_most(own, 2cm3)?
    let inside = [volume_at_most(own, 3cm3)?]
    dbg(inside)
    volume_at_least(own, 0cm3)
}}
fn both(limits: List<Requirement>) -> List<Requirement> {{ dbg(limits) }}
fn build() -> Result<Design> {{
    let own = lid()?
    let before = both([volume_at_most(own, {before})?])
    dbg(before)
    let argument = [volume_at_most(own, {argument})?]
    let found = match tried(own, _limits: []) {{ Ok(own) => [own], Err(_) => argument }}
    dbg(found)
    let after = [volume_at_most(own, {after})?]
    dbg(after)
    design(parts: [own], requirements: [volume_at_most(own, 9cm3)?])
}}"
        );
        let (code, place, text) = refusal(&lines);
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("lost_requirement", "volume_at_most(own, 1cm3)"),
            "{text}"
        );
    }
}
