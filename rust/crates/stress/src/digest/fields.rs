//! Texts for parts from fields

use bloodcad_kernel::{FieldError, FieldErrorKind};

use super::digest_of;
use crate::grown::Grown;

/// The word for a refusal without its numbers and place, which only this engine tells
fn reason(e: FieldError) -> String {
    match e.kind {
        FieldErrorKind::Shape(kind) => format!("ShapeError.{kind:?}"),
        FieldErrorKind::TooManySamples(_) => "TooManySamples".into(),
        FieldErrorKind::TooThin(_) => "TooThin".into(),
        kind => format!("{kind:?}"),
    }
}

/// All parts of a seed
pub fn digest_grown(family: Grown, seed: u64) -> String {
    let Ok(trials) = family.trials(seed) else {
        return "unbuilt".into();
    };
    let texts: Vec<String> = trials
        .into_iter()
        .map(|trial| match trial.made {
            Ok(s) => digest_of(&s),
            Err(e) => reason(e),
        })
        .collect();
    texts.join(" ")
}
