//! Ready-made solids

use crate::affine::{Affine, Affine2};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, OutOfReach},
};
use crate::faces::{END_FACE, FaceNumber, START_FACE};
use crate::path::{Loop, Path};
use crate::plane::{Direction, Plane};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{Section, extrude, loft, revolve};
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{ORIGIN, V3, v2, v3};

/// Which point of a box is given
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoxPosition {
    /// The corner with the lowest coordinates
    Corner(V3),
    /// The middle
    Center(V3),
}

/// Where a cylinder or cone stands
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoundOptions {
    /// The middle of the base, or of the whole shape if `centered`
    pub at: V3,
    /// The way it rises
    pub axis: Direction,
    /// Whether `at` is the middle
    pub centered: bool,
    /// How closely the facets follow the round side
    pub tolerance: Tolerance,
}

/// Where a sphere or torus sits
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingOptions {
    /// The center
    pub at: V3,
    /// The axis of its facets
    pub axis: Direction,
    /// How closely the facets follow the surface
    pub tolerance: Tolerance,
}

impl Default for RoundOptions {
    fn default() -> Self {
        Self {
            at: ORIGIN,
            axis: Direction::Z,
            centered: false,
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl Default for RingOptions {
    fn default() -> Self {
        Self {
            at: ORIGIN,
            axis: Direction::Z,
            tolerance: Tolerance::STANDARD,
        }
    }
}

/// Fails unless every size is large enough to stay in a file
fn check_sizes<const N: usize>(sizes: [f64; N]) -> Result<(), ShapeError> {
    if sizes.iter().all(|&x| x > SPECK) {
        Ok(())
    } else {
        Err(Degenerate.into())
    }
}

/// A box with sides along the axes
///
/// Its walls are front, right, back and left, in this order, where front looks towards negative y
pub fn block(size: V3, position: BoxPosition) -> Result<Solid, ShapeError> {
    let low = match position {
        BoxPosition::Corner(at) => at,
        BoxPosition::Center(at) => at - size * 0.5,
    };
    let high = low + size;
    check_sizes([size.x, size.y, size.z])?;
    let corners = [
        v2(low.x, low.y),
        v2(high.x, low.y),
        v2(high.x, high.y),
        v2(low.x, high.y),
    ];
    let base = Profile::new(Loop::polygon(&corners)?)?;
    loft(
        &[
            Section::at_height(base.clone(), low.z),
            Section::at_height(base, high.z),
        ],
        Tolerance::STANDARD,
    )
}

/// A cylinder that stands on `at` and rises along the axis
pub fn cylinder(radius: f64, height: f64, options: RoundOptions) -> Result<Solid, ShapeError> {
    check_sizes([radius, height])?;
    let upright = extrude(
        &Profile::new(Loop::circle(radius)?)?,
        height,
        options.tolerance,
    )?;
    stood(
        &upright,
        options.at,
        options.axis,
        if options.centered { height } else { 0.0 },
    )
}

/// A cone, or a frustum if both radii are above zero
pub fn cone(
    bottom: f64,
    top: f64,
    height: f64,
    options: RoundOptions,
) -> Result<Solid, ShapeError> {
    if !(bottom >= 0.0 && top >= 0.0) {
        return Err(Degenerate.into());
    }
    check_sizes([bottom.max(top), height])?;
    let mut side = Path::start(v2(0.0, 0.0))?;
    if bottom > 0.0 {
        side.line_to(v2(bottom, 0.0))?;
    }
    if top > 0.0 {
        side.line_to(v2(top, height))?;
    }
    side.line_to(v2(0.0, height))?;
    let turned = revolve(&Profile::new(side.close()?)?, 360.0, options.tolerance)?;
    // the base and the top are walls of the revolution. A pointed end leaves the number unused
    let round = usize::from(bottom > 0.0);
    let base = if bottom > 0.0 {
        FaceNumber::wall(0)
    } else {
        START_FACE
    };
    let lid = if top > 0.0 {
        FaceNumber::wall(round + 1)
    } else {
        END_FACE
    };
    let faces = turned
        .faces()
        .renumbered(&[base, lid, FaceNumber::wall(round)]);
    stood(
        &turned.with_faces(faces),
        options.at,
        options.axis,
        if options.centered { height } else { 0.0 },
    )
}

/// A ball
///
/// Its corners lie on the true ball. The middle of a facet lies up to two chords of the tolerance
/// inside of it, which is 0.02 mm at the standard one
pub fn sphere(radius: f64, options: RingOptions) -> Result<Solid, ShapeError> {
    check_sizes([radius])?;
    let mut p = Path::start(v2(0.0, -radius))?;
    p.arc_through(v2(radius, 0.0), v2(0.0, radius))?;
    stood(
        &revolve(&Profile::new(p.close()?)?, 360.0, options.tolerance)?,
        options.at,
        options.axis,
        0.0,
    )
}

/// A ring with the radius of its center line and the radius of its tube
///
/// Its corners lie on the true ring. The middle of a facet lies up to two chords of the tolerance
/// inside of it, and around the hole up to one chord outside. That is 0.02 mm and 0.01 mm at the
/// standard one
pub fn torus(
    ring_radius: f64,
    tube_radius: f64,
    options: RingOptions,
) -> Result<Solid, ShapeError> {
    check_sizes([tube_radius])?;
    let tube = Loop::circle(tube_radius)?.moved(Affine2::shift(ring_radius, 0.0))?;
    stood(
        &revolve(&Profile::new(tube)?, 360.0, options.tolerance)?,
        options.at,
        options.axis,
        0.0,
    )
}

/// An ellipsoid with its three radii along the axes
pub fn ellipsoid(radii: V3, center: V3, tolerance: Tolerance) -> Result<Solid, ShapeError> {
    let V3 { x, y, z } = radii;
    check_sizes([x, y, z])?;
    // the tolerance for the ball below means nothing without an end to the radii
    if !radii.is_in_reach() {
        return Err(OutOfReach.into());
    }
    let round = sphere(
        1.0,
        RingOptions {
            tolerance: tolerance.shrunk(x.max(y).max(z)),
            ..RingOptions::default()
        },
    )?;
    round.moved(Affine::scale(x, y, z, ORIGIN).then(Affine::shift(center)))
}

/// Moves an upright shape so that its axis runs through `at`. `length` is what `at` halves
fn stood(s: &Solid, at: V3, axis: Direction, length: f64) -> Result<Solid, ShapeError> {
    let down = Affine::shift(v3(0.0, 0.0, -length / 2.0));
    // an upright axis keeps the seam of the facets at the x axis
    let place = if axis.vector().z == 1.0 {
        Affine::shift(at)
    } else {
        Affine::onto(Plane::facing(at, axis)?)
    };
    s.moved(down.then(place))
}
