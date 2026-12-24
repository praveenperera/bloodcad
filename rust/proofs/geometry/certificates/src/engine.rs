//! What the engine says about two parts

use bloodcad::{Design, Exceptions, Fault, Part, Printer, Subject, Verdict};
use bloodcad_kernel::Solid;

/// What a design with two parts hears about them
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// They share no material. They are apart, or only touch
    ShareNothing,
    /// They share some
    Share,
    /// They touch, and a small move in no direction frees them
    CannotTell,
}

/// Lets a design with both parts be judged, as another crate gets to `Relation::of` in no other way. The design rounds the
/// corners as its files do first
///
/// # Errors
///
/// When there can be no such design
pub fn relation(a: &Solid, b: &Solid) -> Result<Said, Fault> {
    let part = |name, solid: &Solid| Part::new(name, &solid.clone().into());
    let parts = vec![part("first", a)?, part("second", b)?];
    let design = Design::new(&Printer::unmeasured(), parts, Vec::new(), Vec::new())?;
    let report = match design.verify(&Exceptions::none()) {
        Ok(verified) => verified.report().clone(),
        Err(refused) => refused.report,
    };
    let verdict = report
        .answers
        .iter()
        .find(|a| a.subject == Subject::Overlap && a.parts.len() == 2)
        .map(|a| a.verdict);
    Ok(match verdict {
        Some(Verdict::Holds) => Said::ShareNothing,
        Some(Verdict::Fails) => Said::Share,
        _ => Said::CannotTell,
    })
}
