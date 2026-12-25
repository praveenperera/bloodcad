//! Joints that slide or turn into each other and do not bend: rails, bolts, bayonets and
//! lids with a thread

use feruscad_kernel::{self as kernel, Hand};
use feruscad_units::{Angle, Length};

use super::JointPair;
use crate::fault::Result;

/// The sizes that a rail has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DovetailSizes {
    /// How long the rail is
    pub length: Length,
    /// How wide the rail is where it stands on its plate, which is its narrowest place
    pub neck: Length,
    /// How high the rail is. It leans out by 45 degrees, so it is wider by this much on both sides at
    /// the top
    pub height: Length,
}

/// A rail with sides that lean out, and a slider that goes onto it and stops at one end
///
/// Both print flat, the slider with its slot up. It slides off toward x
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DovetailOptions {
    /// Those that you have to give
    pub sizes: DovetailSizes,
    /// The thickness of the plates and of the walls around the slot
    pub wall: Length,
    /// The least gap between both
    pub clearance: Length,
}

impl DovetailOptions {
    /// Walls of 2 mm and a gap of 0.2 mm
    pub fn new(sizes: DovetailSizes) -> Self {
        Self {
            sizes,
            wall: Length::mm(2.0),
            clearance: Length::mm(0.2),
        }
    }

    /// Makes the rail and the slider
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::dovetail(kernel::DovetailSpec {
            length: self.sizes.length.in_mm(),
            neck: self.sizes.neck.in_mm(),
            height: self.sizes.height.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("dovetail", made)
    }
}

/// The sizes that a bolt has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltLatchSizes {
    /// How far the bolt comes out
    pub travel: Length,
    /// How wide the bolt is where it comes out, without the ridges on its sides
    pub width: Length,
    /// How high housing, bolt and keeper are
    pub height: Length,
}

/// A bolt that slides along x in its housing, printed in place, and a keeper that it slides into
///
/// The keeper for the other side of the door is the third part. Only friction keeps the bolt shut
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltLatchOptions {
    /// Those that you have to give
    pub sizes: BoltLatchSizes,
    /// The gap between housing and keeper, such as between a door and its frame
    pub apart: Length,
    /// The walls around the bolt
    pub wall: Length,
    /// The least gap between bolt and housing, 0.2 mm or more
    pub clearance: Length,
}

impl BoltLatchOptions {
    /// Walls of 2 mm, a gap of 0.25 mm around the bolt, and 1 mm between housing and keeper
    pub fn new(sizes: BoltLatchSizes) -> Self {
        Self {
            sizes,
            apart: Length::mm(1.0),
            wall: Length::mm(2.0),
            clearance: Length::mm(0.25),
        }
    }

    /// Makes the housing with its bolt, and the keeper
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::bolt_latch(kernel::BoltLatchSpec {
            travel: self.sizes.travel.in_mm(),
            width: self.sizes.width.in_mm(),
            height: self.sizes.height.in_mm(),
            apart: self.apart.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("bolt latch", made)
    }
}

/// The sizes that a bayonet has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BayonetSizes {
    /// Diameter of the plug without its lugs
    pub diameter: Length,
    /// How far the lugs grip behind the rim of the cap
    pub grip: Length,
    /// How long the plug is above its flange
    pub height: Length,
}

/// A plug with lugs, and a cap that goes over them and turns to lock, such as a lid or a lens
///
/// Seen from above, the cap turns counterclockwise until the lugs come to the end of their grooves.
/// Nothing but friction keeps it from turning back. Both print upright, the cap with its opening up
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BayonetOptions {
    /// Those that you have to give
    pub sizes: BayonetSizes,
    /// How many lugs there are, 2 to 12
    pub lugs: usize,
    /// How far the cap turns to lock
    pub turn: Angle,
    /// The walls of the cap, its rim over the lugs, the flange and the floor
    pub wall: Length,
    /// The least gap between both
    pub clearance: Length,
}

impl BayonetOptions {
    /// Three lugs that turn by 30 degrees, walls of 2 mm and a gap of 0.25 mm
    pub fn new(sizes: BayonetSizes) -> Self {
        Self {
            sizes,
            lugs: 3,
            turn: Angle::degrees(30.0),
            wall: Length::mm(2.0),
            clearance: Length::mm(0.25),
        }
    }

    /// Makes the plug and the cap
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::bayonet(kernel::BayonetSpec {
            diameter: self.sizes.diameter.in_mm(),
            grip: self.sizes.grip.in_mm(),
            height: self.sizes.height.in_mm(),
            lugs: self.lugs,
            turn: self.turn.in_degrees(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("bayonet", made)
    }
}

/// The sizes that a lid with a thread has to be given
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrewLidSizes {
    /// Diameter of the neck across the crests of its thread
    pub diameter: Length,
    /// How long the neck is above its flange, all of it with a thread
    pub height: Length,
}

/// The neck of a jar, and a lid that screws onto it
///
/// The neck is an open tube on a flange, to join to your own box. Both print upright, the lid with
/// its opening up. The lid stops above the flange by the clearance, and nothing but friction keeps
/// it from turning back
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrewLidOptions {
    /// Those that you have to give
    pub sizes: ScrewLidSizes,
    /// How far the thread goes up in one turn, up to half the diameter
    pub pitch: Length,
    /// The walls of the neck behind the thread and of the lid, the flange and the floor of the lid
    pub wall: Length,
    /// The gap between the flanks of both threads
    pub clearance: Length,
    /// Which way the lid turns to close. A left one closes counterclockwise seen from above
    pub hand: Hand,
}

impl ScrewLidOptions {
    /// A right thread with a pitch of 3 mm, walls of 1.6 mm and a gap of 0.25 mm
    pub fn new(sizes: ScrewLidSizes) -> Self {
        Self {
            sizes,
            pitch: Length::mm(3.0),
            wall: Length::mm(1.6),
            clearance: Length::mm(0.25),
            hand: Hand::Right,
        }
    }

    /// Makes the neck and the lid
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::screw_lid(kernel::ScrewLidSpec {
            diameter: self.sizes.diameter.in_mm(),
            height: self.sizes.height.in_mm(),
            pitch: self.pitch.in_mm(),
            wall: self.wall.in_mm(),
            clearance: self.clearance.in_mm(),
            hand: self.hand,
        });
        JointPair::of("screw lid", made)
    }
}
