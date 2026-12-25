//! Shapes given by a signed distance

pub(crate) mod graded;
pub(crate) mod lattice;
mod node;
mod sweep;

use std::sync::Arc;

use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::field::error::{
    FieldError,
    FieldErrorKind::{BadRange, BadSize, Stretched, Unbounded},
};
use crate::field::grid::{Grid, Sampling};
use crate::field::{Exact, Field, check_thickness, is_size};
use crate::plane::Plane;
use crate::solid::Solid;
use crate::threads::fill_rows;
use crate::tolerance::REACH;
use crate::vector::{ORIGIN, V3, v3};
use graded::Graded;
use node::Node;
use sweep::SweepPath;

/// A shape given by a signed distance: below zero inside, above zero outside
///
/// Shapes combine, blend and grow without triangles. [`Implicit::to_solid`] samples the result on a
/// grid and builds a [`Solid`], so its surface is as fine as the cells. Every shape is centered on
/// the origin unless it says otherwise. brepjs calls these functions `sdfSphere`, `sdfBox` and so
/// on, and its boxes take half sizes
#[derive(Clone, Debug)]
pub struct Implicit {
    node: Arc<Node>,
    least: Least,
    exact: Exact,
}

/// The thinnest wall or bar, and the narrowest gap, that a shape was asked for. Infinite when none
/// is known
#[derive(Clone, Copy, Debug, PartialEq)]
struct Least {
    wall: f64,
    gap: f64,
}

impl Least {
    fn wall(thickness: f64) -> Self {
        Self {
            wall: thickness,
            gap: f64::INFINITY,
        }
    }

    fn both(self, b: Self) -> Self {
        Self {
            wall: self.wall.min(b.wall),
            gap: self.gap.min(b.gap),
        }
    }

    /// The same for the air as if it were the material
    fn swapped(self) -> Self {
        Self {
            wall: self.gap,
            gap: self.wall,
        }
    }

    /// After the surface moved out by a distance between two limits. What closes is no longer thin
    fn grown(self, low: f64, high: f64) -> Self {
        let left = |size: f64| if size > 0.0 { size } else { f64::INFINITY };
        Self {
            wall: left(self.wall + 2.0 * low),
            gap: left(self.gap - 2.0 * high),
        }
    }
}

/// Fails unless each of these is a size
fn check_sizes<const N: usize>(sizes: [f64; N]) -> Result<(), FieldError> {
    if sizes.into_iter().all(is_size) {
        Ok(())
    } else {
        Err(BadSize.into())
    }
}

/// The width of a blend, which may be zero
fn check_blend(blend: f64) -> Result<(), FieldError> {
    if (0.0..=REACH).contains(&blend) {
        Ok(())
    } else {
        Err(BadSize.into())
    }
}

impl Implicit {
    fn of(node: Node, least: Least) -> Self {
        Self {
            node: Arc::new(node),
            least,
            exact: Exact::BOTH,
        }
    }

    /// A ball. brepjs calls this `sdfSphere`
    pub fn sphere(radius: f64) -> Result<Self, FieldError> {
        check_sizes([radius])?;
        Ok(Self::of(Node::Ball { radius }, Least::wall(2.0 * radius)))
    }

    /// A box with these full sizes. brepjs calls this `sdfBox` and takes half of each
    pub fn block(size: V3) -> Result<Self, FieldError> {
        check_sizes([size.x, size.y, size.z])?;
        let node = Node::Block {
            half: v3(size.x / 2.0, size.y / 2.0, size.z / 2.0),
            round: 0.0,
        };
        Ok(Self::of(node, Least::wall(size.x.min(size.y).min(size.z))))
    }

    /// A box with these full outer sizes and all edges rounded
    ///
    /// brepjs calls this `sdfRoundedBox`, takes half sizes and adds the radius to them
    pub fn rounded_block(size: V3, radius: f64) -> Result<Self, FieldError> {
        check_sizes([size.x, size.y, size.z, radius])?;
        let least = size.x.min(size.y).min(size.z);
        if 2.0 * radius > least {
            return Err(BadSize.into());
        }
        let half = v3(size.x / 2.0, size.y / 2.0, size.z / 2.0);
        let node = Node::Block {
            half: half - v3(radius, radius, radius),
            round: radius,
        };
        Ok(Self::of(node, Least::wall(least)))
    }

