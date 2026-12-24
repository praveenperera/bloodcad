//! Every way to continue a path besides plain lines and the simple arcs

use super::{Path, in_reach, turned, unit};
use crate::curve::{Curve, blend};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, OutOfReach, StraightArc, TooFine},
};
use crate::tolerance::{JOIN, REACH};
use crate::trig::{atan2, sin_cos_degrees};
use crate::vector::{V2, v2};

/// The direction at an angle in degrees, counterclockwise from x, with length one
pub fn toward(degrees: f64) -> V2 {
    let (s, c) = sin_cos_degrees(degrees);
    v2(c, s)
}

/// Which of the four arcs of an ellipse through two points to draw
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EllipseOptions {
    /// Turn of the ellipse in degrees
    pub rotation: f64,
    /// The arc of more than half the ellipse
    pub long: bool,
    /// Counterclockwise instead of clockwise
    pub counterclockwise: bool,
}

/// How a smooth curve arrives
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrival {
    /// In this direction
    Along(V2),
    /// Opposite to the direction in which it left
    Symmetric,
}

/// The ends of a smooth curve. Larger factors keep to the end directions for longer
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmoothOptions {
    /// The direction in which it leaves. By default that of the last curve
    pub leave: Option<V2>,
    /// The direction in which it arrives
    pub arrive: Arrival,
    /// How long it keeps to the first direction
    pub leave_factor: f64,
    /// How early it turns to the last direction
    pub arrive_factor: f64,
}

impl Default for SmoothOptions {
    fn default() -> Self {
        Self {
            leave: None,
            arrive: Arrival::Along(v2(1.0, 0.0)),
            leave_factor: 1.0,
            arrive_factor: 1.0,
        }
    }
}

impl Path {
    /// Where the pen is
    pub fn place(&self) -> V2 {
        self.last
    }

    /// Where the path began
    pub fn first_place(&self) -> V2 {
        self.first
    }

    /// The curves so far
    pub fn curves(&self) -> &[Curve] {
        &self.curves
    }

    /// Unit direction in which the last curve arrived, or +x before the first curve
    pub fn heading(&self) -> V2 {
        self.curves.last().map_or(v2(1.0, 0.0), |c| c.heading(1.0))
    }

    /// The angle of `heading` in degrees, above -180 and up to 180
    pub fn pen_angle(&self) -> f64 {
        let h = self.heading();
        super::degrees(atan2(h.y, h.x))
    }

    /// Straight line by a distance
    pub fn line(&mut self, dx: f64, dy: f64) -> Result<&mut Self, ShapeError> {
        self.line_to(self.last + v2(dx, dy))
    }

    /// Straight line to the point at a distance and angle from the origin, not from the pen
    pub fn polar_line_to(&mut self, radius: f64, degrees: f64) -> Result<&mut Self, ShapeError> {
        self.line_to(toward(degrees) * radius)
    }

    /// Straight line from the pen by a distance at an angle
    pub fn polar_line(&mut self, distance: f64, degrees: f64) -> Result<&mut Self, ShapeError> {
        self.line_to(self.last + toward(degrees) * distance)
    }

    /// Straight line that carries on in the direction of the last curve
    pub fn tangent_line(&mut self, distance: f64) -> Result<&mut Self, ShapeError> {
        let has_way = !self.curves.is_empty() && distance > JOIN;
        if !has_way {
            return Err(Degenerate.in_sketch(self.last));
        }
        self.line_to(self.last + self.heading() * distance)
    }

    /// Circular arc whose middle is `sagitta` away from the straight way, to the left when positive
    pub fn sagitta_arc_to(&mut self, to: V2, sagitta: f64) -> Result<&mut Self, ShapeError> {
        let is_in_reach = to.is_in_reach() && sagitta.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        let chord = to - self.last;
        if chord.len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        if sagitta.abs() <= 1e-9 * chord.len() {
            return Err(StraightArc.in_sketch(to));
        }
        let middle = self.last + chord * 0.5 + chord.left() * (sagitta / chord.len());
        self.arc_through(middle, to)
    }

    /// Circular arc by its bulge as DXF files give it: the tangent of a quarter of its angle
    ///
    /// Positive runs counterclockwise, so the arc lies right of the straight way. 1 is half a
    /// circle and 0 a straight line
    pub fn bulge_arc_to(&mut self, to: V2, bulge: f64) -> Result<&mut Self, ShapeError> {
        if bulge == 0.0 {
            return self.line_to(to);
        }
        self.sagitta_arc_to(to, -bulge * (to - self.last).len() / 2.0)
    }

