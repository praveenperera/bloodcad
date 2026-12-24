//! From a design to one that may be printed

use std::fmt;

use bloodcad_units::{Length, Quantity};

use crate::design::Design;
use crate::fault::{Fault, FaultCode, Result};
use crate::part::{Part, bounds_of};
use crate::place::Move;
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
}

/// A design with a requirement that does not hold, or that nothing can tell
#[derive(Clone, Debug)]
pub struct Refused {
    /// The design as it was
    pub design: Design,
    /// What the checks found
    pub report: Report,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the design is not verified")?;
        self.report
            .open()
            .try_for_each(|a| write!(f, "\n{} {}: {}", a.verdict.as_str(), a.id(), a.text))
    }
}

impl std::error::Error for Refused {}

impl From<Box<Refused>> for Fault {
    fn from(refused: Box<Refused>) -> Self {
        let open: Vec<String> = refused
            .report
            .open()
            .map(|a| format!("{} {} ({})", a.id(), a.verdict.as_str(), a.text))
            .collect();
        Self::new(FaultCode::NotVerified, "design", open.join("; "))
    }
}

impl Design {
    /// Looks at everything that the design has to hold, also after something fails
    ///
    /// Gives a design that can be exported when all answers hold, or are among the exceptions
    pub fn verify(self, exceptions: &Exceptions) -> std::result::Result<Verified, Box<Refused>> {
        let report = self.report(exceptions);
        if report.open().next().is_some() {
            Err(Box::new(Refused {
                design: self,
                report,
            }))
        } else {
            Ok(Verified {
                design: self,
                report,
            })
        }
    }

    fn report(&self, exceptions: &Exceptions) -> Report {
        let mut answers: Vec<Answer> = Vec::new();
        for part in &self.parts {
            answers.push(sound(part));
            answers.push(
                self.on_the_bed(part)
                    .unwrap_or_else(|fault| unknown(Subject::Bed, part, fault.to_string())),
            );
            let text = "the checks of walls, contact, overhangs and gaps do not exist in the Rust engine yet";
            answers.push(unknown(Subject::Printing, part, text.into()));
        }
        for fit in &self.fits {
            let parts = fit.parts().map(Clone::clone).to_vec();
            let text = "the check of a fit does not exist in the Rust engine yet";
            answers.push(Answer {
                parts,
                ..answer(Subject::Fit, Verdict::NotSupported, text.into())
            });
        }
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

    /// Whether the part has room on the bed, as it is or after a quarter turn
    fn on_the_bed(&self, part: &Part) -> Result<Answer> {
        let size = bounds_of(&part.bodies(), part.options().print)?.size();
        let bed = self.printer.bed();
        let fits = |x: Length, y: Length| x <= bed.width && y <= bed.depth;
        let has_room = size.z <= bed.height && (fits(size.x, size.y) || fits(size.y, size.x));
        let is_split = !part.seams().is_empty();
        let (verdict, text) = match (has_room, is_split) {
            (_, true) => (
                Verdict::NotSupported,
                "the pieces of a split part do not exist in the Rust engine yet".into(),
            ),
            (true, false) => (Verdict::Holds, format!("it takes {size} of the bed")),
            (false, false) => (
                Verdict::Fails,
                format!(
                    "it takes {size}, and the bed has ({}, {}, {})",
                    bed.width, bed.depth, bed.height
                ),
            ),
        };
        Ok(Answer {
            parts: vec![part.name().clone()],
            ..answer(Subject::Bed, verdict, text)
        })
    }
}

fn answer(subject: Subject, verdict: Verdict, text: String) -> Answer {
    Answer {
        subject,
        parts: Vec::new(),
        verdict,
        measured: None,
        limits: None,
        place: None,
        text,
        assumptions: Vec::new(),
    }
}

fn unknown(subject: Subject, part: &Part, text: String) -> Answer {
    Answer {
        parts: vec![part.name().clone()],
        ..answer(subject, Verdict::NotSupported, text)
    }
}

/// A solid is closed and sound by its type
fn sound(part: &Part) -> Answer {
    let text = "every step that made it proved its surface closed".into();
    let assumptions = vec!["the numbers of a file are rounded, which this does not cover".into()];
    Answer {
        parts: vec![part.name().clone()],
        assumptions,
        ..answer(Subject::Sound, Verdict::Holds, text)
    }
}

/// How far facets may leave the size of a round shape, as a share of a volume
const FACET_SHARE: f64 = 0.005;

fn meets(part: &Part, r: &Requirement) -> Answer {
    let bodies = part.bodies();
    let volume = bodies
        .iter()
        .map(|b| b.solid().volume())
        .sum::<bloodcad_units::Volume>();
    let facets = "facets make a round shape up to 0.5 % smaller than its formula";
    // the measure of the facets is exact, but that of the round shape behind them may lie a little
    // above
    let judge = |found: f64, limit: f64, is_most: bool| {
        let high = found * (1.0 + FACET_SHARE);
        let (is_sure, is_out) = if is_most {
            (high <= limit, found > limit)
        } else {
            (found >= limit, high < limit)
        };
        if is_sure {
            Verdict::Holds
        } else if is_out {
            Verdict::Fails
        } else {
            Verdict::NotClear
        }
    };
    let (subject, verdict, measured, limits, assumptions) = match r.rule {
        Rule::VolumeAtMost(limit) => {
            let verdict = judge(volume.in_mm3(), limit.in_mm3(), true);
            (
                Subject::Volume,
                verdict,
                Quantity::from(volume),
                Limits::AtMost(limit.into()),
                vec![facets.into()],
            )
        }
        Rule::VolumeAtLeast(limit) => {
            let verdict = judge(volume.in_mm3(), limit.in_mm3(), false);
            (
                Subject::Volume,
                verdict,
                Quantity::from(volume),
                Limits::AtLeast(limit.into()),
                vec![facets.into()],
            )
        }
        Rule::MassAtMost { limit, density } => {
            let mass = volume * density;
            let verdict = judge(mass.in_grams(), limit.in_grams(), true);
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
        Rule::FitsIn(room) => {
            let made = bounds_of(&bodies, Move::NONE).map(|b| fits_in(part, b.size(), room));
            return made.unwrap_or_else(|fault| unknown(Subject::Size, part, fault.to_string()));
        }
    };
    let text = format!("it has {measured}");
    Answer {
        parts: vec![part.name().clone()],
        measured: Some(measured),
        limits: Some(limits),
        assumptions,
        ..answer(subject, verdict, text)
    }
}

/// Compares the axis that is the farthest over its limit, or the closest to it
fn fits_in(part: &Part, size: Point3, room: Point3) -> Answer {
    let axes = [
        ("x", size.x, room.x),
        ("y", size.y, room.y),
        ("z", size.z, room.z),
    ];
    let over = |(_, size, room): &(&str, Length, Length)| size.in_mm() - room.in_mm();
    let worst = axes
        .iter()
        .max_by(|a, b| over(a).total_cmp(&over(b)))
        .expect("there are three axes");
    // a size from a sum of others is off by its rounding
    let verdict = if over(worst) <= 1e-9 {
        Verdict::Holds
    } else {
        Verdict::Fails
    };
    let text = format!("along {} it takes {}", worst.0, worst.1);
    Answer {
        parts: vec![part.name().clone()],
        measured: Some(worst.1.into()),
        limits: Some(Limits::AtMost(worst.2.into())),
        ..answer(Subject::Size, verdict, text)
    }
}
