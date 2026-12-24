//! Cuts that split a part, and what lines both sides up again

use bloodcad_units::Length;

use crate::fault::{Fault, FaultCode, Result};
use crate::place::{Direction, Plane};
use crate::printer::Fit;
use crate::printer::Gap;

/// Round pins at a right angle to the cut, `count` of them wherever the cut goes through material
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pins {
    /// Of one pin
    pub diameter: Length,
    /// How far a pin reaches into each side
    pub depth: Length,
    /// How many at each place
    pub count: usize,
    /// The least material around a hole. A cut through a place without room for that is refused
    pub wall: Length,
    /// Between a pin and its hole
    pub gap: Gap,
    /// Adds the hole allowance of the printer, for holes that print upright
    pub upright_holes: bool,
    /// Makes the pins part of the piece behind the plane. Otherwise they are parts of their own,
    /// which print upright and need no supports
    pub fixed: bool,
}

impl Default for Pins {
    fn default() -> Self {
        Self {
            diameter: Length::mm(6.0),
            depth: Length::mm(10.0),
            count: 2,
            wall: Length::mm(1.5),
            gap: Fit::Snug.into(),
            upright_holes: false,
            fixed: false,
        }
    }
}

/// Tails that slide into slots along the cut and hold the pieces together, `count` of them wherever
/// the cut goes through material
///
/// The slots are open where the tails come in and closed at the other end, so the pieces stop where
/// they belong
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dovetails {
    /// Where the piece in front of the plane moves to when it slides in
    pub slide: Direction,
    /// How wide a tail is at the cut, which is its narrowest place
    pub width: Length,
    /// How far a tail reaches into the other piece
    pub depth: Length,
    /// How many at each place
    pub count: usize,
    /// The least material around a slot
    pub wall: Length,
    /// Between a tail and its slot
    pub gap: Gap,
}

impl Dovetails {
    /// Tails that slide in along a direction, 12 mm wide and 6 mm deep
    pub fn along(slide: Direction) -> Self {
        Self {
            slide,
            width: Length::mm(12.0),
            depth: Length::mm(6.0),
            count: 1,
            wall: Length::mm(2.0),
            gap: Fit::Snug.into(),
        }
    }
}

/// How two pieces line up
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint {
    /// Flat faces and nothing else, for glue
    Flat,
    /// Round pins at a right angle to the cut
    Pins(Pins),
    /// Tails that slide in along the cut
    Dovetails(Dovetails),
}

impl Joint {
    /// How much longer than its share of the length the joint makes a piece
    pub(crate) fn reach(&self) -> Length {
        match self {
            Self::Dovetails(d) => d.depth,
            Self::Pins(p) if p.fixed => p.depth,
            Self::Pins(_) | Self::Flat => Length::ZERO,
        }
    }

    /// Refuses sizes that no joint can have
    fn check(&self) -> Result<()> {
        let (sizes, wall, count, name) = match self {
            Self::Flat => return Ok(()),
            Self::Pins(p) => ([p.diameter, p.depth], p.wall, p.count, "pins"),
            Self::Dovetails(d) => ([d.width, d.depth], d.wall, d.count, "dovetails"),
        };
        if let Some(&size) = sizes
            .iter()
            .find(|s| !(s.is_finite() && **s > Length::ZERO))
        {
            let fault = Fault::new(
                FaultCode::NotPositive,
                name,
                "the sizes of a joint are above zero",
            );
            return Err(fault.measured(size, Length::mm(1.0)));
        }
        let least = Length::mm(0.1);
        let is_wall = wall.is_finite() && wall >= least;
        if !is_wall {
            let fault = Fault::new(
                FaultCode::OutOfRange,
                name,
                "the wall around a joint is 0.1 mm or more",
            );
            return Err(fault.measured(wall, least));
        }
        if !(1..=MOST_JOINTS).contains(&count) {
            let reason = format!("a joint has 1 to {MOST_JOINTS} at each place, and not {count}");
            return Err(Fault::new(FaultCode::BadCount, name, reason));
        }
        Ok(())
    }
}

/// The most pins or tails at one place
const MOST_JOINTS: usize = 100;

/// A plane that cuts a part in two, with the joint that lines both sides up
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    at: Plane,
    joint: Joint,
}

impl Seam {
    /// The sides go together along the normal of the plane, or along the slide of dovetails
    pub fn new(at: Plane, joint: Joint) -> Result<Self> {
        joint.check()?;
        Ok(Self { at, joint })
    }

    /// Where the cut is
    pub fn plane(&self) -> Plane {
        self.at
    }

    /// What lines both sides up
    pub fn joint(&self) -> &Joint {
        &self.joint
    }
}
