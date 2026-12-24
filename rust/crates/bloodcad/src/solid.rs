//! Closed, sound solids

use std::sync::Arc;

use bloodcad_kernel::{self as kernel, BoxPosition, Id, RingOptions, RoundOptions, ShapeError, v3};
use bloodcad_units::{Area, Density, Length, Mass, Volume};

use crate::bounds::Bounds3;
use crate::digest::{Digested, Digester};
use crate::fault::{InStep, Result};
use crate::measure::MaterialDensity;
use crate::place::Move;
use crate::point::Point3;

/// A closed, sound solid
///
/// Every step refuses what would leave a damaged surface, so whoever holds a `Solid` can rely on it
#[derive(Clone, Debug)]
pub struct Solid(pub(crate) Arc<kernel::Solid>);

impl From<kernel::Solid> for Solid {
    /// Takes a solid that the kernel made, for steps that are not here. It is as sound as any other
    fn from(solid: kernel::Solid) -> Self {
        Self(Arc::new(solid))
    }
}

/// The solids of the kernel behind some
pub(crate) fn inner(solids: &[Solid]) -> Vec<&kernel::Solid> {
    solids.iter().map(|s| &*s.0).collect()
}

impl Solid {
    pub(crate) fn made(
        made: std::result::Result<kernel::Solid, ShapeError>,
        step: &str,
    ) -> Result<Self> {
        made.step(step).map(|s| Self(Arc::new(s)))
    }

    /// The triangles behind it, for tools that need more than the SDK offers
    pub fn kernel(&self) -> &kernel::Solid {
        &self.0
    }

    /// A box around a point, with its width along x, its depth along y and its height along z
    pub fn block(
        width: Length,
        depth: Length,
        height: Length,
        center: impl Into<Point3>,
    ) -> Result<Self> {
        let size = v3(width.in_mm(), depth.in_mm(), height.in_mm());
        Self::made(
            kernel::block(size, BoxPosition::Center(center.into().into())),
            "box",
        )
    }

    /// An upright cylinder that stands on a point. Its facets stay within 0.01 mm of the true one
    pub fn cylinder(radius: Length, height: Length, at: impl Into<Point3>) -> Result<Self> {
        let options = RoundOptions {
            at: at.into().into(),
            ..RoundOptions::default()
        };
        Self::made(
            kernel::cylinder(radius.in_mm(), height.in_mm(), options),
            "cylinder",
        )
    }

    /// A cylinder from one point to another, such as a rod or a hole at any angle
    pub fn cylinder_along(
        radius: Length,
        from: impl Into<Point3>,
        to: impl Into<Point3>,
    ) -> Result<Self> {
        let at = kernel::V3::from(from.into());
        let way = kernel::V3::from(to.into()) - at;
        let axis = kernel::Direction::new(way).step("cylinder")?;
        let options = RoundOptions {
            at,
            axis,
            ..RoundOptions::default()
        };
        Self::made(
            kernel::cylinder(radius.in_mm(), way.len(), options),
            "cylinder",
        )
    }

    /// An upright cone that stands on a point. One of the radii may be zero. Its facets
    /// stay within 0.01 mm of the true one
    pub fn cone(
        bottom: Length,
        top: Length,
        height: Length,
        at: impl Into<Point3>,
    ) -> Result<Self> {
        let options = RoundOptions {
            at: at.into().into(),
            ..RoundOptions::default()
        };
        Self::made(
            kernel::cone(bottom.in_mm(), top.in_mm(), height.in_mm(), options),
            "cone",
        )
    }

    /// A ball around a point. The middle of a facet lies up to 0.02 mm inside of the true ball
    pub fn sphere(radius: Length, center: impl Into<Point3>) -> Result<Self> {
        let options = RingOptions {
            at: center.into().into(),
            ..RingOptions::default()
        };
        Self::made(kernel::sphere(radius.in_mm(), options), "sphere")
    }

    /// A ring that lies flat around a point, with the radius of its middle line and that of its
    /// tube. The middle of a facet lies up to 0.02 mm inside of the true ring, and around the hole
    /// up to 0.01 mm outside
    pub fn torus(ring: Length, tube: Length, center: impl Into<Point3>) -> Result<Self> {
        let options = RingOptions {
            at: center.into().into(),
            ..RingOptions::default()
        };
        Self::made(kernel::torus(ring.in_mm(), tube.in_mm(), options), "torus")
    }

    /// Everything in either solid
    pub fn join(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.union(&other.0), "join")
    }

    /// What is left of it without the other
    pub fn cut(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.cut(&other.0), "cut")
    }

    /// Everything in any of the solids, in one step. At least one is needed
    pub fn join_all(solids: &[Self]) -> Result<Self> {
        Self::made(kernel::Solid::join_all(&inner(solids)), "join")
    }

    /// What is left of it without any of the tools, in one step
    ///
    /// For many small tools in a large part, this is much faster than one cut after the other
    pub fn cut_all(&self, tools: &[Self]) -> Result<Self> {
        Self::made(self.0.cut_all(&inner(tools)), "cut")
    }

    /// Everything that is in both
    pub fn common(&self, other: &Self) -> Result<Self> {
        Self::made(self.0.intersect(&other.0), "common part")
    }

    /// Moves, turns, mirrors or stretches it. Three lengths move it without a turn
    pub fn moved(&self, by: impl Into<Move>) -> Result<Self> {
        Self::made(self.0.moved(by.into().0), "move")
    }

    /// The volume of material
    pub fn volume(&self) -> Volume {
        Volume::mm3(self.0.volume())
    }

    /// The area of the whole surface
    pub fn area(&self) -> Area {
        Area::mm2(self.0.area())
    }

    /// What it weighs without hollows in the print
    ///
    /// The density is above 0 and at most 100 g/cm³
    pub fn mass(&self, density: Density) -> Result<Mass> {
        Ok(self.volume() * MaterialDensity::new("mass", density)?.get())
    }

    /// The smallest box around it
    pub fn bounds(&self) -> Bounds3 {
        Bounds3(self.0.bounds())
    }

    /// The point where it balances
    pub fn centroid(&self) -> Point3 {
        self.0.centroid().into()
    }

    /// How many triangles its surface has
    pub fn triangle_count(&self) -> usize {
        self.0.triangle_count()
    }

    /// How many separate surfaces it has. A sealed hollow counts as one
    pub fn surface_count(&self) -> usize {
        self.0.shell_count()
    }
}

impl Digested for Solid {
    fn digest_into(&self, d: &mut Digester) {
        self.kernel().digest_into(d);
    }
}

impl Digested for kernel::Solid {
    /// Only of the triangles, which is all that files hold of it
    fn digest_into(&self, d: &mut Digester) {
        self.points().as_slice().digest_into(d);
        d.count(self.corners().len());
        for corner in self.corners() {
            d.count(corner.row());
        }
    }
}
