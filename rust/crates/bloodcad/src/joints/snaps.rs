//! Joints that spring together: a hook on a beam, a tongue in a window, a bead in a cap and a ball

use bloodcad_kernel as kernel;
use bloodcad_units::{Angle, Length};

use super::JointPair;
use crate::fault::{Fault, Result};
use crate::solid::Solid;

/// The sizes that a snap fit has to be given, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapFitSizes {
    /// From the base of the beam to the hook
    pub length: Length,
    /// How thick the beam is in the direction in which it bends
    pub thickness: Length,
    /// How wide beam and ledge are, which is their height on the bed
    pub width: Length,
    /// How far the hook grips behind the ledge
    pub grip: Length,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A beam with a hook that bends out of the way and snaps behind a ledge
///
/// The beam lies along x and its hook points to y. Both halves print on their side, so the layers
/// run along the beam. The second half goes over the beam against x. Press the beam from the open
/// side to take them apart. Nothing holds them along the width, so use two of them, or a guide
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapFitOptions {
    /// Those that you have to give
    pub sizes: SnapFitSizes,
    /// The gap between the hook and the parts around it
    pub clearance: Length,
    /// The slope of the hook on the way in, against the beam
    pub lead: Angle,
    /// The thickness of the ledge, the walls behind it and the block that holds the beam
    pub wall: Length,
}

impl SnapFitOptions {
    /// A gap of 0.2 mm, a slope of 30 degrees and walls of 2 mm
    pub fn new(sizes: SnapFitSizes) -> Self {
        Self {
            sizes,
            clearance: Length::mm(0.2),
            lead: Angle::degrees(30.0),
            wall: Length::mm(2.0),
        }
    }

    /// Makes the beam and its housing
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::snap_fit(kernel::SnapFitSpec {
            length: self.sizes.length.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            width: self.sizes.width.in_mm(),
            grip: self.sizes.grip.in_mm(),
            allowed_strain: self.sizes.allowed_strain,
            clearance: self.clearance.in_mm(),
            lead: self.lead.in_degrees(),
            wall: self.wall.in_mm(),
        });
        JointPair::of("snap fit", made)
    }
}

/// The sizes that a round snap has to be given, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapRingSizes {
    /// Diameter of the plug without its bead
    pub diameter: Length,
    /// How far the bead grips behind the rim of the cap, all around
    pub grip: Length,
    /// How long the plug is above its flange
    pub height: Length,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A round plug whose bead snaps into a groove in a cap, which then turns freely
///
/// Both print upright, the cap with its opening up
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapRingOptions {
    /// Those that you have to give
    pub sizes: SnapRingSizes,
    /// The least gap between both
    pub clearance: Length,
    /// The wall of the cap, and the thickness of the flange and of the floor
    pub wall: Length,
}

impl SnapRingOptions {
    /// A gap of 0.2 mm and walls of 1.6 mm
    pub fn new(sizes: SnapRingSizes) -> Self {
        Self {
            sizes,
            clearance: Length::mm(0.2),
            wall: Length::mm(1.6),
        }
    }

    /// Makes the plug and the cap
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::snap_ring(kernel::SnapRingSpec {
            diameter: self.sizes.diameter.in_mm(),
            grip: self.sizes.grip.in_mm(),
            height: self.sizes.height.in_mm(),
            allowed_strain: self.sizes.allowed_strain,
            clearance: self.clearance.in_mm(),
            wall: self.wall.in_mm(),
        });
        JointPair::of("snap ring", made)
    }
}

/// The sizes that a tongue has to be given, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapTongueSizes {
    /// From the face that the tongue stands on to the hook
    pub length: Length,
    /// How thick the tongue is in the direction in which it bends
    pub thickness: Length,
    /// How wide the tongue is
    pub width: Length,
    /// The thickness of the wall with the window
    pub wall: Length,
    /// How far the hook reaches into the window
    pub grip: Length,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A tongue on a lid or a bottom plate, whose hook snaps into a window in the wall beside it
