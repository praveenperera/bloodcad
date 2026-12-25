//! Pockets that hold a nut while its screw turns

use std::f64::consts::{FRAC_PI_2, PI};

use super::super::shape::{boxed, held, level_hole, raised, round, shifted, slide_in};
use super::super::size::{
    JOINT_FACET, JOINT_GAP, JOINT_SLANT, JOINT_WALL, size_between, size_from,
};
use super::super::{Joint, JointError, JointHold};
use super::Pocket;
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::gear::polar;
use crate::path::Loop;
use crate::placement::Placement;
use crate::plane::{Direction, Plane};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::extrude;
use crate::tolerance::Tolerance;
use crate::vector::{V2, v2, v3};

/// The outline of a nut
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NutShape {
    /// Six flats
    Hex,
    /// Four flats
    Square,
}

/// How a nut gets into its pocket
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NutWay {
    /// From the side, in a slot across the screw
    Across,
    /// From behind, along the screw. The pocket has the outline of the nut
    Along,
}

/// The sizes of a nut from its data sheet
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NutSizes {
    /// Its outline
    pub shape: NutShape,
    /// Across two flats
    pub across: f64,
    /// How thick it is
    pub thickness: f64,
    /// Diameter of the screw
    pub screw: f64,
}

/// A nut and its pocket
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NutSpec {
    /// Its outline
    pub shape: NutShape,
    /// Across two flats
    pub across: f64,
    /// How thick it is
    pub thickness: f64,
    /// Diameter of the screw
    pub screw: f64,
    /// The material between the nut and the face that the screw goes in from
    pub grip: f64,
    /// How far the tip of the screw comes out behind the nut. For a nut from behind, how deep it
    /// sits below the rim
    pub tip: f64,
    /// The material around the pocket
    pub wall: f64,
    /// The gap around the nut
    pub clearance: f64,
    /// How the nut goes in, which also turns the screw: along y for [`NutWay::Across`], and along z
    /// for [`NutWay::Along`]
    pub way: NutWay,
}

/// The screw, the size across flats and the thickness of common nuts
const HEX: [[f64; 3]; 5] = [
    [3.0, 5.5, 2.4],
    [4.0, 7.0, 3.2],
    [5.0, 8.0, 4.7],
    [6.0, 10.0, 5.2],
    [8.0, 13.0, 6.8],
];
const SQUARE: [[f64; 3]; 5] = [
    [3.0, 5.5, 1.8],
    [4.0, 7.0, 2.2],
    [5.0, 8.0, 2.7],
    [6.0, 10.0, 3.2],
    [8.0, 13.0, 4.0],
];

impl NutSpec {
    /// A nut from the side with 2 mm of material on both sides of it, walls of 1.6 mm and a gap of
    /// 0.15 mm
    pub fn new(sizes: NutSizes) -> Self {
        Self {
            shape: sizes.shape,
            across: sizes.across,
            thickness: sizes.thickness,
            screw: sizes.screw,
            grip: 2.0,
            tip: 2.0,
            wall: 1.6,
            clearance: 0.15,
            way: NutWay::Across,
        }
    }

    /// A metric hex nut after ISO 4032, for screws of 3, 4, 5, 6 or 8 mm, and nothing for others
    pub fn hex(screw: f64) -> Option<Self> {
        Self::common(NutShape::Hex, &HEX, screw)
    }

    /// A thin metric square nut after DIN 562, for screws of 3, 4, 5, 6 or 8 mm, and nothing for
    /// others
    pub fn square(screw: f64) -> Option<Self> {
        Self::common(NutShape::Square, &SQUARE, screw)
    }

    fn common(shape: NutShape, table: &[[f64; 3]], size: f64) -> Option<Self> {
        let row = table.iter().find(|[screw, ..]| *screw == size);
        row.map(|&[screw, across, thickness]| {
            Self::new(NutSizes {
                shape,
                across,
                thickness,
                screw,
            })
        })
    }

    /// How far the nut with a gap around it reaches down from its middle
    fn corner(&self, gap: f64) -> f64 {
        let flat = self.across / 2.0 + gap;
        match self.shape {
            NutShape::Hex => flat * 2.0 / 3.0f64.sqrt(),
            NutShape::Square => flat,
        }
    }

    /// The nut with a gap around it, seen along its screw. A hex nut has a corner on -y, and a
    /// square one a flat
    fn outline(&self, gap: f64) -> Result<Loop, ShapeError> {
        let corners: Vec<V2> = match self.shape {
            NutShape::Hex => (0..6)
                .map(|k| polar(self.corner(gap), f64::from(k) * PI / 3.0 - FRAC_PI_2))
                .collect(),
            NutShape::Square => (0..4)
                .map(|k| {
                    let radius = (self.across / 2.0 + gap) * JOINT_SLANT;
                    polar(radius, (f64::from(k) + 0.5) * FRAC_PI_2)
                })
                .collect(),
        };
        Loop::polygon(&corners)
    }

    /// The nut itself, lying on z = 0
    fn solid(&self) -> Result<Solid, ShapeError> {
        let hole = Loop::circle(self.screw / 2.0)?;
        let outline = Profile::with_holes(self.outline(0.0)?, vec![hole])?;
        extrude(&outline, self.thickness, Tolerance::STANDARD)
    }

