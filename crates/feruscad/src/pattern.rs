//! Copies of a part in rows, grids and circles, and a part with its mirror image

use feruscad_kernel::{CopyCircle, CopyRow};
use feruscad_units::{Angle, Length};

use crate::fault::{Fault, FaultCode, Result};
use crate::place::{Axis, Direction, Plane};
use crate::solid::Solid;

/// Copies at equal distances along a line
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    /// The way from one copy to the next
    pub along: Direction,
    /// How many there are. The solid itself is the first one and counts
    pub count: usize,
    /// From one copy to the next, so a gap between them is smaller by the size of the solid. Below
    /// zero they go the other way
    pub spacing: Length,
}

impl Row {
    fn checked(self) -> Result<CopyRow> {
        has_copies(self.count)?;
        Ok(CopyRow {
            along: self.along.0,
            count: self.count,
            spacing: self.spacing.in_mm(),
        })
    }
}

impl Solid {
    /// Copies in a row, joined into one solid. A name of the solid is the name of every copy
    ///
    /// ```
    /// use feruscad::{Direction, Point3, Row, Solid, mm};
    ///
    /// let foot = Solid::cylinder(mm(3.0), mm(5.0), Point3::ORIGIN)?;
    /// let feet = foot.in_row(Row { along: Direction::X, count: 4, spacing: mm(20.0) })?;
    /// assert_eq!(feet.surface_count(), 4);
    /// assert!((feet.bounds().size().x - mm(66.0)).abs() < mm(1e-9));
    /// # Ok::<(), feruscad::Fault>(())
    /// ```
    pub fn in_row(&self, row: Row) -> Result<Self> {
        Self::made(self.0.in_row(row.checked()?), ROW)
    }

    /// Rows and columns of copies, joined into one solid
    pub fn in_grid(&self, row: Row, column: Row) -> Result<Self> {
        Self::made(self.0.in_grid(row.checked()?, column.checked()?), ROW)
    }

    /// Copies at equal angles on a full circle around an axis, joined into one solid. The solid
    /// itself counts
    pub fn in_circle(&self, around: impl Into<Axis>, count: usize) -> Result<Self> {
        self.around(around.into(), count, Angle::degrees(FULL))
    }

    /// Copies from where the solid stands up to an angle around an axis, joined into one solid
    ///
    /// The last one stands at the angle, which is at most a full circle. Below zero they go
    /// clockwise, seen from the tip of the axis. On a full circle the last one would stand on the
    /// first, so there it is like [`in_circle`](Self::in_circle)
    pub fn in_arc(&self, around: impl Into<Axis>, count: usize, angle: Angle) -> Result<Self> {
        self.around(around.into(), count, angle)
    }

    fn around(&self, axis: Axis, count: usize, angle: Angle) -> Result<Self> {
        has_copies(count)?;
        let circle = CopyCircle {
            axis: axis.into(),
            count,
            degrees: angle.in_degrees(),
        };
        let made = Self::made(self.0.in_circle(circle), "circle of copies");
        made.map_err(|fault| match fault.code {
            FaultCode::BadAngle if circle.degrees.abs() > FULL => {
                fault.measured(angle, Angle::degrees(FULL.copysign(circle.degrees)))
            }
            _ => fault,
        })
    }

    /// The solid and its mirror image, joined into one. Draw one half of a part and make the whole
    /// of it
    pub fn with_mirror(&self, through: Plane) -> Result<Self> {
        Self::made(self.0.with_mirror(through.0), "mirror")
    }
}

fn has_copies(count: usize) -> Result<()> {
    if count == 0 {
        let reason = "it has no copies, and the solid itself counts as one";
        return Err(Fault::new(FaultCode::BadCount, "copies", reason));
    }
    Ok(())
}

/// A full circle in degrees
const FULL: f64 = 360.0;
const ROW: &str = "row of copies";
