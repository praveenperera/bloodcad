//! From a design to one that may be printed

use std::fmt;

use feruscad_kernel::Limit;
use feruscad_units::{Length, Positive, Quantity, Volume};

use crate::answers::Answers;
use crate::checks::{Judged, MayOverlap, check_layout, check_without_layout};
use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::inexact::{SizeRange, volume_error};
use crate::part::{Part, PartRole, bounds_of};
use crate::piece::{PieceSet, PrintedPiece};
use crate::place::Move;
use crate::plates::{Order, Plates};
use crate::point::Point3;
use crate::report::{Answer, Basis, Limits, Note, Report, Subject, Verdict};
use crate::require::{PartRule, Rule};

/// The answers that a caller goes on without, by their names as [`Answer::id`] gives them. The
/// report shows them
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exceptions {
    /// Each has to be about an answer. A name that no answer has is likely a slip, so the design is
    /// refused, and [`Refused::unknown`] has the name
    Named(Vec<String>),
    /// Those about no answer do nothing, and a note tells them
    ///
    /// This is for one model in many sizes, as a part or a fit may be gone in some of them
    IfThere(Vec<String>),
}

impl Exceptions {
    /// No exceptions
    pub const fn none() -> Self {
        Self::Named(Vec::new())
    }

    /// Goes on without the answers of these names, all of which have to be there
    pub fn named<S: Into<String>>(ids: impl IntoIterator<Item = S>) -> Self {
        Self::Named(ids.into_iter().map(Into::into).collect())
    }

    /// Goes on without those answers of these names that are there
    pub fn if_there<S: Into<String>>(ids: impl IntoIterator<Item = S>) -> Self {
        Self::IfThere(ids.into_iter().map(Into::into).collect())
    }

    fn ids(&self) -> &[String] {
        let (Self::Named(ids) | Self::IfThere(ids)) = self;
        ids
    }
}

fn about_nothing(id: &str) -> String {
    format!("the exception \"{id}\" is about no requirement of this design")
}

/// A design that may be printed, with the report about it
///
/// It cannot be changed, so the report never travels with another shape
#[derive(Clone, Debug)]
pub struct Verified {
    design: Design,
    pub(crate) set: PieceSet,
    /// Why there can be no files, for a design that somebody made an exception for
    pub(crate) plates: Result<Plates>,
    pieces: Vec<PrintedPiece>,
    report: Report,
    /// Which parts the fits let into each other, for whoever checks the files
    pub(crate) overlaps: Vec<MayOverlap>,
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
    pub fn pieces(&self) -> &[PrintedPiece] {
        &self.pieces
    }
}

/// A design with a requirement that does not hold or that nothing can tell, or with an exception
/// that is about nothing
#[derive(Clone, Debug)]
pub struct Refused {
    /// The design as it was
    pub design: Design,
    /// What the checks found
    pub report: Report,
    /// Those of [`Exceptions::Named`] that no answer has the name of. All answers may hold beside
    /// them
    pub unknown: Vec<String>,
    pieces: Vec<PrintedPiece>,
}

impl Refused {
    /// Everything that would print, as [`Verified::pieces`] lists it. A part that cannot be laid on
    /// the bed or cut is missing, and an answer says why
    pub fn pieces(&self) -> &[PrintedPiece] {
        &self.pieces
    }

    /// All that stands in the way
    fn reasons(&self) -> Vec<String> {
        let open = self.report.open();
        let open = open.map(|a| format!("{} {a}", a.verdict.as_str()));
        let unknown = self.unknown.iter().map(|id| about_nothing(id));
        open.chain(unknown).collect()
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the design is not verified")?;
        let mut reasons = self.reasons().into_iter();
        reasons.try_for_each(|reason| write!(f, "\n{reason}"))
    }
}

impl std::error::Error for Refused {}

impl From<Box<Refused>> for Fault {
    fn from(refused: Box<Refused>) -> Self {
        Self::new(
            FaultCode::NotVerified,
            "design",
            refused.reasons().join("; "),
        )
    }
}

impl Design {
    /// Looks at everything that the design has to hold, also after something fails
    ///
    /// Gives a design that can be exported when all answers hold, or are among the exceptions, and
    /// each of [`Exceptions::Named`] is about one of them
    pub fn verify(self, exceptions: &Exceptions) -> std::result::Result<Verified, Box<Refused>> {
        let set = self.piece_set();
        let plates = set.plates(self.printer.area(), &Order::default());
        let (mut report, overlaps) = self.report(&set, &plates, exceptions);
        let is_known = |id: &String| report.answers.iter().any(|a| a.id() == *id);
        let strange = exceptions.ids().iter().filter(|id| !is_known(id));
        let strange: Vec<String> = strange.cloned().collect();
        let unknown = match exceptions {
            Exceptions::Named(_) => strange,
            Exceptions::IfThere(_) => {
                let note = |id: &String| Note {
                    part: None,
                    text: about_nothing(id),
                };
                report.notes.extend(strange.iter().map(note));
                Vec::new()
            }
        };
        let pieces = set.printed(plates.as_ref().ok());
        if !unknown.is_empty() || report.open().next().is_some() {
            Err(Box::new(Refused {
                design: self,
                report,
                unknown,
                pieces,
            }))
        } else {
            Ok(Verified {
                design: self,
                set,
                plates,
                pieces,
                report,
                overlaps,
            })
        }
    }

