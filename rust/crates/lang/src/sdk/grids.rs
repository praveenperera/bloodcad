//! Shapes that have no exact step: blends, lattices, hollows, and shapes given by distances. All of them end on a grid of cells

use std::rc::Rc;

use bloodcad::{
    Axis, Blend, Faces, Fault, FaultCode, LatticeSurface, Length, Move, PathEnds, Plane, Point3,
    Ramp, Result, Sampling, Solid,
};

use super::Describe;
use crate::host::{List, Opaque, Registry};

/// The most shapes that one may be put together from
///
/// Each is looked at for every cell, and a loop that joins a shape with itself would double them in each round
const MOST_SHAPES: usize = 1000;

/// A shape given by the distance to its surface, which knows of how many others it is made
#[derive(Clone)]
pub struct Implicit {
    shape: Rc<bloodcad::Implicit>,
    shapes: usize,
}

impl Implicit {
    fn one(shape: bloodcad::Implicit) -> Self {
        Self {
            shape: Rc::new(shape),
            shapes: 1,
        }
    }

    /// One more shape around so many others. They are counted before it is made
    fn around(others: usize, make: impl FnOnce() -> Result<bloodcad::Implicit>) -> Result<Self> {
        let shapes = others.saturating_add(1);
        if shapes > MOST_SHAPES {
            let reason = format!("it is put together from more than {MOST_SHAPES} shapes");
            return Err(Fault::new(FaultCode::TooLarge, "implicit shape", reason).hint(
                "make a solid from a part of it, and go on with `join`. For a pattern use `lattice` or `struts`",
            ));
        }
        Ok(Self {
            shape: Rc::new(make()?),
            shapes,
        })
    }

    fn with(
        &self,
        other: &Self,
        make: impl FnOnce(&bloodcad::Implicit, &bloodcad::Implicit) -> Result<bloodcad::Implicit>,
    ) -> Result<Self> {
        Self::around(self.shapes.saturating_add(other.shapes), || {
            make(&self.shape, &other.shape)
        })
    }
}

/// A length that may change from place to place. It holds the shape that it depends on
#[derive(Clone)]
pub struct Graded {
    length: bloodcad::Graded,
    shapes: usize,
}

impl Graded {
    fn plain(length: bloodcad::Graded) -> Self {
        Self { length, shapes: 0 }
    }
}

impl Describe for Implicit {
    fn describe(&self) -> String {
        format!("Implicit({} shapes)", self.shapes)
    }
}

impl Describe for Graded {
    fn describe(&self) -> String {
        "Graded".into()
    }
}

impl Opaque for Implicit {}
impl Opaque for Graded {}

/// Cells of a size, or as many as the SDK takes by itself
pub(super) fn cells(cell: Option<Length>) -> Result<Sampling> {
    cell.map_or(Ok(Sampling::STANDARD), Sampling::cell)
}

pub(super) fn register(all: &mut Registry) {
    all.widening(|length: Length| Graded::plain(length.into()));
    solids(all);
    shapes(all);
    mixtures(all);
    lengths(all);
}

fn solids(all: &mut Registry) {
    all.function(
        "blend",
        "joins two solids and fills the seam between them, as a ball of this radius would leave it. The rest stays exact. Flat faces in `beside` stay free. Without `cell`, a cell is a tenth of the radius",
        ["solid", "other", "!radius", "beside", "!cell"],
        |solid: Solid, other: Solid, radius: Length, beside: Option<Faces>, cell: Option<Length>| {
            let how = Blend::of(radius);
            let how = beside.into_iter().fold(how, Blend::beside);
            let how = cell.into_iter().fold(how, Blend::on_cells);
            solid.blend(&other, &how)
        },
    )
    .in_order();
    all.function(
        "infilled",
        "replaces the inside by a lattice, with a closed wall around it. Walls and gaps need two cells. Without `cell`, 48 cells go along the longest side",
        ["solid", "lattice", "!wall", "!cell"],
        |solid: Solid, lattice: Implicit, wall: Length, cell: Option<Length>| {
            solid.infilled(&lattice.shape, wall, cells(cell)?)
        },
    );
    all.function(
        "latticed",
        "keeps the part of a lattice that is inside of it, without a wall around",
        ["solid", "lattice", "!cell"],
        |solid: Solid, lattice: Implicit, cell: Option<Length>| {
            solid.latticed(&lattice.shape, cells(cell)?)
        },
    );
    all.function(
        "voxel_offset",
        "grows a solid by a distance and rounds its outer edges, or shrinks it for one below zero",
        ["solid", "!distance", "!cell"],
        |solid: Solid, distance: Length, cell: Option<Length>| {
            solid.voxel_offset(distance, cells(cell)?)
        },
    );
    all.function(
        "voxel_shell",
        "hollows a solid and leaves a wall. The cavity is sealed, so cut an opening",
        ["solid", "!wall", "!cell"],
        |solid: Solid, wall: Length, cell: Option<Length>| solid.voxel_shell(wall, cells(cell)?),
    );
    all.function(
        "voxel_join",
        "everything in either solid, for two that `join` refuses",
        ["solid", "other", "!cell"],
        |solid: Solid, other: Solid, cell: Option<Length>| solid.voxel_join(&other, cells(cell)?),
    )
    .in_order();
    all.function(
        "voxel_cut",
        "what is left without the other, for two that `cut` refuses",
        ["solid", "other", "!cell"],
        |solid: Solid, other: Solid, cell: Option<Length>| solid.voxel_cut(&other, cells(cell)?),
    )
    .in_order();
    all.function(
        "voxel_common",
        "what is in both, for two that `common` refuses",
        ["solid", "other", "!cell"],
        |solid: Solid, other: Solid, cell: Option<Length>| solid.voxel_common(&other, cells(cell)?),
    )
    .in_order();
    all.function(
        "grid_error",
        "how far a grid may have put a point of the surface off. Zero if none had a part in it",
        ["solid"],
        |solid: Solid| solid.grid_error(),
    );
}

