//! Pins of hinges, and proofs that they stay in

use std::sync::Arc;

use super::hinge::{HingeShape, JOINT_ROUND};
use super::shape::{bar, boxed, level_hole, raised, round, shifted, slide_in};
use super::size::{JOINT_FACET, JOINT_HOLD, JOINT_SLANT, JOINT_WALL, size_between, size_from};
use super::{Held, HeldBy, JointBend, JointError, JointExtra, JointHalf, Kept};
use crate::affine::Affine;
use crate::error::ShapeError;
use crate::path::{Loop, Path};
use crate::plane::Direction;
use crate::solid::Solid;
use crate::trig::sin_cos_degrees;
use crate::vector::{v2, v3};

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
    /// end
    Filament,
    /// A metal pin without a head, pressed into the last knuckle. The hole there is closed at its
    /// end, and narrower than the pin
    Pressed {
        /// How much narrower it is, in mm
        by: f64,
    },
    /// A screw that cuts its own thread into the last knuckle. The others are clear of it
    Screw {
        /// How wide the hole is there, in mm
        hole: f64,
    },
}

/// How far the prongs of a pin reach behind their step once they are inside
const GRIP: f64 = JOINT_HOLD;
/// How much of the slot between the prongs is left when they are pressed together
const SLOT: f64 = 0.2;
/// By how much the tip of a printed pin is narrower than the pin on each side, to find the hole
const TIP: f64 = 0.3;
/// How far a head that is melted on reaches out over the edge of its hole
const MELTED: f64 = 0.4;
/// How deep a hole is wide before it gets narrow, so that the pin starts straight
const START: f64 = 0.5;

/// The hole for a pin and the pin itself
pub(super) struct PinFit {
    pub(super) bore: Solid,
    pub(super) extra: JointExtra,
    /// How the prongs of a printed pin give way
    pub(super) bend: Option<JointBend>,
}

/// Where the axis of a hinge is in the first half
#[derive(Clone, Copy)]
pub(super) struct PinAxis {
    pub(super) y: f64,
    pub(super) z: f64,
}

impl PinAxis {
    pub(super) fn hole(self, radius: f64, from: f64, to: f64) -> Result<Solid, ShapeError> {
        bar(level_hole(v2(self.y, self.z), radius)?, from, to)
    }

    fn map(self) -> Affine {
        Affine::shift(v3(0.0, self.y, self.z))
    }
}

/// A round bar around the axis
fn rod(radius: f64, from: f64, to: f64) -> Result<Solid, ShapeError> {
    round(radius, to - from, v3(from, 0.0, 0.0), Direction::X)
}

/// The radius of the hole in the knuckles
pub(super) fn hole_radius(pin: f64, clearance: f64) -> f64 {
    pin / 2.0 + clearance + JOINT_FACET
}

/// How many directions around a pin are tried
const LOOKS: usize = 36;

/// Proves that no slot along the knuckles lets a pin out to any side
///
/// Each half has to close around the pin in its first knuckle and in its last one, as a pin that is
/// held at one end only would tilt
#[derive(Clone, Debug)]
pub(super) struct PinHold {
    /// Bars as wide as the pin at its narrowest, on the axis where the halves are together
    first: [Solid; 2],
    second: [Solid; 2],
    /// How far a bar moves to be in a slot with all of its width
    way: f64,
}

