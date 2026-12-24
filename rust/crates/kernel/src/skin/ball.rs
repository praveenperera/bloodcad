//! Drawings on a ball, where no sheet fits

use std::f64::consts::PI;

use super::turned::{CurveSpot, Turned, bends_of, turned_line};
use super::{LEAST_RADIUS, SkinError, SkinErrorKind, Span};
use crate::affine::Affine2;
use crate::curve::Curve;
use crate::gap::point_triangle_gap2;
use crate::plane::Direction;
use crate::surface::Surface;
use crate::trig::{asin, atan2, sin_cos};
use crate::vector::{V2, V3, v2};

/// The surface of a ball with a drawing on it. Each point keeps its distance and its direction from
/// the place
///
/// `side` is 1 for a ball and -1 for a hollow
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Ball {
    pub(crate) center: V3,
    /// From the center to the place
    pub(crate) out: V3,
    /// The axes of the drawing at the place
    pub(crate) right: V3,
    pub(crate) up: V3,
    /// The upright direction that was asked for
    pub(crate) axis: Direction,
    pub(crate) radius: f64,
    pub(crate) side: f64,
}

/// A point of the drawing closer than this to the place lies on it
const ON_PLACE: f64 = 1e-12;

impl Ball {
    pub(super) fn new(
        center: V3,
        radius: f64,
        hollow: bool,
        at: V3,
        up: Direction,
    ) -> Result<Self, SkinError> {
        let away = at - center;
        let is_off_center = away.len() > LEAST_RADIUS;
        if !is_off_center {
            return Err(SkinErrorKind::NoDirection.at(at));
        }
        let out = away.unit();
        let level = up.vector() - out * up.vector().dot(out);
        let has_way_up = level.len() > 1e-6;
        if !has_way_up {
            return Err(SkinErrorKind::NoDirection.at(at));
        }
        let side = if hollow { -1.0 } else { 1.0 };
        let along = level.unit();
        Ok(Self {
            center,
            out,
            right: along.cross(out) * side,
            up: along,
            axis: up,
            radius,
            side,
        })
    }

    /// The direction from the center to a point of the drawing
    pub(crate) fn direction(&self, p: V2) -> V3 {
        let far = p.len();
        if far < ON_PLACE {
            return self.out;
        }
        let (s, c) = sin_cos(far / self.radius);
        self.out * c + (self.right * p.x + self.up * p.y) * (s / far)
    }

    /// The place in space of a point of the drawing at a height over the surface
    pub(crate) fn over(&self, p: V2, height: f64) -> V3 {
        self.center + self.direction(p) * (self.radius + self.side * height)
    }

    /// The point of the drawing right below a place in space
    pub(crate) fn drawn(&self, p: V3) -> V2 {
        let way = p - self.center;
        let flat = v2(way.dot(self.right), way.dot(self.up));
        let far = flat.len();
        if far < ON_PLACE {
            return flat;
        }
        flat * (atan2(far, way.dot(self.out)) * self.radius / far)
    }

    pub(crate) fn height_of(&self, p: V3) -> f64 {
        self.side * ((p - self.center).len() - self.radius)
    }

    /// How far a triangle lies from the surface at most, at its corners or at its place next to the
    /// center
    pub(super) fn sag(&self, t: [V3; 3]) -> f64 {
        let off = (self.radius - point_triangle_gap2(self.center, t).sqrt()).abs();
        t.iter()
            .fold(off, |off, &p| off.max(self.height_of(p).abs()))
    }

    /// The ball as a half circle around the axis that is upright at the place
    pub(crate) fn turned(&self) -> Result<Turned, SkinError> {
        let axis = self.axis.vector();
        let place = axis.dot(self.out);
        let away = self.out - axis * place;
        let is_off_axis = away.len() * self.radius > LEAST_RADIUS;
        if !is_off_axis {
            return Err(SkinErrorKind::NoDirection.at(self.center + self.out * self.radius));
        }
        let half = Curve::Arc {
            from: v2(0.0, -self.radius),
            to: v2(0.0, self.radius),
            center: v2(0.0, 0.0),
            u: v2(self.radius, 0.0),
            v: v2(0.0, self.radius),
            start: -PI / 2.0,
            sweep: PI,
        };
        let line = turned_line(
            if self.side > 0.0 {
                half
            } else {
                half.reversed()
            },
            0.0,
        );
        // the way along the curve from its start to the place
        let start = self.radius * (PI / 2.0 + self.side * asin(place.clamp(-1.0, 1.0)));
        let own = Span {
            low: line[0].s - start,
            high: line[line.len() - 1].s - start,
        };
        let out = away.unit();
        Ok(Turned {
            through: self.center,
            out,
            around: axis.cross(out),
            up: axis,
            radius: self.radius * away.len(),
            bends: bends_of(&line),
            line: line
                .iter()
                .map(|p| CurveSpot {
                    s: p.s - start,
                    ..*p
                })
                .collect(),
            own,
            lap: None,
            surface: Surface::Sphere {
                center: self.center,
                radius: self.radius,
                hollow: self.side < 0.0,
            },
            turn: Affine2 {
                x: v2(self.side, 0.0),
                y: v2(0.0, self.side),
                origin: v2(0.0, 0.0),
            },
        })
    }
}