    /// A cylinder along z. brepjs calls this `sdfCylinder`
    pub fn cylinder(radius: f64, height: f64) -> Result<Self, FieldError> {
        check_sizes([radius, height])?;
        let node = Node::Cylinder {
            radius,
            half: height / 2.0,
        };
        Ok(Self::of(node, Least::wall(height.min(2.0 * radius))))
    }

    /// A cone with its base below and its tip above the origin. brepjs calls this `sdfCone`
    pub fn cone(radius: f64, height: f64) -> Result<Self, FieldError> {
        check_sizes([radius, height])?;
        let node = Node::Cone {
            radius,
            half: height / 2.0,
        };
        Ok(Self::of(node, Least::wall(height.min(2.0 * radius))))
    }

    /// A round bar with ball ends around the centers `from` and `to`. brepjs calls this
    /// `sdfCapsule`
    pub fn capsule(from: V3, to: V3, radius: f64) -> Result<Self, FieldError> {
        check_sizes([radius])?;
        if !(from.is_in_reach() && to.is_in_reach()) {
            return Err(BadSize.into());
        }
        let node = Node::Capsule { from, to, radius };
        Ok(Self::of(node, Least::wall(2.0 * radius)))
    }

    /// A ring around z, with the radius of its center line and of its tube. brepjs calls this
    /// `sdfTorus`
    pub fn torus(ring_radius: f64, tube_radius: f64) -> Result<Self, FieldError> {
        check_sizes([ring_radius, tube_radius])?;
        if tube_radius >= ring_radius {
            return Err(BadSize.into());
        }
        let node = Node::Ring {
            radius: ring_radius,
            tube: tube_radius,
        };
        let least = Least {
            wall: 2.0 * tube_radius,
            gap: 2.0 * (ring_radius - tube_radius),
        };
        Ok(Self::of(node, least))
    }

    /// Everything behind a plane, seen along its normal. It has no end. brepjs calls this
    /// `sdfPlane`
    pub fn half_space(plane: Plane) -> Self {
        let normal = plane.normal().vector();
        let node = Node::HalfSpace {
            normal,
            height: plane.origin().dot(normal),
        };
        Self::of(node, Least::wall(f64::INFINITY))
    }

    /// Sweeps the outline that `profile` has at z = 0 along a path of straight parts. brepjs calls
    /// this `sdfSweep`
    ///
    /// The profile keeps its angle to the path as well as it can and does not flip where the path
    /// bends the other way. It turns around the outside of each corner and keeps its size up to
    /// there, while brepjs makes it thicker toward a corner. An open path ends in flat caps. A
    /// profile that reaches past the inside of a tight bend is wrong there. A closed path needs
    /// three points and joins the last to the first
    pub fn sweep(path: &[V3], profile: &Self, ends: PathEnds) -> Result<Self, FieldError> {
        let node = Node::Sweep {
            path: SweepPath::new(path, ends)?,
            profile: profile.node.clone(),
        };
        Ok(Self {
            node: Arc::new(node),
            least: profile.least,
            exact: Exact::NEITHER,
        })
    }

    /// Material in either shape
    #[must_use]
    pub fn union(&self, b: &Self) -> Self {
        self.joined_with(b, Graded::ZERO)
    }

    /// A union whose inner corners are filled over the width `blend`. brepjs calls this
    /// `smoothUnion`
    ///
    /// Where both surfaces cross at a right angle, the fillet is a quarter of `blend` deep
    pub fn smooth_union(&self, b: &Self, blend: f64) -> Result<Self, FieldError> {
        check_blend(blend)?;
        Ok(self.joined_with(b, Graded::constant(blend)?))
    }

    /// A smooth union whose width changes from place to place. brepjs calls this
    /// `smoothUnionField`
    pub fn smooth_union_by(&self, b: &Self, blend: &Graded) -> Result<Self, FieldError> {
        let is_width = blend.low() >= 0.0;
        if !is_width {
            return Err(BadRange.into());
        }
        Ok(self.joined_with(b, blend.clone()))
    }

