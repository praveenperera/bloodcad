//! How far flat triangles may leave a patch

use crate::freeform::error::FreeformError;
use crate::freeform::net::{Bends, Look};
use crate::freeform::tight::Tight;
use crate::tolerance::Tolerance;
use crate::trig::cos;
use crate::vector::{V2, V3};

/// The middle of a triangle lies farther off than those of its sides, so a side may only use this
/// share of the tolerance
const SIDE_SHARE: f64 = 0.6;
/// The share of the tolerance that the middle of a triangle may use
const MIDDLE_SHARE: f64 = 0.9;
/// The most that a front may turn along a side, in radians, whatever the tolerance says
const MOST_TURN: f64 = 1.5;

/// One corner of the triangles over a patch
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub(super) at: V3,
    pub(super) front: V3,
    bends: Bends,
}

impl Corner {
    /// The place at a distance in front of it
    pub(super) fn at_layer(&self, layer: f64) -> V3 {
        self.at + self.front * layer
    }
}

/// How far flat triangles may leave a patch, on the surface and at each distance in `layers`
pub(super) struct Judge<'a> {
    pub(super) layers: &'a [f64],
    pub(super) chord: f64,
    step: f64,
    tight: Tight,
}

impl<'a> Judge<'a> {
    pub(super) fn new(layers: &'a [f64], tolerance: Tolerance) -> Self {
        Self {
            layers,
            chord: SIDE_SHARE * tolerance.chord,
            step: tolerance.step,
            tight: Tight::NONE,
        }
    }

    /// Also remembers the tightest bend that a wall runs into
    pub(super) fn corner(&mut self, l: &Look) -> Corner {
        let front = l.upright();
        let bends = l.bends(front);
        self.tight.see(self.layers, &bends, l.at);
        Corner {
            at: l.at,
            front,
            bends,
        }
    }

    /// Refuses a wall that a bend cannot take
    pub(super) fn check(&self) -> Result<(), FreeformError> {
        self.tight.check()
    }

    /// The least cosine between two fronts beside each other
    pub(super) fn least_cosine(&self) -> f64 {
        cos(self.step.min(MOST_TURN))
    }

    /// How much of the tolerance a straight step uses up, by the bend at its ends. More than 1 is
    /// too long
    pub(super) fn use_of(&self, corners: &[Corner; 3], way: V2) -> f64 {
        let mut most: f64 = 0.0;
        for Corner { bends: b, .. } in corners {
            let bend =
                b.along * way.x * way.x + 2.0 * b.both * way.x * way.y + b.up * way.y * way.y;
            let turn = b.along_turn * way.x * way.x
                + 2.0 * b.both_turn * way.x * way.y
                + b.up_turn * way.y * way.y;
            most = most
                .max(bend.abs() / (8.0 * self.chord))
                .max(turn.max(0.0).sqrt() / self.step);
            for &layer in self.layers {
                most = most.max((bend - layer * turn).abs() / (8.0 * self.chord));
            }
        }
        most
    }

    /// Whether the middle of a triangle lies close enough to it in every layer
    pub(super) fn keeps(&self, own: &[Corner; 3], middle: &Corner) -> bool {
        let allowed = self.chord / SIDE_SHARE * MIDDLE_SHARE;
        for layer in [0.0].into_iter().chain(self.layers.iter().copied()) {
            let [a, b, c] = own.map(|c| c.at_layer(layer));
            let n = (b - a).cross(c - a);
            let has_area = n.len() > 0.0;
            if !has_area {
                return true;
            }
            if (middle.at_layer(layer) - a).dot(n).abs() > allowed * n.len() {
                return false;
            }
        }
        let least = own
            .iter()
            .fold(1.0, |least: f64, c| least.min(c.front.dot(middle.front)));
        least >= self.least_cosine()
    }
}