    /// Part of an ellipse with the given half axes, as an SVG path describes it
    ///
    /// Both half axes grow by the same factor when they are too short to reach
    pub fn ellipse_to(
        &mut self,
        to: V2,
        rx: f64,
        ry: f64,
        options: EllipseOptions,
    ) -> Result<&mut Self, ShapeError> {
        let is_in_reach =
            to.is_in_reach() && v2(rx, ry).is_in_reach() && options.rotation.abs() <= REACH;
        if !is_in_reach {
            return Err(OutOfReach.into());
        }
        let way = to - self.last;
        if rx <= JOIN || ry <= JOIN || way.len() <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        let (s, c) = sin_cos_degrees(options.rotation);
        // where the ellipse is the unit circle
        let half = v2((way.x * c + way.y * s) / rx, (way.y * c - way.x * s) / ry) * 0.5;
        let grow = half.len().max(1.0);
        let h = half * (1.0 / grow);
        let away = (1.0 - h.dot(h)).max(0.0).sqrt();
        // the shorter counterclockwise arc has its center on the left
        let side = if options.long == options.counterclockwise {
            -away
        } else {
            away
        };
        let center = h + h.left() * (side / h.len());
        let a = v2(0.0, 0.0) - center;
        let b = h * 2.0 - center;
        let sweep = turned(atan2(a.cross(b), a.dot(b)), options.counterclockwise);
        let u = v2(c, s) * (rx * grow);
        let v = v2(-s, c) * (ry * grow);
        let (u, v) = (in_reach(u)?, in_reach(v)?);
        let from = self.last;
        Ok(self.follow(Curve::Arc {
            from,
            to,
            center: from + u * center.x + v * center.y,
            u,
            v,
            start: atan2(a.y, a.x),
            sweep,
        }))
    }

    /// Half an ellipse whose one axis is the straight way to `to`. `radius` is the half axis across
    /// it
    pub fn half_ellipse_to(
        &mut self,
        to: V2,
        radius: f64,
        counterclockwise: bool,
    ) -> Result<&mut Self, ShapeError> {
        let way = in_reach(to - self.last)?;
        let rotation = super::degrees(atan2(way.y, way.x));
        self.ellipse_to(
            to,
            way.len() / 2.0,
            radius,
            EllipseOptions {
                rotation,
                long: true,
                counterclockwise,
            },
        )
    }

    /// Bezier curve with two control points
    pub fn cubic_to(&mut self, a: V2, b: V2, to: V2) -> Result<&mut Self, ShapeError> {
        let (a, b, to) = (in_reach(a)?, in_reach(b)?, in_reach(to)?);
        let from = self.last;
        if (a - from).len() + (b - from).len() + (to - from).len() <= 3.0 * JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        Ok(self.follow(Curve::Bezier { from, a, b, to }))
    }

    /// Bezier curve with one control point
    pub fn quadratic_to(&mut self, control: V2, to: V2) -> Result<&mut Self, ShapeError> {
        self.cubic_to(
            blend(self.last, control, 2.0 / 3.0),
            blend(to, control, 2.0 / 3.0),
            to,
        )
    }

    /// Bezier curve with any number of control points
    ///
    /// With three or more it becomes a chain of cubic pieces that stays within 0.00001 mm of the
    /// curve
    pub fn bezier_to(&mut self, controls: &[V2], to: V2) -> Result<&mut Self, ShapeError> {
        match *controls {
            [] => return self.line_to(to),
            [control] => return self.quadratic_to(control, to),
            [a, b] => return self.cubic_to(a, b, to),
            _ => {}
        }
        let mut poles = vec![self.last];
        poles.extend(controls);
        poles.push(to);
        for &p in &poles {
            in_reach(p)?;
        }
        let mut count = 1u32;
        while count <= 1024 {
            let h = 1.0 / f64::from(count);
            let mut pieces = Vec::new();
            let mut worst = 0f64;
            let (mut from, mut leave) = pole(&poles, 0.0);
            for i in 1..=count {
                let (at, arrive) = if i == count {
                    (to, pole(&poles, 1.0).1)
                } else {
                    pole(&poles, f64::from(i) * h)
                };
                let c = Curve::Bezier {
                    from,
                    a: from + leave * (h / 3.0),
                    b: at - arrive * (h / 3.0),
                    to: at,
                };
                for k in [0.25, 0.5, 0.75] {
                    worst = worst.max((c.at(k) - pole(&poles, (f64::from(i - 1) + k) * h).0).len());
                }
                pieces.push(c);
                from = at;
                leave = arrive;
            }
            if worst <= 1e-5 {
                for c in pieces {
                    self.follow(c);
                }
                return Ok(self);
            }
            count *= 2;
        }
        Err(TooFine.in_sketch(to))
    }

    /// Smooth curve that leaves in the direction of the last curve and arrives in a chosen one
    pub fn smooth_to(&mut self, to: V2, options: SmoothOptions) -> Result<&mut Self, ShapeError> {
        let to = in_reach(to)?;
        let reach = (to - self.last).len() / 4.0;
        if reach <= JOIN {
            return Err(Degenerate.in_sketch(to));
        }
        let leave = unit(options.leave.unwrap_or_else(|| self.heading()))?;
        let arrive = match options.arrive {
            Arrival::Along(d) => unit(d)?,
            Arrival::Symmetric => leave * -1.0,
        };
        let a = self.last + leave * (reach * options.leave_factor);
        self.cubic_to(a, to - arrive * (reach * options.arrive_factor), to)
    }
}

/// Point and derivative of a Bezier curve of any degree
fn pole(poles: &[V2], t: f64) -> (V2, V2) {
    let mut row = poles.to_vec();
    while row.len() > 2 {
        row = row.windows(2).map(|w| blend(w[0], w[1], t)).collect();
    }
    (
        blend(row[0], row[1], t),
        (row[1] - row[0]) * (poles.len() - 1) as f64,
    )
}
