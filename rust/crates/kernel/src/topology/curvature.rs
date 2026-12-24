//! How strongly faces bend

use super::{Face, Topology};
use crate::inspect_error::{InspectError, InspectErrorKind::UnknownCurve};
use crate::surface::Surface;
use crate::trig::sin_cos_degrees;
use crate::vector::V3;

/// How strongly a face bends at a point, in 1/mm. Both are 0 on a flat face
///
/// A bend toward the material, as on a ball or a pin, is positive. In the wall of a hole it is
/// negative
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curvature {
    /// Along the direction that bends the most, whichever way
    pub most: f64,
    /// At a right angle to that
    pub least: f64,
}

impl Curvature {
    /// The mean of both bends
    pub fn mean(self) -> f64 {
        (self.most + self.least) / 2.0
    }

    /// The product of both bends. It is 0 for every face that could be unrolled flat
    pub fn gaussian(self) -> f64 {
        self.most * self.least
    }
}

impl Topology<'_> {
    /// How strongly a face bends at its point closest to `p`
    ///
    /// It comes from the surface that the facets follow, so it needs a flat face, a cylinder, a
    /// cone, a ball or a ring. Any other face fails with `UnknownCurve`, and so does the tip of a
    /// cone
    pub fn curvature_at(&self, f: &Face, p: V3) -> Result<Curvature, InspectError> {
        let at = self.nearest_on(f, p)?;
        let unknown = || UnknownCurve.at(at);
        let bend = |radius: f64, hollow: bool| if hollow { -1.0 / radius } else { 1.0 / radius };
        let (most, least) = match f.surface() {
            Surface::Flat { .. } => (0.0, 0.0),
            Surface::Cylinder { radius, hollow, .. } => (bend(radius, hollow), 0.0),
            Surface::Sphere { radius, hollow, .. } => (bend(radius, hollow), bend(radius, hollow)),
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let along = (at - axis.through).dot(axis.direction.vector());
                if along <= 1e-6 {
                    return Err(unknown());
                }
                // the bend across the cone is that of a circle at a right angle to its side
                let (sin, cos) = sin_cos_degrees(degrees);
                (bend(along * sin / cos / cos, hollow), 0.0)
            }
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                // around the axis it bends by how far the tube faces away from the axis here
                let away = axis.away(at);
                let out = (at - axis.through) - away.unit() * ring_radius;
                if away.len() <= 1e-6 || out.len() <= 1e-6 {
                    return Err(unknown());
                }
                let way = if hollow { -1.0 } else { 1.0 };
                let around = out.unit().dot(away.unit()) / away.len() * way;
                let across = bend(tube_radius, hollow);
                if around.abs() > across.abs() {
                    (around, across)
                } else {
                    (across, around)
                }
            }
            Surface::Turned { .. } | Surface::Free | Surface::Unknown { .. } => {
                return Err(unknown());
            }
        };
        Ok(Curvature { most, least })
    }
}
