//! A failure that a model made does not vanish: whoever only counts it or takes it with `_` is told

use feruscad_lang::source::Source;

use crate::model::{around, errors, run_with};

/// A solid that cannot be made, and one that can
const STEPS: &str = "fn hollow() -> Result<Solid> { box(width: 0mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) }
fn whole() -> Result<Solid> { box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm)) }
struct Held { size: Length, rings: List<Result<Solid>> }
enum Kept { Plain, Held(size: Length, made: Result<Solid>), One(made: Result<Solid>) }
fn both() -> List<Result<Solid>> { [whole(), hollow()] }
";

/// Code, place and text of each error
fn refusals(items: &str, lines: &str) -> Vec<(String, String, String)> {
    let source = Source::new(
        "example.fcad",
        around(&format!(
            "{STEPS}{items}\nfn counted() -> Result<()> {{\n{lines}\n}}\n"
        )),
    );
    errors(&run_with(&source, &[]))
        .iter()
        .map(|own| {
            let place = source.slice(own.span).to_string();
            (own.code_text().to_string(), place, own.render(&source))
        })
        .collect()
}

#[test]
fn a_count_of_failures_or_requirements_is_refused_by_its_type() {
    for (items, lines, at) in [
        ("", "let r = [hollow()]\ndbg(r.len())", "r"),
        ("", "let r = [hollow()]\ndbg(len(r))", "r"),
        ("", "let r = [hollow()]\ndbg(r.len)", "r"),
        ("", "let r = [hollow()]\ndbg(r.is_empty())", "r"),
        (
            "",
            "let r = [hollow()]\ndbg(r.first().is_some())",
            "r.first()",
        ),
        (
            "",
            "let r = [hollow()]\ndbg(r.last().is_none())",
            "r.last()",
        ),
        ("", "let r = [hollow()]\ndbg(last(r).is_none)", "last(r)"),
        (
            "",
            "let r = [hollow()]\ndbg(r.reversed().len())",
            "r.reversed()",
        ),
        (
            "",
            "let r = [hollow()]\ndbg(r.reversed.first.is_some)",
            "r.reversed.first",
        ),
        ("", "let r = [hollow()]\ndbg([r].len())", "[r]"),
        (
            "",
            "let r = [hollow()]\ndbg([[r], []].flat().len())",
            "[[r], []].flat()",
        ),
        (
            "",
            "let r = [hollow()]\ndbg([(1mm, r)].len())",
            "[(1mm, r)]",
        ),
        ("", "let r = [[hollow()]]\ndbg(r[0].len())", "r[0]"),
        ("", "let r = hollow()\ndbg(Some(r).is_some())", "Some(r)"),
        (
            "",
            "let r: Result<List<Result<Solid>>> = Ok([hollow()])\ndbg(r?.len())",
            "r?",
        ),
        (
            "fn count(all: List<Result<Solid>>) -> Int { all.len() }",
            "",
            "all",
        ),
        (
            "let all = [hollow()]\nlet count = all.len()",
            "dbg(count)",
            "all",
        ),
        // values without a name
        ("", "dbg([whole(), hollow()].len())", "[whole(), hollow()]"),
        ("", "dbg(both().len())", "both()"),
        (
            "",
            "dbg(both().reversed().last().is_some())",
            "both().reversed().last()",
        ),
        (
            "",
            "dbg((for one in both() { one }).len())",
            "(for one in both() { one })",
        ),
        // records
        (
            "",
            "let held = Held(size: 1mm, rings: [hollow()])\ndbg(held.size)\ndbg(held.rings.len())",
            "held.rings",
        ),
        (
            "",
            "let held = Held(size: 1mm, rings: [hollow()])\ndbg([held].len())",
            "[held]",
        ),
        // by the type alone, also where another line looks at each of them, or a name says that no failure matters
        (
            "",
            "let r = [whole()]\ndbg((for one in r { one? }).len())\ndbg(r.len())",
            "r",
        ),
        ("", "let _r = [hollow()]\ndbg(_r.len())", "_r"),
        // a fit or a requirement in them
        (
            "fn count(all: List<Requirement>) -> Int { all.len() }",
            "",
            "all",
        ),
        (
            "fn is_there(one: Option<PartFit>) -> Bool { one.is_some() }",
            "",
            "one",
        ),
        (
            "struct Judged { part: Part, light: Requirement }\nfn count(all: List<Judged>) -> Int { all.len() }",
            "",
            "all",
        ),
    ] {
        let found = refusals(items, lines);
        assert_eq!(found.len(), 1, "{items}\n{lines}\n{found:?}");
        let (code, place, text) = &found[0];
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("must_be_used", at),
            "{text}"
        );
    }
    let told = &refusals("", "let r = [hollow()]\ndbg(r.len())")[0].2;
    assert!(
        told.contains("count what `for one in all { one? }` gives"),
        "{told}"
    );

    for (items, lines) in [
        ("", "let r = [whole()]\ndbg((for one in r { one? }).len())"),
        (
            "",
            "let r = [whole()]\ndbg(r.first().ok_or(\"none\")??.volume())",
        ),
        (
            "",
            "let r = [whole()?]\ndbg(r.len())\ndbg([1mm].reversed().first().is_some())",
        ),
        (
            "struct Row { len: Result<Solid>, size: Length }",
            "let row = Row(len: whole(), size: 1mm)\ndbg(row.len?.volume())\ndbg(row.size)",
        ),
        // a function of the model with such a name looks at them itself
        (
            "fn len(all: List<Result<Solid>>) -> Result<Int> { for one in all with count = 0 { let _whole = one?\ncount + 1 } }",
            "let r = [whole()]\ndbg(len(r)?)",
        ),
    ] {
        let found = refusals(items, lines);
        assert!(found.is_empty(), "{items}\n{lines}\n{found:?}");
    }
}

