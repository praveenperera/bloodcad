//! The grid that a wall is built on

use crate::bounds::Bounds;
use crate::field::CELLS_PER_WALL;
use crate::field::error::{FieldError, FieldErrorKind};
use crate::field::grid::{Grid, LEAST_CELL, Sampling};
use crate::trig::cbrt;

/// The size of a cell for walls, as a part of their thickness, unless the grid gets too large
const WALL_CELLS: f64 = 4.0;

/// A grid of about this many samples is fast, so a thick wall on a small part gets smaller cells,
/// but not below [`FINE_CELL`]
const FEW_SAMPLES: f64 = 300_000.0;
const FINE_CELL: f64 = 0.3;

/// Empty cells around the part
const PADDING: usize = 4;

/// Refuses a cell that no grid could have, also where the exact way does not need it
pub(super) fn check_cell(depth: f64, cell: Option<f64>) -> Result<(), FieldError> {
    let Some(size) = cell else {
        return Ok(());
    };
    Sampling::cell(size)?;
    // the exact way says what is wrong with the thickness itself
    if depth > 0.0 && size > depth / CELLS_PER_WALL * (1.0 + 1e-9) {
        return Err(FieldErrorKind::BadSampling.into());
    }
    Ok(())
}

/// The grid for a layer. Without a given cell it gets coarser until it fits, as long as a wall has
/// two cells
pub(crate) fn wall_grid(bounds: Bounds, depth: f64, cell: Option<f64>) -> Result<Grid, FieldError> {
    check_cell(depth, cell)?;
    let over = |size| Grid::over(bounds, Sampling::cell(size)?.padded(PADDING)?);
    if let Some(size) = cell {
        return over(size);
    }
    let most = depth / CELLS_PER_WALL;
    let b = bounds.size();
    let small = cbrt(b.x * b.y * b.z / FEW_SAMPLES).max(FINE_CELL);
    let mut size = (depth / WALL_CELLS).min(small).max(LEAST_CELL).min(most);
    loop {
        match over(size) {
            Err(e) if matches!(e.kind, FieldErrorKind::TooManySamples(_)) && size < most => {}
            done => return done,
        }
        size = (1.1 * size).min(most);
    }
}
