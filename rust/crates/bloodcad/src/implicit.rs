//! Shapes given by distances instead of triangles, and the lattices that fill a part

use bloodcad_kernel::{self as kernel, FieldError, LatticeSurface, PathEnds, V3, v3};
use bloodcad_units::Length;

use crate::fault::{Fault, FaultCode, Result};
use crate::field::{InGridStep, Sampling};
use crate::place::{Axis, Move, Plane};
use crate::point::Point3;
use crate::solid::Solid;

/// A shape given by the distance to its surface
///
/// Such shapes join with round seams, grow, repeat without end and change from place to place. None
/// has triangles until [`Implicit::to_solid`] or [`Solid::infilled`] puts it on a grid. Each is
/// centered on the origin unless it says otherwise
#[derive(Clone, Debug)]
pub struct Implicit(pub(crate) kernel::Implicit);

/// A length that may change from place to place, such as a wall that gets thicker toward the bottom
///
/// A [`Length`] is the same everywhere
#[derive(Clone, Debug)]
pub struct Graded(Grade);

#[derive(Clone, Debug)]
enum Grade {
    Level(Length),
    Along(Axis, Ramp),
    Around(Axis, Ramp),
    From { shape: Implicit, ramp: Ramp },
}

/// A straight change from `first` at the distance `from` to `last` at the distance `to`, level
/// outside of them
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ramp {
    /// Where the change begins
    pub from: Length,
    /// Where it ends
    pub to: Length,
    /// The length up to `from`
    pub first: Length,
    /// The length beyond `to`
    pub last: Length,
}

impl From<Ramp> for kernel::Ramp {
    fn from(r: Ramp) -> Self {
        Self {
            from: r.from.in_mm(),
            to: r.to.in_mm(),
            first: r.first.in_mm(),
            last: r.last.in_mm(),
        }
    }
}

impl From<Length> for Graded {
    fn from(everywhere: Length) -> Self {
        Self(Grade::Level(everywhere))
    }
}

impl Graded {
    /// Changes along an axis, with distances from the point that it goes through
    pub fn along(axis: impl Into<Axis>, ramp: Ramp) -> Self {
        Self(Grade::Along(axis.into(), ramp))
    }

    /// Changes with the distance from an axis
    pub fn around(axis: impl Into<Axis>, ramp: Ramp) -> Self {
        Self(Grade::Around(axis.into(), ramp))
    }

    /// Changes with the distance from the surface of a shape, which is below zero inside of it
    pub fn away_from(shape: &Implicit, ramp: Ramp) -> Self {
        Self(Grade::From {
            shape: shape.clone(),
            ramp,
        })
    }

    fn to_kernel(&self) -> std::result::Result<kernel::Graded, FieldError> {
        match &self.0 {
            Grade::Level(length) => kernel::Graded::constant(length.in_mm()),
            &Grade::Along(axis, ramp) => kernel::Graded::along(axis.into(), ramp.into()),
            &Grade::Around(axis, ramp) => kernel::Graded::around(axis.into(), ramp.into()),
            Grade::From { shape, ramp } => {
                let ramp = kernel::Ramp::from(*ramp);
                let slope = (ramp.last - ramp.first) / (ramp.to - ramp.from);
                let start = ramp.first - slope * ramp.from;
                let low = ramp.first.min(ramp.last);
                kernel::Graded::distance(&shape.0, slope, start)?
                    .clamped(low, ramp.first.max(ramp.last))
            }
        }
    }
}

/// A shape that a step of the kernel made
fn made(shape: std::result::Result<kernel::Implicit, FieldError>, step: &str) -> Result<Implicit> {
    shape.on_grid(step).map(Implicit)
}

fn size(width: Length, depth: Length, height: Length) -> V3 {
    v3(width.in_mm(), depth.in_mm(), height.in_mm())
}

impl Implicit {
    /// A ball
    pub fn sphere(radius: Length) -> Result<Self> {
        made(kernel::Implicit::sphere(radius.in_mm()), "implicit sphere")
    }

    /// A box with its width along x, its depth along y and its height along z
    pub fn block(width: Length, depth: Length, height: Length) -> Result<Self> {
        let size = size(width, depth, height);
        made(kernel::Implicit::block(size), "implicit box")
    }

    /// A box with these outer sizes and all edges rounded
    pub fn rounded_block(
        width: Length,
        depth: Length,
        height: Length,
        radius: Length,
    ) -> Result<Self> {
        let size = size(width, depth, height);
        let shape = kernel::Implicit::rounded_block(size, radius.in_mm());
        made(shape, "implicit rounded box")
    }

    /// An upright cylinder
    pub fn cylinder(radius: Length, height: Length) -> Result<Self> {
        let shape = kernel::Implicit::cylinder(radius.in_mm(), height.in_mm());
        made(shape, "implicit cylinder")
    }

    /// An upright cone with its tip above
    pub fn cone(radius: Length, height: Length) -> Result<Self> {
        let shape = kernel::Implicit::cone(radius.in_mm(), height.in_mm());
        made(shape, "implicit cone")
    }

