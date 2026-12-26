//! What the engine says about two parts

use feruscad::{Design, Exceptions, Fault, Part, Printer, Subject, Verdict};
use feruscad_kernel::Solid;

/// What a design with two parts hears about them
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// They share no material. They are apart, or only touch
    ShareNothing,
    /// They share some
    Share,
    /// No verdict, with the words that a user reads
    NotClear(String),
}

/// Lets a design with both parts be judged, as another crate gets to `Relation::of` in no other way. The design rounds the
/// corners as its files do first
///
/// # Errors
///
/// When there can be no such design
///
/// # Panics
///
/// When the design does not say whether its parts share material
pub fn relation(a: &Solid, b: &Solid) -> Result<Said, Fault> {
    let part = |name, solid: &Solid| Part::new(name, &solid.clone().into());
    let parts = vec![part("first", a)?, part("second", b)?];
    let design = Design::new(&Printer::unmeasured(), parts, Vec::new(), Vec::new())?;
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    let answer = report
        .answers
        .iter()
        .find(|a| a.subject == Subject::Overlap && a.parts.len() == 2)
        .expect("a design compares its parts");
    Ok(match answer.verdict {
        Verdict::Holds(_) => Said::ShareNothing,
        Verdict::Fails(_) => Said::Share,
        Verdict::NotClear | Verdict::NotSupported | Verdict::Skipped => {
            Said::NotClear(answer.text.clone())
        }
    })
}