#[test]
fn a_pattern_names_a_failure_before_it_takes_the_rest() {
    for (lines, hint) in [
        (
            "let r = hollow()\ndbg(match r { Ok(x) => x.volume(), _ => 0mm3 })",
            "`Err(_) => ..`",
        ),
        (
            "let r = hollow()\ndbg(match r { _ => 1 })",
            "`Err(_) => ..`",
        ),
        (
            "let r = Some(hollow())\ndbg(match r { Some(_) => 1, None => 0 })",
            "`Some(Err(_)) => ..`",
        ),
        (
            "let r = Some(hollow())\ndbg(match r { None => 0, _ => 1 })",
            "`Some(Err(_)) => ..`",
        ),
        (
            "let r = Some(hollow())\ndbg(match r { None | Some(_) => 1 })",
            "`Some(Err(_)) => ..`",
        ),
        (
            "let r = [hollow()]\ndbg(match r.first() { None => 0, Some(_) => 1 })",
            "`Some(Err(_)) => ..`",
        ),
        (
            "let r: Result<Result<Solid>> = Ok(hollow())\ndbg(match r { Err(_) => 0, _ => 1 })",
            "`Ok(Err(_)) => ..`",
        ),
        (
            "let r = Some([hollow()])\ndbg(match r { None => 0, Some(_) => 1 })",
            "look at each step in it",
        ),
        (
            "let k: Kept = .Held(size: 1mm, made: hollow())\ndbg(match k { .Held(size: size, made: _) => size, .One(Err(_)) => 1mm, .One(_) => 2mm, .Plain => 0mm })",
            "`.Held(made: Err(_), ..) => ..`",
        ),
        (
            "let k: Kept = .One(made: hollow())\ndbg(match k { .Held(size: size, made: Err(_)) => size, .Plain => 1mm, _ => 0mm })",
            "`.One(Err(_)) => ..`",
        ),
    ] {
        let found = refusals("", lines);
        assert_eq!(found.len(), 1, "{lines}\n{found:?}");
        let (code, place, text) = &found[0];
        assert_eq!(
            (code.as_str(), place.as_str()),
            ("must_be_used", "_"),
            "{text}"
        );
        assert!(text.contains(hint), "{text}");
    }
    for lines in [
        "let r = hollow()\ndbg(match r { Err(_) => 0, _ => 1 })",
        "let r = hollow()\ndbg(match r { Err(_) | _ => 1 })",
        "let r = hollow()\ndbg(match r { Ok(_) => 1, Err(_) => 0 })",
        "let r = hollow()\ndbg(match r { Ok(x) => x.volume(), _other => 0mm3 })",
        "let r = Some(hollow())\ndbg(match r { Some(Err(_)) => 0, _ => 1 })",
        "let r = Some(hollow())\ndbg(match r { Some(Err(_)) | None => 0, Some(_) => 1 })",
        "let r = Some(hollow())\ndbg(match r { None => 0, Some(_ring) => 1 })",
        "let r = Some([hollow()])\ndbg(match r { None => 0, Some(_rings) => 1 })",
        "let k: Kept = .One(made: hollow())\ndbg(match k { .Held(size: size, made: Err(_)) => size, .One(Err(_)) => 1mm, _ => 0mm })",
        // no failure is in these
        "let r = Some(1mm)\ndbg(match r { Some(_) => 1, _ => 0 })",
        "let r = hollow()\ndbg(match r { Ok(_) => 1, Err(fault) => match fault.code { .BadSize => 0, _ => 2 } })",
    ] {
        let found = refusals("", lines);
        assert!(found.is_empty(), "{lines}\n{found:?}");
    }
}