    /// A bar with ball ends around two points
    pub fn capsule(from: impl Into<Point3>, to: impl Into<Point3>, radius: Length) -> Result<Self> {
        let (from, to) = (from.into().into(), to.into().into());
        let shape = kernel::Implicit::capsule(from, to, radius.in_mm());
        made(shape, "implicit capsule")
    }

    /// A ring that lies flat, with the radius of its middle line and that of its tube
    pub fn torus(ring: Length, tube: Length) -> Result<Self> {
        let shape = kernel::Implicit::torus(ring.in_mm(), tube.in_mm());
        made(shape, "implicit torus")
    }

    /// Everything behind a plane, seen from the side that it faces. It has no end
    pub fn half_space(plane: Plane) -> Self {
        Self(kernel::Implicit::half_space(plane.0))
    }

    /// Takes the outline that a shape has on the ground along straight lines between points
    ///
    /// The outline turns around the outside of each corner. One that reaches past the inside of a
    /// tight bend is wrong there
    pub fn sweep(path: &[Point3], profile: &Self, ends: PathEnds) -> Result<Self> {
        let path: Vec<V3> = path.iter().map(|&p| p.into()).collect();
        let shape = kernel::Implicit::sweep(&path, &profile.0, ends);
        made(shape, "implicit sweep")
    }

    /// Walls along a surface that repeats without end
    ///
    /// `period` is the size of one cell of the pattern. Letting it change squeezes the pattern,
    /// more so far from the origin, so change the wall instead where possible. A wall is within 3 %
    /// of the thickness asked for while it takes up to a fifth of a period
    pub fn lattice(
        surface: LatticeSurface,
        period: impl Into<Graded>,
        wall: impl Into<Graded>,
    ) -> Result<Self> {
        let step = "lattice";
        let period = period.into().to_kernel().on_grid(step)?;
        let wall = kernel::LatticeWall::Thick(wall.into().to_kernel().on_grid(step)?);
        made(kernel::Implicit::lattice(surface, &period, &wall), step)
    }

    /// Round bars along x, y and z that cross at every multiple of `period`, without end
    pub fn struts(period: Length, radius: impl Into<Graded>) -> Result<Self> {
        let step = "struts";
        let radius = radius.into().to_kernel().on_grid(step)?;
        made(kernel::Implicit::struts(period.in_mm(), &radius), step)
    }

    /// Everything in either shape
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self(self.0.union(&other.0))
    }

    /// Everything in either shape, with inner corners filled over a width. Where both surfaces meet
    /// at a right angle, the filling is a quarter of it deep
    pub fn smooth_join(&self, other: &Self, width: impl Into<Graded>) -> Result<Self> {
        let step = "smooth join";
        let width = width.into().to_kernel().on_grid(step)?;
        made(self.0.smooth_union_by(&other.0, &width), step)
    }

    /// What is left of it without the other
    #[must_use]
    pub fn cut(&self, tool: &Self) -> Self {
        Self(self.0.cut(&tool.0))
    }

    /// What is left of it without the other, with outer edges rounded off over a width
    pub fn smooth_cut(&self, tool: &Self, width: Length) -> Result<Self> {
        made(self.0.smooth_cut(&tool.0, width.in_mm()), "smooth cut")
    }

    /// Everything that is in both
    #[must_use]
    pub fn common(&self, other: &Self) -> Self {
        Self(self.0.intersect(&other.0))
    }

    /// Everything that is in both, with outer edges rounded off over a width
    pub fn smooth_common(&self, other: &Self, width: Length) -> Result<Self> {
        let shape = self.0.smooth_intersect(&other.0, width.in_mm());
        made(shape, "smooth common part")
    }

    /// Grows it by a distance and rounds its outer edges, or shrinks it for one below zero
    pub fn offset(&self, distance: impl Into<Graded>) -> Result<Self> {
        let distance = distance.into().to_kernel().on_grid("implicit offset")?;
        Ok(Self(self.0.offset_by(&distance)))
    }

    /// Keeps a wall that reaches this far to each side of the surface, so it is twice as thick
    pub fn wall(&self, half: impl Into<Graded>) -> Result<Self> {
        let step = "implicit wall";
        let half = half.into().to_kernel().on_grid(step)?;
        made(self.0.onion_by(&half), step)
    }

    /// Moves, turns, mirrors or scales it. A stretch by different factors is refused
    pub fn moved(&self, by: impl Into<Move>) -> Result<Self> {
        made(self.0.moved(by.into().0), "implicit move")
    }

    /// How far a point is from the surface, below zero inside. Away from the surface of a joined or
    /// swept shape it is only a bound
    pub fn distance(&self, point: impl Into<Point3>) -> Length {
        Length::mm(self.0.at(point.into().into()))
    }

    /// Builds the solid of a shape that has an end
    pub fn to_solid(&self, sampling: Sampling) -> Result<Solid> {
        let made = self.0.to_solid(sampling.0);
        made.on_grid("implicit solid").map(Solid::from_kernel)
    }
}

/// Where a shape without end is used as a solid
pub(crate) fn endless(step: &str, reason: String) -> Fault {
    Fault::new(FaultCode::Endless, step, reason)
        .hint("fill a part with it through `infilled` or `latticed`, or take what it has in common with a shape")
}
