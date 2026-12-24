//! A hinge between the back wall of a box and its flat lid

use super::hinge::{HingeShape, HingeSpec, JOINT_ROUND};
use super::pin::{HingePin, PinAxis, PinFit, hole_radius};
use super::shape::{bar, boxed, slide_in, turn};
use super::size::{JOINT_GAP, JOINT_SLANT, JOINT_WALL, size_between, size_from};
use super::{Joint, JointError, JointHalf, Moves};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::path::{Loop, Path};
use crate::placement::Placement;
use crate::plane::{Axis, Direction};
use crate::vector::{v2, v3};

/// The four sizes that every hinge of a box needs
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxHingeSizes {
    /// How long all knuckles are together
    pub length: f64,
    /// From the bed to the rim of the box
    pub height: f64,
    /// How thick the lid is
    pub lid: f64,
    /// Diameter of the pin, such as 1.75 for a piece of filament
    pub pin: f64,
}

/// A hinge between the back wall of a box and its flat lid
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxHingeSpec {
    /// How long all knuckles are together
    pub length: f64,
    /// From the bed to the rim of the box
    pub height: f64,
    /// How thick the lid is
    pub lid: f64,
    /// Diameter of the pin, such as 1.75 for a piece of filament
    pub pin: f64,
    /// How the pin stays in
    pub held: HingePin,
    /// The material around the pin
    pub wall: f64,
    /// An odd number, as the box has the knuckles at both ends
    pub knuckles: usize,
    /// The gap between all parts that turn against each other, and between the rim and the lid. The
    /// pin has as much play, so the lid comes down onto the rim
    pub clearance: f64,
}

impl BoxHingeSpec {
    /// Three knuckles with a wall of 1.8 mm around the pin and gaps of 0.25 mm
    pub fn new(sizes: BoxHingeSizes, held: HingePin) -> Self {
        Self {
            length: sizes.length,
            height: sizes.height,
            lid: sizes.lid,
            pin: sizes.pin,
            held,
            wall: 1.8,
            knuckles: 3,
            clearance: 0.25,
        }
    }
}

/// A hinge for a box of any depth, whose lid prints beside it and goes on afterward
///
/// The box stands on the bed, with the outer face of its back wall at y = 0 and the box toward -y.
/// The knuckles sit behind that wall just below the rim, on slopes of 45 degrees, and lie along x
/// from 0 to `length`. The lid lies on its outer face, with its back edge at y = 0 and the rest
/// toward +y. Join your own box and lid to both halves, which are strips of 0.8 and 1 mm. The box
/// may be longer than the hinge
///
/// [`Joint::place`] shuts the lid. [`Joint::travel`] is how far the lid is open, from 180 degrees
/// down to 0. [`Joint::extra`] is the pin, which goes in along +x from the outer end of the first
/// knuckle
pub fn box_hinge(spec: BoxHingeSpec) -> Result<Joint, JointError> {
    let c = spec.clearance;
    let hole = hole_radius(spec.pin, c);
    let most = hole + spec.wall - c / 2.0;
    size_between("lid", spec.lid, JOINT_WALL, most)?;
    // the head of a screw is about twice as wide as the screw, and has to clear a box that is
    // longer than the hinge
    if let HingePin::Screw { .. } = spec.held {
        size_from("wall", spec.wall, spec.pin * JOINT_ROUND - hole)?;
    }
    let h = HingeShape::new(
        HingeSpec {
            length: spec.length,
            pin: spec.pin,
            // a strip that is as wide as nothing else needs, for your own lid to overlap
            leaf: (hole + spec.wall) / JOINT_ROUND + c + 1.0,
            thickness: spec.lid,
            wall: spec.wall,
            knuckles: spec.knuckles,
            clearance: c,
        },
        hole,
        c,
        JOINT_GAP,
    )?;
    let (r, edge) = (h.barrel, h.edge());
    // the shut lid ends flush with the top of the knuckles
    size_from("height", spec.height, 2.0 * r - spec.lid - c)?;
    let axis = PinAxis {
        y: edge,
        z: spec.height + c + spec.lid - r,
    };
    let PinFit {
        bore,
        extra,
        strain,
    } = h.pinned(Some(spec.held), axis)?;

    let mut first = boxed(
        v3(spec.length, JOINT_WALL, spec.height),
        v3(0.0, -JOINT_WALL, 0.0),
    )?;
    for k in (0..spec.knuckles).step_by(2) {
        let from = h.start(k);
        let knuckle = bar(h.bracket(axis, spec.height)?, from, from + h.knuckle)?;
        first = first.union(&knuckle)?;
    }
    let through = PinAxis { y: 0.0, z: r }.hole(hole, -1.0, spec.length + 1.0)?;
    let second = h
        .half(JointHalf::Second)?
        .cut(&through)?
        .moved(Affine::shift(v3(0.0, -edge, 0.0)))?;
    // the lid turns over onto the box
    let shut = Placement::of_rigid(
        Affine::shift(v3(0.0, edge, -r))
            .then(Affine::turn_x(180.0))
            .then(Affine::shift(v3(0.0, axis.y, axis.z))),
    );
    let around = Axis {
        through: v3(0.0, axis.y, axis.z),
        direction: Direction::X.reversed(),
    };
    Ok(Joint {
        extra: Some(extra),
        strain,
        way_in: vec![slide_in(shut, Direction::Z.reversed(), 2.0 * r + 1.0)],
        moves: Moves::Free {
            travel: turn(shut, around, 180.0, 0.0),
            repeats: None,
        },
        holds: h.pin_holds(),
        ..Joint::of(first.cut(&bore)?, second, shut, c)
    })
}

impl HingeShape {
    /// A knuckle on the wall of a box, seen from +x. A slope carries it, or goes on down to the bed
    fn bracket(&self, axis: PinAxis, rim: f64) -> Result<Loop, ShapeError> {
        let r = self.barrel;
        let (inside, slant) = (-JOINT_WALL / 2.0, r / JOINT_SLANT);
        // the rim meets the barrel above the axis, or below it for a thick lid
        let above = rim - axis.z;
        let mut p = Path::start(v2(inside, rim))?;
        p.line_to(v2(axis.y - (r * r - above * above).sqrt(), rim))?
            .arc_through(
                v2(axis.y + slant, axis.z + slant),
                v2(axis.y + slant, axis.z - slant),
            )?;
        // where the slope reaches the wall
        let foot = axis.z - r * JOINT_SLANT - axis.y + inside;
        if foot > -0.01 {
            p.line_to(v2(inside, foot.max(0.0)))?;
        } else {
            p.line_to(v2(inside - foot, 0.0))?
                .line_to(v2(inside, 0.0))?;
        }
        p.close()
    }
}
