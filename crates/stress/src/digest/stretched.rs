//! Texts for parts that were stretched

use feruscad_kernel::{Solid, StretchError, StretchErrorKind};

use super::digest_of;
use crate::stretched::{StretchAnswers, Stretched, stretch_answers};

/// The word for a refusal in both engines, without the place and the number that only this one tells
fn text(made: Result<Solid, StretchError>) -> String {
    match made.map_err(|e| e.kind) {
        Ok(s) => digest_of(&s),
        Err(StretchErrorKind::NotStraight | StretchErrorKind::NotFlat) => "NotFlat".into(),
        Err(StretchErrorKind::TooLarge { .. }) => "TooLarge".into(),
        Err(StretchErrorKind::Shape(kind)) => format!("ShapeError.{kind:?}"),
        Err(kind) => format!("{kind:?}"),
    }
}

/// The part of a seed, stretched at a plane and at a face
pub fn digest_stretched(family: Stretched, seed: u64) -> String {
    let Ok(StretchAnswers { at_plane, at_face }) = stretch_answers(family, seed) else {
        return "unbuilt".into();
    };
    format!("{} {}", text(at_plane), text(at_face))
}
