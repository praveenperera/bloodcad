//! From a design to one that may be printed

use std::fmt;

use bloodcad_kernel::Limit;
use bloodcad_units::{Length, Positive, Quantity, Volume};

use crate::checks::{check_layout, check_without_layout};
use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::inexact::{SizeRange, volume_error};
use crate::part::{Part, bounds_of};
use crate::piece::{Assembly, PrintedPiece};
use crate::place::Move;
use crate::plates::{Order, Plates};
use crate::point::Point3;
use crate::report::{Answer, Limits, Note, Report, Subject, Verdict};
use crate::require::{Requirement, Rule};

/// The answers that a caller goes on without, by their names. The report shows them
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Exceptions(Vec<String>);

impl Exceptions {
    /// No exceptions
    pub fn none() -> Self {
        Self::default()
    }

    /// Goes on without the answers of these names, as [`Answer::id`] gives them
    pub fn named<S: Into<String>>(ids: impl IntoIterator<Item = S>) -> Self {
        Self(ids.into_iter().map(Into::into).collect())
    }
}

/// A design that may be printed, with the report about it
///
/// It cannot be changed, so the report never travels with another shape
#[derive(Clone, Debug)]
pub struct Verified {
    design: Design,
    pub(crate) assembly: Assembly,
    /// Why there can be no files, for a design that somebody made an exception for
    pub(crate) plates: Result<Plates>,
    report: Report,
}

impl Verified {
    /// The design
    pub fn design(&self) -> &Design {
        &self.design
    }

    /// What the checks found
    pub fn report(&self) -> &Report {
        &self.report
    }

    /// Everything that prints, in the order of the parts. A split part has one entry for each piece
    /// and each loose pin
    pub fn pieces(&self) -> Vec<PrintedPiece> {
        self.assembly.printed(self.plates.as_ref().ok())
    }
}

/// A design with a requirement that does not hold, or that nothing can tell
#[derive(Clone, Debug)]
pub struct Refused {
    /// The design as it was
    pub design: Design,
    /// What the checks found
    pub report: Report,
    assembly: Assembly,
    plates: Option<Plates>,
}

impl Refused {
    /// Everything that would print, as [`Verified::pieces`] lists it. A part that cannot be laid on
    /// the bed or cut is missing, and an answer says why
    pub fn pieces(&self) -> Vec<PrintedPiece> {
        self.assembly.printed(self.plates.as_ref())
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the design is not verified")?;
        self.report
            .open()
            .try_for_each(|a| write!(f, "\n{} {a}", a.verdict.as_str()))
    }
}

impl std::error::Error for Refused {}

impl From<Box<Refused>> for Fault {
    fn from(refused: Box<Refused>) -> Self {
        let open: Vec<String> = refused
            .report
            .open()
            .map(|a| format!("{} {a}", a.verdict.as_str()))
            .collect();
        Self::new(FaultCode::NotVerified, "design", open.join("; "))
    }
}

impl Design {
    /// Looks at everything that the design has to hold, also after something fails
    ///
    /// Gives a design that can be exported when all answers hold, or are among the exceptions
    pub fn verify(self, exceptions: &Exceptions) -> std::result::Result<Verified, Box<Refused>> {
        let assembly = self.assembly();
        let plates = assembly.plates(self.printer.bed(), &Order::default());
        let report = self.report(&assembly, &plates, exceptions);
        if report.open().next().is_some() {
            Err(Box::new(Refused {
                design: self,
                report,
                assembly,
                plates: plates.ok(),
            }))
        } else {
            Ok(Verified {
                design: self,
                assembly,
                plates,
                report,
            })
        }
    }

    fn report(
        &self,
        assembly: &Assembly,
        plates: &Result<Plates>,
        exceptions: &Exceptions,
    ) -> Report {
        let mut answers: Vec<Answer> = assembly.answers.clone();
        let (filed, found) = assembly
            .judge(&self.fits, &self.printer)
            .unwrap_or_else(|limit| (Vec::new(), vec![not_judged(assembly, limit)]));
        answers.extend(found);
        let bed = self.printer.bed();
        answers.extend(match plates {
            Ok(plates) => check_layout(&filed, plates.iter(), bed),
            Err(fault) => check_without_layout(&filed, fault, bed),
        });
        for r in &self.requirements {
            answers.extend(
                self.parts
                    .iter()
                    .find(|p| p.name() == r.part())
                    .map(|part| meets(part, r)),
            );
        }
        let missing = self.printer.defaults();
        let mut notes = Vec::new();
        if !missing.is_empty() {
            let text = format!(
                "nobody has measured these values of the printer, so they are defaults: {}",
                missing.join(", ")
            );
            notes.push(Note { part: None, text });
        }
        // an exception that is about nothing would hide a mistake in its name
        for id in exceptions
            .0
            .iter()
            .filter(|&id| !answers.iter().any(|a| a.id() == *id))
        {
            notes.push(Note {
                part: None,
                text: format!("the exception \"{id}\" is about no requirement of this design"),
            });
        }
        Report {
            answers,
            exceptions: exceptions.0.clone(),
            notes,
            digest: self.digest(),
        }
    }
}

/// The answer in place of all others when the budget ends the checks. The run ends with that limit
/// too, whatever comes of the design
fn not_judged(assembly: &Assembly, limit: Limit) -> Answer {
    let text = format!("the checks ended before they knew: {limit}");
    Answer {
        parts: assembly.pieces.iter().map(|p| p.name.clone()).collect(),
        ..Answer::new(Subject::Bodies, Verdict::NotClear, text)
    }
}

