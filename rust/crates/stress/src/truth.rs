//! Exact shapes by formulas of their own, to judge what a grid made
//!
//! Every shape gives a number for each place: below zero inside and above it outside, and never
//! more than the distance to the surface. So a grid that promises to be within some distance has
//! to agree wherever the number is larger than that

use std::fmt;
use std::sync::Arc;

use feruscad_kernel::trig::hypot;
use feruscad_kernel::{Affine, LatticeSurface, Solid, V3, v3};

use crate::grown::periodic_value;
use crate::judge::surrounds;

/// An exact shape
#[derive(Clone)]
pub struct Truth(Arc<dyn Fn(V3) -> f64 + Send + Sync>);

impl fmt::Debug for Truth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Truth")
    }
}

/// The nearest place of a segment
fn on_segment(p: V3, [a, b]: [V3; 2]) -> V3 {
    let along = b - a;
    let long = along.dot(along);
    if long == 0.0 {
        return a;
    }
    a + along * ((p - a).dot(along) / long).clamp(0.0, 1.0)
}

/// The nearest place of a triangle: on its plane where the way there meets it, or else on a side
fn on_triangle(p: V3, t: [V3; 3]) -> V3 {
    let [a, b, c] = t;
    let n = (b - a).cross(c - a);
    if n.len() > 0.0 {
        let n = n.unit();
        let foot = p - n * (p - a).dot(n);
        let is_left = |a: V3, b: V3| (b - a).cross(foot - a).dot(n) >= 0.0;
        if is_left(a, b) && is_left(b, c) && is_left(c, a) {
            return foot;
        }
    }
    [[a, b], [b, c], [c, a]]
        .map(|side| on_segment(p, side))
        .into_iter()
        .min_by(|x, y| (p - *x).len().total_cmp(&(p - *y).len()))
        .expect("a triangle has sides")
}

/// The nearest place on the surface of a solid
fn on_surface(s: &Solid, p: V3) -> V3 {
    s.places()
        .map(|t| on_triangle(p, t))
        .min_by(|x, y| (p - *x).len().total_cmp(&(p - *y).len()))
        .expect("a solid has triangles")
}

/// The signed distance to a solid
fn signed(s: &Solid, p: V3) -> f64 {
    let far = (p - on_surface(s, p)).len();
    if surrounds(s, p) > 0.5 { -far } else { far }
}

/// The smaller one of two numbers, lowered where both are within `blend` of each other
fn smooth_low(a: f64, b: f64, blend: f64) -> f64 {
    let near = (blend - (a - b).abs()).max(0.0) / blend;
    a.min(b) - near * near * blend / 4.0
}

impl Truth {
    fn of(value: impl Fn(V3) -> f64 + Send + Sync + 'static) -> Self {
        Self(Arc::new(value))
    }

    /// The number of a place
    pub fn at(&self, p: V3) -> f64 {
        (self.0)(p)
    }

    /// A solid as its triangles have it
    pub fn solid(s: &Solid) -> Self {
        let s = s.clone();
        Self::of(move |p| signed(&s, p))
    }

    /// A ball around the origin
    pub fn ball(radius: f64) -> Self {
        Self::of(move |p| p.len() - radius)
    }

    /// A box around the origin
    pub fn block(size: V3) -> Self {
        Self::of(move |p| {
            let far = v3(
                p.x.abs() - size.x / 2.0,
                p.y.abs() - size.y / 2.0,
                p.z.abs() - size.z / 2.0,
            );
            let inside = far.x.max(far.y).max(far.z);
            if inside < 0.0 {
                inside
            } else {
                v3(far.x.max(0.0), far.y.max(0.0), far.z.max(0.0)).len()
            }
        })
    }

    /// A convex outline of radius and height, counterclockwise from the axis to the axis, turned
    /// around z
    pub fn turned(outline: &[[f64; 2]]) -> Self {
        let outline = outline.to_vec();
        Self::of(move |p| {
            let at = v3(hypot(p.x, p.y), p.z, 0.0);
            let mut is_inside = true;
            let mut far = f64::INFINITY;
            for side in outline.windows(2) {
                let [a, b] = [0, 1].map(|k| v3(side[k][0], side[k][1], 0.0));
                is_inside &= (b - a).cross(at - a).z > 0.0;
                far = far.min((at - on_segment(at, [a, b])).len());
            }
            if is_inside { -far } else { far }
        })
    }

    /// A circle around z without thickness
    pub fn ring(radius: f64) -> Self {
        Self::of(move |p| hypot(hypot(p.x, p.y) - radius, p.z))
    }

    /// A path of straight lines without thickness
    pub fn path(points: &[V3]) -> Self {
        let points = points.to_vec();
        Self::of(move |p| {
            points
                .windows(2)
                .map(|ends| (p - on_segment(p, [ends[0], ends[1]])).len())
                .fold(f64::INFINITY, f64::min)
        })
    }

