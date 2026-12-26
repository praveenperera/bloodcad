//! Where the size of a part can go, and who said so

use std::fmt;

use feruscad_kernel::{self as kernel, V3};
use feruscad_units::{Angle, Length};

use super::range::Range;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::place::{Axis, Direction};
use crate::printer::{Fit, Printer};
use crate::text::{plain, way_text};

/// The largest tolerance, in mm
const MOST: f64 = 1000.0;

/// The largest angle that a part may lean, in degrees
const MOST_LEAN: f64 = 45.0;

/// How far one size or place of a part may be from its nominal one, as a drawing would say
///
/// In a [`ToleranceChain`](crate::ToleranceChain) a size tolerance is about the length of its
/// contributor. In a [`GeometricStack`](crate::GeometricStack) it is about the surface of a whole
/// part: every point of it ends up between `minus` inside and `plus` outside of where it was modeled
///
/// That is a profile tolerance, which moves each point of a surface by itself, so a sharp corner that
/// grows comes out round. Where whole flat faces move out instead, their corner goes farther: by 1.73
/// times as much where three faces meet at right angles. A proof does not cover that, and the
/// assumptions of its answer say so
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartTolerance(PartRule);

#[derive(Clone, Copy, Debug, PartialEq)]
enum PartRule {
    Size(Offset),
    /// On the diameter
    Round(Feature, Offset),
    Shift(Direction, Offset),
    Position {
        radius: f64,
        around: Direction,
    },
    Angular {
        axis: Axis,
        degrees: f64,
    },
}

/// What a diameter belongs to. A larger hole takes material away, and a larger shaft adds some
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Feature {
    Hole,
    Shaft,
}

/// From `minus` below the nominal size to `plus` above it, in mm. Neither is below zero, so the
/// nominal size is always one of those allowed
#[derive(Clone, Copy, Debug, PartialEq)]
struct Offset {
    plus: f64,
    minus: f64,
}

impl Offset {
    fn new(what: &str, plus: Length, minus: Length) -> Result<Self> {
        Ok(Self {
            plus: size(&format!("{what}, plus"), plus)?,
            minus: size(&format!("{what}, minus"), minus)?,
        })
    }

    fn range(self) -> Range {
        Range::new(0.0 - self.minus, self.plus)
    }
}

/// A finite number from zero up to the largest tolerance
fn size(what: &str, x: Length) -> Result<f64> {
    let mm = x.in_mm();
    if (0.0..=MOST).contains(&mm) {
        return Ok(mm + 0.0);
    }
    let near = Length::mm(if mm > MOST { MOST } else { 0.0 });
    let reason = "a tolerance is a number from 0 to 1000 mm. It says how far a size may be off, whichever way that is";
    Err(Fault::new(FaultCode::BadTolerance, what, reason).measured(x, near))
}

impl PartTolerance {
    /// As much above the nominal size as below it
    pub fn bilateral(by: Length) -> Result<Self> {
        Ok(Self(PartRule::Size(Offset::new("tolerance", by, by)?)))
    }

    /// Up to `plus` above the nominal size and up to `minus` below it. Both are zero or more
    pub fn unilateral(plus: Length, minus: Length) -> Result<Self> {
        Ok(Self(PartRule::Size(Offset::new("tolerance", plus, minus)?)))
    }

    /// The diameter of a hole may be so much above and below the nominal one. A larger hole makes
    /// more room
    pub fn hole(plus: Length, minus: Length) -> Result<Self> {
        let offset = Offset::new("tolerance of a hole", plus, minus)?;
        Ok(Self(PartRule::Round(Feature::Hole, offset)))
    }

    /// The diameter of a shaft may be so much above and below the nominal one. A larger shaft takes
    /// room away
    pub fn shaft(plus: Length, minus: Length) -> Result<Self> {
        let offset = Offset::new("tolerance of a shaft", plus, minus)?;
        Ok(Self(PartRule::Round(Feature::Shaft, offset)))
    }

    /// The part may sit so far to one side and so far to the other
    pub fn shift(along: Direction, plus: Length, minus: Length) -> Result<Self> {
        let offset = Offset::new("tolerance of a place", plus, minus)?;
        Ok(Self(PartRule::Shift(along, offset)))
    }

    /// True position: the feature lies anywhere in a circle of this radius around where it should
    /// be, at right angles to `around`
    ///
    /// A drawing gives the diameter of this zone, which is twice as much
    pub fn position(radius: Length, around: Direction) -> Result<Self> {
        let radius = size("tolerance of a position", radius)?;
        Ok(Self(PartRule::Position { radius, around }))
    }

