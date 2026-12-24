//! Springs of round or flat wire

use bloodcad_kernel::{self as kernel, Hand, SpringEnds, SweepError, Tolerance};
use bloodcad_units::Length;

use crate::fault::{Fault, Result};
use crate::solid::Solid;
use crate::sweep::SweptStep;
use crate::wire::Wire;

/// The space between coils that are wound as closely as a printer allows. Coils that touch would
/// fuse
const COIL_GAP_MM: f64 = 0.4;

/// The gap through which a hook is hung in, unless it is told otherwise
const HOOK_OPENING_MM: f64 = 3.0;

/// The wire of a spring, by its cut
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpringWire {
    /// Round wire of this diameter
    Round(Length),
    /// Rectangular wire
    Flat {
        /// Size across the axis of the spring
        width: Length,
        /// Size along that axis
        height: Length,
    },
}

/// How far apart the coils of a compression spring are
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpringRise {
    /// From the middle of a coil to the middle of the next one
    Pitch(Length),
    /// The length without a load, from end to end. The pitch follows from it
    Length(Length),
}

/// How the coil of a compression spring gets wider or narrower on its way up
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SpringShape {
    /// The same all the way
    #[default]
    Even,
    /// A cone. A flat strip with open ends whose turns go into each other is a volute spring
    Cone {
        /// The diameter of the coil at its top
        top: Length,
    },
    /// A barrel, or an hourglass if this diameter is less than that at both ends
    Barrel {
        /// The diameter halfway up
        middle: Length,
    },
}

/// A spring that is pushed together. It stands on the ground around the z axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompressionSpring {
    /// What it is wound from
    pub wire: SpringWire,
    /// The diameter of the coil at the bottom, from the middle of the wire to the middle of the wire
    pub coil: Length,
    /// Turns of a closed end keep the diameter that they start with
    pub shape: SpringShape,
    /// Turns that move. Closed ends add one more turn each
    pub turns: f64,
    /// Its pitch or its length
    pub rise: SpringRise,
    /// What it stands on
    pub ends: SpringEnds,
    /// The way it turns as it climbs
    pub hand: Hand,
}

impl CompressionSpring {
    /// A right-handed spring of even width whose ends are closed and cut flat
    pub fn new(wire: SpringWire, coil: Length, turns: f64, rise: SpringRise) -> Self {
        Self {
            wire,
            coil,
            shape: SpringShape::Even,
            turns,
            rise,
            ends: SpringEnds::ClosedGround,
            hand: Hand::Right,
        }
    }
}

/// A loop at the end of an extension spring that stands upright over its axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringHook {
    /// The diameter of the loop, from the middle of the wire to the middle of the wire. The same as
    /// the coil when left out
    pub across: Option<Length>,
    /// The gap through which the loop is hung in
    pub opening: Length,
}

impl Default for SpringHook {
    fn default() -> Self {
        Self {
            across: None,
            opening: Length::mm(HOOK_OPENING_MM),
        }
    }
}

/// A spring that is pulled apart, of round wire around the z axis, with its lowest point on the
/// ground
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtensionSpring {
    /// The diameter of the wire
    pub wire: Length,
    /// The diameter of the coil, from the middle of the wire to the middle of the wire
    pub coil: Length,
    /// Turns between the hooks
    pub turns: f64,
    /// The space between the coils. Printed coils that touch would fuse
    pub gap: Length,
    /// The loop at the bottom. Without one the wire ends where the coil does
    pub lower: Option<SpringHook>,
    /// The loop at the top
    pub upper: Option<SpringHook>,
    /// The way it turns as it climbs
    pub hand: Hand,
}

impl ExtensionSpring {
    /// A right-handed spring with a hook at each end and 0.4 mm between its coils
    pub fn new(wire: Length, coil: Length, turns: f64) -> Self {
        Self {
            wire,
            coil,
            turns,
            gap: Length::mm(COIL_GAP_MM),
            lower: Some(SpringHook::default()),
            upper: Some(SpringHook::default()),
            hand: Hand::Right,
        }
    }
}

/// A spring that is wound up by its two straight legs, around the z axis, with its lowest point on
/// the ground
///
/// The lower leg comes in along y and meets the coil on the x axis. The turns decide where the upper
/// one leaves: after 5.25 turns it stands at a right angle to the lower one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TorsionSpring {
    /// What it is wound from
    pub wire: SpringWire,
    /// The diameter of the coil, from the middle of the wire to the middle of the wire
    pub coil: Length,
    /// Turns between the legs
    pub turns: f64,
    /// The space between the coils. Printed coils that touch would fuse
    pub gap: Length,
    /// The length of the lower leg from where it leaves the coil. Zero leaves it out
    pub lower_leg: Length,
    /// The length of the upper leg
    pub upper_leg: Length,
    /// The way it turns as it climbs
    pub hand: Hand,
}