fn meets(part: &Part, r: &Requirement) -> Answer {
    let bodies = part.bodies();
    let volume = bodies.iter().map(|b| b.solid().volume()).sum::<Volume>();
    let error = volume_error(&bodies);
    // facets can hold less than a round shape or, around a hole, more, so the answer is about what
    // prints and not about the shape behind it
    let facets = "it is about the facets that print, and round shapes have a little more or less";
    let (subject, verdict, measured, limits, mut assumptions) = match r.rule {
        Rule::VolumeAtMost(limit) => {
            let limit = limit.get();
            let verdict = judge(volume.in_mm3(), error.in_mm3(), limit.in_mm3(), true);
            (
                Subject::Volume,
                verdict,
                Quantity::from(volume),
                Limits::AtMost(limit.into()),
                vec![facets.into()],
            )
        }
        Rule::VolumeAtLeast(limit) => {
            let limit = limit.get();
            let verdict = judge(volume.in_mm3(), error.in_mm3(), limit.in_mm3(), false);
            (
                Subject::Volume,
                verdict,
                Quantity::from(volume),
                Limits::AtLeast(limit.into()),
                vec![facets.into()],
            )
        }
        Rule::MassAtMost { limit, density } => {
            let (limit, density) = (limit.get(), density.get());
            let mass = volume * density;
            let error = error * density;
            let verdict = judge(mass.in_grams(), error.in_grams(), limit.in_grams(), true);
            let assumptions = vec![
                facets.into(),
                format!("it prints without hollows, at {density}"),
            ];
            (
                Subject::Mass,
                verdict,
                Quantity::from(mass),
                Limits::AtMost(limit.into()),
                assumptions,
            )
        }
        Rule::Holds(ref what) => return what.judge(part),
        Rule::FitsIn(room) => {
            let made = bounds_of(&bodies, Move::NONE).map(|b| {
                let range = SizeRange::of(&bodies, Move::NONE);
                fits_in(part, b.size(), range, room.map(Positive::get))
            });
            return made.unwrap_or_else(|fault| Answer {
                parts: vec![part.name().clone()],
                ..Answer::new(Subject::Size, Verdict::NotClear, fault.to_string())
            });
        }
    };
    if error > Volume::ZERO {
        assumptions.push(format!(
            "a grid or fewer triangles rounded some faces, so the volume is off by up to {error}"
        ));
    }
    let text = "of material, without hollows".into();
    Answer {
        parts: vec![part.name().clone()],
        measured: Some(measured),
        limits: Some(limits),
        assumptions,
        ..Answer::new(subject, verdict, text)
    }
}

/// Whether a value that may be off by an `error` is within its limit. That is the most that it may be,
/// or else the least
fn judge(found: f64, error: f64, limit: f64, is_most: bool) -> Verdict {
    let (low, high) = (found - error, found + error);
    let (is_sure, is_out) = if is_most {
        (high <= limit, low > limit)
    } else {
        (low >= limit, high < limit)
    };
    if is_sure {
        Verdict::Holds
    } else if is_out {
        Verdict::Fails
    } else {
        Verdict::NotClear
    }
}

/// Compares the axis that is the farthest over its limit, or the closest to it
fn fits_in(part: &Part, size: Point3, range: SizeRange, room: [Length; 3]) -> Answer {
    let axes = ["x", "y", "z"];
    let sides = |of: Point3| [of.x, of.y, of.z];
    let size = sides(size);
    // how far each axis is over its limit
    let over = |of: Point3| {
        let of = sides(of);
        [0, 1, 2].map(|axis| (of[axis] - room[axis]).in_mm())
    };
    let (verdict, axis) = judge_sides(over(range.least), over(range.most));
    let mut assumptions = Vec::new();
    let error = sides(range.most)[axis] - size[axis];
    if error > Length::ZERO {
        assumptions.push(format!(
            "a grid or fewer triangles rounded some faces, so this size may be up to {error} larger"
        ));
    }
    let text = format!("along {}, as modeled", axes[axis]);
    Answer {
        parts: vec![part.name().clone()],
        measured: Some(size[axis].into()),
        limits: Some(Limits::AtMost(room[axis].into())),
        assumptions,
        ..Answer::new(Subject::Size, verdict, text)
    }
}

/// The verdict on three axes, and the one that it is about. Takes how far each is surely over its
/// limit and how far it may be, in mm. Nothing is clear when one of these is not a number
fn judge_sides(sure: [f64; 3], possible: [f64; 3]) -> (Verdict, usize) {
    // one kind of it sorts above all numbers and the other below, and neither is above the slack
    let is_unknown = |&axis: &usize| sure[axis].is_nan() || possible[axis].is_nan();
    if let Some(axis) = (0..3).find(is_unknown) {
        return (Verdict::NotClear, axis);
    }
    let worst = |over: [f64; 3]| {
        let axis = (0..3).max_by(|&a, &b| over[a].total_cmp(&over[b]));
        axis.expect("there are three axes")
    };
    let (is_out, may_be_out) = (worst(sure), worst(possible));
    // a size from a sum of others is off by its rounding
    let slack = 1e-9;
    if sure[is_out] > slack {
        (Verdict::Fails, is_out)
    } else if possible[may_be_out] > slack {
        (Verdict::NotClear, may_be_out)
    } else {
        (Verdict::Holds, may_be_out)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