    fn joined_with(&self, b: &Self, blend: Graded) -> Self {
        let is_sharp = blend.high() == 0.0;
        Self {
            node: Arc::new(Node::Union {
                a: self.node.clone(),
                b: b.node.clone(),
                blend,
            }),
            least: self.least.both(b.least),
            exact: Exact {
                inside: false,
                outside: is_sharp && self.exact.outside && b.exact.outside,
            },
        }
    }

    /// Material in both shapes. brepjs calls this `intersection`
    #[must_use]
    pub fn intersect(&self, b: &Self) -> Self {
        self.shared_with(b, 0.0)
    }

    /// An intersection whose outer edges are rounded off over the width `blend`. brepjs calls this
    /// `smoothIntersection`
    pub fn smooth_intersect(&self, b: &Self, blend: f64) -> Result<Self, FieldError> {
        check_blend(blend)?;
        Ok(self.shared_with(b, blend))
    }

    /// Material in this shape and not in the tool. brepjs calls this `difference`
    #[must_use]
    pub fn cut(&self, tool: &Self) -> Self {
        self.shared_with(&tool.outside(), 0.0)
    }

    /// A cut whose outer edges are rounded off over the width `blend`. brepjs calls this
    /// `smoothDifference`
    pub fn smooth_cut(&self, tool: &Self, blend: f64) -> Result<Self, FieldError> {
        self.smooth_intersect(&tool.outside(), blend)
    }

    /// Everything around the shape
    fn outside(&self) -> Self {
        Self {
            node: Arc::new(Node::Not {
                inner: self.node.clone(),
            }),
            least: self.least.swapped(),
            exact: Exact {
                inside: self.exact.outside,
                outside: self.exact.inside,
            },
        }
    }

    fn shared_with(&self, b: &Self, blend: f64) -> Self {
        Self {
            node: Arc::new(Node::Intersection {
                a: self.node.clone(),
                b: b.node.clone(),
                blend,
            }),
            least: self.least.both(b.least),
            exact: Exact {
                inside: blend == 0.0 && self.exact.inside && b.exact.inside,
                outside: false,
            },
        }
    }

    /// Grows the shape, or shrinks it for a distance below zero. brepjs also calls this `round`
    ///
    /// Growing rounds outer edges, and only a shape that keeps true distances grows evenly.
    /// [`Field::offset`] measures them again where a combination lost them
    pub fn offset(&self, distance: f64) -> Result<Self, FieldError> {
        Ok(self.offset_by(&Graded::constant(distance)?))
    }

    /// Grows the shape by a distance that changes from place to place. brepjs calls this
    /// `offsetField` and `roundField`
    #[must_use]
    pub fn offset_by(&self, distance: &Graded) -> Self {
        let (low, high) = distance.limits();
        let is_level = low == high;
        Self {
            node: Arc::new(Node::Offset {
                inner: self.node.clone(),
                by: distance.clone(),
            }),
            least: self.least.grown(low, high),
            exact: Exact {
                inside: is_level && self.exact.inside && low <= 0.0,
                outside: is_level && self.exact.outside && low >= 0.0,
            },
        }
    }

    /// Keeps a wall that reaches `half` to each side of the surface. brepjs calls this `shell` and
    /// `onion`
    ///
    /// The wall is twice as thick as `half`. [`Field::shell`] makes a wall that only goes inward
    pub fn onion(&self, half: f64) -> Result<Self, FieldError> {
        self.onion_by(&Graded::constant(half)?)
    }

    /// An onion whose half wall changes from place to place. brepjs calls this `shellField`
    pub fn onion_by(&self, half: &Graded) -> Result<Self, FieldError> {
        let (low, high) = half.limits();
        let is_wall = low > 0.0;
        if !is_wall {
            return Err(BadRange.into());
        }
        Ok(Self {
            node: Arc::new(Node::Onion {
                inner: self.node.clone(),
                half: half.clone(),
            }),
            // the wall eats into the gaps of the shape and into its material, which becomes the
            // inner gap
            least: Least {
                wall: 2.0 * low,
                gap: self
                    .least
                    .grown(-high, high)
                    .gap
                    .min(self.least.swapped().grown(-high, high).gap),
            },
            exact: Exact {
                inside: false,
                outside: self.exact == Exact::BOTH && low == high,
            },
        })
    }

