//! Springs that are pulled apart by the loops at their ends

use std::f64::consts::TAU;

use super::coil::{
    CURVES, CoilStretch, SpringKnot, coil_curves, end_height, through, touching_pitch,
};
use super::{Spring, SpringWire, WireSize, handed, is_length};
use crate::affine::Affine;
use crate::sweep::SweepError;
use crate::tolerance::Tolerance;
use crate::trig::{acos, sin_cos};
use crate::vector::{ORIGIN, v3};
use crate::wire::{Hand, SpaceCurve, Wire};

/// A loop at the end of an extension spring that stands upright over its axis
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringHook {
    /// Diameter of the loop, from the middle of the wire to the middle of the wire. The same as the
    /// coil when left out
    pub across: Option<f64>,
    /// The gap through which the loop is hung in
    pub opening: f64,
}

impl Default for SpringHook {
    fn default() -> Self {
        Self {
            across: None,
            opening: 3.0,
        }
    }
}

/// A spring that is pulled apart, of round wire around the z axis, with its lowest point on z = 0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtensionSpec {
    /// Diameter of the wire
    pub wire: f64,
    /// Diameter of the coil, from the middle of the wire to the middle of the wire
    pub coil: f64,
    /// Turns between the hooks
    pub turns: f64,
    /// Space between the coils, 0.4 mm if in doubt. Printed coils that touch would fuse
    pub gap: f64,
    /// Without a hook the wire ends where the coil does
    pub lower: Option<SpringHook>,
    /// The one at the top
    pub upper: Option<SpringHook>,
    /// The way it turns as it climbs
    pub hand: Hand,
    /// How closely facets follow the surface
    pub tolerance: Tolerance,
}

/// The way of a hook from the end of a coil, and how high its middle gets
struct HookWay {
    curves: Vec<SpaceCurve>,
    reach: f64,
}

/// Winds an extension spring. Each hook goes from the coil to the axis in a half circle, and then
/// around its loop
pub fn extension_spring(spec: &ExtensionSpec) -> Result<Spring, SweepError> {
    let &ExtensionSpec {
        wire,
        coil,
        turns,
        gap,
        lower,
        upper,
        hand,
        tolerance,
    } = spec;
    let wire = SpringWire::Round(wire);
    let size = WireSize::wound(wire, coil, turns)?;
    if !is_length(gap) {
        return Err(SweepError::BadSize);
    }
    let WireSize { height, .. } = size;
    let radius = coil / 2.0;
    let pitch = touching_pitch(height, coil) + gap;
    let top = turns * pitch;
    let lean = end_height(height, radius, pitch, 0.0);
    let mut curves = Vec::new();
    let mut low = lean;
    let (mut inner_low, mut inner_high) = (lean, lean);
    if let Some(h) = lower {
        // the lower hook is the upper one, turned over around the x axis
        let HookWay { curves: own, reach } = h.way(radius, size, pitch)?;
        let flip = Affine {
            x: v3(1.0, 0.0, 0.0),
            y: v3(0.0, -1.0, 0.0),
            z: v3(0.0, 0.0, -1.0),
            origin: ORIGIN,
        };
        let placed = Wire::of_curves(own).reversed().moved(flip)?;
        curves.extend_from_slice(placed.curves());
        low = reach + height / 2.0;
        inner_low = reach - height / 2.0;
    }
    curves.extend(coil_curves(&[CoilStretch::even(turns, pitch)], radius, 0.0));
    if let Some(h) = upper {
        let HookWay { curves: own, reach } = h.way(radius, size, pitch)?;
        let on = Affine::turn_z(turns * 360.0).then(Affine::shift(v3(0.0, 0.0, top)));
        curves.extend_from_slice(Wire::of_curves(own).moved(on)?.curves());
        inner_high = reach - height / 2.0;
    }
    let path = Wire::of_curves(curves).moved(Affine::shift(v3(0.0, 0.0, low)))?;
    let free = top + inner_low + inner_high;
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

impl SpringHook {
    /// The way from the end of a coil at (radius, 0, 0) that runs along y
    fn way(self, radius: f64, wire: WireSize, pitch: f64) -> Result<HookWay, SweepError> {
        let round = self.across.unwrap_or(2.0 * radius) / 2.0;
        if !is_length(round) || !is_length(self.opening) {
            return Err(SweepError::BadSize);
        }
        // both bends need room on their inside
        wire.check_bend((radius / 2.0).min(round))?;
        // the tip ends this far above the wire where the loop starts
        let up = self.opening + wire.height;
        if up >= 1.5 * round {
            return Err(SweepError::BadSize);
        }
        let bend = (0..=6).map(|i| on_bend(radius, pitch, f64::from(i) / 12.0));
        let mut curves: Vec<SpaceCurve> = through(bend, 1.0 / 12.0).collect();
        let bottom = on_bend(radius, pitch, 0.5).at.z;
        let end = 1.0 - acos(1.0 - up / round) / TAU;
        let count = (end * CURVES).ceil() as u32;
        let step = end / f64::from(count);
        let around = (0..=count).map(|i| on_loop(round, bottom, step * f64::from(i)));
        curves.extend(through(around, step));
        Ok(HookWay {
            curves,
            reach: bottom + 2.0 * round,
        })
    }
}

/// The half circle from the coil to the axis. It rises as the coil does at first, and is level at the
/// axis
fn on_bend(radius: f64, pitch: f64, turn: f64) -> SpringKnot {
    let half = radius / 2.0;
    let (s, c) = sin_cos(turn * TAU);
    // the coil climbs by its pitch in one turn, and this circle is half as long
    let rise = pitch / 2.0;
    SpringKnot {
        at: v3(half + half * c, half * s, rise * turn * (1.0 - turn)),
        way: v3(-half * s * TAU, half * c * TAU, rise * (1.0 - 2.0 * turn)),
    }
}

/// The upright circle over the axis, from its bottom
fn on_loop(radius: f64, bottom: f64, turn: f64) -> SpringKnot {
    let (s, c) = sin_cos(turn * TAU);
    SpringKnot {
        at: v3(0.0, -radius * s, bottom + radius * (1.0 - c)),
        way: v3(0.0, -radius * c * TAU, radius * s * TAU),
    }
}
