//! What an entity draws

use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine2, ChainPen, SPECK, ShapeError, V2,
    trig::{atan, sin_cos, sin_cos_degrees},
    v2, v3,
};

use super::entities::Entity;
use super::spline::spline;
use crate::error::{ImportError, ImportErrorKind};
use crate::outline::check_curves;

/// The kinds of entities that draw something
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Line,
    Circle,
    Arc,
    Ellipse,
    LightPolyline,
    /// A list of points that come as entities of their own
    Polyline,
    Spline,
    Other,
}

/// The curves of an entity with their height in mm
pub(super) type Drawn = (ChainPen, f64);

/// A point of a polyline, with the bend up to the next one
#[derive(Clone, Copy, Debug)]
struct Stop {
    at: V2,
    /// The tangent of a quarter of the turn to the next point, above zero for a left turn
    bulge: f64,
}

/// Takes the points of an entity to millimeters. Seen from below, the x axis points the other way
pub(super) fn placed(scale: f64, is_flipped: bool) -> Affine2 {
    Affine2::scale(if is_flipped { -scale } else { scale }, scale)
}

/// Whether two heights of the file are the same, apart from rounding
pub(super) fn is_level(a: f64, b: f64, scale: f64) -> bool {
    (a - b).abs() * scale <= SPECK
}

impl Entity<'_> {
    fn point(self, x: u32) -> Result<V2, ImportError> {
        Ok(v2(self.number(x)?, self.number(x + 10)?))
    }

    /// The same error with the place of this entity
    pub(super) fn refuses(self) -> impl Fn(ShapeError) -> ImportError {
        move |e| self.fault(e.into())
    }

    /// Whether the plane of the entity is seen from below. Its x axis then points the other way
    fn is_flipped(self) -> Result<bool, ImportError> {
        let n = v3(
            self.number_or(210, 0.0)?,
            self.number_or(220, 0.0)?,
            self.number_or(230, 1.0)?,
        )
        .unit();
        if n.x.abs() > 1e-9 || n.y.abs() > 1e-9 || n.z == 0.0 {
            return Err(self.fault(ImportErrorKind::Unsupported));
        }
        Ok(n.z < 0.0)
    }
}

impl Kind {
    pub(super) fn of(name: &[u8]) -> Self {
        match name {
            b"LINE" => Self::Line,
            b"CIRCLE" => Self::Circle,
            b"ARC" => Self::Arc,
            b"ELLIPSE" => Self::Ellipse,
            b"LWPOLYLINE" => Self::LightPolyline,
            b"POLYLINE" => Self::Polyline,
            b"SPLINE" => Self::Spline,
            _ => Self::Other,
        }
    }

