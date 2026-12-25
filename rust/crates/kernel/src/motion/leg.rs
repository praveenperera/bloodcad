//! How one part moves as seen from another one, and how far from its place anything can get
//!
//! Relative motion is slow where gears roll on each other, although both teeth are fast

use std::f64::consts::PI;

use super::moves::PartMove;
use super::ring::Axle;
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::placement::Placement;
use crate::vector::{ORIGIN, V3, v3};

/// Turns around axes that differ by less than this have one axis, as a sine
const ONE_AXIS: f64 = 1e-12;

/// A move, or a place that a part has before or after its moves
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Move(PartMove),
    Fixed(Affine),
}

/// One step of the first part as seen from the second, with its speed for each unit of the range
#[derive(Clone, Copy)]
pub(super) struct Link {
    step: Step,
    /// Where the drive is when the move starts from nothing
    since: f64,
    /// A vector along the axis, as long as the speed of the turn in radians
    spin: V3,
    center: V3,
    slide: V3,
}

/// How the first part moves over a piece of the range that has no corner of a path in it
pub(super) struct Leg {
    from: f64,
    span: f64,
    links: Vec<Link>,
    /// The direction that all turns share, if there is one
    axis: Option<V3>,
    /// How much of a bend goes along x, y and z
    across: V3,
}

/// The motion around one moment: where points are and how they move, and `half` the time that it
/// stands for
pub(super) struct Frame<'a> {
    leg: &'a Leg,
    pub(super) share: f64,
    pub(super) half: f64,
    pub(super) map: Affine,
    /// A point at x moves with `spin x x + drift`
    pub(super) spin: V3,
    pub(super) drift: V3,
    /// Where each link starts from
    before: Vec<Affine>,
}

/// A box that moves with the first part, where it is in the middle of the time of a frame
#[derive(Clone, Copy)]
pub(super) struct MovingBox {
    pub(super) bounds: Bounds,
    /// No point of it gets farther than this along each axis during that time
    pace: V3,
    /// Nor farther than this along any direction
    any: f64,
}

/// How far a triangle of the first part reaches along a direction, and by how much that may change
/// during the time of a frame
#[derive(Clone, Copy)]
pub(super) struct Reach {
    along: V3,
    low: f64,
    high: f64,
    /// For its speed in the middle
    pace: f64,
    /// For how the speed changes
    bend: f64,
}

impl Link {
    pub(super) fn of_move(m: PartMove, span: f64, since: f64) -> Self {
        let step = Step::Move(m);
        match m {
            PartMove::Turn { around, ratio } => Self {
                step,
                since,
                center: around.through,
                spin: around.direction.vector() * (ratio * span * PI / 180.0),
                slide: ORIGIN,
            },
            PartMove::Slide { along, ratio } => Self {
                step,
                since,
                center: ORIGIN,
                spin: ORIGIN,
                slide: along.vector() * (ratio * span),
            },
        }
    }

    pub(super) fn of_place(place: Affine) -> Self {
        Self {
            step: Step::Fixed(place),
            since: 0.0,
            center: ORIGIN,
            spin: ORIGIN,
            slide: ORIGIN,
        }
    }

    fn at(self, value: f64) -> Affine {
        match self.step {
            Step::Move(m) => m.at(value - self.since),
            Step::Fixed(place) => place,
        }
    }

    fn backwards(self) -> Self {
        Self {
            step: match self.step {
                Step::Move(m) => Step::Move(m.backwards()),
                Step::Fixed(place) => Step::Fixed(Placement::of_rigid(place).inverse().map()),
            },
            spin: self.spin * -1.0,
            slide: self.slide * -1.0,
            ..self
        }
    }

    fn is_like(self, other: Self) -> bool {
        self.step == other.step && self.since == other.since
    }

    /// Whether a shift before this step does the same as one after it
    fn keeps(self, by: V3) -> bool {
        match self.step {
            Step::Move(PartMove::Slide { .. }) => true,
            Step::Move(PartMove::Turn { around, .. }) => {
                around.direction.vector().cross(by).len() == 0.0
            }
            Step::Fixed(place) => (place.vector(by) - by).len() == 0.0,
        }
    }

    fn moves(self) -> bool {
        self.spin.len() > 0.0 || self.slide.len() > 0.0
    }
}

/// How much of a bend goes along a direction. Turns around one axis only bend paths across it
fn share_across(axis: Option<V3>, n: V3) -> f64 {
    let Some(a) = axis else { return 1.0 };
    let along = n.dot(a);
    (1.0 - along * along).max(0.0).sqrt()
}