    /// The part may lean by up to this angle either way around an axis, at most 45 degrees
    pub fn angular(axis: impl Into<Axis>, angle: Angle) -> Result<Self> {
        let degrees = angle.in_degrees();
        if !(0.0..=MOST_LEAN).contains(&degrees) {
            let near = Angle::degrees(if degrees > MOST_LEAN { MOST_LEAN } else { 0.0 });
            let reason = "a tolerance of an angle is a number from 0 to 45 degrees";
            let fault = Fault::new(FaultCode::BadTolerance, "tolerance of an angle", reason);
            return Err(fault.measured(angle, near));
        }
        Ok(Self(PartRule::Angular {
            axis: axis.into(),
            degrees: degrees + 0.0,
        }))
    }
}

/// What a printer does to a size
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrintEffect {
    /// A wall lies beside its place, across the bed. It counts once for each wall
    Outline,
    /// A face lies above or below its place, as a slicer cuts a part into whole layers
    Layers,
    /// An upright round hole comes out smaller. It counts on the diameter
    Hole,
    /// The first layer spreads on the bed. It counts once for each side
    FirstLayer,
}

impl PrintEffect {
    /// All of them
    pub const ALL: [Self; 4] = [Self::Outline, Self::Layers, Self::Hole, Self::FirstLayer];

    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Layers => "layers",
            Self::Hole => "hole",
            Self::FirstLayer => "first-layer",
        }
    }
}

/// Where the number of a tolerance comes from
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToleranceOrigin {
    /// The design gives it
    Design,
    /// Somebody measured this value of the printer, and its profile has it
    Measured {
        /// Its name in a profile, such as `hole_allowance_mm`
        setting: &'static str,
    },
    /// Nobody has measured this value of the printer, so it is a default
    Default {
        /// Its name in a profile
        setting: &'static str,
    },
}

impl ToleranceOrigin {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Design => "design",
            Self::Measured { .. } => "measured",
            Self::Default { .. } => "default",
        }
    }

    /// The value of the printer that it was made from
    pub fn setting(self) -> Option<&'static str> {
        match self {
            Self::Design => None,
            Self::Measured { setting } | Self::Default { setting } => Some(setting),
        }
    }
}

/// How far the printer may put a size from its nominal one
///
/// It always says whether somebody measured the number that it was made from
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ManufacturingTolerance {
    effect: PrintEffect,
    offset: Offset,
    origin: ToleranceOrigin,
}

impl ManufacturingTolerance {
    /// What the values of a printer say about an effect
    ///
    /// - `Outline`: half of `fits_mm.snug` either way. Two walls this far apart still hold by
    ///   friction, so together they can take up that gap
    /// - `Layers`: half of `first_layer.height_mm` either way, as a slicer rounds to a whole layer
    /// - `Hole`: up to `hole_allowance_mm` smaller, on the diameter
    /// - `FirstLayer`: up to `first_layer.relief_mm` wider on each side
    ///
    /// No profile has a spread between prints. Where you measured one, give it with
    /// [`ManufacturingTolerance::given`]
    pub fn of(effect: PrintEffect, printer: &Printer) -> Self {
        let (setting, plus, minus) = match effect {
            PrintEffect::Outline => {
                let half = printer.gap(Fit::Snug).in_mm() / 2.0;
                ("fits_mm.snug", half, half)
            }
            PrintEffect::Layers => {
                let half = printer.first_layer().in_mm() / 2.0;
                ("first_layer.height_mm", half, half)
            }
            PrintEffect::Hole => {
                // some printers make holes larger, which is an allowance below zero
                let smaller = printer.hole(Length::ZERO).in_mm();
                ("hole_allowance_mm", (-smaller).max(0.0), smaller.max(0.0))
            }
            PrintEffect::FirstLayer => {
                let wider = printer.first_layer_spread().in_mm();
                ("first_layer.relief_mm", wider, 0.0)
            }
        };
        let is_default = printer.defaults().iter().any(|name| name == setting);
        Self {
            effect,
            offset: Offset { plus, minus },
            origin: if is_default {
                ToleranceOrigin::Default { setting }
            } else {
                ToleranceOrigin::Measured { setting }
            },
        }
    }

    /// An effect with numbers of your own, which are zero or more
    pub fn given(effect: PrintEffect, plus: Length, minus: Length) -> Result<Self> {
        let what = format!("tolerance of the printer, {}", effect.as_str());
        Ok(Self {
            effect,
            offset: Offset::new(&what, plus, minus)?,
            origin: ToleranceOrigin::Design,
        })
    }

