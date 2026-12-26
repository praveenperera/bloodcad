//! Tilts faces so that a part comes out of its mold

use std::f64::consts::{FRAC_PI_2, PI};

use crate::chosen::ChosenFaces;
use crate::error::ShapeErrorKind::BadAngle;
use crate::ids::{Table, Triangle};
use crate::level::Level;
use crate::offset::error::OffsetError;
use crate::plane::Plane;
use crate::solid::Solid;
use crate::trig::{atan2, sin_cos};

/// A face whose normal is closer to the direction of the mold than this has no way to tilt
const SQUARE: f64 = 0.01;

/// Tilted faces have to stay this far from lying flat in the mold, in radians
const SPARE: f64 = 0.001;

/// The way that a mold opens, and how far faces tilt in it
#[derive(Clone, Copy)]
struct Mold {
    neutral: Plane,
    /// In radians
    angle: f64,
}

impl Mold {
    /// The face through the line where the old one meets the neutral plane
    fn tilted(self, old: Level) -> Result<Level, OffsetError> {
        let pull = self.neutral.normal().vector();
        let base = self.neutral.origin().dot(pull);
        let up = old.normal.dot(pull);
        let across = old.normal - pull * up;
        if across.len() < SQUARE {
            return Err(OffsetError::BadEdge);
        }
        // turn the normal towards the pull direction
        let slope = atan2(up, across.len()) + self.angle;
        if slope.abs() >= FRAC_PI_2 - SPARE {
            return Err(OffsetError::Shape(BadAngle.into()));
        }
        let (sin, cos) = sin_cos(slope);
        let normal = across.unit() * cos + pull * sin;
        // a point of the old face in the neutral plane
        let on = pull * base + across.unit() * ((old.height - up * base) / across.len());
        Ok(Level {
            normal,
            height: normal.dot(on),
        })
    }
}

impl Solid {
    /// Tilts faces for a mold, around the line where each of them meets the neutral plane
    ///
    /// The normal of `neutral` is the direction in which the mold opens. A positive angle in
    /// degrees makes the part narrower in that direction. Round faces turn into cones, and the
    /// faces keep their numbers and names. Faces square to the direction cannot tilt and are
    /// refused with [`BadEdge`](OffsetError::BadEdge). Fails with `BadAngle` for no angle or one
    /// that lays a face flat, and with [`TooLarge`](OffsetError::TooLarge) where a face would
    /// vanish
    pub fn draft(
        &self,
        faces: &ChosenFaces,
        neutral: Plane,
        degrees: f64,
    ) -> Result<Self, OffsetError> {
        let is_usable = degrees.abs() < 90.0 && degrees != 0.0;
        if !is_usable {
            return Err(OffsetError::Shape(BadAngle.into()));
        }
        let mold = Mold {
            neutral,
            angle: degrees * PI / 180.0,
        };
        let mut levels: Table<Triangle, Level> =
            self.triangles().map(|t| Level::of(self, t)).collect();
        for &t in faces.triangles_on(self)? {
            levels[t] = mold.tilted(levels[t])?;
        }
        self.on_levels(&levels)
    }
}