/// The direction that all turns share as the second part sees them, if there is one
fn shared_axis(links: &[Link]) -> Option<V3> {
    let mut axis: Option<V3> = None;
    for l in links {
        if let Step::Fixed(place) = l.step {
            axis = axis.map(|a| place.vector(a));
        }
        if l.spin.len() == 0.0 {
            continue;
        }
        let d = l.spin.unit();
        match axis {
            Some(a) if a.cross(d).len() > ONE_AXIS => return None,
            Some(_) => {}
            None => axis = Some(d),
        }
    }
    axis
}

impl Leg {
    /// How a part that takes the steps `first` moves as seen from one that takes `second`. `apart`
    /// is how much farther the first one has sunk
    pub(super) fn new(
        [from, to]: [f64; 2],
        mut first: Vec<Link>,
        mut second: Vec<Link>,
        apart: V3,
    ) -> Self {
        // what both do last changes nothing between them, such as the carrier under a planet and
        // its pin
        while let (Some(a), Some(b)) = (first.last(), second.last())
            && a.is_like(*b)
            && a.keeps(apart)
        {
            first.pop();
            second.pop();
        }
        let mut links = first;
        if apart.len() > 0.0 {
            links.push(Link::of_place(Affine::shift(apart)));
        }
        // seen from the second part, its own moves run backwards and in the opposite order
        links.extend(second.into_iter().rev().map(Link::backwards));
        let axis = shared_axis(&links);
        Self {
            from,
            span: to - from,
            axis,
            across: v3(
                share_across(axis, v3(1.0, 0.0, 0.0)),
                share_across(axis, v3(0.0, 1.0, 0.0)),
                share_across(axis, v3(0.0, 0.0, 1.0)),
            ),
            links,
        }
    }

    /// Whether the parts move against each other
    pub(super) fn moves(&self) -> bool {
        self.links.iter().any(|l| l.moves())
    }

    /// How far a direction of the second part turns at most as the first one sees it, in radians for
    /// the whole leg
    pub(super) fn tilt(&self, way: V3) -> f64 {
        let is_kept = |a: V3| a.cross(way).len() <= ONE_AXIS;
        if self.axis.is_none_or(is_kept) && self.links.iter().all(|l| l.keeps(way)) {
            return 0.0;
        }
        self.links.iter().map(|l| l.spin.len()).sum()
    }

    /// The line that the parts turn around as the second one sees it, if nothing else moves them
    pub(super) fn axle(&self) -> Option<Axle> {
        let mut axle: Option<Axle> = None;
        for l in &self.links {
            if l.slide.len() > 0.0 {
                return None;
            }
            if l.spin.len() > 0.0 {
                if axle.is_some() {
                    return None;
                }
                axle = Some(Axle {
                    through: l.center,
                    along: l.spin.unit(),
                });
            } else if let (Some(a), Step::Fixed(place)) = (&mut axle, l.step) {
                *a = Axle {
                    through: place.point(a.through),
                    along: place.vector(a.along),
                };
            }
        }
        axle
    }

    pub(super) fn frame(&self, share: f64, half: f64) -> Frame<'_> {
        let mut f = Frame {
            leg: self,
            share,
            half,
            map: Affine::IDENTITY,
            spin: ORIGIN,
            drift: ORIGIN,
            before: Vec::with_capacity(self.links.len()),
        };
        for l in &self.links {
            f.before.push(f.map);
            let step = l.at(self.from + self.span * share);
            // the next move carries the speed of a point along and adds its own
            let spin = step.vector(f.spin);
            f.drift =
                step.vector(f.drift) - spin.cross(step.origin) + l.slide - l.spin.cross(l.center);
            f.spin = spin + l.spin;
            f.map = f.map.then(step);
        }
        f
    }
}

