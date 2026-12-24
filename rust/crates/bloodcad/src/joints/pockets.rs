//! Pockets for bought parts: heat-set inserts, nuts and ball bearings

use bloodcad_kernel as kernel;
use bloodcad_units::Length;

use super::JointPair;
use crate::fault::{Fault, FaultCode, Result};
use crate::solid::Solid;

/// A pocket for a bought part, and a block around it
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Pocket {
    /// The first half is the block with the pocket, and the second one the part that goes in, which
    /// is not for printing
    pub joint: JointPair,
    /// The pocket alone, in its place in the block. Cut it from your own part, and keep the
    /// direction
    pub cutter: Solid,
    /// How high the block is. The pocket opens at this height, so shift the cutter down by this much
    /// and up to the top of your part
    pub top: Length,
}

impl Pocket {
    fn of(
        kind: &'static str,
        made: std::result::Result<kernel::Pocket, kernel::JointError>,
    ) -> Result<Self> {
        let made = made.map_err(|e| Fault::of_joint(kind, e))?;
        let joint = JointPair {
            kind,
            made: made.joint,
        };
        Ok(Self {
            top: joint.first().bounds().high().z,
            cutter: Solid::from_kernel(made.cutter),
            joint,
        })
    }
}

/// The sizes of an insert from the page of its maker
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertSizes {
    /// Diameter over the knurls
    pub diameter: Length,
    /// How long it is
    pub length: Length,
    /// Diameter of the hole, which the maker of the insert gives
    pub hole: Length,
    /// Diameter of the thread inside
    pub thread: Length,
}

/// A hole for a brass insert that a hot iron melts in, open at the top
///
/// The insert is wider than the hole, so the two share material in place
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertOptions {
    /// Those of the insert
    pub sizes: InsertSizes,
    /// How much deeper the hole is, for the screw and the plastic that is pushed down
    pub spare: Length,
    /// The material around the insert and below its hole
    pub wall: Length,
}

impl InsertOptions {
    /// A hole that is 1 mm deeper than the insert, in walls of 1.6 mm
    pub fn new(sizes: InsertSizes) -> Self {
        Self {
            sizes,
            spare: Length::mm(1.0),
            wall: Length::mm(1.6),
        }
    }

    /// Makes the pocket
    pub fn make(&self) -> Result<Pocket> {
        let made = kernel::insert_pocket(kernel::InsertSpec {
            diameter: self.sizes.diameter.in_mm(),
            length: self.sizes.length.in_mm(),
            hole: self.sizes.hole.in_mm(),
            thread: self.sizes.thread.in_mm(),
            spare: self.spare.in_mm(),
            wall: self.wall.in_mm(),
        });
        Pocket::of("insert pocket", made)
    }
}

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
    /// From the side, in a slot that opens upward. The screw lies level, along y
    Across,
    /// From behind, in a pocket with the outline of the nut that opens upward. The screw comes up
    /// from below, along z
    Along,
}

/// The sizes of a nut from its data sheet
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NutSizes {
    /// Its outline
    pub shape: NutShape,
    /// Across two flats
    pub across: Length,
    /// How thick it is
    pub thickness: Length,
    /// Diameter of the screw
    pub screw: Length,
}

/// A pocket that a nut slides into, and in which it cannot turn
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NutOptions {
    /// Those of the nut
    pub sizes: NutSizes,
    /// How it goes in
    pub way: NutWay,
    /// The material between the nut and the face that the screw goes in from
    pub grip: Length,
    /// How far the tip of the screw comes out behind the nut. For a nut from behind, how deep it sits
    /// below the rim
    pub tip: Length,
    /// The material around the pocket
    pub wall: Length,
    /// The gap around the nut
    pub clearance: Length,
}

impl NutOptions {
    /// A nut from the side with 2 mm of material on both sides of it, walls of 1.6 mm and a gap of
    /// 0.15 mm
    pub fn new(sizes: NutSizes) -> Self {
        Self {
            sizes,
            way: NutWay::Across,
            grip: Length::mm(2.0),
            tip: Length::mm(2.0),
            wall: Length::mm(1.6),
            clearance: Length::mm(0.15),
        }
    }

    /// A metric hex nut after ISO 4032, for screws of 3, 4, 5, 6 or 8 mm
    pub fn hex(screw: Length) -> Result<Self> {
        Self::common(NutShape::Hex, screw, kernel::NutSpec::hex(screw.in_mm()))
    }