    /// What it is about
    pub fn effect(&self) -> PrintEffect {
        self.effect
    }

    /// Where its number comes from
    pub fn origin(&self) -> ToleranceOrigin {
        self.origin
    }

    /// How far above the nominal size it goes
    pub fn plus(&self) -> Length {
        Length::mm(self.offset.plus)
    }

    /// How far below the nominal size it goes
    pub fn minus(&self) -> Length {
        Length::mm(self.offset.minus)
    }
}

/// A tolerance of a part or of the printer
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum StackTolerance {
    /// The drawing of a part allows it
    Part(PartTolerance),
    /// The printer causes it
    Printer(ManufacturingTolerance),
}

impl From<PartTolerance> for StackTolerance {
    fn from(own: PartTolerance) -> Self {
        Self::Part(own)
    }
}

impl From<ManufacturingTolerance> for StackTolerance {
    fn from(own: ManufacturingTolerance) -> Self {
        Self::Printer(own)
    }
}

/// What a tolerance does to a length
#[derive(Clone, Copy, Debug)]
pub(super) enum OnLength {
    /// Adds this much to it
    Size(Range),
    /// Moves its end along a direction
    Shift(V3, Range),
    /// Moves its end anywhere in a circle
    Disc { around: V3, radius: f64 },
    /// Turns it either way
    Turn { around: V3, degrees: f64 },
}

/// What a tolerance does to a solid
#[derive(Clone, Copy, Debug)]
pub(super) enum OnSolid {
    /// Every point of the surface moves out of the material by one of these
    Grow { by: Range, ways: Ways },
    /// The whole solid moves along a direction
    Shift { along: V3, by: Range },
    /// The whole solid moves anywhere in a circle
    Disc { around: V3, radius: f64 },
    /// The whole solid turns either way
    Turn { axis: kernel::Axis, degrees: f64 },
}

/// The directions in which a surface moves
#[derive(Clone, Copy, Debug)]
pub(super) enum Ways {
    Every,
    /// Only at right angles to the way that the part prints
    Across(V3),
    /// Only along it
    Along(V3),
    /// At right angles to it, and only as high above the bed as this
    FirstLayer(V3, f64),
}

impl StackTolerance {
    /// Where its number comes from
    pub fn origin(&self) -> ToleranceOrigin {
        match self {
            Self::Part(_) => ToleranceOrigin::Design,
            Self::Printer(own) => own.origin,
        }
    }

    /// What a move of the surface is as the tolerance is written, which for a hole or a shaft is on the
    /// diameter
    pub(super) fn as_written(&self, out: f64) -> f64 {
        let times = match self {
            Self::Part(PartTolerance(PartRule::Round(Feature::Shaft, _))) => 2.0,
            Self::Part(PartTolerance(PartRule::Round(Feature::Hole, _))) => -2.0,
            Self::Printer(own) if own.effect == PrintEffect::Hole => -2.0,
            Self::Part(_) | Self::Printer(_) => 1.0,
        };
        out * times + 0.0
    }

    pub(super) fn on_length(&self) -> OnLength {
        match self {
            Self::Part(PartTolerance(rule)) => match *rule {
                PartRule::Size(offset) | PartRule::Round(_, offset) => {
                    OnLength::Size(offset.range())
                }
                PartRule::Shift(along, offset) => OnLength::Shift(along.0.vector(), offset.range()),
                PartRule::Position { radius, around } => OnLength::Disc {
                    around: around.0.vector(),
                    radius,
                },
                PartRule::Angular { axis, degrees } => OnLength::Turn {
                    around: axis.direction.0.vector(),
                    degrees,
                },
            },
            Self::Printer(own) => OnLength::Size(own.offset.range()),
        }
    }