impl Frame<'_> {
    /// How far a point within `around` of `center` may leave its straight path during the time of
    /// the frame. `center` is a place of the first part before any move
    pub(super) fn bend(&self, center: V3, around: f64) -> f64 {
        if self.half == 0.0 {
            return 0.0;
        }
        let (mut speed, mut turn) = (0.0f64, 0.0f64);
        for (l, before) in self.leg.links.iter().zip(&self.before) {
            let rate = l.spin.len();
            let earlier = speed;
            speed += l.slide.len();
            if rate > 0.0 {
                let from = before.point(center) - l.center;
                // the earlier moves can take the point farther from this axis than it is in the
                // middle
                speed += from.cross(l.spin).len() + rate * (around + earlier * self.half);
                turn += rate * (speed + earlier);
            }
        }
        turn * self.half * self.half / 2.0
    }

    /// How a point of the first part moves in the middle of that time. `p` is where it is then
    pub(super) fn velocity(&self, p: V3) -> V3 {
        self.spin.cross(p) + self.drift
    }

    pub(super) fn speed(&self, p: V3) -> f64 {
        self.velocity(p).len()
    }

    /// The box around a box of the first part after its moves
    pub(super) fn moved(&self, b: Bounds) -> Bounds {
        let m = self.map;
        let middle = m.point(b.center());
        let e = b.size() * 0.5;
        let wide = v3(
            m.x.x.abs() * e.x + m.y.x.abs() * e.y + m.z.x.abs() * e.z,
            m.x.y.abs() * e.x + m.y.y.abs() * e.y + m.z.y.abs() * e.z,
            m.x.z.abs() * e.x + m.y.z.abs() * e.y + m.z.z.abs() * e.z,
        );
        Bounds {
            low: middle - wide,
            high: middle + wide,
        }
    }

    /// A box of the first part, given where it is in the middle of the time of the frame
    pub(super) fn pace(&self, bounds: Bounds) -> MovingBox {
        let (e, w) = (bounds.size() * 0.5, self.spin);
        let speed = w.cross(bounds.center()) + self.drift;
        // the fastest that any point of the box moves along each axis
        let x = speed.x.abs() + w.y.abs() * e.z + w.z.abs() * e.y;
        let y = speed.y.abs() + w.z.abs() * e.x + w.x.abs() * e.z;
        let z = speed.z.abs() + w.x.abs() * e.y + w.y.abs() * e.x;
        MovingBox {
            bounds,
            pace: v3(x * self.half, y * self.half, z * self.half),
            any: v3(x, y, z).len() * self.half,
        }
    }

    /// Whether everything in the two boxes stays farther apart than `enough` during the time of the
    /// frame
    #[inline]
    pub(super) fn keeps_off(&self, b: &MovingBox, other: Bounds, bend: f64, enough: f64) -> bool {
        let (own, across) = (b.bounds, self.leg.across);
        // boxes that slide along each other stay apart across the slide
        (own.low.x - other.high.x).max(other.low.x - own.high.x) - b.pace.x - bend * across.x
            > enough
            || (own.low.y - other.high.y).max(other.low.y - own.high.y) - b.pace.y - bend * across.y
                > enough
            || (own.low.z - other.high.z).max(other.low.z - own.high.z) - b.pace.z - bend * across.z
                > enough
            || own.gap2(other).sqrt() - b.any - bend > enough
    }

    /// None for no direction at all
    pub(super) fn reach(&self, p: [V3; 3], bend: f64, along: V3) -> Option<Reach> {
        let long = along.len();
        if long.is_nan() || long <= 0.0 {
            return None;
        }
        let n = along * (1.0 / long);
        let [a, b, c] = p.map(|x| n.dot(x));
        // a point moves along the direction by n . (spin x point + drift), which is even across the
        // triangle
        let turn = n.cross(self.spin);
        let drift = n.dot(self.drift);
        let [i, j, k] = p.map(|x| (turn.dot(x) + drift).abs());
        Some(Reach {
            along: n,
            low: a.min(b).min(c),
            high: a.max(b).max(c),
            pace: i.max(j).max(k) * self.half,
            bend: bend * share_across(self.leg.axis, n),
        })
    }

    /// How far two triangles stay apart at least, from the gap between them in the middle of that
    /// time and the nearest points
    pub(super) fn apart(
        &self,
        p: [V3; 3],
        q: [V3; 3],
        [on_p, on_q]: [V3; 2],
        gap: f64,
        bend: f64,
    ) -> f64 {
        let n = (on_p - on_q) * (1.0 / gap);
        // a plane across the shortest line between them separates them, and only motion towards it
        // counts
        let (mut low, mut high, mut fastest) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64);
        for (p, q) in p.into_iter().zip(q) {
            let speed = self.spin.cross(p) + self.drift;
            fastest = fastest.max(speed.len());
            low = low.min(n.dot(p - on_q) - n.dot(speed).abs() * self.half);
            high = high.max(n.dot(q - on_q));
        }
        (low - high - bend * share_across(self.leg.axis, n)).max(gap - fastest * self.half - bend)
    }
}

impl Reach {
    /// How far a triangle of the second part stays away at least along that direction
    pub(super) fn apart(&self, q: [V3; 3]) -> f64 {
        let [a, b, c] = q.map(|x| self.along.dot(x));
        (self.low - a.max(b).max(c)).max(a.min(b).min(c) - self.high) - self.pace - self.bend
    }
}