fn shapes(all: &mut Registry) {
    all.function(
        "implicit_sphere",
        "a ball around the origin, given by distances",
        ["!radius"],
        |radius: Length| bloodcad::Implicit::sphere(radius).map(Implicit::one),
    );
    all.function(
        "implicit_box",
        "a box around the origin, given by distances. `radius` rounds all its edges",
        ["!width", "!depth", "!height", "!radius"],
        |width: Length, depth: Length, height: Length, radius: Option<Length>| {
            let made = match radius {
                Some(radius) => bloodcad::Implicit::rounded_block(width, depth, height, radius),
                None => bloodcad::Implicit::block(width, depth, height),
            };
            made.map(Implicit::one)
        },
    );
    all.function(
        "implicit_cylinder",
        "an upright cylinder around the origin, given by distances",
        ["!radius", "!height"],
        |radius: Length, height: Length| {
            bloodcad::Implicit::cylinder(radius, height).map(Implicit::one)
        },
    );
    all.function(
        "implicit_cone",
        "an upright cone around the origin with its tip above, given by distances",
        ["!radius", "!height"],
        |radius: Length, height: Length| {
            bloodcad::Implicit::cone(radius, height).map(Implicit::one)
        },
    );
    all.function(
        "implicit_torus",
        "a ring that lies flat around the origin, with the radius of its middle line and that of its tube",
        ["!ring", "!tube"],
        |ring: Length, tube: Length| bloodcad::Implicit::torus(ring, tube).map(Implicit::one),
    );
    all.function(
        "capsule",
        "a bar with ball ends around two points, given by distances",
        ["!from", "!to", "radius"],
        |from: Point3, to: Point3, radius: Length| {
            bloodcad::Implicit::capsule(from, to, radius).map(Implicit::one)
        },
    );
    all.function(
        "half_space",
        "everything behind a plane, seen from the side that it faces. It has no end",
        ["plane"],
        |plane: Plane| Implicit::one(bloodcad::Implicit::half_space(plane)),
    );
    all.function(
        "sweep",
        "takes the outline that a shape has on the ground along straight lines between points",
        ["path", "profile", "closed"],
        |path: List<Point3>, profile: Implicit, closed: Option<bool>| {
            let ends = if closed == Some(true) {
                PathEnds::Closed
            } else {
                PathEnds::Open
            };
            // each piece of the way is looked at like a shape
            let shapes = profile.shapes.saturating_add(path.0.len());
            Implicit::around(shapes, || {
                bloodcad::Implicit::sweep(&path.0, &profile.shape, ends)
            })
        },
    );
    all.case::<LatticeSurface, _, _>(
        "Gyroid",
        "one wall without straight lines, which is stiff in all directions",
        [],
        || LatticeSurface::Gyroid,
    );
    all.case::<LatticeSurface, _, _>("SchwarzP", "round rooms with round windows", [], || {
        LatticeSurface::SchwarzP
    });
    all.case::<LatticeSurface, _, _>(
        "Diamond",
        "narrow rooms that meet as in a diamond",
        [],
        || LatticeSurface::Diamond,
    );
    all.function(
        "lattice",
        "walls along a surface that repeats without end, for `infilled` and `latticed`. `period` is the size of one cell of the pattern",
        ["surface", "!period", "!wall"],
        |surface: LatticeSurface, period: Graded, wall: Graded| {
            Implicit::around(period.shapes.saturating_add(wall.shapes), || {
                bloodcad::Implicit::lattice(surface, period.length, wall.length)
            })
        },
    );
    all.function(
        "struts",
        "round bars along x, y and z that cross at every multiple of `period`, without end",
        ["!period", "!radius"],
        |period: Length, radius: Graded| {
            Implicit::around(radius.shapes, || {
                bloodcad::Implicit::struts(period, radius.length)
            })
        },
    );
}

