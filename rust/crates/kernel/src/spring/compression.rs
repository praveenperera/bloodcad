//! Springs that are pushed together

use std::f64::consts::{PI, TAU};

use super::coil::{Change, CoilStretch, coil_curves, end_height, touching_pitch};
use super::{Spring, SpringWire, WireSize, handed};
use crate::sweep::SweepError;
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::trig::{atan2, sin_cos};
use crate::wire::{Hand, Wire};

/// How far the coils of a closed end are apart, as a share of the height of the wire. They have to
/// overlap
const FUSE: f64 = 0.9;

/// Turns over which a closed end goes over into the pitch of the spring
const RAMP: f64 = 0.5;

/// Turns that a closed end is cut flat over
const FLAT: f64 = 0.75;

/// Curves of three quarters of a turn, which never meet themselves
const APART: usize = 9;

/// Places along the turns at which the height of the pushed spring is added up
const TURN_PLACES: u32 = 64;

/// How a compression spring ends
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpringEnds {
    /// The coils run out at their pitch
    Open,
    /// Open, and cut flat through the middle of the wire at its tip
    OpenGround,
    /// One more turn at each end lies on its neighbor and is joined to it
    Closed,
    /// Closed, and cut flat over three quarters of a turn, so that the spring stands on its own
    #[default]
    ClosedGround,
}

impl SpringEnds {
    fn are_closed(self) -> bool {
        matches!(self, Self::Closed | Self::ClosedGround)
    }

    fn are_ground(self) -> bool {
        matches!(self, Self::OpenGround | Self::ClosedGround)
    }
}

/// How far apart the coils of a compression spring are
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpringRise {
    /// From the middle of a coil to the middle of the next one
    Pitch(f64),
    /// The length without a load, from end to end. The pitch follows from it
    Length(f64),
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
        top: f64,
    },
    /// A barrel, or an hourglass if this diameter is less than that at both ends
    Barrel {
        /// The diameter halfway up
        middle: f64,
    },
}

/// A spring that is pushed together. It stands on z = 0 around the z axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompressionSpec {
    /// What it is wound from
    pub wire: SpringWire,
    /// Diameter of the coil at the bottom, from the middle of the wire to the middle of the wire
    pub coil: f64,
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
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

/// Winds a compression spring. Fails with `CoilsTouch` if its coils are no further apart than the
/// wire is high
///
/// The turns of a cone with open ends may lie lower than that, if each is far enough inside of its
/// neighbor
pub fn compression_spring(spec: &CompressionSpec) -> Result<Spring, SweepError> {
    let coils = Coils::new(spec)?;
    let rise = coils.rise()?;
    let curves = coil_curves(
        &coils.stretches(rise.pitch)?,
        spec.coil / 2.0,
        coils.end(rise.pitch, spec.coil),
    );
    let n = curves.len();
    let mut cuts = vec![0];
    if spec.ends.are_closed() {
        cuts.extend([APART, 2 * APART]);
        let last = [n - 2 * APART, n - APART];
        cuts.extend(last.into_iter().filter(|&c| c > 2 * APART));
    }
    cuts.push(n);
    Ok(Spring {
        wire: spec.wire,
        path: handed(Wire::chained(curves)?, spec.hand)?,
        cuts,
        is_ground: spec.ends.are_ground(),
        pitch: rise.pitch,
        free: rise.free,
        solid: coils.pushed(rise),
        tolerance: spec.tolerance,
    })
}

/// How a spring climbs without a load
#[derive(Clone, Copy)]
struct Rise {
    pitch: f64,
    free: f64,
}

/// A spring whose wire can be wound to its coils
struct Coils<'a> {
    spec: &'a CompressionSpec,
    wire: WireSize,
    /// The diameters at the top and where it is farthest from that at the bottom
    top: f64,
    narrow: f64,
    /// The rise of the wire is this much, and `moving` times the pitch
    fixed: f64,
    moving: f64,
}

