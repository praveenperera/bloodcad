//! What a design is judged by before it prints
//!
//! Every check runs, also after one has failed, so that one run shows all faults. They look at the
//! parts as files hold them, with rounded points. Only those for thin walls and overhangs look at
//! them as they were made, since rounding tilts flat faces a little

mod balance;
mod file;
mod fits;
mod foot;
mod gaps;
mod layout;
mod lying;
pub(crate) mod model;
mod relation;
mod width;

use feruscad_kernel::{Bounds, Limit, OverhangAngle, V3, in_parallel, limit_now};
use feruscad_units::{Length, Quantity};

use file::Filed;
pub(crate) use file::FiledSet;
pub(crate) use fits::MayOverlap;
pub(crate) use layout::{check_layout, check_without_layout};

use crate::name::Name;
use crate::piece::PieceSet;
use crate::printer::Printer;
use crate::report::{Answer, Basis, Subject, Verdict};
use crate::require::PartFit;
use crate::text::{point_text, size_text};

/// Faces that lean less than this from level count as hanging over, in degrees, unless the printer
/// has an angle of its own. Slopes of 45 degrees do not
pub(crate) const OVERHANG_DEGREES: f64 = 40.0;

/// Overlaps less deep than this count as contact, in mm
const TOUCH: f64 = 0.001;

/// What a check found
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Passed,
    /// It keeps nothing from being printed, and somebody should look at it
    Warned,
    Failed,
}

impl Outcome {
    fn answer(self, basis: Basis, subject: Subject, parts: &[&Name], text: String) -> Answer {
        let answer = match self {
            Self::Passed => Answer::new(subject, Verdict::Holds(basis), text),
            Self::Warned => Answer::warning(subject, Verdict::Holds(basis), text),
            Self::Failed => Answer::new(subject, Verdict::Fails(basis), text),
        };
        about(answer, parts)
    }
}

/// An answer for what nobody can tell
fn unclear(subject: Subject, parts: &[&Name], text: String) -> Answer {
    about(Answer::new(subject, Verdict::NotClear, text), parts)
}

fn about(answer: Answer, parts: &[&Name]) -> Answer {
    Answer {
        parts: parts.iter().map(|&n| n.clone()).collect(),
        ..answer
    }
}

fn mm(count: f64) -> Quantity {
    Length::mm(count).into()
}

fn count(n: usize) -> Quantity {
    Quantity::number(n as f64)
}

/// From which angle on faces hang over for a printer. A profile counts it from upright, and the
/// kernel from level
pub(crate) fn overhang_angle(printer: &Printer) -> OverhangAngle {
    let from_level = 90.0 - printer.max_overhang().in_degrees();
    OverhangAngle::new(from_level).expect("the profile keeps its angle in range")
}

/// Says where something is
fn inside(b: Bounds) -> String {
    let (size, at) = (size_text(b.size()), point_text(b.center()));
    format!("inside {size} around {at}")
}

/// Says where something is on a part that lies the way it prints, before it moves to its place on a
/// plate
fn inside_lying(b: Bounds) -> String {
    format!("{}, with the part turned the way it prints", inside(b))
}

/// The distance between two boxes along the axis where it is largest, below zero when they meet
fn box_gap(a: Bounds, b: Bounds) -> f64 {
    let gap = |axis: fn(V3) -> f64| (axis(a.low) - axis(b.high)).max(axis(b.low) - axis(a.high));
    gap(|p| p.x).max(gap(|p| p.y)).max(gap(|p| p.z))
}

/// Follows the parents of a node to the first one. Shortens the way for the next time
fn root(parent: &mut [usize], of: usize) -> usize {
    let mut at = of;
    while parent[at] != at {
        parent[at] = parent[parent[at]];
        at = parent[at];
    }
    at
}

/// Ends the checks when a limit of the budget came before a failure, which says nothing about the part
/// then. Whatever else fails is for the check to tell
fn unless_limited<T, E>(made: Result<T, E>) -> Result<Result<T, E>, Limit> {
    match (&made, limit_now()) {
        (Err(_), Some(limit)) => Err(limit),
        _ => Ok(made),
    }
}

/// A check of one piece, which adds its answers. Fails only when the budget is used up
type Check = fn(&Filed<'_>, &Printer, &mut Vec<Answer>) -> Result<(), Limit>;

/// What every check that does not depend on the plates found
pub(crate) struct Judged<'a> {
    /// The pieces that print as files hold them, for the check of the plates
    pub(crate) filed: FiledSet<'a>,
    pub(crate) answers: Vec<Answer>,
    /// What the fits let into each other
    pub(crate) overlaps: Vec<MayOverlap>,
}

impl PieceSet {
    /// The pieces as files hold them, without any answers
    pub(crate) fn filed(&self) -> FiledSet<'_> {
        FiledSet::new(self.pieces.iter().map(Filed::of).collect())
    }

    /// Every check that does not depend on the place of the pieces on the plates. `fits` are those
    /// of the design, and the joints of split parts have more
    ///
    /// The parts that nobody prints have to be sound in the files of the finished object, and nothing asks
    /// how they would print. All parts count for overlaps and fits
    ///
    /// When the budget ends it, there is nothing, so no plate can name a piece that nobody looked at
    pub(crate) fn judge(&self, fits: &[PartFit], printer: &Printer) -> Result<Judged<'_>, Limit> {
        let made = in_parallel(&self.pieces, |p| {
            let mut own = Vec::new();
            Filed::checked(p, &mut own).map(|filed| (filed, own))
        });
        let made: Result<Vec<_>, Limit> = made.into_iter().collect();
        let (mut filed, found): (Vec<Filed<'_>>, Vec<Vec<Answer>>) = made?.into_iter().unzip();
        let mut answers = found.concat();
        let bought = in_parallel(&self.references, |one| {
            let mut own = Vec::new();
            Filed::checked_reference(&one.piece, &mut own).map(|filed| (filed, own))
        });
        let checks: [Check; 3] = [
            |f, printer, answers| f.check_lying(printer, answers),
            |f, printer, answers| f.check_body_gaps(printer, answers),
            |f, printer, answers| {
                f.check_widths(printer, answers);
                Ok(())
            },
        ];
        let todo: Vec<_> = filed
            .iter()
            .flat_map(|f| checks.map(|check| (f, check)))
            .collect();
        let found = in_parallel(&todo, |(f, check)| {
            let mut own = Vec::new();
            check(f, printer, &mut own).map(|()| own)
        });
        for own in found {
            answers.extend(own?);
        }
        // behind all that prints, so that the numbers of the pieces stay as they are
        let count = filed.len();
        for made in bought {
            let (one, own) = made?;
            filed.push(one);
            answers.extend(own);
        }
        let fits = fits.iter().chain(&self.fits);
        let overlaps = fits::check(&filed, fits, printer, &mut answers);
        filed.truncate(count);
        Ok(Judged {
            filed: FiledSet::new(filed),
            answers,
            overlaps,
        })
    }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