fn mixtures(all: &mut Registry) {
    all.function(
        "join",
        "everything in either shape",
        ["shape", "other"],
        |own: Implicit, other: Implicit| own.with(&other, |own, other| Ok(own.join(other))),
    )
    .in_order();
    all.function(
        "cut",
        "what is left without the other",
        ["shape", "other"],
        |own: Implicit, other: Implicit| own.with(&other, |own, other| Ok(own.cut(other))),
    )
    .in_order();
    all.function(
        "common",
        "what is in both",
        ["shape", "other"],
        |own: Implicit, other: Implicit| own.with(&other, |own, other| Ok(own.common(other))),
    )
    .in_order();
    all.function(
        "smooth_join",
        "everything in either shape, with inner corners filled over a width",
        ["shape", "other", "!width"],
        |own: Implicit, other: Implicit, width: Graded| {
            let shapes = own.shapes.saturating_add(other.shapes);
            Implicit::around(shapes.saturating_add(width.shapes), || {
                own.shape.smooth_join(&other.shape, width.length)
            })
        },
    )
    .in_order();
    all.function(
        "smooth_cut",
        "what is left without the other, with outer edges rounded off over a width",
        ["shape", "other", "!width"],
        |own: Implicit, other: Implicit, width: Length| {
            own.with(&other, |own, other| own.smooth_cut(other, width))
        },
    )
    .in_order();
    all.function(
        "smooth_common",
        "what is in both, with outer edges rounded off over a width",
        ["shape", "other", "!width"],
        |own: Implicit, other: Implicit, width: Length| {
            own.with(&other, |own, other| own.smooth_common(other, width))
        },
    )
    .in_order();
    all.function(
        "offset",
        "grows a shape by a distance and rounds its outer edges, or shrinks it for one below zero",
        ["shape", "!distance"],
        |own: Implicit, distance: Graded| {
            Implicit::around(own.shapes.saturating_add(distance.shapes), || {
                own.shape.offset(distance.length)
            })
        },
    );
    all.function(
        "wall",
        "keeps a wall that reaches this far to each side of the surface, so it is twice as thick",
        ["shape", "!half"],
        |own: Implicit, half: Graded| {
            Implicit::around(own.shapes.saturating_add(half.shapes), || {
                own.shape.wall(half.length)
            })
        },
    );
    all.function(
        "moved",
        "the same shape moved, turned, mirrored or scaled",
        ["shape", "by"],
        |own: Implicit, by: Move| Implicit::around(own.shapes, || own.shape.moved(by)),
    );
    all.function(
        "distance",
        "how far a point is from the surface, below zero inside. Away from the surface of a joined shape it is only a bound",
        ["shape", "from"],
        |own: Implicit, from: Point3| own.shape.distance(from),
    );
    all.function(
        "to_solid",
        "the solid of a shape that has an end. Walls need two cells. Without `cell`, 48 cells go along the longest side",
        ["shape", "!cell"],
        |own: Implicit, cell: Option<Length>| own.shape.to_solid(cells(cell)?),
    );
}

/// Lengths that change from place to place
fn lengths(all: &mut Registry) {
    all.function(
        "graded_along",
        "a length that changes along an axis, from `first` at the distance `from` to `last` at the distance `to`. The distances start at the point that the axis goes through",
        ["axis", "!from", "!to", "!first", "!last"],
        |axis: Axis, from: Length, to: Length, first: Length, last: Length| {
            Graded::plain(bloodcad::Graded::along(axis, Ramp { from, to, first, last }))
        },
    );
    all.function(
        "graded_around",
        "a length that changes with the distance from an axis, from `first` at the distance `from` to `last` at the distance `to`",
        ["axis", "!from", "!to", "!first", "!last"],
        |axis: Axis, from: Length, to: Length, first: Length, last: Length| {
            Graded::plain(bloodcad::Graded::around(axis, Ramp { from, to, first, last }))
        },
    );
    all.function(
        "graded_away_from",
        "a length that changes with the distance from the surface of a shape, which is below zero inside of it",
        ["shape", "!from", "!to", "!first", "!last"],
        |shape: Implicit, from: Length, to: Length, first: Length, last: Length| Graded {
            length: bloodcad::Graded::away_from(&shape.shape, Ramp { from, to, first, last }),
            shapes: shape.shapes,
        },
    );
}
