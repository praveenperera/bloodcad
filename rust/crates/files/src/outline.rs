//! Drawings out of the outlines of a file

use bloodcad_kernel::{Drawing, FillRule, Loop, ShapeErrorKind};

use crate::error::ImportErrorKind;

/// Most curves of one drawing
pub const MOST_CURVES: usize = 200_000;

/// Refuses drawings with more than [`MOST_CURVES`]
pub(crate) fn check_curves(count: usize) -> Result<(), ImportErrorKind> {
    if count > MOST_CURVES {
        return Err(ImportErrorKind::TooMany { most: MOST_CURVES });
    }
    Ok(())
}

/// The areas inside of closed outlines, as [`Drawing::from_loops`] sorts them
///
/// Fails with `Empty` without any, and with `OutlinesMeet` when two of them cross or touch
pub fn drawing_of(loops: &[Loop], rule: FillRule) -> Result<Drawing, ImportErrorKind> {
    Drawing::from_loops(loops, rule).map_err(|e| match e.kind {
        ShapeErrorKind::Nothing => ImportErrorKind::Empty,
        ShapeErrorKind::Touching => ImportErrorKind::OutlinesMeet,
        _ => ImportErrorKind::Shape(e),
    })
}
