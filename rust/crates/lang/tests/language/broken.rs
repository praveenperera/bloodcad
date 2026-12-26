//! Broken and random texts. Each one gets an answer in a short time, and none ends the program

use std::panic::catch_unwind;
use std::time::{Duration, Instant};

use feruscad::Printer;
use feruscad_lang::diagnostic::{Code, Severity};
use feruscad_lang::source::Source;
use feruscad_lang::{Job, Limits, Outcome, calls, codes, explain, format, run};

/// Texts in one run of the tests. `FERUSCAD_FUZZ_TEXTS` asks for more
const TEXTS: u64 = 3_000;
/// More than any text here takes to check, by far: the largest is some 200 lines, and the build may be a slow one
const LONGEST_CHECK: Duration = Duration::from_secs(2);

/// Forms of a zero, which takes its type from its place
const ZEROS: [&str; 9] = [
    "0",
    "{ 0 }",
    "(if true { 0 } else { 0 })",
    "(match true { true => 0, false => { 0 } })",
    "[0, 0][0]",
    "(0, 0)",
    "[0, 0]",
    "Some(0)",
    "(for _i in 0..2 { 0 })",
];

/// Lines with values of one kind in blocks, rounds and arms, and zeros in all that can hold one
const NESTED: &str = "let wide = width > 1mm
let corner = if wide { (0, 0) } else { (1mm, 2mm) }
let rows = if wide { [[0], []] } else { [[1mm]] }
let named = if wide { [(0, \"a\")] } else { [(5mm, \"b\")] }
let found = if wide { Some(0) } else { Some(5mm) }
let kept = for i in 0..3 with sum = 10mm { let x = i * 1mm
let y = if i == 1 { let z = x + 100mm
z } else { x }
sum + y + x }
let f = match found { Some(g) => { let h = g + corner.x
h } None => kept }
let turned: List<(Text, Angle)> = [(\"a\", 0)]
for i in { let n = 2
n }..{ let m = 5
m } { dbg((i, turned[0], f, rows, named)) }";

/// Random numbers that are the same in every run
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, end: usize) -> usize {
        (self.next() % end.max(1) as u64) as usize
    }

    fn one<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

/// Models to break: those of the repository and of the page about the language, and both sides of every explanation
fn seeds() -> Vec<String> {
    let models = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models");
    let mut seeds: Vec<String> = std::fs::read_dir(models)
        .expect("the models are there")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| path.extension().is_some_and(|end| end == "fcad"))
        .map(|path| std::fs::read_to_string(path).expect("a model is text"))
        .collect();
    assert!(seeds.len() >= 3, "the models moved");
    // those of the page about the language, which has one for faces and edges
    let page = include_str!("../../../../docs/language.md");
    let shown = page.split("```fcad\n").skip(1);
    seeds.extend(shown.filter_map(|rest| rest.split_once("```").map(|(text, _)| text.into())));
    seeds.sort();
    seeds.push(super::model::around(NESTED));
    for code in codes() {
        let explanation = explain(code).expect("every code has an explanation");
        for lines in [explanation.wrong, explanation.right].into_iter().flatten() {
            seeds.push(super::model::around(lines));
        }
    }
    seeds
}

/// Pieces that a text is cut into: words, numbers with their units, signs and spaces
fn pieces(text: &str) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    let mut last = None;
    for letter in text.chars() {
        let kind = match letter {
            _ if letter.is_alphanumeric() || letter == '_' => 0,
            _ if letter.is_whitespace() => 1,
            _ => 2,
        };
        match pieces.last_mut() {
            Some(piece) if last == Some(kind) && kind != 2 => piece.push(letter),
            _ => pieces.push(letter.to_string()),
        }
        last = Some(kind);
    }
    pieces
}

/// Words and signs that mean something, and some that mean nothing anywhere
fn vocabulary() -> Vec<String> {
    let signs = "( ) [ ] { } , . : ; ? ! | || & && = == != < > <= >= + - * / % ^ ^2 -> => .. ..= _ \" ' // /// //! /* */ # @ \\ \n \u{0} \u{feff} é 🦀 \u{202e} let fn input struct enum match if else for in with return true false null mut while loop pub use import const self 0 1 -1 0mm 1mm 1e999mm 1e-999 99999999999999999999 0x10 1_000 5% 1.5.2 3mm2 2kg 10N 20degC 3MPa 45deg 1turn Length Int Number Text Bool Point2 Point3 List<Length> Option<Length> Result<Solid> Solid Drawing Loop Path Design X Z GROUND printer Ok( Err( Some( None";
    let mut words: Vec<String> = signs.split(' ').map(String::from).collect();
    words.extend(calls(None).into_iter().map(|call| {
        let name = call.signature.split(['(', ':']).next().unwrap_or_default();
        format!("{name}(")
    }));
    words
}

fn is_number(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_ascii_digit())
}

fn broken(random: &mut Random, seeds: &[String], words: &[String]) -> String {
    let seed = random.one(seeds).clone();
    let mut pieces = pieces(&seed);
    match random.below(14) {
        // nothing of a model at all
        0 => {
            let count = random.below(60);
            return (0..count)
                .map(|_| random.one(words).clone() + if random.below(3) == 0 { "" } else { " " })
                .collect();
        }
        1 => {
            let count = random.below(200);
            return (0..count)
                .filter_map(|_| char::from_u32(random.below(0x3000) as u32))
                .collect();
        }
        // zeros alone, in a model that often still runs
        12 | 13 => {
            let mut pieces = self::pieces(&super::model::around(NESTED));
            for _ in 0..=random.below(4) {
                let numbers: Vec<usize> = (0..pieces.len())
                    .filter(|at| is_number(&pieces[*at]))
                    .collect();
                pieces[*random.one(&numbers)] = random.one(&ZEROS).to_string();
            }
            return pieces.concat();
        }
        // much of one thing
        2 => {
            let at = random.below(pieces.len());
            let count = 1 << random.below(14);
            let word = random.one(words).clone();
            pieces.insert(at, word.repeat(count));
        }
        // the end is missing
        3 => {
            let at = random.below(pieces.len());
            pieces.truncate(at);
        }
        _ => {
            for _ in 0..=random.below(4) {
                let at = random.below(pieces.len());
                let other = random.below(pieces.len());
                match random.below(7) {
                    0 => {
                        pieces.remove(at);
                    }
                    1 => pieces[at] = random.one(words).clone(),
                    2 => pieces.insert(at, random.one(words).clone()),
                    3 => pieces.swap(at, other),
                    // a zero in one of its forms in the place of a number
                    6 => {
                        if let Some(next) = pieces[at..].iter().position(|piece| is_number(piece)) {
                            pieces[at + next] = random.one(&ZEROS).to_string();
                        }
                    }
                    // a stretch goes, or comes twice
                    4 => {
                        let end = (at + random.below(12)).min(pieces.len());
                        pieces.drain(at..end);
                    }
                    _ => {
                        let end = (at + random.below(12)).min(pieces.len());
                        let copy = pieces[at..end].to_vec();
                        let other = other.min(pieces.len());
                        pieces.splice(other..other, copy);
                    }
                }
                if pieces.is_empty() {
                    break;
                }
            }
        }
    }
    pieces.concat()
}

/// The text without the space that a formatter may change
fn without_space(text: &str) -> String {
    text.chars()
        .filter(|own| !(own.is_whitespace() || *own == '\u{feff}'))
        .collect()
}

fn outcome_of(source: &Source) -> Outcome {
    run(&Job {
        source,
        sizes: &[],
        printer: Printer::unmeasured(),
        limits: Limits {
            steps: 20_000,
            elements: 20_000,
            letters: 100_000,
            triangles: 20_000,
            memory: 1_000_000_000,
            // the threads of a step also do work of the tests beside this one, so the clock may run far longer than
            // the model needs. The other limits do not depend on that
            time: Duration::from_secs(60),
        },
        read: &|_| Err(std::io::ErrorKind::NotFound.into()),
    })
}

/// The codes of everything that a run tells, in the order of the text
fn told(outcome: &Outcome) -> Vec<Code> {
    outcome
        .checked
        .problems
        .iter()
        .map(|own| own.code)
        .collect()
}

fn answers(text: &str) -> usize {
    let source = Source::new("broken.fcad", text);
    let outcome = outcome_of(&source);
    let checked = &outcome.checked;
    assert!(
        outcome.check_time < LONGEST_CHECK,
        "checking took {:?}",
        outcome.check_time
    );
    for problem in &checked.problems {
        assert!(
            problem.code != Code::Internal,
            "{}",
            problem.render(&source)
        );
        // a place inside of a letter would end the program here
        problem.render(&source);
    }
    let errors = checked
        .problems
        .iter()
        .filter(|problem| problem.severity == Severity::Error)
        .count();
    assert!(
        errors > 0 || outcome.design.is_some(),
        "neither a design nor an error"
    );
    if let Ok(formatted) = format(&source) {
        let again = Source::new("formatted.fcad", formatted.as_str());
        let twice = format(&again).expect("a formatted text is read again");
        assert_eq!(formatted, twice, "a second run changes the text again");
        assert_eq!(
            told(&outcome),
            told(&outcome_of(&again)),
            "the formatted text means something else:\n{formatted}"
        );
        if !text.contains([';', ',']) && !text.contains("::") {
            assert_eq!(without_space(text), without_space(&formatted));
        }
    }
    errors
}

#[test]
fn every_text_gets_an_answer() {
    let texts = std::env::var("FERUSCAD_FUZZ_TEXTS")
        .ok()
        .map_or(TEXTS, |count| count.parse().expect("a number of texts"));
    let first = std::env::var("FERUSCAD_FUZZ_FIRST")
        .ok()
        .map_or(0, |seed| seed.parse().expect("the number of a text"));
    let (seeds, words) = (seeds(), vocabulary());
    let start = Instant::now();
    let mut refused = 0;
    let mut slowest = (Duration::ZERO, 0);
    for number in first..first + texts {
        let text = broken(&mut Random(number), &seeds, &words);
        let began = Instant::now();
        let errors = catch_unwind(|| answers(&text));
        let took = began.elapsed();
        slowest = slowest.max((took, number));
        match errors {
            Ok(errors) => refused += u64::from(errors > 0),
            Err(_) => {
                let shown: String = text.chars().take(6_000).collect();
                panic!("text {number} ends the program:\n{shown}");
            }
        }
    }
    println!(
        "{texts} texts, {refused} refused, in {:?}. The slowest, {}, took {:?}",
        start.elapsed(),
        slowest.1,
        slowest.0
    );
    // most texts are broken, and some still are models
    assert!(refused > texts / 2, "{refused} of {texts}");
}
