//! Points, directions and axes of a file

use feruscad_kernel::ShapeErrorKind::OutOfReach;
use feruscad_kernel::{Affine, Placement, V3, v3};

use super::book::{Book, Id, Record};
use super::units::Units;
use crate::error::{
    ImportError,
    ImportErrorKind::{BadNumber, BadSyntax, Shape},
};

const X: V3 = v3(1.0, 0.0, 0.0);
const Y: V3 = v3(0.0, 1.0, 0.0);
const Z: V3 = v3(0.0, 0.0, 1.0);

/// Shorter directions point nowhere
const NO_LENGTH: f64 = 1e-12;
/// Two directions of length one whose cross part is shorter than this run along each other
const ALONG: f64 = 1e-9;

/// Where an axis placement is, in millimeters, and its three directions at right angles
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub(super) at: V3,
    pub(super) x: V3,
    pub(super) y: V3,
    pub(super) z: V3,
}

impl Book<'_> {
    /// A point in millimeters
    pub(super) fn point(&self, id: Id, scale: f64) -> Result<V3, ImportError> {
        let p = self.triple(id, "CARTESIAN_POINT")? * scale;
        if p.is_in_reach() {
            Ok(p)
        } else {
            Err(self.fault(id, Shape(OutOfReach.into())))
        }
    }

    /// The three numbers of a point or a direction
    fn triple(&self, id: Id, word: &str) -> Result<V3, ImportError> {
        let r = self.record(id)?;
        if r.word() != word {
            return Err(r.fault(BadSyntax));
        }
        match r.reals(1)?[..] {
            [x, y, z] => Ok(v3(x, y, z)),
            _ => Err(r.fault(BadSyntax)),
        }
    }

    /// The place and the directions of an axis placement, where the file may leave out directions
    pub(super) fn frame(&self, id: Id, scale: f64) -> Result<Frame, ImportError> {
        let r = self.record(id)?;
        if r.word() != "AXIS2_PLACEMENT_3D" {
            return Err(r.fault(BadSyntax));
        }
        let at = self.point(r.id(1)?, scale)?;
        let z = self.way(&r, 2, Z)?;
        let x = self.way(&r, 3, X)?;
        let mut across = x - z * x.dot(z);
        // a direction along the axis says nothing, and the format then takes another one
        if across.len() < ALONG {
            let other = if z.x.abs() < 0.9 { X } else { Y };
            across = other - z * other.dot(z);
        }
        let x = across.unit();
        Ok(Frame {
            at,
            x,
            y: z.cross(x),
            z,
        })
    }

    /// The direction of length one that a value names, or `other` where the file has none
    pub(super) fn way(&self, r: &Record<'_>, i: usize, other: V3) -> Result<V3, ImportError> {
        if r.is_left_out(i) {
            return Ok(other);
        }
        self.direction(r, i)
    }

    fn direction(&self, r: &Record<'_>, i: usize) -> Result<V3, ImportError> {
        let v = self.triple(r.id(i)?, "DIRECTION")?;
        match v.len() {
            // divided by a length beyond all numbers it is nothing, and would pass for left out
            long if !long.is_finite() => Err(r.fault(BadNumber)),
            long if long > NO_LENGTH => Ok(v.unit()),
            _ => Err(r.fault(BadSyntax)),
        }
    }

    /// The direction and the length of a vector, which has to name both
    pub(super) fn vector(&self, id: Id) -> Result<(V3, f64), ImportError> {
        let r = self.record(id)?;
        if r.word() != "VECTOR" {
            return Err(r.fault(BadSyntax));
        }
        let length = r.real(2)?;
        if length < 0.0 {
            return Err(r.fault(BadNumber));
        }
        Ok((self.direction(&r, 1)?, length))
    }

    /// Where an axis placement puts things
    pub(super) fn placement(&self, id: Id, units: Units) -> Result<Placement, ImportError> {
        let Frame { at, x, y, z } = self.frame(id, units.scale)?;
        let map = Affine::from_columns(x, y, z, at).map_err(|e| self.fault(id, e.into()))?;
        Placement::new(map).map_err(|_| self.fault(id, BadSyntax))
    }

    /// The move of a transformation operator, or `None` when it stretches or mirrors
    pub(super) fn operator(
        &self,
        r: &Record<'_>,
        units: Units,
    ) -> Result<Option<Placement>, ImportError> {
        // some programs write more texts in front, so the places count from the end: two axes, the
        // origin, the scale, and the third axis
        let n = r.values().len();
        if n < 6 {
            return Err(r.fault(BadSyntax));
        }
        let at = self.point(r.id(n - 3)?, units.scale)?;
        let size = if r.is_left_out(n - 2) {
            1.0
        } else {
            r.real(n - 2)?
        };
        let z = self.way(r, n - 1, Z)?;
        // without a first axis the format takes x, or y when the third one runs along x
        let other = if z.x.abs() < 1.0 - 1e-12 { X } else { Y };
        let x = self.way(r, n - 5, other)?;
        let x = x - z * x.dot(z);
        let y = z.cross(x);
        let mirrors = self.way(r, n - 4, y)?.dot(y) <= 0.0;
        if x.len() < ALONG || (size - 1.0).abs() > 1e-9 || mirrors {
            return Ok(None);
        }
        let map = Affine::from_columns(x.unit(), y.unit(), z, at).map_err(|e| r.fault(e.into()))?;
        Ok(Placement::new(map).ok())
    }
}