impl PinHold {
    /// Whether a half stops the pin on every way to the side
    pub(super) fn closes(&self, solid: &Solid, half: JointHalf) -> Result<bool, ShapeError> {
        let bars = match half {
            JointHalf::First => &self.first,
            JointHalf::Second => &self.second,
        };
        for bar in bars {
            for k in 0..LOOKS {
                let (s, c) = sin_cos_degrees(360.0 * k as f64 / LOOKS as f64);
                let there = bar.moved(Affine::shift(v3(0.0, c * self.way, s * self.way)))?;
                if solid.closest_points(&there)?.distance > 0.0 {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

impl HingeShape {
    fn hole(&self) -> f64 {
        hole_radius(self.spec.pin, self.spec.clearance)
    }

    /// A printed pin with its head at the first knuckle, around the origin
    fn printed_pin(&self, to: f64) -> Result<Solid, ShapeError> {
        let c = self.spec.clearance;
        let head = (self.barrel - JOINT_FACET).min(self.hole() + 2.0 * JOINT_WALL);
        rod(self.spec.pin / 2.0, -c, to)?.union(&rod(head, -c - 2.0 * JOINT_WALL, -c)?)
    }

    /// How far the axis of a printed pin is above the bed
    fn pin_low(&self) -> f64 {
        self.spec.pin / 2.0 / JOINT_SLANT
    }

    /// Takes everything off a printed pin that would hang over
    fn flat_pin(&self, pin: &Solid) -> Result<Solid, ShapeError> {
        let far = self.spec.length + 10.0 + 4.0 * self.barrel;
        let low = self.pin_low();
        let above = boxed(v3(2.0 * far, 2.0 * far, far), v3(-far, -far, -low))?;
        pin.intersect(&above)?
            .moved(Affine::shift(v3(0.0, 0.0, low)))
    }

    /// The pin that goes in last, and its hole through all knuckles. Without a way to stay in, it is
    /// a printed pin that nothing holds but glue
    pub(super) fn pinned(
        &self,
        how: Option<HingePin>,
        axis: PinAxis,
    ) -> Result<PinFit, JointError> {
        let pin = self.spec.pin;
        match how {
            None => {
                let end = self.spec.length;
                let bore = axis.hole(self.hole(), -1.0, end + 1.0)?;
                let pin = self.flat_pin(&self.printed_pin(end)?)?;
                Ok(fit(bore, pin, axis, self.pin_low(), end, Kept::Unproven))
            }
            Some(HingePin::Snaps { allowed_strain }) => self.snap_pin(allowed_strain, axis),
            Some(HingePin::Filament) => Ok(self.melted_pin(axis)?),
            Some(HingePin::Pressed { by }) => {
                size_between("press", by, 0.02, (0.1 * pin).min(0.4))?;
                self.biting_pin(pin - by, Cuts::Pressed, axis)
            }
            Some(HingePin::Screw { hole }) => {
                size_between("hole of the screw", hole, 0.7 * pin, pin - 0.1)?;
                self.biting_pin(hole, Cuts::Screw, axis)
            }
        }
    }

    /// `least` is the radius of a round bar that passes wherever the pin does
    fn pin_hold(&self, axis: PinAxis, least: f64) -> Result<PinHold, ShapeError> {
        let hole = self.hole();
        let way = (hole * hole - least * least).sqrt() + 0.1;
        // the slot may lie between two of the directions, and is narrower for the bar by this much
        // then
        let (aside, _) = sin_cos_degrees(180.0 / LOOKS as f64);
        let thin = least - way * aside;
        let last = self.spec.knuckles - 1;
        let at =
            |k: usize| rod(thin, self.start(k), self.start(k) + self.knuckle)?.moved(axis.map());
        Ok(PinHold {
            first: [at(0)?, at(last)?],
            second: [at(1)?, at(last - 1)?],
            way,
        })
    }

    /// A pin whose end is split. Its prongs bend toward each other along the bed, and so along their
    /// layers
    fn snap_pin(&self, allowed: f64, axis: PinAxis) -> Result<PinFit, JointError> {
        let (c, r, end) = (self.spec.clearance, self.spec.pin / 2.0, self.spec.length);
        // each prong gives way by this much, which clears the hole on both sides
        let out = GRIP + c;
        let slot = 2.0 * out + SLOT;
        let thick = r - slot / 2.0;
        size_from("pin", self.spec.pin, slot + 2.0 * JOINT_WALL)?;
        // the corners of the level roof over the prongs come closest to the outside
        let wide = r + out;
        let room = wide + c + JOINT_FACET;
        let least = room / JOINT_ROUND + JOINT_WALL - self.hole();
        size_from("wall", self.spec.wall, least)?;
        let ramp = out + TIP;
        let catch_at = end - JOINT_WALL - ramp;
        let step = catch_at - c;
        size_from("length of a knuckle", self.knuckle, end - step + JOINT_WALL)?;
        let is_share = allowed > 0.0 && allowed < 1.0;
        if !is_share {
            return Err(JointError::BadSize {
                name: "allowed strain",
            });
        }
        // just as long as the strain asks for, and the slot has to end before the first knuckle does
        let long = (1.5 * thick * out / allowed).sqrt().max(3.0 * thick);
        let missing = long - (catch_at - slot / 2.0 - self.start(1));
        // a longer hinge gives all of its length but that of the first knuckle to them
        if missing > 0.0 {
            return Err(JointError::TooSmall {
                name: "length",
                size: end,
                least: end + missing / (1.0 - 1.0 / self.spec.knuckles as f64),
            });
        }

        // from above, the barbs end in a tip that finds the hole
        let tip = r - TIP;
        let outline = Loop::polygon(&[
            v2(catch_at, -wide),
            v2(catch_at + JOINT_WALL, -wide),
            v2(end, -tip),
            v2(end, tip),
            v2(catch_at + JOINT_WALL, wide),
            v2(catch_at, wide),
        ])?;
        let from_above = raised(outline, 4.0 * r)?.moved(Affine::shift(v3(0.0, 0.0, -2.0 * r)))?;
        // each side is round from the flat below up to the top
        let low = self.pin_low();
        let mut p = Path::start(v2(-out - low, -low))?;
        p.line_to(v2(out + low, -low))?
            .arc_through(v2(out + r, 0.0), v2(out, r))?
            .line_to(v2(-out, r))?
            .arc_through(v2(-out - r, 0.0), v2(-out - low, -low))?;
        let barbs = bar(p.close()?, catch_at, end)?.intersect(&from_above)?;
        let shaft = self.printed_pin(catch_at + JOINT_WALL / 2.0)?;
        let gap = boxed(
            v3(end + 1.0 - catch_at + long, slot, 4.0 * r),
            v3(catch_at - long, -slot / 2.0, -2.0 * r),
        )?
        .union(&round(
            slot / 2.0,
            4.0 * r,
            v3(catch_at - long, 0.0, -2.0 * r),
            Direction::Z,
        )?)?;
        let pin = shaft.union(&barbs)?.cut(&gap)?;
        // pressed together, both prongs are inside of the round pin
        let squeezed = shaft.union(&rod(r, catch_at, end)?.intersect(&from_above)?)?;

        let bore =
            axis.hole(self.hole(), -1.0, end + 1.0)?
                .union(&axis.hole(room, step, end + 1.0)?)?;
        let flat = self.flat_pin(&pin)?;
        let kept = kept(
            self.pin_hold(axis, (r + low) / 2.0)?,
            HeldBy::Shape {
                on_way: Arc::new(self.flat_pin(&squeezed)?),
            },
        );
        Ok(PinFit {
            bend: Some(JointBend {
                by: out,
                strain: 1.5 * thick * out / (long * long),
            }),
            ..fit(bore, flat, axis, low, end, kept)
        })
    }

    /// A piece of filament with a melted head at both ends
    fn melted_pin(&self, axis: PinAxis) -> Result<PinFit, ShapeError> {
        let (c, r, end) = (self.spec.clearance, self.spec.pin / 2.0, self.spec.length);
        let head = self.hole() + MELTED;
        // what a head takes to melt
        let stock = JOINT_WALL * head * head / (r * r);
        let one = rod(r, -c, end + c)?.union(&rod(head, -c - JOINT_WALL, -c)?)?;
        let both = one.union(&rod(head, end + c, end + c + JOINT_WALL)?)?;
        let on_way = one.union(&rod(r, end, end + c + stock)?)?;
        let up = Affine::shift(v3(0.0, 0.0, head));
        let kept = kept(
            self.pin_hold(axis, r)?,
            HeldBy::Shape {
                on_way: Arc::new(on_way.moved(up)?),
            },
        );
        let bore = axis.hole(self.hole(), -1.0, end + 1.0)?;
        Ok(fit(
            bore,
            both.moved(up)?,
            axis,
            head,
            end + stock + c,
            kept,
        ))
    }

    /// A metal pin or a screw that makes its own way into the last knuckle, whose hole is `narrow`
    /// mm wide
    fn biting_pin(&self, narrow: f64, how: Cuts, axis: PinAxis) -> Result<PinFit, JointError> {
        let (c, r, end) = (self.spec.clearance, self.spec.pin / 2.0, self.spec.length);
        // as long a hold as the pin is thick
        let floor = match how {
            Cuts::Pressed => JOINT_WALL,
            Cuts::Screw => 0.0,
        };
        let least = 2.0 * r + START + floor + c;
        size_from("length of a knuckle", self.knuckle, least)?;
        let bite = self.start(self.spec.knuckles - 1) + START;
        // the pin ends flush with the first knuckle, and a screw has a head of twice its width in
        // front of it
        let (past, stop, low) = match how {
            Cuts::Pressed => (end - floor, end - floor - c, r),
            Cuts::Screw => (end + 1.0, end, 2.0 * r),
        };
        let shaft = match how {
            Cuts::Pressed => rod(r, 0.0, stop)?,
            Cuts::Screw => rod(r, -c, stop)?.union(&rod(2.0 * r, -c - 1.6 * r, -c)?)?,
        };
        let tight = axis.hole(narrow / 2.0, bite - 0.1, past)?;
        let bore = axis.hole(self.hole(), -1.0, bite)?.union(&tight)?;
        let there = axis.map();
        let core = rod(narrow / 2.0 - 3.0 * JOINT_FACET, bite - 0.1, stop)?;
        let by = HeldBy::Bite {
            room: Arc::new(axis.hole(self.hole(), bite - 0.1, past)?),
            grip: Arc::new(rod(r, bite, stop)?.moved(there)?.cut(&tight)?),
            core: Arc::new(core.moved(there)?),
        };
        let kept = kept(self.pin_hold(axis, r)?, by);
        let pin = shaft.moved(Affine::shift(v3(0.0, 0.0, low)))?;
        Ok(fit(bore, pin, axis, low, end, kept))
    }
}

/// How a pin makes its own way
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cuts {
    /// Into a hole that is closed at its end
    Pressed,
    /// Into a hole that goes through
    Screw,
}

fn kept(around: PinHold, by: HeldBy) -> Kept {
    Kept::Held(Box::new(Held { around, by }))
}

/// A pin that prints with its axis `low` above the bed and goes in along its `long` way
fn fit(bore: Solid, pin: Solid, axis: PinAxis, low: f64, long: f64, kept: Kept) -> PinFit {
    let place = shifted(0.0, axis.y, axis.z - low);
    PinFit {
        bore,
        extra: JointExtra {
            solid: Arc::new(pin),
            place,
            way_in: Some(slide_in(place, Direction::X, long + 1.0)),
            kept,
        },
        bend: None,
    }
}