    /// The curves of an entity, or nothing for one that the reader skips
    pub(super) fn draw(
        self,
        e: Entity<'_>,
        points: &[Entity<'_>],
        scale: f64,
    ) -> Result<Option<Drawn>, ImportError> {
        Ok(Some(match self {
            Self::Line => line(e, scale)?,
            Self::Circle => round(e, 0.0, 360.0, scale)?,
            Self::Arc => {
                let start = e.number(50)?;
                // an arc runs counterclockwise, so the end may have the smaller angle
                let sweep = (e.number(51)? - start).rem_euclid(360.0);
                round(e, start, if sweep == 0.0 { 360.0 } else { sweep }, scale)?
            }
            Self::Ellipse => ellipse(e, scale)?,
            Self::LightPolyline => light_polyline(e, scale)?,
            Self::Polyline => return polyline(e, points, scale),
            Self::Spline => spline(e, scale)?,
            Self::Other => return Ok(None),
        }))
    }
}

fn line(e: Entity<'_>, scale: f64) -> Result<Drawn, ImportError> {
    let (from, to) = (e.point(10)?, e.point(11)?);
    let z = e.number_or(30, 0.0)?;
    if !is_level(z, e.number_or(31, 0.0)?, scale) {
        return Err(e.fault(ImportErrorKind::Unsupported));
    }
    let mut pen = ChainPen::new(placed(scale, false), from).map_err(e.refuses())?;
    pen.line_to(to).map_err(e.refuses())?;
    Ok((pen, z * scale))
}

/// A circle or a part of one, with angles in degrees
fn round(e: Entity<'_>, start: f64, sweep: f64, scale: f64) -> Result<Drawn, ImportError> {
    let is_flipped = e.is_flipped()?;
    let c = e.point(10)?;
    let r = e.number(40)?;
    if r <= 0.0 {
        return Err(e.fault(ImportErrorKind::BadNumber));
    }
    let on = |degrees: f64| {
        let (s, k) = sin_cos_degrees(degrees);
        c + v2(r * k, r * s)
    };
    let radians = PI / 180.0;
    let place = placed(scale, is_flipped);
    let mut pen = ChainPen::new(place, on(start)).map_err(e.refuses())?;
    let axes = [v2(r, 0.0), v2(0.0, r)];
    let (from, turn) = (start * radians, sweep * radians);
    pen.arc_to(on(start + sweep), c, axes, from, turn)
        .map_err(e.refuses())?;
    let z = e.number_or(30, 0.0)? * scale;
    Ok((pen, if is_flipped { -z } else { z }))
}

fn ellipse(e: Entity<'_>, scale: f64) -> Result<Drawn, ImportError> {
    // unlike a circle, an ellipse has its center and axis in the world
    let is_flipped = e.is_flipped()?;
    let (c, u) = (e.point(10)?, e.point(11)?);
    if !is_level(0.0, e.number_or(31, 0.0)?, scale) {
        return Err(e.fault(ImportErrorKind::Unsupported));
    }
    let ratio = e.number(40)?;
    if ratio <= 0.0 || ratio > 1.0 || u.len() <= 0.0 {
        return Err(e.fault(ImportErrorKind::BadNumber));
    }
    let v = u.left() * if is_flipped { -ratio } else { ratio };
    let start = e.number_or(41, 0.0)?;
    let between = e.number_or(42, TAU)? - start;
    if !between.is_finite() {
        return Err(e.fault(ImportErrorKind::BadNumber));
    }
    let turn = between.rem_euclid(TAU);
    // both ends in one place mean the whole ellipse, also when the numbers were rounded
    let is_whole = !(1e-9..=TAU - 1e-6).contains(&turn);
    let sweep = if is_whole { TAU } else { turn };
    let on = |angle: f64| {
        let (s, k) = sin_cos(angle);
        c + u * k + v * s
    };
    let first = on(start);
    let last = if is_whole { first } else { on(start + sweep) };
    let mut pen = ChainPen::new(placed(scale, false), first).map_err(e.refuses())?;
    pen.arc_to(last, c, [u, v], start, sweep)
        .map_err(e.refuses())?;
    Ok((pen, e.number_or(30, 0.0)? * scale))
}

fn light_polyline(e: Entity<'_>, scale: f64) -> Result<Drawn, ImportError> {
    let is_flipped = e.is_flipped()?;
    let z = e.number_or(38, 0.0)? * scale;
    let mut stops: Vec<Stop> = Vec::new();
    for g in e.groups {
        match (g.code, stops.last_mut()) {
            (10, _) => stops.push(Stop {
                at: v2(g.number()?, 0.0),
                bulge: 0.0,
            }),
            (20, Some(last)) => last.at.y = g.number()?,
            (42, Some(last)) => last.bulge = g.number()?,
            (20 | 42, None) => return Err(g.fault(ImportErrorKind::BadSyntax)),
            _ => {}
        }
    }
    let is_closed = e.count(70)?.unwrap_or(0) % 2 == 1;
    let pen = bends(e, placed(scale, is_flipped), &stops, is_closed)?;
    Ok((pen, if is_flipped { -z } else { z }))
}

fn polyline(
    e: Entity<'_>,
    points: &[Entity<'_>],
    scale: f64,
) -> Result<Option<Drawn>, ImportError> {
    let flags = e.count(70)?.unwrap_or(0);
    // 16 and 64 mark grids and lists of faces
    if flags & 80 != 0 {
        return Ok(None);
    }
    let is_in_space = flags & 8 != 0;
    let is_flipped = !is_in_space && e.is_flipped()?;
    let mut z = e.number_or(30, 0.0)?;
    let mut stops: Vec<Stop> = Vec::new();
    for &p in points {
        // 16 marks a control point of a spline whose curve is there too
        if p.count(70)?.unwrap_or(0) & 16 != 0 {
            continue;
        }
        let height = p.number_or(30, 0.0)?;
        if is_in_space && stops.is_empty() {
            z = height;
        }
        if is_in_space && !is_level(z, height, scale) {
            return Err(p.fault(ImportErrorKind::Unsupported));
        }
        stops.push(Stop {
            at: p.point(10)?,
            bulge: if is_in_space {
                0.0
            } else {
                p.number_or(42, 0.0)?
            },
        });
    }
    let pen = bends(e, placed(scale, is_flipped), &stops, flags % 2 == 1)?;
    Ok(Some((pen, if is_flipped { -z } else { z } * scale)))
}

/// Lines and arcs from point to point
fn bends(
    e: Entity<'_>,
    place: Affine2,
    stops: &[Stop],
    is_closed: bool,
) -> Result<ChainPen, ImportError> {
    let first = stops.first().ok_or(e.fault(ImportErrorKind::BadSyntax))?;
    let mut pen = ChainPen::new(place, first.at).map_err(e.refuses())?;
    let rest = stops[1..].iter().chain(is_closed.then_some(first));
    for (stop, next) in stops.iter().zip(rest) {
        let (from, to, b) = (stop.at, next.at, stop.bulge);
        let d = to - from;
        // a flat arc is a line once its middle is less than a millionth of its length off
        if b.abs() < 2e-6 || d.len() == 0.0 {
            pen.line_to(to).map_err(e.refuses())?;
            continue;
        }
        let center = (from + to) * 0.5 + d.left() * ((1.0 - b * b) / (4.0 * b));
        let u = from - center;
        pen.arc_to(to, center, [u, u.left()], 0.0, 4.0 * atan(b))
            .map_err(e.refuses())?;
        // here and not at the end, since one bend may stand for many lines
        check_curves(pen.curve_count()).map_err(|kind| e.fault(kind))?;
    }
    Ok(pen)
}