    /// The ways that the pocket closes, all but the one that the nut came from
    fn holds(&self) -> Vec<JointHold> {
        let [x, y, z] = [Direction::X, Direction::Y, Direction::Z];
        let ways = [x, x.reversed(), y, y.reversed(), z.reversed()];
        held(ways, 2.0 * self.clearance + 0.05)
    }
}

/// A pocket that a nut slides into, and in which it cannot turn
///
/// Across its screw, the nut goes into a slot that opens upward. The screw lies level, along y, so
/// nothing but the flat roof of its hole needs a bridge. Along its screw, the nut goes into a pocket
/// that opens upward, and the screw comes up from below, along z. `tip` is then how deep the nut
/// sits below the rim. In a part that prints with this pocket down, the flat face above the nut
/// needs a bridge
pub fn nut_pocket(nut: NutSpec) -> Result<Pocket, JointError> {
    let c = nut.clearance;
    size_from("clearance", c, JOINT_GAP)?;
    size_from("screw", nut.screw, 1.0)?;
    size_from("across", nut.across, nut.screw + 1.0)?;
    size_from("thickness", nut.thickness, 0.5)?;
    size_from("grip", nut.grip, JOINT_WALL)?;
    size_from("tip", nut.tip, 0.0)?;
    size_from("wall", nut.wall, JOINT_WALL)?;
    // a nut turns in a slot that is wider than its flats by more than this
    let free = match nut.shape {
        NutShape::Hex => 2.0 / 3.0f64.sqrt() - 1.0,
        NutShape::Square => 2.0f64.sqrt() - 1.0,
    };
    size_between("clearance", c, 0.0, nut.across * free / 4.0)?;
    Ok(match nut.way {
        NutWay::Across => from_the_side(&nut)?,
        NutWay::Along => from_behind(&nut)?,
    })
}

fn from_the_side(nut: &NutSpec) -> Result<Pocket, ShapeError> {
    let (c, wall) = (nut.clearance, nut.wall);
    let below = nut.corner(c);
    let middle = wall + below;
    let top = middle + nut.corner(0.0);
    let (front, slot) = (nut.grip, nut.thickness + 2.0 * c);
    let half = nut.across / 2.0 + c + wall;
    let deep = front + slot + nut.tip + wall;

    // the slot has the outline of the nut below and goes straight up
    let flat = nut.across / 2.0 + c;
    let mut right = match nut.shape {
        NutShape::Hex => vec![v2(0.0, middle - below), v2(flat, middle - below / 2.0)],
        NutShape::Square => vec![v2(flat, middle - below)],
    };
    right.push(v2(flat, top + 1.0));
    let left = right.iter().rev().filter(|p| p.x > 0.0);
    let left: Vec<V2> = left.map(|p| v2(-p.x, p.y)).collect();
    let opening = along_y(Loop::polygon(&[right, left].concat())?, front, front + slot)?;
    let hole = level_hole(v2(0.0, middle), nut.screw / 2.0 + c + JOINT_FACET)?;
    let cutter = opening.union(&along_y(hole, -1.0, front + slot + nut.tip)?)?;
    let block = boxed(v3(2.0 * half, deep, top), v3(-half, 0.0, 0.0))?;

    // the nut lies flat, and then stands up with a corner or a flat down
    let stood = Affine::turn_x(90.0);
    let place =
        Placement::of_rigid(stood.then(Affine::shift(v3(0.0, front + c + nut.thickness, middle))));
    let far = 2.0 * nut.corner(0.0) + 1.0;
    Ok(Pocket {
        joint: Joint {
            way_in: vec![slide_in(place, Direction::Z.reversed(), far)],
            holds: nut.holds(),
            ..Joint::of(block.cut(&cutter)?, nut.solid()?, place, c)
        },
        cutter,
    })
}

fn from_behind(nut: &NutSpec) -> Result<Pocket, ShapeError> {
    let (c, floor) = (nut.clearance, nut.grip);
    let top = floor + c + nut.thickness + nut.tip;
    let half = nut.corner(c) + nut.wall;
    let room =
        raised(nut.outline(c)?, top + 1.0 - floor)?.moved(Affine::shift(v3(0.0, 0.0, floor)))?;
    let hole = round(
        nut.screw / 2.0 + c + JOINT_FACET,
        floor + 2.0,
        v3(0.0, 0.0, -1.0),
        Direction::Z,
    )?;
    let cutter = room.union(&hole)?;
    let block = boxed(v3(2.0 * half, 2.0 * half, top), v3(-half, -half, 0.0))?;
    let place = shifted(0.0, 0.0, floor + c);
    Ok(Pocket {
        joint: Joint {
            way_in: vec![slide_in(place, Direction::Z.reversed(), top - floor + 1.0)],
            holds: nut.holds(),
            ..Joint::of(block.cut(&cutter)?, nut.solid()?, place, c)
        },
        cutter,
    })
}

/// A solid along y from an outline with z up
fn along_y(outline: Loop, from: f64, to: f64) -> Result<Solid, ShapeError> {
    let side = Plane::new(v3(0.0, to, 0.0), Direction::X, Direction::Y.reversed())?;
    raised(outline, to - from)?.moved(Affine::onto(side))
}
