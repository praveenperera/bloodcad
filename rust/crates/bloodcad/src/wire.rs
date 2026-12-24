//! Curves in space

use bloodcad_kernel::{self as kernel, ShapeError, TurnOptions, V3};
use bloodcad_units::Length;

use crate::fault::{InStep, Result};
use crate::place::{Axis, Move};
use crate::point::Point3;

/// A chain of lines and curves in space, open or closed, such as the outline of a sail or a rib
/// that a surface follows
///
/// [`Path::on`](crate::Path::on) and [`Loop::on`](crate::Loop::on) lay a drawing on a plane
#[derive(Clone, Debug, PartialEq)]
pub struct Wire(pub(crate) kernel::Wire);

impl Wire {
    fn made(made: std::result::Result<kernel::Wire, ShapeError>, step: &str) -> Result<Self> {
        made.step(step).map(Self)
    }

    /// Straight lines from point to point. Repeat the first point at the end to close it
    pub fn lines(points: &[Point3]) -> Result<Self> {
        Self::made(kernel::Wire::lines(&in_mm(points)), "lines")
    }

    /// An arc of a circle through a point on its way to another
    pub fn arc(
        from: impl Into<Point3>,
        through: impl Into<Point3>,
        to: impl Into<Point3>,
    ) -> Result<Self> {
        let [from, through, to] = [from.into(), through.into(), to.into()].map(V3::from);
        Self::made(kernel::Wire::arc_through(from, through, to), "arc")
    }

    /// A full circle. The axis goes through its center
    pub fn circle(radius: Length, around: impl Into<Axis>) -> Result<Self> {
        let Axis { through, direction } = around.into();
        let options = TurnOptions {
            at: through.into(),
            axis: direction.0,
            ..TurnOptions::default()
        };
        Self::made(kernel::Wire::circle(radius.in_mm(), options), "circle")
    }

    /// A smooth curve through all points in their order
    pub fn through(points: &[Point3]) -> Result<Self> {
        Self::made(kernel::Wire::through(&in_mm(points)), "curve")
    }

    /// A smooth ring through at least three points. Do not repeat the first one
    pub fn ring_through(points: &[Point3]) -> Result<Self> {
        Self::made(kernel::Wire::ring_through(&in_mm(points)), "ring")
    }

    /// One wire from several that meet end to end, in any order
    pub fn joined(wires: &[Self]) -> Result<Self> {
        Self::made(kernel::Wire::joined(&inner(wires)), "joined wires")
    }

    /// Moves, turns, mirrors or stretches it
    pub fn moved(&self, by: impl Into<Move>) -> Result<Self> {
        Self::made(self.0.moved(by.into().0), "move")
    }

    /// Whether it ends where it starts
    pub fn is_closed(&self) -> bool {
        self.0.is_closed()
    }

    /// Where it starts
    pub fn start(&self) -> Point3 {
        self.0.first_place().into()
    }

    /// Where it ends
    pub fn end(&self) -> Point3 {
        self.0.last_place().into()
    }

    /// Its length along all curves
    pub fn length(&self) -> Length {
        Length::mm(self.0.length())
    }
}

pub(crate) fn in_mm(points: &[Point3]) -> Vec<V3> {
    points.iter().map(|&p| p.into()).collect()
}

pub(crate) fn inner(wires: &[Wire]) -> Vec<kernel::Wire> {
    wires.iter().map(|w| w.0.clone()).collect()
}
