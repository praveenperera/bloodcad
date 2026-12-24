//! How far a detail leans out over the layers below it in a print

use std::f64::consts::PI;

use crate::faces::FaceNumber;
use crate::solid::Solid;
use crate::trig::asin;
use crate::vector::V3;

/// The direction along a surface that stands upright in a print
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Upright {
    pub(super) way: V3,
    /// How much the skin goes up along it. Below zero the part stands on its other end, and at
    /// zero it lies on its side and may be turned to either end
    pub(super) rises: f64,
}

impl Upright {
    /// How far a triangle leans out over what lies below it, as a sine. The worse one of both ends
    /// counts when either may be up
    pub(super) fn lean(self, normal: V3) -> f64 {
        let size = normal.len();
        let has_size = size > 0.0;
        if !has_size {
            return 0.0;
        }
        let down = -normal.dot(self.way) / size;
        if self.rises.abs() < 1e-9 {
            down.abs()
        } else if self.rises > 0.0 {
            down
        } else {
            -down
        }
    }

    /// How far the steepest triangle of a face leans out, in degrees from upright
    pub(super) fn steepest_on(self, s: &Solid, face: FaceNumber) -> f64 {
        let normals = s.triangles().filter(|&t| s.faces().of[t] == face);
        self.steepest(normals.map(|t| s.normal(t)))
    }

    /// How far the steepest of some triangles leans out, in degrees from upright
    pub(super) fn steepest(self, normals: impl IntoIterator<Item = V3>) -> f64 {
        let steepest = normals
            .into_iter()
            .fold(0.0_f64, |most, n| most.max(self.lean(n)));
        asin(steepest.min(1.0)) * 180.0 / PI
    }
}
