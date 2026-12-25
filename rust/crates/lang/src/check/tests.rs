//! Values without names, over all types of the language: each has one place, or the call is refused

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::thread::available_parallelism;

use super::check;
use crate::diagnostic::Code as ErrorCode;
use crate::host::Registry;
use crate::sdk;
use crate::source::Source;

mod names;

/// Types whose lists, `Option`s and pairs are tried as well
const HELD: [&str; 12] = [
    "Number", "Int", "Length", "Angle", "Bool", "Text", "Point2", "Point3", "Loop", "Drawing",
    "Solid", "FaceName",
];

/// Values that are no variables. Many of them get their type from the parameter
const WRITTEN: [&str; 37] = [
    "0",
    "2",
    "0.5",
    "0mm",
    "-0",
    "2mm",
    "0deg",
    "\"top\"",
    "\"{key.own}\"",
    "true",
    "None",
    "Some(0)",
    "Some(2)",
    "Some(None)",
    "[]",
    "[0]",
    "[2]",
    "[0.5]",
    "[0, 2]",
    "[[]]",
    "[None]",
    "[\"top\"]",
    "(0, 0)",
    "(2, 0)",
    "(0, 0, 0)",
    "(0mm, 2mm)",
    "(0mm, 0, 2mm)",
    "[(0, 0)]",
    "for i in 0..2 { i }",
    "for i in 0..2 { 0 }",
    "if key.own == 1 { 0 } else { 2 }",
    "if key.own == 1 { [] } else { [2] }",
    "match key.own { 1 => None, _ => 2 }",
    ".Auto",
    "{ 2 }",
    "{ None }",
    "if key.own == 1 { { .Auto } } else { .Auto }",
];

/// The code of the first error in each line of a model that has one
fn refused(text: String, registry: &Registry) -> BTreeMap<usize, ErrorCode> {
    let source = Source::new("example.bcad", text);
    let starts: Vec<usize> = source
        .text()
        .match_indices('\n')
        .map(|(at, _)| at)
        .collect();
    let mut found = BTreeMap::new();
    for problem in check(&source, registry).problems {
        // nothing in here reads what it takes
        if problem.is_error() && problem.code != ErrorCode::MustBeUsed {
            let line = starts.partition_point(|at| *at < problem.span.start as usize);
            found.entry(line).or_insert(problem.code);
        }
    }
    found
}

/// Calls to check, each in a line of its own, with what they need
struct Sheet<'t> {
    types: &'t [String],
    items: String,
    calls: Vec<String>,
}

impl<'t> Sheet<'t> {
    fn new(types: &'t [String]) -> Self {
        Self {
            types,
            items: "struct Key { own: Int }\n".to_string(),
            calls: Vec::new(),
        }
    }

    /// Whether each of the calls is taken, or why not
    fn answers(self, registry: &Registry) -> Vec<Option<ErrorCode>> {
        let mut text = self.items;
        text.push_str("fn calls(key: Key");
        for (at, ty) in self.types.iter().enumerate() {
            _ = write!(text, ", v{at}: {ty}");
        }
        text.push_str(") -> Int {\n");
        let first = text.matches('\n').count();
        for call in &self.calls {
            _ = writeln!(text, "let _ = {call}");
        }
        text.push_str("1\n}\nfn build() -> Result<Design> { Err(fault(\"none\")) }\n");
        let mut found = refused(text, registry);
        let answers = (first..first + self.calls.len())
            .map(|line| found.remove(&line))
            .collect();
        assert!(found.is_empty(), "other lines have errors: {found:?}");
        answers
    }
}

/// All types that a parameter can have, as a model writes them
fn all_types(registry: &Registry) -> Vec<String> {
    let mut all: BTreeSet<String> = registry.types().map(|ty| ty.to_string()).collect();
    for held in HELD {
        all.extend([
            held.to_string(),
            format!("List<{held}>"),
            format!("Option<{held}>"),
            format!("Option<List<{held}>>"),
            format!("Option<Option<{held}>>"),
            format!("List<List<{held}>>"),
            format!("Result<{held}>"),
            format!("({held}, {held})"),
            format!("({held}, Length)"),
        ]);
    }
    let all: Vec<String> = all.into_iter().collect();
    // a type such as `()` has values, and no name that a parameter could give it
    let mut text = String::new();
    for ty in &all {
        _ = writeln!(text, "struct {} {{ own: {ty} }}", big_name(text.len()));
    }
    let refused = refused(text, registry);
    let known = all.into_iter().enumerate();
    known
        .filter(|(line, _)| !refused.contains_key(line))
        .map(|(_, ty)| ty)
        .collect()
}

