//! Rounds, bevels and dogbones in the corners of an outline

use std::f64::consts::TAU;

use super::tidy::tidy_curves;
use super::{Loop, Path, circle_arc, degrees, runs_on};
use crate::curve::{Curve, MEET};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{BadSize, CornerTooLarge, NoCorner},
};
use crate::profile::Profile;
use crate::tolerance::{JOIN, REACH, is_off};
use crate::trig::atan2;
use crate::vector::V2;

/// What replaces a corner
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerCut {
    /// An arc of this radius that touches both edges
    Round(f64),
    /// A straight edge between the points where an arc of this radius would touch
    Bevel(f64),
    /// An arc of this radius that bulges through the corner, so that a square corner fits inside
    Dogbone(f64),
}

impl CornerCut {
    /// The radius, also of a bevel, which ends where an arc would
    pub fn radius(self) -> f64 {
        match self {
            Self::Round(r) | Self::Bevel(r) | Self::Dogbone(r) => r,
        }
    }
}

/// A corner of an outline, for choosing some of them
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    /// Where it is
    pub at: V2,
    /// Change of direction in degrees. Positive corners point out of the material, also at holes
    pub turn: f64,
    /// Whether the corner belongs to a hole
    pub in_hole: bool,
}

/// Where a cut corner leaves the first curve and joins the second, and what lies between
struct Trim {
    s: f64,
    t: f64,
    bridge: Curve,
}

/// Finds the cut for the corner where `c` ends and `d` starts
fn cut_between(c: Curve, d: Curve, cut: CornerCut) -> Result<Trim, ShapeError> {
    let r = cut.radius();
    let corner = c.to_point();
    let is_good = r > MEET && r <= REACH;
    if !is_good {
        return Err(BadSize.in_sketch(corner));
    }
    let too_large = CornerTooLarge.in_sketch(corner);
    let into = c.heading(1.0);
    let out = d.heading(0.0);
    let turns_left = into.cross(out) > 0.0;
    if let CornerCut::Dogbone(_) = cut {
        // the center lies one radius away from the corner, halfway between the edges
        let way = out - into;
        let center = corner + way * (r / way.len());
        let u = corner - center;
        let ring = Curve::Arc {
            from: corner,
            to: corner,
            center,
            u,
            v: u.left(),
            start: 0.0,
            sweep: TAU,
        };
        let on_first = c
            .meeting(ring)
            .points
            .into_iter()
            .map(|m| m.s)
            .filter(|&s| s < 1.0 - 1e-9 && s > 0.0);
        let on_second = d
            .meeting(ring)
            .points
            .into_iter()
            .map(|m| m.s)
            .filter(|&t| t > 1e-9 && t < 1.0);
        let s = on_first.reduce(f64::max).ok_or(too_large)?;
        let t = on_second.reduce(f64::min).ok_or(too_large)?;
        return Ok(Trim {
            s,
            t,
            bridge: circle_arc(c.at(s), d.at(t), center, !turns_left),
        });
    }
    // the center is one radius away from both curves. Start at the corner and let the radius grow
    let side = if turns_left { 1.0 } else { -1.0 };
    let mut s = 1.0;
    let mut t = 0.0;
    const STEPS: u32 = 32;
    for i in 1..=STEPS {
        let k = side * r * f64::from(i) / f64::from(STEPS);
        for _ in 0..12 {
            let gap = c.raw(s) + c.heading(s).left() * k - d.raw(t) - d.heading(t).left() * k;
            let ds = c.velocity(s) * (1.0 - k * c.curvature(s));
            let dt = d.velocity(t) * (1.0 - k * d.curvature(t));
            let w = ds.cross(dt);
            // the radius reached the center of a bend, where no arc can touch
            if w.abs() <= 1e-12 * c.velocity(s).len() * d.velocity(t).len() {
                return Err(too_large);
            }
            let a = gap.cross(dt) / w;
            let b = gap.cross(ds) / w;
            s -= a;
            t -= b;
            let is_near = s > -1.0 && s < 2.0 && t > -1.0 && t < 2.0;
            if !is_near {
                return Err(too_large);
            }
            if a.abs() + b.abs() < 1e-15 {
                break;
            }
        }
        if 1.0 - k * c.curvature(s) <= 0.0 || 1.0 - k * d.curvature(t) <= 0.0 {
            return Err(too_large);
        }
        let on_curve = -1e-9..=1.0 + 1e-9;
        if !on_curve.contains(&s) || !on_curve.contains(&t) {
            return Err(too_large);
        }
    }
    let s = s.clamp(0.0, 1.0);
    let t = t.clamp(0.0, 1.0);
    let from = c.at(s);
    let to = d.at(t);
    let center = c.raw(s) + c.heading(s).left() * (side * r);
    let other = d.raw(t) + d.heading(t).left() * (side * r);
    if (center - other).len() > 1e-7 {
        return Err(too_large);
    }
    // the edges run on so smoothly that the cut would vanish
    if (from - to).len() <= MEET {
        return Err(NoCorner.in_sketch(corner));
    }
    let bridge = if let CornerCut::Round(_) = cut {
        let arc = circle_arc(from, to, center, !turns_left);
        arc.if_in_reach().ok_or(too_large)?
    } else {
        Curve::Line { from, to }
    };
    Ok(Trim { s, t, bridge })
}

