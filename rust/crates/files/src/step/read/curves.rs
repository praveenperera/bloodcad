//! The curves of edges

use bloodcad_kernel::{EdgeCurve, REACH, V3};

use super::book::{Id, Record};
use super::drawing::{Drawing, MOST_STEPS, Unread};
use super::frame::Frame;
use super::scan::Value;
use crate::error::{
    ImportError,
    ImportErrorKind::{BadNumber, BadSyntax, Cycle},
};

/// More degrees than this are no place on a round curve that anybody means
const MOST_DEGREES: f64 = 1e6;

impl Drawing<'_> {
    pub(super) fn curve(&mut self, id: Id) -> Result<EdgeCurve, Unread> {
        self.curve_in(id, 0)
    }

    fn curve_in(&mut self, id: Id, depth: usize) -> Result<EdgeCurve, Unread> {
        if depth > MOST_STEPS {
            return Err(self.book.fault(id, Cycle).into());
        }
        let words = self.book.records(id)?;
        let [r] = &words[..] else {
            return self.spline_curve(&words);
        };
        Ok(match r.word() {
            "LINE" => {
                // the corners tell where it runs, but a damaged record is a damaged body
                self.book.point(r.id(1)?, self.units.scale)?;
                self.book.vector(r.id(2)?)?;
                EdgeCurve::Line
            }
            "CIRCLE" => {
                let (f, radius) = (self.frame_of(r)?, self.size(r, 2)?);
                EdgeCurve::Ellipse {
                    center: f.at,
                    x: f.x * radius,
                    y: f.y * radius,
                }
            }
            "ELLIPSE" => {
                let f = self.frame_of(r)?;
                EdgeCurve::Ellipse {
                    center: f.at,
                    x: f.x * self.size(r, 2)?,
                    y: f.y * self.size(r, 3)?,
                }
            }
            "HYPERBOLA" => {
                let f = self.frame_of(r)?;
                EdgeCurve::Hyperbola {
                    center: f.at,
                    x: f.x * self.size(r, 2)?,
                    y: f.y * self.size(r, 3)?,
                }
            }
            "PARABOLA" => {
                let (f, focus) = (self.frame_of(r)?, self.size(r, 2)?);
                EdgeCurve::Parabola {
                    tip: f.at,
                    x: f.x * focus,
                    y: f.y * (2.0 * focus),
                }
            }
            "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => {
                self.curve_in(r.id(1)?, depth + 1)?
            }
            "TRIMMED_CURVE" => {
                trim(r, 2)?;
                trim(r, 3)?;
                if !r.is_true(4)? {
                    let kind = "trimmed curve that runs backward";
                    return Err(Unread::Strange(kind.into()));
                }
                self.curve_in(r.id(1)?, depth + 1)?
            }
            "POLYLINE" => self.polyline(r)?,
            _ => self.spline_curve(&words)?,
        })
    }

    pub(super) fn frame_of(&self, r: &Record<'_>) -> Result<Frame, ImportError> {
        self.book.frame(r.id(1)?, self.units.scale)
    }

    /// A length above zero, in millimeters
    pub(super) fn size(&self, r: &Record<'_>, i: usize) -> Result<f64, ImportError> {
        let size = r.real(i)? * self.units.scale;
        if size > 0.0 && size <= REACH {
            Ok(size)
        } else {
            Err(r.fault(BadNumber))
        }
    }

    /// Where a curve that the file cuts off starts and ends, if it says so
    ///
    /// Numbers along a spline count from where its knots start, so there only places tell
    pub(super) fn cut_ends(
        &self,
        id: Id,
        curve: &EdgeCurve,
    ) -> Result<Option<[V3; 2]>, ImportError> {
        if self.book.word(id) != "TRIMMED_CURVE" {
            return Ok(None);
        }
        let r = self.book.record(id)?;
        let (from, to) = (self.cut_end(&r, 2, curve)?, self.cut_end(&r, 3, curve)?);
        Ok(from.zip(to).map(<[V3; 2]>::from))
    }

    fn cut_end(
        &self,
        r: &Record<'_>,
        i: usize,
        curve: &EdgeCurve,
    ) -> Result<Option<V3>, ImportError> {
        let mut found = None;
        for v in trim(r, i)? {
            if let Value::Link(number) = v {
                let point = r.resolved(*number)?;
                found = Some(self.book.point(point, self.units.scale)?);
            } else if let (Some(t), EdgeCurve::Ellipse { center, x, y }) = (v.real(), curve) {
                let degrees = t * self.units.angle;
                if degrees.abs() <= MOST_DEGREES {
                    let (sin, cos) = bloodcad_kernel::trig::sin_cos_degrees(degrees);
                    // a number is more exact than a place that was rounded
                    return Ok(Some(*center + *x * cos + *y * sin));
                }
            }
        }
        Ok(found)
    }
}

/// One end of a curve that is cut off, as a number along it, a place, or both
fn trim<'r, 'b>(r: &'r Record<'b>, i: usize) -> Result<&'r [Value<'b>], ImportError> {
    let row = r.list(i)?;
    let is_end = |v: &Value<'_>| matches!(v, Value::Link(_)) || v.real().is_some();
    if matches!(row.len(), 1 | 2) && row.iter().all(is_end) {
        Ok(row)
    } else {
        Err(r.fault(BadSyntax))
    }
}
