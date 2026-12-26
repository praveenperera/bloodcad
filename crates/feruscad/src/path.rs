//! Outlines that are still open

use feruscad_kernel as kernel;
use feruscad_units::{Angle, Length};

use crate::drawing::Loop;
use crate::fault::{InStep, Result};
use crate::place::Plane;
use crate::point::Point2;
use crate::wire::Wire;

/// An open row of lines and curves. [`Path::close`] makes a [`Loop`] of it, which can become a
/// solid
#[derive(Clone, Debug, PartialEq)]
pub struct Path(pub(crate) kernel::Path);

impl From<kernel::Path> for Path {
    fn from(path: kernel::Path) -> Self {
        Self(path)
    }
}

impl Path {
    /// Starts at a point
    pub fn start(at: impl Into<Point2>) -> Result<Self> {
        kernel::Path::start(at.into().into()).step("path").map(Self)
    }

    /// The path after one more step of the pen
    fn drawn(
        &self,
        name: &str,
        step: impl FnOnce(&mut kernel::Path) -> std::result::Result<(), kernel::ShapeError>,
    ) -> Result<Self> {
        let mut path = self.0.clone();
        step(&mut path).step(name)?;
        Ok(Self(path))
    }

    /// A straight line to a point
    pub fn line(&self, to: impl Into<Point2>) -> Result<Self> {
        let to = to.into().into();
        self.drawn("line", |p| p.line_to(to).map(drop))
    }

    /// An arc of a circle through a point on its way to another
    pub fn arc(&self, through: impl Into<Point2>, to: impl Into<Point2>) -> Result<Self> {
        let (through, to) = (through.into().into(), to.into().into());
        self.drawn("arc", |p| p.arc_through(through, to).map(drop))
    }

    /// An arc of a circle that goes on in the direction where the pen came from
    pub fn tangent_arc(&self, to: impl Into<Point2>) -> Result<Self> {
        let to = to.into().into();
        self.drawn("arc", |p| p.tangent_arc_to(to).map(drop))
    }

    /// A smooth curve that leaves toward `a` and arrives from `b`
    pub fn curve(
        &self,
        a: impl Into<Point2>,
        b: impl Into<Point2>,
        to: impl Into<Point2>,
    ) -> Result<Self> {
        let (a, b, to) = (a.into().into(), b.into().into(), to.into().into());
        self.drawn("curve", |p| p.cubic_to(a, b, to).map(drop))
    }

    /// Rounds the corner between the last two edges
    pub fn round(&self, radius: Length) -> Result<Self> {
        self.drawn("round", |p| {
            p.cut_corner(kernel::CornerCut::Round(radius.in_mm()))
                .map(drop)
        })
    }

    /// Where the pen is
    pub fn end(&self) -> Point2 {
        self.0.place().into()
    }

    /// The direction where the pen goes, counterclockwise from +x
    pub fn heading(&self) -> Angle {
        Angle::degrees(self.0.pen_angle())
    }

    /// Lays it on a plane in space
    pub fn on(&self, plane: Plane) -> Result<Wire> {
        self.0.on(plane.0).step("path on a plane").map(Wire)
    }

    /// Goes back to the start in a straight line, unless the pen is there already
    ///
    /// This is the place where an outline that crosses or touches itself is refused
    pub fn close(&self) -> Result<Loop> {
        Loop::of_kernel(self.0.clone().close().step("close")?, "close")
    }
}
