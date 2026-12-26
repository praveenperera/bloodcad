//! Every check, on parts whose numbers are known by hand

mod balance;
mod bodies;
mod file;
mod fits;
mod foot;
mod gaps;
mod layout;
mod part;
mod reach;
mod relief;
mod thin;
mod tip;
mod width;

use std::sync::Arc;

use feruscad_kernel::{
    Affine, BoxPosition, Loop, Profile, Solid, Tolerance, V2, V3, block, extrude, v2, v3,
};

use super::Outcome;
use crate::design::Design;
use crate::part::{Body, Part};
use crate::place::Move;
use crate::printer::Printer;
use crate::report::{Answer, Limits, Subject, Verdict};
use crate::require::PartFit;
use crate::verify::Exceptions;
use crate::{Filament, mm};

/// A block around a place
fn cube(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

/// A block between two places along each axis
fn span((x0, x1): (f64, f64), (y0, y1): (f64, f64), (z0, z1): (f64, f64)) -> Solid {
    let size = v3(x1 - x0, y1 - y0, z1 - z0);
    block(size, BoxPosition::Corner(v3(x0, y0, z0))).unwrap()
}

/// A post on the bed with a corner at the origin
fn post(side: f64, height: f64) -> Solid {
    span((0.0, side), (0.0, side), (0.0, height))
}

fn shifted(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    s.moved(Affine::shift(v3(x, y, z))).unwrap()
}

fn joined(a: &Solid, b: &Solid) -> Solid {
    a.union(b).unwrap()
}

fn without(a: &Solid, b: &Solid) -> Solid {
    a.cut(b).unwrap()
}

fn outline(corners: &[(f64, f64)]) -> Profile {
    let corners: Vec<V2> = corners.iter().map(|&(x, y)| v2(x, y)).collect();
    Profile::new(Loop::polygon(&corners).unwrap()).unwrap()
}

/// A polygon that rises along z
fn prism(corners: &[(f64, f64)], height: f64) -> Solid {
    extrude(&outline(corners), height, Tolerance::STANDARD).unwrap()
}

fn sdk(s: &Solid) -> crate::Solid {
    crate::Solid(Arc::new(s.clone()))
}

fn part(name: &str, s: &Solid) -> Part {
    Part::new(name, &sdk(s)).unwrap()
}

fn thing(s: &Solid) -> Part {
    part("thing", s)
}

fn body(name: &str, s: &Solid, ink: Option<&Filament>) -> Body {
    Body::plain(crate::Name::new(name).unwrap(), sdk(s).0, ink.cloned())
}

fn turned(p: &Part, by: Affine) -> Part {
    p.with_print(Move(by)).unwrap()
}

/// Every answer about a design, whether it holds or not
fn answers_with(printer: &Printer, parts: Vec<Part>, fits: Vec<PartFit>) -> Vec<Answer> {
    answers_of(Design::new(printer, parts, fits, vec![]).unwrap())
}

fn answers_of(design: Design) -> Vec<Answer> {
    match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().answers.to_vec(),
        Err(refused) => {
            assert!(refused.report.open().next().is_some());
            refused.report.answers.to_vec()
        }
    }
}

fn answers(parts: Vec<Part>) -> Vec<Answer> {
    answers_with(&Printer::unmeasured(), parts, vec![])
}

/// The answers that a person has to look at
fn found(answers: Vec<Answer>) -> Vec<Answer> {
    let is_open = |a: &Answer| a.verdict.is_open() || a.is_warning;
    answers.into_iter().filter(is_open).collect()
}

/// The only answer about a part that a person has to look at
#[track_caller]
fn fault(p: Part) -> Answer {
    let name = p.name().clone();
    let all = found(answers(vec![p]));
    let [only] = &all[..] else {
        panic!("{} answers: {all:#?}", all.len())
    };
    assert_eq!(only.parts, [name]);
    only.clone()
}

/// The answers of one kind
fn of(subject: Subject, answers: Vec<Answer>) -> Vec<Answer> {
    answers
        .into_iter()
        .filter(|a| a.subject == subject)
        .collect()
}

/// The answer of this kind for a part, whatever came of it
#[track_caller]
fn look(subject: Subject, p: Part) -> Answer {
    let mut all = of(subject, answers(vec![p]));
    assert_eq!(all.len(), 1);
    all.remove(0)
}

fn outcome(a: &Answer) -> Option<Outcome> {
    match (a.verdict, a.is_warning) {
        (Verdict::Holds(_), false) => Some(Outcome::Passed),
        (Verdict::Holds(_), true) => Some(Outcome::Warned),
        (Verdict::Fails(_), _) => Some(Outcome::Failed),
        (Verdict::NotClear | Verdict::NotSupported | Verdict::Skipped, _) => None,
    }
}

fn number(a: &Answer) -> Option<f64> {
    a.measured.map(|q| q.value)
}

fn least(a: &Answer) -> Option<f64> {
    match a.limits {
        Some(Limits::AtLeast(x) | Limits::Between(x, _)) => Some(x.value),
        _ => None,
    }
}

fn most(a: &Answer) -> Option<f64> {
    match a.limits {
        Some(Limits::AtMost(x) | Limits::Between(_, x)) => Some(x.value),
        _ => None,
    }
}

#[track_caller]
fn assert_is(a: &Answer, subject: Subject, wanted: Outcome, measured: f64) {
    assert_eq!((a.subject, outcome(a)), (subject, Some(wanted)), "{a}");
    let off = number(a).map(|x| (x - measured).abs());
    assert!(off.is_some_and(|off| off < 1e-6), "{measured} in {a}");
}

#[track_caller]
fn assert_says(a: &Answer, words: &str) {
    assert!(a.text.contains(words), "\"{words}\" in \"{}\"", a.text);
}
