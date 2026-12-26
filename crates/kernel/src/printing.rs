//! What a part is judged by before it prints: what it stands on, what hangs, and what starts in
//! the air
//!
//! A part stands on the bed as it lies, with the bed at z = 0 and up along z

mod air;
mod bed;
mod bridges;
mod directions;
mod grid;
mod places;
mod reach;
mod sets;
mod unaided;

use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadAngle, BadSize, OutOfReach},
};
use crate::ids::Triangle;
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::trig::sin_cos_degrees;
use crate::vector::{V2, V3, v2};

pub use air::{AirStart, Growth};
pub use bed::{BedFit, PrintRoom};
pub use directions::{
    BetterDirection, DirectionGain, DirectionRules, DirectionStep, DirectionTest, PrintDirection,
    PrintDirections, PrintGoal,
};
pub use places::{HeldPoint, OverhangPlace, SMALL_OVERHANG};
pub use reach::OverhangHold;
pub use unaided::LongestBridge;

/// How far a face may be off the bed and still count as lying on it, in mm
///
/// A file rounds the points of a large part by up to 0.00003 mm, and turning the part takes that
/// along
pub const ON_BED: f64 = 1e-4;

/// A slope counts as steep enough when it is this close to the limit, in degrees. So rounding does
/// not make half of a slope of exactly the limit hang
const SLOPE_SLACK: f64 = 0.008;

/// A face that looks down hangs when it lies less than this from level, in degrees
///
/// Slicers support such faces by default. At 0 nothing hangs
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct OverhangAngle(f64);

impl OverhangAngle {
    /// Fails with `BadAngle` unless the angle is from 0 to 90 degrees
    pub fn new(degrees: f64) -> Result<Self, ShapeError> {
        if (0.0..=90.0).contains(&degrees) {
            Ok(Self(degrees))
        } else {
            Err(BadAngle.into())
        }
    }

    /// In degrees from level
    pub fn degrees(self) -> f64 {
        self.0
    }
}

/// How thick a printed layer is, in mm
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct LayerHeight(f64);

impl LayerHeight {
    /// Fails with `BadSize` unless the layer is above 0 and at most 10 mm
    pub fn new(mm: f64) -> Result<Self, ShapeError> {
        if mm > 0.0 && mm <= 10.0 {
            Ok(Self(mm))
        } else {
            Err(BadSize.into())
        }
    }

    /// In mm
    pub fn mm(self) -> f64 {
        self.0
    }
}

/// A place as seen from above
fn from_above(p: V3) -> V2 {
    v2(p.x, p.y)
}

/// The length of the way between two places as seen from above
fn flat_length(a: V3, b: V3) -> f64 {
    v2(b.x - a.x, b.y - a.y).len()
}

impl Solid {
    /// Area that rests on a print bed at z = 0, in mm²
    pub fn bed_contact(&self) -> f64 {
        self.triangles()
            .filter(|&t| self.rests(t))
            .fold(0.0, |sum, t| sum + self.normal(t).len() / 2.0)
    }

    /// Area of the faces above the bed that look down and lie less than `angle` from level, in mm²
    ///
    /// Short bridges count too, although they print without help
    pub fn overhang(&self, angle: OverhangAngle) -> f64 {
        self.area_of(&self.hanging(angle))
    }

    fn area_of(&self, faces: &[Triangle]) -> f64 {
        faces
            .iter()
            .fold(0.0, |sum, &t| sum + self.normal(t).len() / 2.0)
    }

    /// The faces that [`overhang`](Self::overhang) counts
    fn hanging(&self, OverhangAngle(degrees): OverhangAngle) -> Vec<Triangle> {
        // a limit near 0 keeps half of its angle, so that level faces still count
        let (_, limit) = sin_cos_degrees((degrees - SLOPE_SLACK).max(degrees / 2.0));
        self.triangles()
            .filter(|&t| {
                let n = self.normal(t);
                !self.rests(t) && -n.z > limit * n.len()
            })
            .collect()
    }

    fn rests(&self, t: Triangle) -> bool {
        self.triangle(t).iter().all(|p| p.z.abs() <= ON_BED)
    }

    /// Area of the cross section at height `z`, in mm². It is 0 above and below the solid
    ///
    /// At the exact height of a level face, this is the section just above it
    pub fn section_area(&self, z: f64) -> Result<f64, ShapeError> {
        if z.abs() <= REACH {
            Ok(self.area_at(z))
        } else {
            Err(OutOfReach.into())
        }
    }

    fn area_at(&self, z: f64) -> f64 {
        let o = self.near();
        let twice = self
            .triangles()
            .fold(0.0, |sum, t| sum + self.section_side(t, z, o));
        twice.abs() / 2.0
    }

    /// What a triangle adds to twice the area of the section at height `z`, as seen from `o`.
    /// Outlines around material add up to more than 0
    fn section_side(&self, t: Triangle, z: f64, o: V3) -> f64 {
        let (mut down, mut up) = (None, None);
        for h in t.sides() {
            let (a, b) = (self.corner(h), self.corner(h.after()));
            if (a.z > z) == (b.z > z) {
                continue;
            }
            let x = a + (b - a) * ((z - a.z) / (b.z - a.z)) - o;
            *(if a.z > z { &mut down } else { &mut up }) = Some(x);
        }
        // the outline runs from the side that goes down to the one that goes up, material on its
        // left
        match (down, up) {
            (Some(p), Some(q)) => p.x * q.y - p.y * q.x,
            _ => 0.0,
        }
    }

    /// Area of the first layer on a bed at z = 0, in mm², cut through the middle of the layer
    ///
    /// Unlike [`bed_contact`](Self::bed_contact) it counts rounded and slightly raised bottoms. It
    /// is 0 when the solid starts above the first layer
    pub fn first_layer_area(&self, layer: LayerHeight) -> f64 {
        self.area_at(layer.mm() / 2.0)
    }
}