impl Path {
    /// Replaces the corner between the last two curves
    ///
    /// Draw both edges first, then cut the corner between them. A radius of 0 leaves the corner as
    /// it is
    pub fn cut_corner(&mut self, cut: CornerCut) -> Result<&mut Self, ShapeError> {
        if is_off(cut.radius()) {
            return Ok(self);
        }
        let [.., c, d] = self.curves[..] else {
            return Err(NoCorner.in_sketch(self.last));
        };
        if runs_on(c.heading(1.0), d.heading(0.0)) {
            return Err(NoCorner.in_sketch(c.to_point()));
        }
        let trim = cut_between(c, d, cut)?;
        // what is left of an edge may be nothing
        self.curves.truncate(self.curves.len() - 2);
        if trim.s > 1e-9 {
            self.curves.push(c.piece(0.0, trim.s));
        } else if self.curves.is_empty() {
            self.first = trim.bridge.from_point();
        }
        self.curves.push(trim.bridge);
        if trim.t < 1.0 - 1e-9 {
            self.curves.push(d.piece(trim.t, 1.0));
        }
        self.last = self.curves[self.curves.len() - 1].to_point();
        Ok(self)
    }

    /// Closes the chain like `close` and replaces the corner at the start. A radius of 0 leaves it
    /// as it is
    pub fn close_cut(self, cut: CornerCut) -> Result<Loop, ShapeError> {
        let first = self.first;
        let l = self.close()?;
        if is_off(cut.radius()) {
            return Ok(l);
        }
        let start = l.curves[0].from_point();
        let end = l.curves[l.curves.len() - 1];
        if (start - first).len() > JOIN || runs_on(end.heading(1.0), l.curves[0].heading(0.0)) {
            return Err(NoCorner.in_sketch(first));
        }
        l.cut_at(&[Some(cut)])
    }
}

impl Loop {
    /// Replaces corners. Entry `i` is for the corner where curve `i` starts, and missing entries
    /// keep theirs
    pub(crate) fn cut_at(&self, cuts: &[Option<CornerCut>]) -> Result<Self, ShapeError> {
        let n = self.curves.len();
        let mut low = vec![0.0; n];
        let mut high = vec![1.0; n];
        let mut bridges: Vec<Option<Curve>> = vec![None; n];
        for (i, cut) in cuts.iter().enumerate() {
            let Some(cut) = *cut else { continue };
            let before = (i + n - 1) % n;
            match cut_between(self.curves[before], self.curves[i], cut) {
                Ok(trim) => {
                    high[before] = trim.s;
                    low[i] = trim.t;
                    bridges[i] = Some(trim.bridge);
                }
                Err(e) if e.kind == NoCorner => {}
                Err(e) => return Err(e),
            }
        }
        let mut out: Vec<Curve> = Vec::new();
        for (i, c) in self.curves.iter().enumerate() {
            out.extend(bridges[i]);
            // both cuts together may use up an edge, but not more than that
            if low[i] >= high[i] {
                if (low[i] - high[i]) * c.length() > MEET {
                    return Err(CornerTooLarge.in_sketch(c.from_point()));
                }
                continue;
            }
            if (high[i] - low[i]) * c.length() > MEET {
                out.push(c.piece(low[i], high[i]));
            }
        }
        // where an edge is gone, its neighbors take over the exact same point
        for i in 0..out.len() {
            let k = (i + 1) % out.len();
            let end = out[i].to_point();
            if end != out[k].from_point() {
                out[k] = out[k].pinned(end, out[k].to_point());
            }
        }
        Ok(Self {
            curves: tidy_curves(out),
        })
    }

    pub(crate) fn corner(&self, i: usize, in_hole: bool) -> Option<Corner> {
        let n = self.curves.len();
        let a = self.curves[(i + n - 1) % n].heading(1.0);
        let b = self.curves[i].heading(0.0);
        (!runs_on(a, b)).then(|| Corner {
            at: self.curves[i].from_point(),
            turn: degrees(atan2(a.cross(b), a.dot(b))),
            in_hole,
        })
    }
}

impl Profile {
    /// The corners of the outline and the holes, without joints that run on smoothly
    pub fn corners(&self) -> Vec<Corner> {
        let of_loop = |(k, l): (usize, &Loop)| {
            (0..l.curves.len())
                .filter_map(|i| l.corner(i, k > 0))
                .collect::<Vec<_>>()
        };
        self.loops().iter().enumerate().flat_map(of_loop).collect()
    }
}
