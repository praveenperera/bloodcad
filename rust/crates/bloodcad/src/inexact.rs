//! What a part can measure at least and at most when a grid rounded some of its faces

use bloodcad_kernel::V3;
use bloodcad_units::{Length, Volume};

use crate::fault::{InStep, Result};
use crate::part::Body;
use crate::place::Move;
use crate::point::Point3;

/// The sizes of a box around some bodies that the exact shape can have
#[derive(Clone, Copy, Debug)]
pub(crate) struct SizeRange {
    /// No side is shorter than this
    pub(crate) least: Point3,
    /// No side is longer than this
    pub(crate) most: Point3,
}

impl SizeRange {
    /// After a turn. Every corner may be off by the error of its own face, so an exact face at the
    /// end counts as it is
    pub(crate) fn of(bodies: &[Body], turn: Move) -> Result<Self> {
        let all = f64::INFINITY;
        // the lowest and the highest place that a surface reaches surely, and that it may reach
        let (mut sure_low, mut sure_high) = ([all; 3], [-all; 3]);
        let (mut low, mut high) = ([all; 3], [-all; 3]);
        for body in bodies {
            let turned = body.solid().kernel().moved(turn.0).step("move")?;
            for (triangle, &face) in turned.places().zip(turned.face_numbers()) {
                let error = turned.grid_error(face);
                for V3 { x, y, z } in triangle {
                    for (axis, at) in [x, y, z].into_iter().enumerate() {
                        sure_low[axis] = sure_low[axis].min(at + error);
                        sure_high[axis] = sure_high[axis].max(at - error);
                        low[axis] = low[axis].min(at - error);
                        high[axis] = high[axis].max(at + error);
                    }
                }
            }
        }
        let between = |low: [f64; 3], high: [f64; 3]| {
            let [x, y, z] = [0, 1, 2].map(|axis| Length::mm((high[axis] - low[axis]).max(0.0)));
            Point3::new(x, y, z)
        };
        Ok(Self {
            least: between(sure_low, sure_high),
            most: between(low, high),
        })
    }
}

/// How far the volume of some bodies may be off, as every face can move by its own error
///
/// This leaves out what the edges between moved faces add. The error of a face is more than twice
/// what the stress runs ever found, which leaves room for that
pub(crate) fn volume_error(bodies: &[Body]) -> Volume {
    let of_body = |body: &Body| -> f64 {
        let s = body.solid().kernel();
        s.places()
            .zip(s.face_numbers())
            .map(|([a, b, c], &face)| (b - a).cross(c - a).len() / 2.0 * s.grid_error(face))
            .sum()
    };
    Volume::mm3(bodies.iter().map(of_body).sum())
}