/// A name for a type that nothing else has
fn big_name(at: usize) -> String {
    let letters = at.to_string();
    let letters = letters.bytes().map(|digit| char::from(b'a' + digit - b'0'));
    format!("Own{}", letters.collect::<String>())
}

/// What two parameters of one call have to say about two values
struct Expected {
    call: String,
    /// Whether the values fit in the order that the call has, or in any order where it says nothing
    fits: bool,
    is_taken: bool,
}

/// What a thread found out about some pairs of types
#[derive(Default)]
struct Found {
    taken: usize,
    refused: usize,
    wrong: Vec<String>,
}

impl Found {
    /// Compares the answers of one sheet with what they have to be
    fn judge(&mut self, sheet: Sheet<'_>, expected: Vec<Expected>, registry: &Registry) {
        for (answer, own) in sheet.answers(registry).into_iter().zip(expected) {
            let Expected {
                call,
                fits,
                is_taken,
            } = own;
            self.taken += usize::from(is_taken);
            self.refused += usize::from(!is_taken);
            let is_right = match answer {
                None => is_taken,
                // names cure it, so it says them. What a loop gives is not known before its place is, so it may ask without need
                Some(ErrorCode::UnnamedArgument) => !is_taken || call.contains("for i in"),
                Some(_) => !is_taken && !fits,
            };
            if !is_right {
                self.wrong
                    .push(format!("{call} is taken: {is_taken}, but {answer:?}"));
            }
        }
    }
}

/// Does something for each type, in some threads
fn for_each_type<T: Send>(types: &[String], work: impl Fn(usize, &Registry) -> T + Sync) -> Vec<T> {
    let threads = available_parallelism().map_or(1, |all| all.get().min(8));
    let work = &work;
    let mut done: Vec<(usize, T)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads)
            .map(|thread| {
                scope.spawn(move || {
                    // a registry stays in its thread
                    let registry = sdk::registry();
                    let own = (thread..types.len()).step_by(threads);
                    own.map(|at| (at, work(at, &registry))).collect::<Vec<_>>()
                })
            })
            .collect();
        let all = running.into_iter().map(|own| own.join());
        all.flat_map(|own| own.expect("no thread fails")).collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, own)| own).collect()
}

/// All values as a model writes them, and those of them that each type takes by a name
struct Values {
    texts: Vec<String>,
    fitting: Vec<BTreeSet<usize>>,
}

impl Values {
    fn of(types: &[String]) -> Self {
        let mut texts: Vec<String> = (0..types.len()).map(|at| format!("v{at}")).collect();
        texts.extend(WRITTEN.map(String::from));
        let fitting = for_each_type(types, |at, registry| {
            let ty = &types[at];
            let mut sheet = Sheet::new(types);
            _ = writeln!(sheet.items, "fn takes(own: {ty}) -> Int {{ 1 }}");
            let calls = texts.iter().map(|value| format!("takes(own: {value})"));
            sheet.calls = calls.collect();
            let answers = sheet.answers(registry);
            let fits = answers.iter().enumerate().filter(|(_, own)| own.is_none());
            let fits: BTreeSet<usize> = fits.map(|(value, _)| value).collect();
            assert!(fits.contains(&at), "a {ty} does not fit a {ty}");
            fits
        });
        Self { texts, fitting }
    }

    /// Some values that the first type takes, the second one, or both. Another pair gets others
    fn for_pair(&self, one: usize, other: usize) -> Vec<usize> {
        let (a, b) = (&self.fitting[one], &self.fitting[other]);
        let turn = one + other;
        let some = |all: Vec<usize>, count: usize| {
            let from = turn % all.len().max(1);
            let turned = all[from..].iter().chain(&all[..from]);
            turned.take(count).copied().collect::<Vec<usize>>()
        };
        let common: Vec<usize> = a.intersection(b).copied().collect();
        // most types have nothing in common, or only `None` or `[]`, and there all goes alike
        let is_variable = |own: &usize| *own < self.fitting.len();
        let every = match common.iter().any(is_variable) {
            true => 1,
            false if common.is_empty() => 64,
            false => 24,
        };
        if !turn.is_multiple_of(every) {
            return Vec::new();
        }
        let mut found = some(common, 3);
        found.extend(some(a.difference(b).copied().collect(), 2));
        found.extend(some(b.difference(a).copied().collect(), 2));
        found
    }
}