///
/// The tongue prints upright, so its layers run across it, and it breaks more easily than a
/// [snap fit](SnapFitOptions). Press the hook from outside to open it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapTongueOptions {
    /// Those that you have to give
    pub sizes: SnapTongueSizes,
    /// How far the wall can lift until the hook stops it
    pub clearance: Length,
    /// The gap between tongue and wall, and on both sides of the hook
    pub gap: Length,
    /// How tall the hook is where it reaches out the farthest
    pub land: Length,
    /// The slope of the hook on the way in, against the tongue
    pub lead: Angle,
}

/// A tongue and its window, for a wall of your own
///
/// Both are drawn in place: the tongue stands on z = 0 with its middle at x = 0, and the wall goes up
/// from y = 0, its inner face
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SnapTongue {
    /// Add it to your lid or plate. It reaches 1 mm below z = 0, so that both overlap
    pub tongue: Solid,
    /// Cut it from your wall
    pub window: Solid,
    /// Both on a small plate and a piece of wall, to check or to print as a trial
    pub joint: JointPair,
    /// How far the tip swings away from the wall. Leave that much room behind the tongue
    pub swing: Length,
}

impl SnapTongueOptions {
    /// A clearance of 0.2 mm, gaps of 0.3 mm, and a hook of 1 mm with a slope of 30 degrees
    pub fn new(sizes: SnapTongueSizes) -> Self {
        Self {
            sizes,
            clearance: Length::mm(0.2),
            gap: Length::mm(0.3),
            land: Length::mm(1.0),
            lead: Angle::degrees(30.0),
        }
    }

    /// Makes the tongue and the window
    pub fn make(&self) -> Result<SnapTongue> {
        let kind = "snap tongue";
        let made = kernel::snap_tongue(kernel::SnapTongueSpec {
            length: self.sizes.length.in_mm(),
            thickness: self.sizes.thickness.in_mm(),
            width: self.sizes.width.in_mm(),
            wall: self.sizes.wall.in_mm(),
            grip: self.sizes.grip.in_mm(),
            allowed_strain: self.sizes.allowed_strain,
            clearance: self.clearance.in_mm(),
            gap: self.gap.in_mm(),
            land: self.land.in_mm(),
            lead: self.lead.in_degrees(),
        });
        let made = made.map_err(|e| Fault::of_joint(kind, e))?;
        Ok(SnapTongue {
            tongue: Solid::from_kernel(made.tongue),
            window: Solid::from_kernel(made.window),
            joint: JointPair {
                kind,
                made: made.joint,
            },
            swing: Length::mm(made.swing),
        })
    }
}

/// The sizes that a ball joint has to be given, and what its material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallJointSizes {
    /// Diameter of the ball
    pub ball: Length,
    /// Diameter of the stem. A thinner one swings farther
    pub stem: Length,
    /// How far the rim of the socket reaches over the ball, all around
    pub grip: Length,
    /// How far the stem reaches from the middle of the ball
    pub reach: Length,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A ball on a stem that snaps into a socket with fingers, and swings in every direction
///
/// The first half is the socket, which prints with its opening up. The ball stands on a flat end with
/// its stem up. Join your parts to the end of the stem and to the foot of the socket
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallJointOptions {
    /// Those that you have to give
    pub sizes: BallJointSizes,
    /// The wall of the socket
    pub wall: Length,
    /// The socket is slit into this many fingers. More of them bend more easily
    pub fingers: usize,
    /// The least gap between ball and socket
    pub clearance: Length,
}

impl BallJointOptions {
    /// Eight fingers of 1.6 mm and a gap of 0.2 mm
    pub fn new(sizes: BallJointSizes) -> Self {
        Self {
            sizes,
            wall: Length::mm(1.6),
            fingers: 8,
            clearance: Length::mm(0.2),
        }
    }

    /// Makes the socket and the ball
    pub fn make(&self) -> Result<JointPair> {
        let made = kernel::ball_joint(kernel::BallJointSpec {
            ball: self.sizes.ball.in_mm(),
            stem: self.sizes.stem.in_mm(),
            grip: self.sizes.grip.in_mm(),
            reach: self.sizes.reach.in_mm(),
            allowed_strain: self.sizes.allowed_strain,
            wall: self.wall.in_mm(),
            fingers: self.fingers,
            clearance: self.clearance.in_mm(),
        });
        JointPair::of("ball joint", made)
    }
}
