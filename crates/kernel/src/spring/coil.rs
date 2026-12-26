//! The way of the wire around the axis of a spring

use std::f64::consts::{PI, TAU};

use crate::trig::{sin_cos, tan};
use crate::vector::{V3, v3};
use crate::wire::SpaceCurve;

/// Curves for one turn. A cubic follows a twelfth of a circle within a millionth of its radius
pub(super) const CURVES: f64 = 12.0;

/// A place on the path of a spring, and how it goes on for each turn
#[derive(Clone, Copy)]
pub(super) struct SpringKnot {
    pub(super) at: V3,
    pub(super) way: V3,
}

impl SpringKnot {
    /// A place on a coil after some turns, whose radius grows by `grow` with each turn
    pub(super) fn on_coil(radius: f64, turn: f64, z: f64, pitch: f64, grow: f64) -> Self {
        let (s, c) = sin_cos(turn * TAU);
        let around = radius * TAU;
        Self {
            at: v3(radius * c, radius * s, z),
            way: v3(grow * c - around * s, grow * s + around * c, pitch),
        }
    }

    /// The curve between two places, along which the way turns by `turns`
    pub(super) fn to(self, b: Self, turns: f64) -> SpaceCurve {
        // the handles with which a cubic comes closest to an arc
        let reach = 4.0 / 3.0 * tan(turns * TAU / 4.0) / TAU;
        SpaceCurve::Bezier {
            from: self.at,
            a: self.at + self.way * reach,
            b: b.at - b.way * reach,
            to: b.at,
        }
    }
}

/// The curves through knots that lie `step` turns apart
pub(super) fn through(
    knots: impl IntoIterator<Item = SpringKnot>,
    step: f64,
) -> impl Iterator<Item = SpaceCurve> {
    let mut last = None;
    knots
        .into_iter()
        .filter_map(move |k| last.replace(k).map(|l: SpringKnot| l.to(k, step)))
}

/// A value that changes evenly over a stretch of coils
#[derive(Clone, Copy)]
pub(super) struct Change {
    pub(super) from: f64,
    pub(super) to: f64,
}

impl Change {
    pub(super) fn still(at: f64) -> Self {
        Self { from: at, to: at }
    }
}

/// A stretch of coils whose pitch changes evenly, and so does the rate at which the radius grows
#[derive(Clone, Copy)]
pub(super) struct CoilStretch {
    pub(super) turns: f64,
    pub(super) pitch: Change,
    pub(super) grow: Change,
}

impl CoilStretch {
    /// Coils of one pitch and one radius
    pub(super) fn even(turns: f64, pitch: f64) -> Self {
        Self {
            turns,
            pitch: Change::still(pitch),
            grow: Change::still(0.0),
        }
    }
}

/// Winds coils up from `z`, starting on the x axis
pub(super) fn coil_curves(stretches: &[CoilStretch], radius: f64, z: f64) -> Vec<SpaceCurve> {
    let mut out = Vec::new();
    let (mut done, mut height, mut wide) = (0.0, z, radius);
    let mut last: Option<SpringKnot> = None;
    for &CoilStretch { turns, pitch, grow } in stretches {
        let count = (turns * CURVES - 1e-9).ceil().max(1.0) as usize;
        let step = turns / count as f64;
        let knot = |i: usize| {
            let t = step * i as f64;
            let own = pitch.from + (pitch.to - pitch.from) * t / turns;
            let rate = grow.from + (grow.to - grow.from) * t / turns;
            SpringKnot::on_coil(
                wide + (grow.from + rate) / 2.0 * t,
                done + t,
                height + (pitch.from + own) / 2.0 * t,
                own,
                rate,
            )
        };
        // the start of a stretch is the end of the one before, to the last digit
        let mut before = last.unwrap_or_else(|| knot(0));
        for i in 1..=count {
            let k = knot(i);
            out.push(before.to(k, step));
            before = k;
        }
        last = Some(before);
        done += turns;
        height += (pitch.from + pitch.to) / 2.0 * turns;
        wide += (grow.from + grow.to) / 2.0 * turns;
    }
    out
}

/// The pitch at which coils touch. They lean, so it is a little more than the height of the wire
pub(super) fn touching_pitch(height: f64, coil: f64) -> f64 {
    let lean = height / (PI * coil);
    height / (1.0 - lean * lean).max(1e-9).sqrt()
}

/// Half the height that wire takes up where it ends, as its end face leans with the coil
pub(super) fn end_height(height: f64, radius: f64, pitch: f64, grow: f64) -> f64 {
    let around = TAU * radius;
    let lean = pitch / (around * around + grow * grow).sqrt();
    height / 2.0 / (1.0 + lean * lean).sqrt()
}
