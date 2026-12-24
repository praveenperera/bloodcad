//! Texts for frames of bars

use bloodcad_kernel::FrameErrorKind as Kind;

use super::digest_of;
use crate::frames::{Framed, framed};

/// The frame of a seed, or the bars and points that its refusal names
pub fn digest_frame(family: Framed, seed: u64) -> String {
    let kind = match framed(family, seed) {
        Ok(s) => return digest_of(&s),
        Err(e) => e.kind,
    };
    match kind {
        Kind::NoPoint { bar, point } => format!("NoPoint.{bar}.{point}"),
        Kind::NoLength { bar } => format!("NoLength.{bar}"),
        Kind::SameBar { first, second } => format!("SameBar.{first}.{second}"),
        Kind::SamePlace { first, second } => format!("SamePlace.{first}.{second}"),
        Kind::PassesPoint { bar, point } => format!("PassesPoint.{bar}.{point}"),
        Kind::UnusedPoint { point } => format!("UnusedPoint.{point}"),
        Kind::OutOfReach { point } => format!("OutOfReach.{point}"),
        Kind::BadRadius { bar } => format!("BadRadius.{bar}"),
        Kind::BadCount { bars, radii } => format!("BadCount.{bars}.{radii}"),
        Kind::SmallBall { point, least } => format!("SmallBall.{point}.{}", least.to_bits()),
        Kind::Apart { point } => format!("Apart.{point}"),
        Kind::Shape(kind) => format!("Shape.{kind:?}"),
        Kind::Empty | Kind::BadBall | Kind::CutOff | Kind::Nothing => format!("{kind:?}"),
    }
}
