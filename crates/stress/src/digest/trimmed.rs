//! Texts for solids from trimmed bodies

use feruscad_kernel::{Id, TrimmedError, TrimmedErrorKind};

use super::{Hash, digest_of};
use crate::trimmed::{Trimmed, TrimmedAnswers, trimmed_answers};

/// The word for a refusal, with a number for its place where both engines tell it
fn reason(e: TrimmedError) -> String {
    use TrimmedErrorKind::{
        BadEdge, BadOutlines, BadSeam, BrokenOutline, EitherSide, NoCorner, NoPlainSurface,
        OpenEdge, Shape, Tangled,
    };
    let word = match e.kind {
        BrokenOutline { face } => return format!("BrokenOutline.{}", face.row()),
        NoCorner { edge } => return format!("NoCorner.{}", edge.row()),
        NoPlainSurface { face } => return format!("NoPlainSurface.{}", face.row()),
        BadOutlines { face } => return format!("BadOutlines.{}", face.row()),
        BadSeam { face } => return format!("BadSeam.{}", face.row()),
        EitherSide { face } => return format!("EitherSide.{}", face.row()),
        Shape(kind) => return format!("Shape.{kind:?}"),
        OpenEdge => "OpenEdge",
        BadEdge => "BadEdge",
        Tangled => "Tangled",
    };
    let mut h = Hash::new();
    for x in e.place.into_iter().flat_map(|p| [p.x, p.y, p.z]) {
        h.add((x + 0.0).to_bits());
    }
    format!("{word}.{}", h.0)
}

/// The solid of a seed, and how far its edges miss its faces
pub fn digest_trimmed(family: Trimmed, seed: u64) -> String {
    let Ok(TrimmedAnswers { solid, off }) = trimmed_answers(family, seed) else {
        return "unbuilt".into();
    };
    let made = solid.map_or_else(reason, |s| digest_of(&s));
    let off = off.map_or_else(reason, |x| format!("off{}", (x + 0.0).to_bits()));
    format!("{made} {off}")
}
