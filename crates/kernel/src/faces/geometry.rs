//! Authoritative surface geometry owned by each modeling face

use std::collections::HashMap;
use std::sync::Arc;

use crate::affine::Affine;
use crate::error::ShapeError;
use crate::surface::Surface;
use crate::trimmed::{EdgeCurve, SurfaceSpline};

/// How closely a smooth spline patch represents its defining mathematical surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SurfaceAccuracy {
    /// Exact mathematical representation of the defining surface
    Exact,
    /// Controlled approximation with a verified upper geometric deviation bound in mm
    Approximate {
        /// Maximum deviation from the defining surface, in mm
        max_error: f64,
    },
}

impl SurfaceAccuracy {
    /// Upper deviation bound in mm (`0.0` for exact surfaces)
    pub fn max_error(self) -> f64 {
        match self {
            Self::Exact => 0.0,
            Self::Approximate { max_error } => max_error,
        }
    }

    /// Scales the error bound under an affine map
    pub(crate) fn scaled(self, stretch: f64) -> Self {
        match self {
            Self::Exact => Self::Exact,
            Self::Approximate { max_error } => Self::Approximate {
                max_error: max_error * stretch,
            },
        }
    }
}

/// One smooth B-spline surface patch with its material orientation, verified accuracy, and
/// generating boundary curves
#[derive(Clone, Debug, PartialEq)]
pub struct SmoothPatch {
    /// Underlying B-spline or rational NURBS surface (shared across faces that form one smooth sheet)
    pub spline: Arc<SurfaceSpline>,
    /// Whether the surface normal `(dS/du) x (dS/dv)` points out of the solid
    pub outward: bool,
    /// Geometric accuracy relative to the defining mathematical surface
    pub accuracy: SurfaceAccuracy,
    /// Known boundary curves generated alongside this patch (empty if none were retained)
    pub boundaries: Arc<[EdgeCurve]>,
}

impl SmoothPatch {
    /// Creates a smooth patch without retained boundary curves
    pub fn new(spline: Arc<SurfaceSpline>, outward: bool, accuracy: SurfaceAccuracy) -> Self {
        Self {
            spline,
            outward,
            accuracy,
            boundaries: Arc::from([]),
        }
    }

    /// Creates a smooth patch and retains all clamped isoparametric boundary curves of `spline`
    pub fn from_spline(
        spline: Arc<SurfaceSpline>,
        outward: bool,
        accuracy: SurfaceAccuracy,
    ) -> Self {
        let boundaries: Vec<EdgeCurve> = spline
            .boundary_curves()
            .into_iter()
            .map(EdgeCurve::Spline)
            .collect();
        Self {
            spline,
            outward,
            accuracy,
            boundaries: Arc::from(boundaries),
        }
    }

    /// Attaches known generating boundary curves to this patch
    pub fn with_boundaries(mut self, boundaries: Vec<EdgeCurve>) -> Self {
        self.boundaries = Arc::from(boundaries);
        self
    }

    /// Same patch with reversed material orientation
    pub(crate) fn flipped(&self) -> Self {
        Self {
            spline: Arc::clone(&self.spline),
            outward: !self.outward,
            accuracy: self.accuracy,
            boundaries: Arc::clone(&self.boundaries),
        }
    }

    /// Same patch transformed by `m`, deduplicating shared `Arc<SurfaceSpline>` allocations via
    /// `cache` so multi-face sheets keep shared patch identity after moves
    pub(crate) fn moved(
        &self,
        m: Affine,
        cache: &mut HashMap<*const SurfaceSpline, Arc<SurfaceSpline>>,
    ) -> Result<Self, ShapeError> {
        let key = Arc::as_ptr(&self.spline);
        let spline = if let Some(existing) = cache.get(&key) {
            Arc::clone(existing)
        } else {
            let moved = Arc::new(self.spline.moved(m)?);
            cache.insert(key, Arc::clone(&moved));
            moved
        };
        let mut boundaries = Vec::with_capacity(self.boundaries.len());
        for curve in self.boundaries.iter() {
            if let Some(moved) = curve.moved_if_exact(m)? {
                boundaries.push(moved);
            }
        }
        Ok(Self {
            spline,
            outward: self.outward ^ m.mirrors(),
            accuracy: self.accuracy.scaled(m.most_stretch()),
            boundaries: Arc::from(boundaries),
        })
    }
}

/// Authoritative geometry of a single modeling face
///
/// Every face owns either a plain analytic/flat/free/unknown [`Surface`] or a [`SmoothPatch`] —
/// never both — making conflicting or stale dual surface records unrepresentable
#[derive(Clone, Debug, PartialEq)]
pub enum FaceGeometry {
    /// Analytic quadric, flat plane, turned curve, free, or unknown mesh surface
    Plain(Surface),
    /// Smooth B-spline or rational NURBS patch
    Spline(Box<SmoothPatch>),
}

impl FaceGeometry {
    /// Plain surface classification (`Surface::Free` for spline patches)
    pub fn surface(&self) -> Surface {
        match self {
            Self::Plain(s) => *s,
            Self::Spline(_) => Surface::Free,
        }
    }

    /// Smooth patch if this face carries one
    pub fn smooth_patch(&self) -> Option<&SmoothPatch> {
        match self {
            Self::Plain(_) => None,
            Self::Spline(patch) => Some(patch),
        }
    }

    /// Mutable smooth patch if this face carries one
    pub(crate) fn smooth_patch_mut(&mut self) -> Option<&mut SmoothPatch> {
        match self {
            Self::Plain(_) => None,
            Self::Spline(patch) => Some(patch),
        }
    }

    /// Same geometry with material side reversed
    pub(crate) fn flipped(&self) -> Self {
        match self {
            Self::Plain(s) => Self::Plain(s.flipped()),
            Self::Spline(patch) => Self::Spline(Box::new(patch.flipped())),
        }
    }

    /// Same geometry transformed by `m`
    pub(crate) fn moved(
        &self,
        m: Affine,
        cache: &mut HashMap<*const SurfaceSpline, Arc<SurfaceSpline>>,
    ) -> Result<Self, ShapeError> {
        Ok(match self {
            Self::Plain(s) => Self::Plain(s.moved(m)),
            Self::Spline(patch) => Self::Spline(Box::new(patch.moved(m, cache)?)),
        })
    }
}

impl From<Surface> for FaceGeometry {
    fn from(surface: Surface) -> Self {
        Self::Plain(surface)
    }
}