    /// Moves, turns, mirrors or scales the shape. brepjs calls these `translate`, `rotate` and
    /// `scale`
    ///
    /// Fails for a map that stretches, as the values would no longer be distances
    pub fn moved(&self, by: Affine) -> Result<Self, FieldError> {
        let scale = by.x.len();
        if !(is_size(scale) && by.origin.is_in_reach()) {
            return Err(BadSize.into());
        }
        let slack = 1e-9 * scale * scale;
        let is_near = |product: f64, wanted: f64| (product - wanted).abs() <= slack;
        if !is_near(by.y.dot(by.y), scale * scale)
            || !is_near(by.z.dot(by.z), scale * scale)
            || !is_near(by.x.dot(by.y), 0.0)
            || !is_near(by.y.dot(by.z), 0.0)
            || !is_near(by.z.dot(by.x), 0.0)
        {
            return Err(Stretched.into());
        }
        // the inverse of an even map is its transpose over the square of the scale
        let k = 1.0 / (scale * scale);
        let turn = Affine {
            x: v3(by.x.x, by.y.x, by.z.x) * k,
            y: v3(by.x.y, by.y.y, by.z.y) * k,
            z: v3(by.x.z, by.y.z, by.z.z) * k,
            origin: ORIGIN,
        };
        let back = Affine {
            origin: turn.vector(by.origin) * -1.0,
            ..turn
        };
        Ok(Self {
            node: Arc::new(Node::Moved {
                inner: self.node.clone(),
                by,
                back,
                scale,
            }),
            least: Least {
                wall: self.least.wall * scale,
                gap: self.least.gap * scale,
            },
            exact: self.exact,
        })
    }

    /// The value at a place: below zero inside, above zero outside, and near the surface the
    /// distance to it
    pub fn at(&self, p: V3) -> f64 {
        self.node.at(p)
    }

    /// A box that holds the whole shape, if it has an end. It may be larger than the shape
    pub fn reach(&self) -> Option<Bounds> {
        self.node.reach(0.0)
    }

    /// Samples the shape on a grid. Parts outside of the grid are left out
    ///
    /// Fails when the thinnest wall, bar or gap that the shape was asked for is thinner than two
    /// cells
    pub fn sampled_on(&self, grid: Grid) -> Result<Field, FieldError> {
        check_thickness(self.least.wall.min(self.least.gap), grid.cell)?;
        let mut values = vec![0f32; grid.samples()];
        fill_rows(&mut values, grid.count[0], |r, out| {
            for (value, p) in out.iter_mut().zip(grid.row(r)) {
                *value = self.node.at(p) as f32;
            }
        })?;
        Ok(Field::new(grid, values, self.exact))
    }

    /// Samples a shape that has an end. brepjs calls this `rasterize`
    pub fn to_field(&self, sampling: Sampling) -> Result<Field, FieldError> {
        let reach = self.reach().ok_or(Unbounded)?;
        self.sampled_on(Grid::over(reach, sampling)?)
    }

    /// Samples the part of a shape inside a box, which may be cut out of a shape without end.
    /// brepjs calls this `rasterizeIn`, and leaves the surface open at the box
    pub fn to_field_in(&self, bounds: Bounds, sampling: Sampling) -> Result<Field, FieldError> {
        let grid = Grid::over(bounds, sampling)?;
        let block = Self::block(bounds.size())?.moved(Affine::shift(bounds.center()))?;
        self.intersect(&block).sampled_on(grid)
    }

    /// Builds the solid of a shape that has an end
    ///
    /// The surface follows curves to a fraction of a cell and rounds sharp edges by up to 0.9 of
    /// one
    pub fn to_solid(&self, sampling: Sampling) -> Result<Solid, FieldError> {
        self.to_field(sampling)?.to_solid()
    }
}

/// What a path of points does at its ends
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PathEnds {
    /// It ends in flat caps
    #[default]
    Open,
    /// The last point runs on to the first
    Closed,
}