impl<'a> Coils<'a> {
    fn new(spec: &'a CompressionSpec) -> Result<Self, SweepError> {
        let &CompressionSpec {
            wire, coil, turns, ..
        } = spec;
        let size = WireSize::wound(wire, coil, turns)?;
        let (top, far) = match spec.shape {
            SpringShape::Even => (coil, coil),
            SpringShape::Cone { top } => (top, top),
            SpringShape::Barrel { middle } => (coil, middle),
        };
        for other in [top, far] {
            WireSize::wound(wire, other, turns)?;
        }
        let is_closed = spec.ends.are_closed();
        if is_closed && turns < 2.0 * RAMP {
            return Err(SweepError::BadSize);
        }
        let fused = FUSE * size.height;
        let (fixed, moving) = if is_closed {
            (2.0 * fused + RAMP * fused, turns - RAMP)
        } else {
            (0.0, turns)
        };
        Ok(Self {
            spec,
            wire: size,
            top,
            narrow: coil.min(far),
            fixed,
            moving,
        })
    }

    /// The pitch that was asked for, or that follows from the length
    fn rise(&self) -> Result<Rise, SweepError> {
        let pitch = match self.spec.rise {
            SpringRise::Pitch(p) => p,
            SpringRise::Length(l) => {
                // the ends of an open spring lean with the pitch
                (0..=20).fold(0.0, |p, _| (l - self.fixed - self.beyond(p)) / self.moving)
            }
        };
        let is_usable = pitch.abs() <= REACH;
        if !is_usable {
            return Err(SweepError::BadSize);
        }
        // the closed turn of a cone lies under one of its own size, so there only the height parts
        // them
        let nested = match self.spec.shape {
            SpringShape::Cone { .. } if !self.spec.ends.are_closed() => self.rate(),
            _ => 0.0,
        };
        let touching = self.touching(nested);
        if pitch <= touching + SPECK {
            return Err(SweepError::CoilsTouch {
                pitch,
                least: self.least_pitch(nested) + 0.01,
            });
        }
        Ok(Rise {
            pitch,
            free: self.fixed + self.moving * pitch + self.beyond(pitch),
        })
    }

    fn stretches(&self, pitch: f64) -> Result<Vec<CoilStretch>, SweepError> {
        let turns = self.spec.turns;
        let from = self.rate();
        let to = match self.spec.shape {
            SpringShape::Barrel { .. } => -from,
            SpringShape::Even | SpringShape::Cone { .. } => from,
        };
        let moving = |turns| CoilStretch {
            turns,
            pitch: Change::still(pitch),
            grow: Change { from, to },
        };
        if !self.spec.ends.are_closed() {
            return Ok(vec![moving(turns)]);
        }
        let fused = FUSE * self.wire.height;
        let mut rows = vec![
            CoilStretch::even(1.0, fused),
            CoilStretch {
                turns: RAMP,
                pitch: Change {
                    from: fused,
                    to: pitch,
                },
                grow: Change {
                    from: 0.0,
                    to: from,
                },
            },
        ];
        if turns - 2.0 * RAMP > 1e-6 {
            rows.push(moving(turns - 2.0 * RAMP));
        } else if from != to {
            // the wire of a barrel would have a corner here
            return Err(SweepError::BadSize);
        }
        rows.push(CoilStretch {
            turns: RAMP,
            pitch: Change {
                from: pitch,
                to: fused,
            },
            grow: Change { from: to, to: 0.0 },
        });
        rows.push(CoilStretch::even(1.0, fused));
        Ok(rows)
    }

    /// The length once each turn has gone down until it meets the one below
    fn pushed(&self, rise: Rise) -> f64 {
        let places = f64::from(TURN_PLACES);
        let least = (0..TURN_PLACES).fold(0.0, |sum, i| {
            let step = self.step_at((f64::from(i) + 0.5) / places);
            sum + self.touching(step) / places
        });
        // turns that go into each other are still as high as the wire, unless the grinding leaves
        // less
        let low = self.wire.height.min(rise.free);
        (self.fixed + self.moving * least + self.beyond(least)).max(low)
    }

    /// How far the spring goes on beyond the middle of the wire at a tip on a coil this wide
    fn end(&self, pitch: f64, coil: f64) -> f64 {
        let height = self.wire.height;
        match self.spec.ends {
            SpringEnds::Open => end_height(height, coil / 2.0, pitch, self.rate()),
            SpringEnds::OpenGround => 0.0,
            SpringEnds::Closed => end_height(height, coil / 2.0, FUSE * height, 0.0),
            SpringEnds::ClosedGround => height * (0.5 - FLAT * FUSE),
        }
    }

    /// What both ends add to the rise of the wire
    fn beyond(&self, pitch: f64) -> f64 {
        self.end(pitch, self.spec.coil) + self.end(pitch, self.top)
    }

