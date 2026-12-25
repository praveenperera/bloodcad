//! Hinges for two flat parts, with a pin of their own or in one piece

use super::pin::{HingePin, PinAxis, PinFit, hole_radius};
use super::shape::{bar, every_way, held, slide_in, turn};
use super::size::{
    JOINT_EIGHTH, JOINT_FACET, JOINT_GAP, JOINT_OPEN, JOINT_SLANT, JOINT_WALL, joined,
    size_between, size_from,
};
use super::{Joint, JointError, JointHalf, JointHold, Moves};
use crate::affine::{Affine, Affine2};
use crate::error::ShapeError;
use crate::path::{Loop, Path, RectanglePosition};
use crate::placement::Placement;
use crate::plane::{Axis, Direction, Plane};
use crate::primitive::{RoundOptions, cone};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::revolve;
use crate::tolerance::Tolerance;
use crate::vector::{V3, v2, v3};

/// The four sizes that every hinge for two flat parts needs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeSizes {
    /// How long all knuckles are together
    pub length: f64,
    /// Diameter of the pin. A hinge that prints in place has cones that are this wide at their foot
    pub pin: f64,
    /// How far a leaf reaches from the axis
    pub leaf: f64,
    /// How thick the leaves are
    pub thickness: f64,
}

/// Two leaves on one pin
///
/// The knuckles lie along x. Both leaves lie flat on the bed when the hinge is open, and the second
/// one folds up and over the first one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeSpec {
    /// How long all knuckles are together
    pub length: f64,
    /// Diameter of the pin. A hinge that prints in place has cones that are this wide at their foot
    pub pin: f64,
    /// How far a leaf reaches from the axis
    pub leaf: f64,
    /// How thick the leaves are
    pub thickness: f64,
    /// The material around the pin
    pub wall: f64,
    /// An odd number, as the first half has the knuckles at both ends
    pub knuckles: usize,
    /// The gap between all parts that turn against each other
    pub clearance: f64,
}

impl HingeSpec {
    /// Three knuckles with a wall of 1.6 mm around the pin and gaps of 0.25 mm
    pub fn new(sizes: HingeSizes) -> Self {
        Self {
            length: sizes.length,
            pin: sizes.pin,
            leaf: sizes.leaf,
            thickness: sizes.thickness,
            wall: 1.6,
            knuckles: 3,
            clearance: 0.25,
        }
    }
}

/// The sizes that follow from a [`HingeSpec`]
#[derive(Clone, Copy)]
pub(super) struct HingeShape {
    pub(super) spec: HingeSpec,
    /// The radius of the knuckles, and how high the axis is above the bed
    pub(super) barrel: f64,
    /// Between two knuckles
    pub(super) gap: f64,
    /// How long one is
    pub(super) knuckle: f64,
}

/// The cosine of 22.5 degrees. The corners of a bar that prints lying down are farther out by its
/// inverse
pub(super) const JOINT_ROUND: f64 = 0.923_879_532_511_286_7;

impl HingeShape {
    /// `hole` is the radius that the wall goes around, and `gap` that between two knuckles
    pub(super) fn new(
        spec: HingeSpec,
        hole: f64,
        gap: f64,
        least_gap: f64,
    ) -> Result<Self, JointError> {
        size_from("clearance", spec.clearance, least_gap)?;
        size_from("pin", spec.pin, 1.0)?;
        size_from("wall", spec.wall, JOINT_WALL)?;
        size_from("thickness", spec.thickness, JOINT_WALL)?;
        if spec.knuckles < 3 || spec.knuckles.is_multiple_of(2) || spec.knuckles > 99 {
            return Err(JointError::BadCount {
                name: "knuckles",
                count: spec.knuckles,
                least: 3,
                most: 99,
                is_odd: true,
            });
        }
        let barrel = hole + spec.wall;
        // folded leaves lie on each other with the gap between them
        let most = barrel - spec.clearance / 2.0;
        size_between("thickness", spec.thickness, JOINT_WALL, most)?;
        let least = barrel / JOINT_ROUND + spec.clearance + JOINT_WALL;
        size_from("leaf", spec.leaf, least)?;
        let n = spec.knuckles as f64;
        size_from("length", spec.length, n * JOINT_WALL + (n - 1.0) * gap)?;
        Ok(Self {
            spec,
            barrel,
            gap,
            knuckle: (spec.length - (n - 1.0) * gap) / n,
        })
    }

    /// How far the inner edge of a leaf is from the axis, so that the knuckles of the other half
    /// turn past it
    pub(super) fn edge(&self) -> f64 {
        self.barrel / JOINT_ROUND + self.spec.clearance
    }

    /// Where a knuckle starts
    pub(super) fn start(&self, k: usize) -> f64 {
        k as f64 * (self.knuckle + self.gap)
    }

    /// One half without holes, with its leaf towards -y or +y. The first half has the knuckles 0,
    /// 2, 4 and so on
    pub(super) fn half(&self, half: JointHalf) -> Result<Solid, ShapeError> {
        let (leaf, t) = (self.spec.leaf, self.spec.thickness);
        let (side, first) = match half {
            JointHalf::First => (-1.0, 0),
            JointHalf::Second => (1.0, 1),
        };
        let edge = self.edge();
        let flat = Loop::rectangle(leaf - edge, t, RectanglePosition::default())?
            .moved(Affine2::shift(side * (leaf + edge) / 2.0, t / 2.0))?;
        let mut out = bar(flat, 0.0, self.spec.length)?;
        for k in (first..self.spec.knuckles).step_by(2) {
            let from = self.start(k);
            out = out.union(&bar(self.section(side)?, from, from + self.knuckle)?)?;
        }
        Ok(out)
    }