/// Calls of functions, records and cases with these two types, by all pairs of some values
fn pairs_with(one: usize, types: &[String], values: &Values, registry: &Registry) -> Found {
    let first = &types[one];
    let mut found = Found::default();
    let mut sheet = Sheet::new(types);
    let mut expected = Vec::new();
    for (other, second) in types.iter().enumerate() {
        let tried = values.for_pair(one, other);
        if tried.is_empty() {
            continue;
        }
        _ = writeln!(
            sheet.items,
            "fn two{other}(a: {first}, b: {second}) -> Int {{ 1 }}
fn three{other}(k: Key, a: {first}, b: {second}) -> Int {{ 1 }}"
        );
        let form = big_name(other);
        let form = if (one + other).is_multiple_of(2) {
            _ = writeln!(
                sheet.items,
                "struct {form} {{ k: Key, a: {first}, b: {second} }}"
            );
            form
        } else {
            _ = writeln!(
                sheet.items,
                "enum {form} {{ None, Own(k: Key, a: {first}, b: {second}) }}"
            );
            format!("{form}.Own")
        };
        let (a, b) = (&values.fitting[one], &values.fitting[other]);
        // a variable goes by its name, wherever it stands, and a value beside it must not be meant for the same place
        if one != other {
            _ = writeln!(
                sheet.items,
                "fn first{other}(v{one}: {first}, v{other}: {second}) -> Int {{ 1 }}
fn last{other}(v{other}: {second}, v{one}: {first}) -> Int {{ 1 }}"
            );
            for w in tried.iter().filter(|w| **w != one) {
                let fits = b.contains(w);
                let is_taken = *w == other || fits && !a.contains(w);
                let w = &values.texts[*w];
                for call in [
                    format!("first{other}({w}, v{one})"),
                    format!("last{other}(v{one}, {w})"),
                ] {
                    expected.push(Expected {
                        call: format!("{call} with v{one}: {first}, v{other}: {second}"),
                        fits,
                        is_taken,
                    });
                    sheet.calls.push(call);
                }
            }
        }
        for v in &tried {
            for w in &tried {
                let in_turn = a.contains(v) && b.contains(w);
                let fits = in_turn || a.contains(w) && b.contains(v);
                // the first value of a call lies in the first place
                let after_first = in_turn && !a.contains(w);
                let has_one_place = |own: &usize| a.contains(own) != b.contains(own);
                let forced = fits && has_one_place(v) && has_one_place(w);
                let (v, w) = (&values.texts[*v], &values.texts[*w]);
                for (call, fits, is_taken) in [
                    (format!("two{other}({v}, {w})"), in_turn, after_first),
                    (format!("three{other}(key, {v}, {w})"), fits, forced),
                    (format!("key.three{other}({v}, {w})"), fits, forced),
                    (format!("{form}(key, {v}, {w})"), fits, forced),
                ] {
                    expected.push(Expected {
                        call: format!("{call} with a: {first}, b: {second}"),
                        fits,
                        is_taken,
                    });
                    sheet.calls.push(call);
                }
            }
        }
        // one text stays far below the most that is read
        if sheet.calls.len() > 5_000 {
            let full = std::mem::replace(&mut sheet, Sheet::new(types));
            found.judge(full, std::mem::take(&mut expected), registry);
        }
    }
    found.judge(sheet, expected, registry);
    found
}

#[test]
fn a_value_without_a_name_has_one_place_whatever_the_order() {
    let types = all_types(&sdk::registry());
    assert!(types.len() > 200, "only {} types", types.len());
    let values = Values::of(&types);
    let found = for_each_type(&types, |one, registry| {
        pairs_with(one, &types, &values, registry)
    });
    let taken: usize = found.iter().map(|own| own.taken).sum();
    let refused: usize = found.iter().map(|own| own.refused).sum();
    let wrong: Vec<&str> = found
        .iter()
        .flat_map(|own| own.wrong.iter().map(String::as_str))
        .collect();
    println!(
        "{} types, {taken} calls taken and {refused} refused",
        types.len()
    );
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong[..wrong.len().min(40)].join("\n")
    );
    assert!(
        taken > 10_000 && refused > 10_000,
        "{taken} taken, {refused} refused"
    );
}