    /// `up` is where the bed is not, for a part that prints in one piece. Its pieces may each lie
    /// another way, so without it a tolerance of the printer counts in every direction
    pub(super) fn on_solid(&self, up: Option<V3>, printer: &Printer) -> OnSolid {
        let half = |r: Range| r.times(0.5);
        match self {
            Self::Part(PartTolerance(rule)) => match *rule {
                PartRule::Size(offset) => OnSolid::Grow {
                    by: offset.range(),
                    ways: Ways::Every,
                },
                PartRule::Round(Feature::Shaft, offset) => OnSolid::Grow {
                    by: half(offset.range()),
                    ways: Ways::Every,
                },
                PartRule::Round(Feature::Hole, offset) => OnSolid::Grow {
                    by: half(offset.range()).times(-1.0),
                    ways: Ways::Every,
                },
                PartRule::Shift(along, offset) => OnSolid::Shift {
                    along: along.0.vector(),
                    by: offset.range(),
                },
                PartRule::Position { radius, around } => OnSolid::Disc {
                    around: around.0.vector(),
                    radius,
                },
                PartRule::Angular { axis, degrees } => OnSolid::Turn {
                    axis: axis.into(),
                    degrees,
                },
            },
            Self::Printer(own) => {
                let by = own.offset.range();
                let ways = |of: fn(V3) -> Ways| up.map_or(Ways::Every, of);
                match own.effect {
                    PrintEffect::Outline => OnSolid::Grow {
                        by,
                        ways: ways(Ways::Across),
                    },
                    PrintEffect::Layers => OnSolid::Grow {
                        by,
                        ways: ways(Ways::Along),
                    },
                    PrintEffect::Hole => OnSolid::Grow {
                        by: half(by).times(-1.0),
                        ways: ways(Ways::Across),
                    },
                    PrintEffect::FirstLayer => OnSolid::Grow {
                        by,
                        ways: up.map_or(Ways::Every, |up| {
                            Ways::FirstLayer(up, printer.first_layer().in_mm())
                        }),
                    },
                }
            }
        }
    }
}

impl fmt::Display for Offset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [plus, minus] = [self.plus, self.minus].map(plain);
        if plus == minus {
            write!(f, "±{plus} mm")
        } else {
            write!(f, "+{plus}/-{minus} mm")
        }
    }
}

impl fmt::Display for StackTolerance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Part(PartTolerance(rule)) => match rule {
                PartRule::Size(offset) => write!(f, "{offset}"),
                PartRule::Round(Feature::Hole, offset) => write!(f, "{offset} on a hole"),
                PartRule::Round(Feature::Shaft, offset) => write!(f, "{offset} on a shaft"),
                PartRule::Shift(along, offset) => {
                    write!(f, "{offset} along {}", way_text(along.0))
                }
                PartRule::Position { radius, around } => write!(
                    f,
                    "a circle of radius {} mm around {}",
                    plain(*radius),
                    way_text(around.0)
                ),
                PartRule::Angular { axis, degrees } => write!(
                    f,
                    "±{} degrees around {}",
                    plain(*degrees),
                    way_text(axis.direction.0)
                ),
            },
            Self::Printer(own) => {
                let from = match own.origin {
                    ToleranceOrigin::Design => "",
                    ToleranceOrigin::Measured { .. } => ", measured",
                    ToleranceOrigin::Default { .. } => ", a default that nobody measured",
                };
                let (offset, effect) = (own.offset, own.effect.as_str());
                write!(f, "{offset} of the printer ({effect}{from})")
            }
        }
    }
}

impl Digested for Offset {
    fn digest_into(&self, d: &mut Digester) {
        let Self { plus, minus } = self;
        d.number(*plus);
        d.number(*minus);
    }
}

impl Digested for StackTolerance {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Part(PartTolerance(rule)) => match rule {
                PartRule::Size(offset) => {
                    d.text("size");
                    offset.digest_into(d);
                }
                PartRule::Round(feature, offset) => {
                    d.text(match feature {
                        Feature::Hole => "hole",
                        Feature::Shaft => "shaft",
                    });
                    offset.digest_into(d);
                }
                PartRule::Shift(along, offset) => {
                    d.text("shift");
                    d.all(&[along, offset]);
                }
                PartRule::Position { radius, around } => {
                    d.text("position");
                    d.number(*radius);
                    around.digest_into(d);
                }
                PartRule::Angular { axis, degrees } => {
                    d.text("angular");
                    axis.digest_into(d);
                    d.number(*degrees);
                }
            },
            Self::Printer(own) => {
                let ManufacturingTolerance {
                    effect,
                    offset,
                    origin,
                } = own;
                d.text("printer");
                d.text(match effect {
                    PrintEffect::Outline => "outline",
                    PrintEffect::Layers => "layers",
                    PrintEffect::Hole => "hole",
                    PrintEffect::FirstLayer => "first layer",
                });
                offset.digest_into(d);
                match origin {
                    ToleranceOrigin::Design => d.text("design"),
                    ToleranceOrigin::Measured { setting } => {
                        d.text("measured");
                        d.text(setting);
                    }
                    ToleranceOrigin::Default { setting } => {
                        d.text("default");
                        d.text(setting);
                    }
                }
            }
        }
    }
}