    /// Lines along x, y and z through every multiple of `period`, without thickness
    pub fn struts(period: f64) -> Self {
        Self::of(move |p| {
            let beside = |x: f64| x - period * (x / period).round();
            let at = v3(beside(p.x), beside(p.y), beside(p.z));
            hypot(at.x, at.y)
                .min(hypot(at.y, at.z))
                .min(hypot(at.z, at.x))
        })
    }

    /// The places where the formula of a repeating surface is less than half of `level` off zero
    pub fn periodic(surface: LatticeSurface, period: f64, level: f64) -> Self {
        // none of the formulas is steeper than this
        let steepest = 3f64.sqrt() * 2.0 * std::f64::consts::PI / period;
        Self::of(move |p| (periodic_value(surface, period, p).abs() - level / 2.0) / steepest)
    }

    /// The shape at another place. The move must not stretch
    pub fn moved(&self, by: Affine) -> Self {
        let inner = self.clone();
        let [x, y, z, origin] = by.columns();
        Self::of(move |p| {
            let d = p - origin;
            inner.at(v3(d.dot(x), d.dot(y), d.dot(z)))
        })
    }

    /// The places within a distance, or the ones deeper than that for one below zero
    pub fn grown(&self, by: f64) -> Self {
        let inner = self.clone();
        Self::of(move |p| inner.at(p) - by)
    }

    /// The places within a distance of the surface
    pub fn skin(&self, half: f64) -> Self {
        let inner = self.clone();
        Self::of(move |p| inner.at(p).abs() - half)
    }

    /// Everything outside
    pub fn outside(&self) -> Self {
        let inner = self.clone();
        Self::of(move |p| -inner.at(p))
    }

    /// Both shapes
    pub fn with(&self, other: &Self) -> Self {
        let (a, b) = (self.clone(), other.clone());
        Self::of(move |p| a.at(p).min(b.at(p)))
    }

    /// What both shapes share
    pub fn shared(&self, other: &Self) -> Self {
        let (a, b) = (self.clone(), other.clone());
        Self::of(move |p| a.at(p).max(b.at(p)))
    }

    /// This shape and not the other
    pub fn without(&self, other: &Self) -> Self {
        self.shared(&other.outside())
    }

    /// Both shapes and a smooth corner between them
    pub fn smoothly_with(&self, other: &Self, blend: f64) -> Self {
        let (a, b) = (self.clone(), other.clone());
        Self::of(move |p| smooth_low(a.at(p), b.at(p), blend))
    }

    /// What both shapes share, with a smooth edge
    pub fn smoothly_shared(&self, other: &Self, blend: f64) -> Self {
        self.outside()
            .smoothly_with(&other.outside(), blend)
            .outside()
    }

    /// Two solids and the places near both that no ball reaches which stays clear of them
    pub fn blend(p: &Solid, q: &Solid, radius: f64) -> Self {
        let solids = [p.clone(), q.clone()];
        Self::of(move |at| blend_value(&solids, radius, at))
    }
}

/// How many centers of balls to try along a radius
const TRIES: i32 = 5;

/// The number of a place for a blend. It is a guaranteed distance on both sides
fn blend_value(solids: &[Solid; 2], radius: f64, at: V3) -> f64 {
    let gaps = [0, 1].map(|k| signed(&solids[k], at));
    let near = gaps[0].min(gaps[1]);
    if near <= 0.0 {
        return near;
    }
    // a seam needs both solids: a ball at the nearest spot of one of them has to hit the other
    let beyond = [0, 1]
        .map(|k| {
            let spot = on_surface(&solids[k], at);
            let center = spot + (at - spot) * (radius / gaps[k]);
            signed(&solids[1 - k], center) - radius
        })
        .into_iter()
        .fold(f64::NEG_INFINITY, f64::max);
    if beyond >= 0.0 {
        return near.min(beyond);
    }
    let step = radius / f64::from(TRIES);
    // the most room around any center that was tried, less its way to the place
    let (mut open, mut room) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let around = -TRIES - 1..=TRIES + 1;
    for z in around.clone() {
        for y in around.clone() {
            for x in around.clone() {
                let way = v3(f64::from(x), f64::from(y), f64::from(z)) * step;
                if way.len() > radius + step {
                    continue;
                }
                let clear = solids
                    .iter()
                    .map(|s| signed(s, at + way))
                    .fold(f64::INFINITY, f64::min);
                room = room.max(clear);
                if clear >= radius {
                    open = open.max(clear - way.len());
                }
            }
        }
    }
    if open > 0.0 {
        return open.min(near);
    }
    // a center between those that were tried has at most this much more room
    let shut = radius - room - step * 3f64.sqrt() / 2.0;
    -shut.min(-beyond).max(0.0)
}