impl TorsionSpring {
    /// A right-handed spring with two legs of one length and 0.4 mm between its coils
    pub fn new(wire: SpringWire, coil: Length, turns: f64, legs: Length) -> Self {
        Self {
            wire,
            coil,
            turns,
            gap: Length::mm(COIL_GAP_MM),
            lower_leg: legs,
            upper_leg: legs,
            hand: Hand::Right,
        }
    }
}

/// A spring whose sizes fit together, with the lengths that it can have
#[derive(Clone, Debug)]
pub struct Spring(kernel::Spring);

impl Spring {
    fn wound(step: &str, made: std::result::Result<kernel::Spring, SweepError>) -> Result<Self> {
        made.map(Self).map_err(|e| Fault::of_sweep(step, e, None))
    }

    /// The length without a load, from end to end. For an extension spring it is between the insides
    /// of the hooks
    pub fn free_length(&self) -> Length {
        Length::mm(self.0.free_length())
    }

    /// The length once all coils touch, measured like the free length
    ///
    /// For an extension or torsion spring this is only as much shorter as the gaps between its coils
    pub fn solid_length(&self) -> Length {
        Length::mm(self.0.solid_length())
    }

    /// From the middle of a coil to the middle of the next one, away from closed ends
    pub fn pitch(&self) -> Length {
        Length::mm(self.0.pitch())
    }

    /// The middle of the wire, from the bottom to the top
    pub fn path(&self) -> Wire {
        Wire(self.0.path().clone())
    }

    /// The spring as one body
    pub fn solid(&self) -> Result<Solid> {
        self.0.solid().swept("spring")
    }
}

impl CompressionSpring {
    /// Checks the sizes and winds the spring. Coils that are no farther apart than the wire is high
    /// are refused
    pub fn wind(&self) -> Result<Spring> {
        let mm = Length::in_mm;
        let spec = kernel::CompressionSpec {
            wire: self.wire.into(),
            coil: mm(self.coil),
            shape: match self.shape {
                SpringShape::Even => kernel::SpringShape::Even,
                SpringShape::Cone { top } => kernel::SpringShape::Cone { top: mm(top) },
                SpringShape::Barrel { middle } => {
                    kernel::SpringShape::Barrel { middle: mm(middle) }
                }
            },
            turns: self.turns,
            rise: match self.rise {
                SpringRise::Pitch(pitch) => kernel::SpringRise::Pitch(mm(pitch)),
                SpringRise::Length(length) => kernel::SpringRise::Length(mm(length)),
            },
            ends: self.ends,
            hand: self.hand,
            tolerance: Tolerance::STANDARD,
        };
        Spring::wound("compression spring", kernel::compression_spring(&spec))
    }
}

impl ExtensionSpring {
    /// Checks the sizes and winds the spring. Each hook goes from the coil to the axis in a half
    /// circle, and then around its loop
    pub fn wind(&self) -> Result<Spring> {
        let mm = Length::in_mm;
        let hook = |hook: SpringHook| kernel::SpringHook {
            across: hook.across.map(mm),
            opening: mm(hook.opening),
        };
        let spec = kernel::ExtensionSpec {
            wire: mm(self.wire),
            coil: mm(self.coil),
            turns: self.turns,
            gap: mm(self.gap),
            lower: self.lower.map(hook),
            upper: self.upper.map(hook),
            hand: self.hand,
            tolerance: Tolerance::STANDARD,
        };
        Spring::wound("extension spring", kernel::extension_spring(&spec))
    }
}

impl TorsionSpring {
    /// Checks the sizes and winds the spring
    pub fn wind(&self) -> Result<Spring> {
        let mm = Length::in_mm;
        let spec = kernel::TorsionSpec {
            wire: self.wire.into(),
            coil: mm(self.coil),
            turns: self.turns,
            gap: mm(self.gap),
            lower_leg: mm(self.lower_leg),
            upper_leg: mm(self.upper_leg),
            hand: self.hand,
            tolerance: Tolerance::STANDARD,
        };
        Spring::wound("torsion spring", kernel::torsion_spring(&spec))
    }
}

impl From<SpringWire> for kernel::SpringWire {
    fn from(wire: SpringWire) -> Self {
        match wire {
            SpringWire::Round(across) => Self::Round(across.in_mm()),
            SpringWire::Flat { width, height } => Self::Flat {
                width: width.in_mm(),
                height: height.in_mm(),
            },
        }
    }
}