    /// A knuckle with its part of the leaf
    fn section(&self, side: f64) -> Result<Loop, ShapeError> {
        let (r, leaf, t) = (self.barrel, self.spec.leaf, self.spec.thickness);
        let slope = r / JOINT_SLANT;
        let foot = r * JOINT_EIGHTH;
        let is_thin = t < r - slope;
        // where the top of the leaf meets the barrel
        let meets = if is_thin {
            foot + t
        } else {
            (r * r - (r - t) * (r - t)).sqrt()
        };
        let mut p = Path::start(v2(-side * foot, 0.0))?;
        p.line_to(v2(side * leaf, 0.0))?
            .line_to(v2(side * leaf, t))?
            .line_to(v2(side * meets, t))?;
        if is_thin {
            p.line_to(v2(side * slope, r - slope))?;
        }
        // the arc goes over the top to the slope on the other side
        p.arc_through(v2(0.0, 2.0 * r), v2(-side * slope, r - slope))?;
        p.close()
    }

    /// The second leaf turns up and over the first one
    fn fold(&self) -> Moves {
        let around = Axis {
            through: v3(0.0, 0.0, self.barrel),
            direction: Direction::X,
        };
        Moves::Free {
            travel: turn(Placement::STILL, around, 0.0, 180.0),
            repeats: None,
        }
    }

    /// The pin is loose in both halves, and its flat gives it a little more play than the clearance
    /// on each side
    pub(super) fn pin_holds(&self) -> Vec<JointHold> {
        held(every_way(), 3.0 * self.spec.clearance + 0.1)
    }
}

/// A hinge for two flat parts with a pin of its own, which goes in last
///
/// All three print lying flat. `pin` says how the pin stays in. Without it, [`Joint::extra`] is a
/// printed pin with a head at one end, which stays with the first half: glue the head, or melt it
/// on. A piece of wire works as well
pub fn pin_hinge(spec: HingeSpec, pin: Option<HingePin>) -> Result<Joint, JointError> {
    let c = spec.clearance;
    let h = HingeShape::new(spec, hole_radius(spec.pin, c), c, JOINT_GAP)?;
    let r = h.barrel;
    let PinFit { bore, extra, bend } = h.pinned(pin, PinAxis { y: 0.0, z: r })?;
    let place = Placement::STILL;
    Ok(Joint {
        extra: Some(extra),
        bend,
        // the knuckles go between each other from the side
        way_in: vec![slide_in(
            place,
            Direction::Y.reversed(),
            2.0 * r + spec.leaf,
        )],
        moves: h.fold(),
        holds: h.pin_holds(),
        ..Joint::of(
            h.half(JointHalf::First)?.cut(&bore)?,
            h.half(JointHalf::Second)?.cut(&bore)?,
            place,
            c,
        )
    })
}

/// A hinge that prints in one piece and turns as it comes off the bed
///
/// Cones on the knuckles of the first half sit in hollows of the second one. All their sides lean
/// by 45 degrees, so they need no support, and the gap is open to the side everywhere
pub fn print_in_place_hinge(spec: HingeSpec) -> Result<Joint, JointError> {
    let c = spec.clearance;
    // the cones are this far from their hollows along the axis, which is the clearance across the
    // slope
    let gap = (c + JOINT_FACET) * JOINT_SLANT;
    let foot = spec.pin / 2.0;
    let h = HingeShape::new(spec, foot, gap, JOINT_OPEN)?;
    let tip = foot * 0.25;
    let high = foot - tip;
    // the hinge may slide by the gap to one side, and still has to be held on the other
    joined(high - 2.0 * gap)?;
    size_from("length of a knuckle", h.knuckle, 2.0 * high + JOINT_WALL)?;
    let mut first = h.half(JointHalf::First)?;
    let mut second = h.half(JointHalf::Second)?;
    for k in 0..spec.knuckles - 1 {
        // the cone starts inside its own knuckle, and its hollow outside of the other one
        let (from, way, axis) = if k.is_multiple_of(2) {
            (h.start(k) + h.knuckle, 1.0, Direction::X)
        } else {
            (h.start(k + 1), -1.0, Direction::X.reversed())
        };
        let inside = (h.knuckle / 2.0).min(foot / 2.0);
        first = first.union(&peg(foot, high, inside, v3(from, 0.0, h.barrel), axis)?)?;
        let hollow = v3(from + way * gap, 0.0, h.barrel);
        second = second.cut(&hollow_of(foot, high, gap / 2.0, hollow, axis)?)?;
    }
    Ok(Joint {
        in_place: true,
        moves: h.fold(),
        holds: held(every_way(), 2.0 * gap + 0.1),
        ..Joint::of(first, second, Placement::STILL, c)
    })
}

/// A cone of 45 degrees on a short cylinder that starts `below` the foot of the cone
fn peg(foot: f64, high: f64, below: f64, at: V3, axis: Direction) -> Result<Solid, ShapeError> {
    let start = at - axis.vector() * below;
    let mut p = Path::start(v2(0.0, 0.0))?;
    for corner in [
        v2(foot, 0.0),
        v2(foot, below),
        v2(foot - high, below + high),
        v2(0.0, below + high),
    ] {
        p.line_to(corner)?;
    }
    let side = Profile::new(p.close()?)?;
    let there = Affine::onto(Plane::facing(start, axis)?);
    revolve(&side, 360.0, Tolerance::STANDARD)?.moved(there)
}

/// The hollow for a [`peg`], whose slope goes on by `flare` below its foot
fn hollow_of(
    foot: f64,
    high: f64,
    flare: f64,
    at: V3,
    axis: Direction,
) -> Result<Solid, ShapeError> {
    let there = RoundOptions {
        at: at - axis.vector() * flare,
        axis,
        ..RoundOptions::default()
    };
    cone(foot + flare, foot - high, high + flare, there)
}