    /// A thin metric square nut after DIN 562, for screws of 3, 4, 5, 6 or 8 mm
    pub fn square(screw: Length) -> Result<Self> {
        let known = kernel::NutSpec::square(screw.in_mm());
        Self::common(NutShape::Square, screw, known)
    }

    fn common(shape: NutShape, screw: Length, known: Option<kernel::NutSpec>) -> Result<Self> {
        let Some(known) = known else {
            let reason = format!("the table has no nut for a screw of {screw}");
            return Err(Fault::new(FaultCode::OutOfRange, "nut pocket", reason)
                .hint("use a screw of 3, 4, 5, 6 or 8 mm, or give the sizes from the data sheet"));
        };
        Ok(Self::new(NutSizes {
            shape,
            across: Length::mm(known.across),
            thickness: Length::mm(known.thickness),
            screw,
        }))
    }

    /// Makes the pocket
    pub fn make(&self) -> Result<Pocket> {
        let made = kernel::nut_pocket(kernel::NutSpec {
            shape: match self.sizes.shape {
                NutShape::Hex => kernel::NutShape::Hex,
                NutShape::Square => kernel::NutShape::Square,
            },
            across: self.sizes.across.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            screw: self.sizes.screw.in_mm(),
            grip: self.grip.in_mm(),
            tip: self.tip.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
            way: match self.way {
                NutWay::Across => kernel::NutWay::Across,
                NutWay::Along => kernel::NutWay::Along,
            },
        });
        Pocket::of("nut pocket", made)
    }
}

/// A ball bearing, by the sizes from its data sheet, and its seat
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BearingOptions {
    /// Diameter of the shaft
    pub bore: Length,
    /// Diameter of the outer ring
    pub outer: Length,
    /// How wide it is along the shaft
    pub width: Length,
    /// The material around the bearing and beside it
    pub wall: Length,
    /// The gap around the outer ring. A tight one needs a light push
    pub clearance: Length,
    /// Diameter of the hole for the shaft next to the bearing. By default, a ledge covers a quarter of
    /// the way from the outer ring to the shaft. A narrower hole rubs on the inner ring
    pub hole: Option<Length>,
    /// Keeps one side closed, for a shaft that ends in the bearing: the floor of a seat, and the side
    /// at y of a split one. A recess of 0.5 mm keeps the inner ring free there
    pub is_closed: bool,
}

impl BearingOptions {
    /// A bearing in walls of 2.4 mm with a gap of 0.1 mm, by its bore, its outer diameter and its
    /// width, which is the order of all tables
    pub fn new(bore: Length, outer: Length, width: Length) -> Self {
        Self {
            bore,
            outer,
            width,
            wall: Length::mm(2.4),
            clearance: Length::mm(0.1),
            hole: None,
            is_closed: false,
        }
    }

    /// The bearing 608, as in a skateboard: 8 x 22 x 7 mm
    pub fn b608() -> Self {
        Self::new(Length::mm(8.0), Length::mm(22.0), Length::mm(7.0))
    }

    /// The bearing 623: 3 x 10 x 4 mm
    pub fn b623() -> Self {
        Self::new(Length::mm(3.0), Length::mm(10.0), Length::mm(4.0))
    }

    /// The bearing 625: 5 x 16 x 5 mm
    pub fn b625() -> Self {
        Self::new(Length::mm(5.0), Length::mm(16.0), Length::mm(5.0))
    }

    fn spec(&self) -> kernel::BearingSpec {
        kernel::BearingSpec {
            bore: self.bore.in_mm(),
            outer: self.outer.in_mm(),
            width: self.width.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
            hole: self.hole.map(Length::in_mm),
            closed: self.is_closed,
        }
    }

    /// Makes a seat that is open at the top. A ledge carries the outer ring, and something else has
    /// to hold the bearing down
    pub fn seat(&self) -> Result<Pocket> {
        Pocket::of("bearing seat", kernel::bearing_seat(self.spec()))
    }

    /// Makes the seat in a housing that comes apart along the shaft, which lies level along y
    ///
    /// The other half of the housing is the third part. It has the same shape and turns over to close
    /// the seat. Screws have to keep both together. The middle of the bearing is halfway along the
    /// first half and at its top
    pub fn split_seat(&self) -> Result<Pocket> {
        Pocket::of(
            "split bearing seat",
            kernel::split_bearing_seat(self.spec()),
        )
    }
}
