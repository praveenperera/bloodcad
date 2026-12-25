//! Hinges, with a pin or printed in one piece

use feruscad_kernel as kernel;
use feruscad_units::{Angle, Length};

use super::JointPair;
use crate::fault::Result;

/// The sizes that a hinge has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeSizes {
    /// How long all knuckles are together
    pub length: Length,
    /// Diameter of the pin. A hinge that prints in place has cones that are this wide at their foot
    pub pin: Length,
    /// How far a leaf reaches from the axis
    pub leaf: Length,
    /// How thick the leaves are
    pub thickness: Length,
}

/// A hinge of two leaves that lie flat on the bed when it is open, and fold by 180 degrees
///
/// The axis runs along x. The first leaf lies toward -y and the second one toward y
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HingeOptions {
    /// Those that you have to give
    pub sizes: HingeSizes,
    /// The material around the pin
    pub wall: Length,
    /// An odd number, as the first half has the knuckles at both ends
    pub knuckles: usize,
    /// The gap between all parts that turn against each other
    pub clearance: Length,
}

/// How the pin of a hinge stays in. It always goes in from the side of the first knuckle
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HingePin {
    /// A printed pin with a head at one end and two prongs at the other, which spring apart behind
    /// a step in the last knuckle
    Snaps {
        /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
        /// percent
        allowed_strain: f64,
    },
    /// A piece of filament. Melt a head onto one end, push it through, and melt one onto the other
    Filament,
    /// A metal pin without a head, pressed into the last knuckle
    Pressed {
        /// How much narrower than the pin the hole is there
        by: Length,
    },
    /// A screw that cuts its own thread into the last knuckle. The others are clear of it
    Screw {
        /// How wide the hole is there
        hole: Length,
    },
}

impl HingePin {
    fn made(self) -> kernel::HingePin {
        match self {
            Self::Snaps { allowed_strain } => kernel::HingePin::Snaps { allowed_strain },
            Self::Filament => kernel::HingePin::Filament,
            Self::Pressed { by } => kernel::HingePin::Pressed { by: by.in_mm() },
            Self::Screw { hole } => kernel::HingePin::Screw { hole: hole.in_mm() },
        }
    }
}

impl HingeOptions {
    /// Three knuckles with a wall of 1.6 mm around the pin and gaps of 0.25 mm
    pub fn new(sizes: HingeSizes) -> Self {
        Self {
            sizes,
            wall: Length::mm(1.6),
            knuckles: 3,
            clearance: Length::mm(0.25),
        }
    }

    fn spec(&self) -> kernel::HingeSpec {
        kernel::HingeSpec {
            length: self.sizes.length.in_mm(),
            pin: self.sizes.pin.in_mm(),
            leaf: self.sizes.leaf.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            wall: self.wall.in_mm(),
            knuckles: self.knuckles,
            clearance: self.clearance.in_mm(),
        }
    }

    /// Makes the hinge in one print, with cones in place of a pin. The clearance has to be 0.2 mm or
    /// more, as less would fuse
    pub fn print_in_place(&self) -> Result<JointPair> {
        JointPair::of("hinge", kernel::print_in_place_hinge(self.spec()))
    }

    /// Makes both leaves and a pin that stays in, which is the third part
    pub fn with_pin(&self, held: HingePin) -> Result<JointPair> {
        JointPair::of("hinge", kernel::pin_hinge(self.spec(), Some(held.made())))
    }

    /// Makes both leaves and a pin that needs glue, or a drop of melted filament. The check says
    /// nothing about whether it stays in
    pub fn with_glued_pin(&self) -> Result<JointPair> {
        JointPair::of("hinge", kernel::pin_hinge(self.spec(), None))
    }
}

/// The sizes that a flat hinge has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeSizes {
    /// Diameter of the pin at its widest, halfway up
    pub pin: Length,
    /// How wide the first bar is where it goes through the socket. A wide one is stronger, a narrow
    /// one turns farther
    pub neck: Length,
    /// How wide both bars are outside of the socket
    pub width: Length,
    /// How far both bars reach from the axis
    pub reach: Length,
    /// How thick the bars are, and how high the pin is
    pub thickness: Length,
}

/// How far a flat hinge turns. At 0 degrees both bars are in one line
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeRange {
    /// The least angle of the second bar
    pub from: Angle,
    /// The greatest angle. About 90 degrees more than `from` is the most, as the pin slips out of a
    /// socket that is open wider
    pub to: Angle,
    /// The angle at which it prints
    pub at: Angle,
}

/// A hinge of two flat bars in one plane, which prints in one piece
///
/// The axis is z. The first bar lies toward -x and the second one toward x
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatHingeOptions {
    /// Those that you have to give
    pub sizes: FlatHingeSizes,
    /// How far it turns
    pub range: FlatHingeRange,
    /// By how much the radius of the pin grows from the faces to halfway up, which keeps the bars
    /// level
    pub grip: Length,
    /// The material around the pin
    pub wall: Length,
    /// The least gap between both, 0.2 mm or more
    pub clearance: Length,
}

impl FlatHingeOptions {
    /// A grip of 1 mm, a wall of 1.6 mm and a gap of 0.25 mm
    pub fn new(sizes: FlatHingeSizes, range: FlatHingeRange) -> Self {
        Self {
            sizes,
            range,
            grip: Length::mm(1.0),
            wall: Length::mm(1.6),
            clearance: Length::mm(0.25),
        }
    }

    /// Makes both bars, at the angle at which they print
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::flat_hinge(kernel::FlatHingeSpec {
            pin: self.sizes.pin.in_mm(),
            neck: self.sizes.neck.in_mm(),
            width: self.sizes.width.in_mm(),
            reach: self.sizes.reach.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            from: self.range.from.in_degrees(),
            to: self.range.to.in_degrees(),
            at: self.range.at.in_degrees(),
            grip: self.grip.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("flat hinge", made)
    }
}

/// The sizes that a hinge on a box has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxHingeSizes {
    /// How long all knuckles are together
    pub length: Length,
    /// From the bed to the rim of the box
    pub height: Length,
    /// How thick the lid is
    pub lid: Length,
    /// Diameter of the pin, such as 1.75 mm for a piece of filament
    pub pin: Length,
}

/// A hinge at the back of a box, whose flat lid lies on the rim when it is shut
///
/// The axis runs along x. The first half stands on the bed as a strip of the back wall, and the lid
/// prints flat
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxHingeOptions {
    /// Those that you have to give
    pub sizes: BoxHingeSizes,
    /// How the pin stays in
    pub held: HingePin,
    /// The material around the pin
    pub wall: Length,
    /// An odd number, as the box has the knuckles at both ends
    pub knuckles: usize,
    /// The gap between all parts that turn against each other, and between the rim and the lid. The
    /// pin has as much play, so the lid comes down onto the rim
    pub clearance: Length,
}

impl BoxHingeOptions {
    /// Three knuckles with a wall of 1.8 mm around the pin and gaps of 0.25 mm
    pub fn new(sizes: BoxHingeSizes, held: HingePin) -> Self {
        Self {
            sizes,
            held,
            wall: Length::mm(1.8),
            knuckles: 3,
            clearance: Length::mm(0.25),
        }
    }

    /// Makes both halves, and the pin as the third part
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::box_hinge(kernel::BoxHingeSpec {
            length: self.sizes.length.in_mm(),
            height: self.sizes.height.in_mm(),
            lid: self.sizes.lid.in_mm(),
            pin: self.sizes.pin.in_mm(),
            held: self.held.made(),
            wall: self.wall.in_mm(),
            knuckles: self.knuckles,
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("box hinge", made)
    }
}
