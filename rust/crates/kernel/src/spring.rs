//! Springs of round or flat wire: compression, extension and torsion

mod coil;
mod compression;
mod hook;

use std::f64::consts::PI;

use crate::affine::Affine;
use crate::error::ShapeErrorKind::Tangled;
use crate::path::{Loop, RectanglePosition};
use crate::plane::Direction;
use crate::primitive::{BoxPosition, block};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{SweepError, SweepFrame, SweepOptions, sweep, sweep_round_tube};
use crate::tolerance::{REACH, SPECK, Tolerance};
use crate::vector::{ORIGIN, v3};
use crate::wire::{Hand, SpaceCurve, Wire};
use coil::{CoilStretch, SpringKnot, coil_curves, touching_pitch};

pub use compression::{CompressionSpec, SpringEnds, SpringRise, SpringShape, compression_spring};
pub use hook::{ExtensionSpec, SpringHook, extension_spring};

/// The wire of a spring, by its cut
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpringWire {
    /// Diameter
    Round(f64),
    /// Rectangular
    Flat {
        /// Size across the axis of the spring
        width: f64,
        /// Size along that axis
        height: f64,
    },
}

/// A spring that is wound up by its two straight legs, around the z axis, with its lowest point on
/// z = 0
///
/// The lower leg comes in along y and meets the coil on the x axis. The turns decide where the upper
/// one leaves: after 5.25 turns it stands at a right angle to the lower one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TorsionSpec {
    /// What it is wound from
    pub wire: SpringWire,
    /// Diameter of the coil, from the middle of the wire to the middle of the wire
    pub coil: f64,
    /// Turns between the legs
    pub turns: f64,
    /// Space between the coils, 0.4 mm if in doubt. Printed coils that touch would fuse
    pub gap: f64,
    /// Length of the lower leg from where it leaves the coil. Zero leaves it out
    pub lower_leg: f64,
    /// Length of the upper leg
    pub upper_leg: f64,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

/// A spring whose sizes fit together
#[derive(Clone, Debug)]
pub struct Spring {
    wire: SpringWire,
    path: Wire,
    /// The curves at which the path is cut, so that no piece runs into itself
    cuts: Vec<usize>,
    /// Whether both ends are cut flat, at 0 and at the free length
    is_ground: bool,
    pitch: f64,
    free: f64,
    solid: f64,
    tolerance: Tolerance,
}

/// Width across the axis of a spring and height along it
#[derive(Clone, Copy)]
struct WireSize {
    width: f64,
    height: f64,
}

fn is_length(x: f64) -> bool {
    x > SPECK && x <= REACH
}

impl SpringWire {
    fn size(self) -> Result<WireSize, SweepError> {
        let size = match self {
            Self::Round(d) => WireSize {
                width: d,
                height: d,
            },
            Self::Flat { width, height } => WireSize { width, height },
        };
        if is_length(size.width) && is_length(size.height) {
            Ok(size)
        } else {
            Err(SweepError::BadSize)
        }
    }

    fn swept(self, path: &Wire, options: &SweepOptions) -> Result<Solid, SweepError> {
        match self {
            Self::Round(d) => sweep_round_tube(d / 2.0, path, options),
            Self::Flat { width, height } => {
                let outline = Loop::rectangle(width, height, RectanglePosition::default())?;
                sweep(&Profile::new(outline)?, path, options)
            }
        }
    }
}

/// How much room the inside of a coil gets where a refusal names the least one
const COIL_ROOM: f64 = 1.002;

impl WireSize {
    /// The size of a wire that can be wound to such a coil
    fn wound(wire: SpringWire, coil: f64, turns: f64) -> Result<Self, SweepError> {
        let size = wire.size()?;
        let is_coil = is_length(coil) && turns > 0.0 && turns <= 1000.0;
        if !is_coil {
            return Err(SweepError::BadSize);
        }
        // wire as high as the coil is around leans so far that no pitch keeps its turns apart
        if size.height >= PI * coil {
            return Err(SweepError::TooLarge);
        }
        // the inside of the coil needs a hole
        size.check_bend(coil / 2.0)?;
        Ok(size)
    }

    /// Fails with `TightBend` when the wire has no room on the inside of a round
    fn check_bend(self, radius: f64) -> Result<(), SweepError> {
        let least = self.width / 2.0;
        if radius <= least + SPECK {
            Err(SweepError::TightBend {
                along: 0.0,
                radius,
                // the wire around the coil needs some more than its outline alone
                least: least * COIL_ROOM + 0.01,
            })
        } else {
            Ok(())
        }
    }
}

