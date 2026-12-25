//! Copies of a solid in rows, grids and circles, and a solid with its mirror image

use crate::affine::Affine;
use crate::budget::step;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadAngle, BadSize, OutOfReach, TooFine},
};
use crate::plane::{Axis, Direction, Plane};
use crate::solid::Solid;
use crate::tolerance::{MOST_TRIANGLES, REACH, SPECK};
use crate::vector::V3;

/// Copies at equal distances along a line. The first one stands where the solid does
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyRow {
    /// The way from one copy to the next
    pub along: Direction,
    /// How many there are, with the solid itself
    pub count: usize,
    /// From one copy to the next in mm, not the gap between them. Below zero they go the other way
    pub spacing: f64,
}

impl CopyRow {
    /// The solid itself and no copy
    const ALONE: Self = Self {
        along: Direction::Y,
        count: 1,
        spacing: 0.0,
    };

    /// Copies closer together than a speck would differ by rounding only
    fn check(self) -> Result<(), ShapeError> {
        let size = self.spacing.abs();
        let has_room = size > SPECK && size <= REACH;
        if self.count == 0 || self.count > 1 && !has_room {
            return Err(BadSize.into());
        }
        Ok(())
    }

    fn step(self, k: usize) -> V3 {
        self.along.vector() * (self.spacing * k as f64)
    }
}

/// Copies at equal angles around an axis. The first one stands where the solid does
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopyCircle {
    /// The line that they stand around
    pub axis: Axis,
    /// How many there are, with the solid itself
    pub count: usize,
    /// 360 spaces them evenly around the full circle. Over less than that the last copy stands at
    /// this angle. Below zero they go clockwise, seen from the tip of the axis
    pub degrees: f64,
}

impl Solid {
    /// The solid and its mirror image, joined into one
    pub fn with_mirror(&self, through: Plane) -> Result<Self, ShapeError> {
        let image = self.moved(Affine::mirror(through))?;
        Self::join_all(&[self, &image])
    }

    /// Copies in a row, joined into one solid. brepjs calls this `linearPattern`
    ///
    /// Fails with `BadSize` without any copy or for a spacing that no part can have, and with
    /// `TooFine` when all of them together have too many triangles
    pub fn in_row(&self, row: CopyRow) -> Result<Self, ShapeError> {
        self.in_grid(row, CopyRow::ALONE)
    }

    /// Rows and columns of copies, joined into one solid. brepjs calls this `gridPattern` and
    /// `rectangularPattern`. Fails like [`in_row`](Self::in_row)
    pub fn in_grid(&self, row: CopyRow, column: CopyRow) -> Result<Self, ShapeError> {
        row.check()?;
        column.check()?;
        let count = row.count.saturating_mul(column.count);
        self.copies(count, |k| {
            Affine::shift(row.step(k / column.count) + column.step(k % column.count))
        })
    }

    /// Copies around an axis, joined into one solid. brepjs calls this `circularPattern`
    ///
    /// Fails with `BadSize` without any copy, with `BadAngle` for no angle or one beyond a full
    /// circle, and with `TooFine` when all of them together have too many triangles
    pub fn in_circle(&self, circle: CopyCircle) -> Result<Self, ShapeError> {
        let CopyCircle {
            axis,
            count,
            degrees,
        } = circle;
        if count == 0 {
            return Err(BadSize.into());
        }
        let turn = degrees.abs();
        let is_a_turn = turn > 0.0 && turn <= 360.0;
        if !is_a_turn {
            return Err(BadAngle.into());
        }
        if !axis.through.is_in_reach() {
            return Err(OutOfReach.into());
        }
        // the last copy of a full circle would stand on the first one
        let gaps = if turn == 360.0 || count == 1 {
            count
        } else {
            count - 1
        };
        self.copies(count, |k| {
            Affine::turn(degrees * k as f64 / gaps as f64, axis)
        })
    }

    /// So many copies, each where its number says. The size is judged before the first one is made
    fn copies(&self, count: usize, place: impl Fn(usize) -> Affine) -> Result<Self, ShapeError> {
        if count.saturating_mul(self.triangle_count()) > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        let copy = |k| {
            step(self.triangle_count())?;
            self.moved(place(k))
        };
        let all: Vec<Self> = (0..count).map(copy).collect::<Result<_, ShapeError>>()?;
        Self::join_all(&all.iter().collect::<Vec<_>>())
    }
}