    /// How much the radius grows for each turn, where it starts to in full. It fades in and out
    /// beside a closed end
    fn rate(&self) -> f64 {
        let CompressionSpec { coil, turns, .. } = *self.spec;
        match self.spec.shape {
            SpringShape::Even => 0.0,
            SpringShape::Cone { top } => {
                let faded = if self.spec.ends.are_closed() {
                    RAMP
                } else {
                    0.0
                };
                (top - coil) / 2.0 / (turns - faded)
            }
            // the rate goes evenly to its opposite at the other end
            SpringShape::Barrel { middle } => 2.0 * (middle - coil) / turns,
        }
    }

    /// How much further out a turn lies than the one below it, at a share of the way up through the
    /// turns that move
    fn step_at(&self, share: f64) -> f64 {
        match self.spec.shape {
            SpringShape::Even => 0.0,
            SpringShape::Cone { .. } => self.rate(),
            SpringShape::Barrel { .. } => self.rate() * (1.0 - 2.0 * share),
        }
    }

    /// The pitch at which coils touch that lie `step` further out or in than their neighbor
    ///
    /// The turns of a spiral come a little closer to each other than `step`, most of all where it is
    /// narrowest
    fn touching(&self, step: f64) -> f64 {
        let WireSize { width, height } = self.wire;
        if step == 0.0 {
            return touching_pitch(height, self.narrow);
        }
        match self.spec.wire {
            SpringWire::Round(d) => round_pitch(d, self.narrow / 2.0, step.abs()),
            // a strip lies on its neighbor as soon as it reaches over the edge of it
            SpringWire::Flat { .. } => {
                let gap = |x: f64| turn_gap(self.narrow / 2.0, step.abs(), x);
                if turn_peak(|x| -gap(x)) <= -width * width {
                    0.0
                } else {
                    touching_pitch(height, self.narrow)
                }
            }
        }
    }

    /// The least pitch at which the wire has room beside its neighbor
    ///
    /// `touching` takes the neighbor for a straight wire. In a coil that is hardly wider than its wire
    /// the neighbor bends closer than that
    fn least_pitch(&self, step: f64) -> f64 {
        let radius = self.narrow / 2.0;
        let least = match self.spec.wire {
            SpringWire::Round(d) => round_pitch(d, radius, step.abs()),
            SpringWire::Flat { width, height } if step == 0.0 => {
                flat_pitch(height, radius, radius - width / 2.0)
            }
            SpringWire::Flat { .. } => 0.0,
        };
        least.max(self.touching(step))
    }
}

/// The pitch at which the turns of round wire touch, as their middles are one diameter apart there
fn round_pitch(diameter: f64, radius: f64, step: f64) -> f64 {
    let gap = |x: f64| turn_gap(radius, step, x);
    let square = turn_peak(|x| (diameter * diameter - gap(x)) / (x * x));
    square.max(0.0).sqrt()
}

/// The pitch at which the turns of a strip touch, which they do at its inner edge
fn flat_pitch(height: f64, radius: f64, inner: f64) -> f64 {
    // the strip leans, so the ends of its height lie on both sides of the place it belongs to. On the
    // inside they are further around the axis, and the turn goes on climbing over that way
    (0..60).fold(height, |pitch, _| {
        let lean = atan2(pitch, TAU * radius);
        let (sin, cos) = sin_cos(lean);
        height * cos + pitch / PI * atan2(height / 2.0 * sin, inner)
    })
}

/// Square of the distance, seen from above, between the inner end of a spiral and its place `x` turns
/// further on
fn turn_gap(radius: f64, step: f64, x: f64) -> f64 {
    let out = step * x;
    // the law of cosines, in the form that is exact for places close together
    let (half, _) = sin_cos(x * PI);
    out * out + 4.0 * radius * (radius + out) * half * half
}

/// The most that a function reaches between half a turn and a whole one, if it has a single peak there
fn turn_peak(f: impl Fn(f64) -> f64) -> f64 {
    let (mut low, mut high) = (0.5f64, 1.0f64);
    for _ in 0..80 {
        let a = low + (high - low) / 3.0;
        let b = high - (high - low) / 3.0;
        if f(a) < f(b) {
            low = a;
        } else {
            high = b;
        }
    }
    f(0.5 * (low + high))
}