/// Winds a torsion spring
pub fn torsion_spring(spec: &TorsionSpec) -> Result<Spring, SweepError> {
    let &TorsionSpec {
        wire,
        coil,
        turns,
        gap,
        lower_leg,
        upper_leg,
        hand,
        tolerance,
    } = spec;
    let WireSize { height, .. } = WireSize::wound(wire, coil, turns)?;
    let is_leg = |l: f64| l == 0.0 || is_length(l);
    if !is_length(gap) || !is_leg(lower_leg) || !is_leg(upper_leg) {
        return Err(SweepError::BadSize);
    }
    let radius = coil / 2.0;
    let pitch = touching_pitch(height, coil) + gap;
    let first = SpringKnot::on_coil(radius, 0.0, 0.0, pitch, 0.0);
    let last = SpringKnot::on_coil(radius, turns, turns * pitch, pitch, 0.0);
    let mut curves = Vec::new();
    if lower_leg > 0.0 {
        curves.push(SpaceCurve::Line {
            from: first.at - first.way.unit() * lower_leg,
            to: first.at,
        });
    }
    curves.extend(coil_curves(&[CoilStretch::even(turns, pitch)], radius, 0.0));
    if upper_leg > 0.0 {
        curves.push(SpaceCurve::Line {
            from: last.at,
            to: last.at + last.way.unit() * upper_leg,
        });
    }
    let path = Wire::chained(curves)?;
    // the legs keep the slope of the coil
    let end = coil::end_height(height, radius, pitch, 0.0);
    let low = end - path.first_place().z;
    let free = path.last_place().z + low + end;
    let path = path.moved(Affine::shift(v3(0.0, 0.0, low)))?;
    Ok(Spring {
        wire,
        cuts: vec![0, path.curves().len()],
        path: handed(path, hand)?,
        is_ground: false,
        pitch,
        free,
        solid: free - turns * gap,
        tolerance,
    })
}

/// Mirrored in y for a left-handed spring
fn handed(path: Wire, hand: Hand) -> Result<Wire, SweepError> {
    match hand {
        Hand::Right => Ok(path),
        Hand::Left => Ok(path.moved(Affine {
            x: v3(1.0, 0.0, 0.0),
            y: v3(0.0, -1.0, 0.0),
            z: v3(0.0, 0.0, 1.0),
            origin: ORIGIN,
        })?),
    }
}

impl Spring {
    /// The length without a load, from end to end. Between the insides of the hooks for an extension
    /// spring
    pub fn free_length(&self) -> f64 {
        self.free
    }

    /// The length once all coils touch, measured as [`Spring::free_length`]
    ///
    /// For an extension or torsion spring this is only as much shorter as the gaps between its coils
    pub fn solid_length(&self) -> f64 {
        self.solid
    }

    /// From the middle of a coil to the middle of the next one, away from closed ends
    pub fn pitch(&self) -> f64 {
        self.pitch
    }

    /// The middle of the wire, from the bottom to the top
    pub fn path(&self) -> &Wire {
        &self.path
    }

    /// The spring as one body
    pub fn solid(&self) -> Result<Solid, SweepError> {
        // where the coils of a closed end run apart, two facets can lie within rounding of each
        // other. Slightly finer ones lie elsewhere
        for finer in [1.0, 1.1, 1.25] {
            match self.built(self.tolerance.shrunk(finer)) {
                Err(e) if e.is_tangled() => {}
                made => return made,
            }
        }
        Err(Tangled.into())
    }

    fn built(&self, tolerance: Tolerance) -> Result<Solid, SweepError> {
        let WireSize { width, height } = self.wire.size()?;
        // round wire need not stand upright, and a hook has no way that is up
        let is_free = self.cuts.len() == 2 && matches!(self.wire, SpringWire::Round(_));
        let options = SweepOptions {
            frame: if is_free {
                SweepFrame::Steady
            } else {
                SweepFrame::Upright(Direction::Z)
            },
            tolerance,
            ..SweepOptions::default()
        };
        let parts = self
            .cuts
            .windows(2)
            .map(|w| {
                let piece = self.path.curves()[w[0]..w[1]].to_vec();
                self.wire.swept(&Wire::chained(piece)?, &options)
            })
            .collect::<Result<Vec<Solid>, _>>()?;
        let mut whole = Solid::join_all(&parts.iter().collect::<Vec<_>>())?;
        if self.is_ground {
            let starts = self.path.curves().iter().map(|c| c.from_point().len());
            let far = starts.fold(0.0, f64::max);
            let wide = 4.0 * (far + self.free + width + height);
            let middle = v3(0.0, 0.0, self.free / 2.0);
            let keep = block(v3(wide, wide, self.free), BoxPosition::Center(middle))?;
            whole = whole.intersect(&keep)?;
        }
        Ok(whole.proven()?)
    }
}