    /// The report, and which parts the fits let into each other
    fn report(
        &self,
        set: &PieceSet,
        plates: &Result<Plates>,
        exceptions: &Exceptions,
    ) -> (Report, Vec<MayOverlap>) {
        let mut answers: Vec<Answer> = set.answers.clone();
        let mut overlaps = Vec::new();
        match set.judge(&self.fits, &self.printer) {
            Ok(Judged {
                filed,
                answers: found,
                overlaps: allowed,
            }) => {
                answers.extend(found);
                overlaps = allowed;
                let area = self.printer.area();
                answers.extend(match plates {
                    Ok(plates) => check_layout(&filed, plates.iter(), area),
                    Err(fault) => check_without_layout(&filed, fault, area),
                });
            }
            Err(limit) => answers.push(not_judged(set, limit)),
        }
        for r in &self.requirements {
            answers.extend(r.moving_answers(
                &self.parts,
                &self.fits,
                self.rigid_groups(),
                &self.printer,
            ));
            answers.extend(r.rule().and_then(|rule| {
                let part = self.parts.iter().find(|p| *p.name() == rule.part)?;
                Some(meets(part, rule, set))
            }));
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
        notes.extend(self.tips(set, &answers));
        let report = Report {
            answers: Answers::gather(answers),
            exceptions: exceptions.ids().to_vec(),
            notes,
            digest: self.digest(),
        };
        (report, overlaps)
    }
}

/// The answer in place of all others when the budget ends the checks. The run ends with that limit
/// too, whatever comes of the design
fn not_judged(set: &PieceSet, limit: Limit) -> Answer {
    let text = format!("the checks ended before they knew: {limit}");
    Answer {
        parts: set.finished().map(|p| p.name.clone()).collect(),
        ..Answer::new(Subject::Bodies, Verdict::NotClear, text)
    }
}

/// The volume of the facets of a part as modeled. The bodies of one that nobody prints may be in each
/// other, and what they share counts once
fn volume_of(part: &Part, set: &PieceSet) -> Result<Volume> {
    Ok(match part.role() {
        PartRole::Printed => part.bodies().iter().map(|b| b.solid().volume()).sum(),
        PartRole::Reference => {
            let placed = set
                .references
                .iter()
                .find(|one| &one.piece.name == part.name());
            let volume = match placed {
                Some(one) => one.piece.placed.volume(),
                None => part.whole()?.volume(),
            };
            Volume::mm3(volume)
        }
    })
}

/// Whether a part meets a requirement
fn meets(part: &Part, r: &PartRule, set: &PieceSet) -> Answer {
    let bodies = part.bodies();
    let untold = |fault: Fault| Answer {
        parts: vec![part.name().clone()],
        ..Answer::new(r.subject(), Verdict::NotClear, fault.to_string())
    };
    if let Rule::FitsIn(room) = r.rule {
        let made = bounds_of(&bodies, Move::NONE).map(|b| {
            let range = SizeRange::of(&bodies, Move::NONE);
            fits_in(part, b.size(), range, room.map(Positive::get))
        });
        return made.unwrap_or_else(untold);
    }
    let modeled = match volume_of(part, set) {
        Ok(volume) => volume,
        Err(fault) => return untold(fault),
    };
    let taken = set.taken_by_relief(part);
    let volume = modeled - taken.unwrap_or(Volume::ZERO);
    let error = volume_error(&bodies);
    // facets can hold less than a round shape or, around a hole, more, so the answer is about the
    // facets and not about the shape behind them
    let (facets, filled) = match part.role() {
        PartRole::Printed => (
            "it is about the facets that print, and round shapes have a little more or less",
            "it prints without hollows",
        ),
        PartRole::Reference => (
            "it is about the facets of the model, and round shapes have a little more or less",
            "it is as solid as its model",
        ),
    };
    let (verdict, measured, limits, mut assumptions) = match r.rule {
        Rule::VolumeAtMost(limit) => {
            let limit = limit.get();
            let verdict = judge(volume.in_mm3(), error.in_mm3(), limit.in_mm3(), true);
            (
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
            let assumptions = vec![facets.into(), format!("{filled}, at {density}")];
            (
                verdict,
                Quantity::from(mass),
                Limits::AtMost(limit.into()),
                assumptions,
            )
        }
        Rule::FitsIn(_) => unreachable!("size is checked before measuring volume"),
    };
    let verdict = match taken {
        Some(taken) => {
            if taken > Volume::ZERO {
                assumptions.push(format!(
                    "the relief of its first layer took {taken} of what was modeled"
                ));
            }
            verdict
        }
        None => {
            let unknown = "its first layer could not be narrowed, so this counts it as modeled";
            assumptions.push(unknown.into());
            Verdict::NotClear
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
        ..Answer::new(r.subject(), verdict, text)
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
        Verdict::Holds(Basis::Bounded)
    } else if is_out {
        Verdict::Fails(Basis::Bounded)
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
        (Verdict::Fails(Basis::Bounded), is_out)
    } else if possible[may_be_out] > slack {
        (Verdict::NotClear, may_be_out)
    } else {
        (Verdict::Holds(Basis::Bounded), may_be_out)
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
