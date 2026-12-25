//! Curves in space, as outlines and as paths

use bloodcad_kernel::{self as kernel, Hand, ShapeError, Tolerance, TurnOptions, V3};
use bloodcad_units::Length;

use crate::fault::{Fault, InStep, Result};
use crate::place::{Axis, Direction, Move};
use crate::point::Point3;

/// A chain of lines and curves in space, open or closed, such as the outline of a sail or a rib
/// that a surface follows, or the path of a sweep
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

    /// An arc of a circle that leaves a point in a direction, on its way to another
    pub fn tangent_arc(
        from: impl Into<Point3>,
        leave: Direction,
        to: impl Into<Point3>,
    ) -> Result<Self> {
        let [from, to] = [from.into(), to.into()].map(V3::from);
        Self::made(kernel::Wire::tangent_arc(from, leave.0, to), "tangent arc")
    }

    /// Straight lines from corner to corner with an arc of this radius at every one of them, as a
    /// tube or a handle is bent
    ///
    /// Repeat the first corner at the end to close it. Then it is rounded there too. The fault of a
    /// piece without room for the arcs at its ends says how long it would have to be
    pub fn bent(corners: &[Point3], radius: Length) -> Result<Self> {
        let corners = in_mm(corners);
        kernel::Wire::bent(&corners, radius.in_mm())
            .map(Self)
            .map_err(|e| {
                let sharp = kernel::Wire::lines(&corners).ok();
                Fault::of_sweep("bent path", e, sharp.as_ref())
            })
    }

    /// A screw line that climbs by `pitch` with each turn, up to `height` above where the axis
    /// starts
    pub fn helix(
        radius: Length,
        pitch: Length,
        height: Length,
        hand: Hand,
        around: impl Into<Axis>,
    ) -> Result<Self> {
        let Axis { through, direction } = around.into();
        let options = TurnOptions {
            at: through.into(),
            axis: direction.0,
            ..TurnOptions::default()
        };
        let made =
            kernel::Wire::helix(pitch.in_mm(), height.in_mm(), radius.in_mm(), hand, options);
        Self::made(made, "helix")
    }

    /// A curve that leaves the first point towards the second one and arrives at the last one from
    /// the one before it, as drawing programs have it (Bezier)
    pub fn bezier(points: &[Point3]) -> Result<Self> {
        Self::made(kernel::Wire::bezier(&in_mm(points)), "Bezier curve")
    }

    /// The curve that a function draws. The function gets how far along it is, from 0 to 1
    ///
    /// It has to be smooth. At a corner, make a wire for each side and use [`Wire::joined`]
    pub fn along(place: impl Fn(f64) -> Point3) -> Result<Self> {
        let made = kernel::Wire::along(0.0, 1.0, Tolerance::STANDARD, |t| place(t).into());
        Self::made(made, "curve of a function")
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
        Self::made(
            kernel::Wire::joined(wires.iter().map(|w| &w.0)),
            "joined wires",
        )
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

    /// The point at a part of the way, from 0 at its start to 1 at its end
    pub fn at(&self, part: f64) -> Result<Point3> {
        self.0.at(part).step("place on a path").map(Point3::from)
    }

    /// The direction that it has at a part of the way
    pub fn direction(&self, part: f64) -> Result<Direction> {
        let way = self.0.tangent(part).step("direction of a path");
        way.map(Direction)
    }

    /// The same from its end to its start
    #[must_use]
    pub fn reversed(&self) -> Self {
        Self(self.0.reversed())
    }

    /// Its length along all curves
    pub fn length(&self) -> Length {
        Length::mm(self.0.length())
    }
}

pub(crate) fn in_mm(points: &[Point3]) -> Vec<V3> {
    points.iter().map(|&p| p.into()).collect()
}

/// Copies of the wires, for options of the kernel that keep theirs
pub(crate) fn copied(wires: &[Wire]) -> Vec<kernel::Wire> {
    wires.iter().map(|w| w.0.clone()).collect()
}
