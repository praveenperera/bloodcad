//! Cuts that split a part, and what lines both sides up again

use bloodcad_units::Length;

use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::place::{Direction, Plane};
use crate::printer::{Fit, Gap};
use crate::solid::Solid;
use crate::split::span;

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

impl Digested for Pins {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            diameter,
            depth,
            count,
            wall,
            gap,
            upright_holes,
            fixed,
        } = self;
        d.all(&[diameter, depth, count, wall, gap, upright_holes, fixed]);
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

impl Digested for Dovetails {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            slide,
            width,
            depth,
            count,
            wall,
            gap,
        } = self;
        d.all(&[slide, width, depth, count, wall, gap]);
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
        let checks = sizes.map(|size| (size, Length::mm(1.0), "the sizes of a joint are"));
        // the search for room looks at the material in steps of the wall, and less than this is no
        // wall in any print
        let most = Length::mm(MOST_SIZE);
        let wall = (wall, Length::mm(0.1), "the wall around a joint is");
        for (size, least, what) in checks.into_iter().chain([wall]) {
            if !(least..=most).contains(&size) {
                let code = if size > Length::ZERO {
                    FaultCode::OutOfRange
                } else {
                    FaultCode::NotPositive
                };
                let near = if size > most { most } else { least };
                let fault = Fault::new(code, name, format!("{what} {least} to {most}"));
                return Err(fault.measured(size, near));
            }
        }
        if !(1..=MOST_JOINTS).contains(&count) {
            let reason = format!("a joint has 1 to {MOST_JOINTS} at each place, and not {count}");
            return Err(Fault::new(FaultCode::BadCount, name, reason));
        }
        Ok(())
    }
}

impl Digested for Joint {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Flat => d.text("flat"),
            Self::Pins(pins) => {
                d.text("pins");
                pins.digest_into(d);
            }
            Self::Dovetails(tails) => {
                d.text("dovetails");
                tails.digest_into(d);
            }
        }
    }
}

/// The largest size of a joint, in mm
const MOST_SIZE: f64 = 1000.0;

/// The most pins or tails at one place
const MOST_JOINTS: usize = 100;

/// The most pieces of the same length
const MOST_PIECES: usize = 100;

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

    /// Seams that cut a solid into pieces of the same length along a direction, with the same joint
    /// in each. One piece needs none
    pub fn evenly(
        solid: &Solid,
        along: Direction,
        pieces: usize,
        joint: Joint,
    ) -> Result<Vec<Self>> {
        if !(1..=MOST_PIECES).contains(&pieces) {
            let reason = format!("a part goes into 1 to {MOST_PIECES} pieces, and not {pieces}");
            return Err(Fault::new(FaultCode::BadCount, "seams", reason));
        }
        let solid = solid.kernel();
        let n = along.0.vector();
        let (low, high) = span(solid.points(), n);
        let middle = solid.bounds().center();
        (1..pieces)
            .map(|i| {
                let level = low + (high - low) * i as f64 / pieces as f64;
                let at = middle + n * (level - middle.dot(n));
                Self::new(Plane::across(at, along)?, joint)
            })
            .collect()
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

impl Digested for Seam {
    fn digest_into(&self, d: &mut Digester) {
        let Self { at, joint } = self;
        d.all(&[at, joint]);
    }
}
