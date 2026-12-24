//! Rounds that no single surface describes, as a ball makes them that rolls along two surfaces

use std::collections::HashSet;
use std::f64::consts::PI;

use crate::ids::Side;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::topology::{FaceId, Topology, angle_between};
use crate::trig::{cos, sin};
use crate::vector::{V2, V3, v2, v3};

use super::rims::Rims;
use super::rounds::LEAST_TURN;
use crate::order::{by_key, by_size};

/// How many points of a face tell its radius
const POINTS: usize = 300;

/// More faces beside one than this, and the search gives up
const SIDES: usize = 20;

/// How far the points of a round may lie beside it, in mm and as a share of its radius. A cut
/// through a round has corners on its flat facets
pub(super) const OFF: f64 = 0.02;

/// How far the radius may be off, as a share of it
const RADIUS_OFF: f64 = 0.03;

/// How far the exact points of a round may lie beside it, as a share of its radius. The walls that a
/// shell or an offset makes stray that much
const EXACT: f64 = 0.0005;

/// A round that no single surface describes, or one whose points in a file lie beside it
#[derive(Clone, Copy, Debug)]
pub(super) struct RolledRound {
    pub(super) radius: f64,
    /// Whether it fills a corner
    pub(super) inner: bool,
    /// How far it turns, in degrees
    pub(super) degrees: f64,
    pub(super) length: f64,
    /// A place in the middle of it
    pub(super) at: V3,
    /// The way that it runs or turns around, where it has one
    pub(super) axis: Option<Direction>,
}

/// A ball between two surfaces that rolls along both, and so makes a round between them
#[derive(Clone, Copy, Debug)]
pub(super) struct RollingBall {
    pub(super) one: Surface,
    pub(super) two: Surface,
    /// Whether it rolls on the outside of the material, as for the round in a corner. That of an
    /// outer edge rolls inside
    pub(super) outside: bool,
}

/// Where the ball lies when a point is on it
#[derive(Clone, Copy, Debug)]
pub(super) struct BallPlace {
    pub(super) middle: V3,
    radius: f64,
    /// The way to the place where it touches the first surface
    one: V3,
    /// The way to the place where it touches the second one
    pub(super) two: V3,
}

impl BallPlace {
    /// How far the ball turns from one surface to the other, in radians
    fn width(&self) -> f64 {
        angle_between(self.one, self.two)
    }
}

impl RollingBall {
    /// The ball of a known radius that lies nearest to a point, in the plane across its way
    pub(super) fn of_size(&self, p: V3, radius: f64) -> Option<BallPlace> {
        self.at(p, Some(radius))
    }

    /// The ball whose side toward the edge holds a point
    fn through(&self, p: V3) -> Option<BallPlace> {
        self.at(p, None)
    }

    fn at(&self, p: V3, radius: Option<f64>) -> Option<BallPlace> {
        let side = if self.outside { 1.0 } else { -1.0 };
        let (mut from, mut size) = (p, radius.unwrap_or(0.0));
        for _ in 0..30 {
            let (high, far) = (self.one.height_over(from)?, self.two.height_over(from)?);
            let up = self.one.outward_beside(from)?.vector();
            let out = self.two.outward_beside(from)?.vector();
            let along = up.cross(out);
            let sine = along.len();
            if sine < sin(LEAST_TURN * PI / 180.0) {
                return None;
            }
            // the middle is `base` for a ball without size, and moves by `slope` for each mm of
            // radius
            let across = 1.0 / (sine * sine);
            let right = out.cross(along) * across;
            let left = along.cross(up) * across;
            let stay = along * across;
            let base =
                right * (up.dot(from) - high) + left * (out.dot(from) - far) + stay * along.dot(p);
            let slope = (right + left) * side;
            if radius.is_none() {
                let (off, square) = (base - p, slope.dot(slope) - 1.0);
                let half = off.dot(slope);
                // a point in the material of an inner round has no such ball
                let rest = half * half - square * off.dot(off);
                if square < 1e-9 || half > 0.0 {
                    return None;
                }
                size = (-half + rest.max(0.0).sqrt()) / square;
            }
            let middle = base + slope * size;
            if !middle.is_in_reach() {
                return None;
            }
            if (middle - from).len() < 1e-10 * (1.0 + size) {
                return Some(BallPlace {
                    middle,
                    radius: size,
                    one: up * -side,
                    two: out * -side,
                });
            }
            from = middle;
        }
        None
    }

    /// How far a point lies from the round, in mm, if the ball touches both surfaces beside it
    pub(super) fn gap(&self, p: V3, radius: f64) -> Option<f64> {
        let at = self.of_size(p, radius)?;
        let way = p - at.middle;
        // beyond the places where the ball touches, the surfaces themselves go on
        let most = at.width() + (0.02 + 0.02 / radius);
        let is_beyond = angle_between(way, at.one) > most || angle_between(way, at.two) > most;
        (!is_beyond).then(|| (way.len() - radius).abs())
    }

    /// The line that the ball rolls along or around, when both surfaces have the same
    fn shared_axis(&self) -> Option<Axis> {
        if let (Surface::Flat { through, outward }, Surface::Flat { outward: other, .. }) =
            (self.one, self.two)
        {
            let along = outward.vector().cross(other.vector()).unit();
            return Some(Axis {
                through,
                direction: Direction::of_unit(along),
            });
        }
        let axis = self.one.own_axis().or_else(|| self.two.own_axis())?;
        let is_shared = self.one.turns_around(axis) && self.two.turns_around(axis);
        is_shared.then_some(axis)
    }

    fn is_straight(&self) -> bool {
        matches!(
            (self.one, self.two),
            (Surface::Flat { .. }, Surface::Flat { .. })
        )
    }
}

impl Surface {
    fn own_axis(self) -> Option<Axis> {
        match self {
            Self::Cylinder { axis, .. }
            | Self::Cone { axis, .. }
            | Self::Torus { axis, .. }
            | Self::Turned { axis, .. } => Some(axis),
            Self::Flat { .. } | Self::Sphere { .. } | Self::Free | Self::Unknown { .. } => None,
        }
    }

    /// Whether a surface stays the same when it turns around an axis
    fn turns_around(self, axis: Axis) -> bool {
        match self {
            Self::Flat { outward, .. } => {
                outward.vector().cross(axis.direction.vector()).len() < 1e-4
            }
            Self::Sphere { center, radius, .. } => axis.view(center).out < 1e-3 * radius,
            _ => self.own_axis().is_some_and(|own| own.is_near(axis, 1e-3)),
        }
    }

    /// How far a point lies from the surface, on either side
    fn gap_to(self, p: V3) -> f64 {
        let off = self.round_gap(p).map(|gap| gap.off);
        // a turned wall has its own way to tell it
        off.or_else(|| self.height_over(p))
            .map_or(f64::INFINITY, f64::abs)
    }
}

/// The balls between each two of some surfaces
struct Balls(Vec<RollingBall>);

/// The ball that comes nearest to a point, and where it lies then
struct NearBall<'b> {
    ball: &'b RollingBall,
    at: BallPlace,
}

/// How exactly the points of a face are known
#[derive(Clone, Copy)]
struct Exactness {
    /// Points that count as exact lie this close to the round, in mm
    exact: f64,
    noise: f64,
}

impl Balls {
    fn between(sides: &[Surface], outside: bool) -> Self {
        let pairs = sides.iter().enumerate().flat_map(|(i, &one)| {
            sides[i + 1..]
                .iter()
                .map(move |&two| RollingBall { one, two, outside })
        });
        Self(pairs.collect())
    }

    fn near(&self, p: V3, radius: f64) -> Option<NearBall<'_>> {
        let mut best = None;
        let mut least = f64::INFINITY;
        for ball in &self.0 {
            let Some(gap) = ball.gap(p, radius).filter(|&gap| gap < least) else {
                continue;
            };
            if let Some(at) = ball.of_size(p, radius) {
                least = gap;
                best = Some(NearBall { ball, at });
            }
        }
        best
    }

    /// The angle that the ball turns between both surfaces, over all points that it is near to
    fn mean_turn(&self, points: &[V3], radius: f64) -> Option<f64> {
        let (mut turn, mut count) = (0.0, 0);
        for near in points.iter().filter_map(|&p| self.near(p, radius)) {
            turn += near.at.width();
            count += 1;
        }
        (count > 0).then(|| turn / f64::from(count))
    }

    /// How far half of the points lie from the round at most
    fn usual_gap(&self, points: &[V3], radius: f64) -> f64 {
        let least = |&p: &V3| {
            let gaps = self.0.iter().filter_map(|b| b.gap(p, radius));
            gaps.fold(f64::INFINITY, f64::min)
        };
        let mut gaps: Vec<f64> = points.iter().map(least).collect();
        gaps.sort_by(by_size);
        gaps.get(gaps.len() / 2).copied().unwrap_or(f64::INFINITY)
    }

    /// Whether the ball touches the points of a face, but for one in fifty. A narrow slice of a
    /// round needs more exact points, since others fit there nearly as well
    fn touch_all(&self, points: &[V3], radius: f64, exact: f64) -> bool {
        // how far the middle of the round moves for each mm that its radius grows
        let Some(turn) = self.mean_turn(points, radius) else {
            return false;
        };
        let sharp = 1.0 / cos(0.5 * turn) - 1.0;
        let off = (OFF * radius.min(1.0)).min(RADIUS_OFF * radius * sharp) + exact;
        let is_missed = |p: &&V3| {
            let mut gaps = self.0.iter().filter_map(|b| b.gap(**p, radius));
            !gaps.any(|gap| gap <= off)
        };
        let missed = points.iter().filter(is_missed).count();
        points.len() >= 6 && 50 * missed <= points.len()
    }

    /// Whether the round has the same radius all over: between each two surfaces and in each region
    /// along them, most corners of the facets lie exactly on the ball, and the others tell no other
    /// radius
    ///
    /// The corners of cuts lie beside a true round, and all others on it. A round that was squeezed,
    /// or one whose radius changes along the edge, comes near the ball everywhere and touches it
    /// only here and there. A corner between two strips can lie on the ball of the other strip, so
    /// all of a facet counts for one ball
    fn lie_even(&self, facets: &[[V3; 3]], radius: f64, exact: f64) -> bool {
        let mut strips: Vec<Vec<RolledCorner>> = vec![Vec::new(); self.0.len()];
        for facet in facets {
            let mut best = None;
            let mut least = f64::INFINITY;
            for (i, ball) in self.0.iter().enumerate() {
                let [Some(a), Some(b), Some(c)] = facet.map(|p| ball.gap(p, radius)) else {
                    continue;
                };
                let most = a.max(b).max(c);
                if most >= least {
                    continue;
                }
                let corners = facet.map(|at| {
                    let middle = ball.of_size(at, radius)?.middle;
                    Some(RolledCorner { middle, at })
                });
                if let [Some(a), Some(b), Some(c)] = corners {
                    least = most;
                    best = Some((i, [a, b, c]));
                }
            }
            if let Some((i, corners)) = best {
                strips[i].extend(corners);
            }
        }
        let (mut good, mut all) = (0, 0);
        for (ball, strip) in self.0.iter().zip(&strips) {
            for group in regions(strip, radius) {
                // one facet tells nothing
                if group.len() < 6 {
                    continue;
                }
                let is_on = |c: &&RolledCorner| {
                    ((c.at - c.middle).len() - radius).abs() <= exact.max(EXACT * radius)
                };
                let places: Vec<V3> = group.iter().filter(is_on).map(|c| c.at).collect();
                good += places.len();
                all += group.len();
                // the corners of a small cut can tell another radius together
                let told = BallSize::of(std::slice::from_ref(ball), &places);
                let is_other = told.is_some_and(|told| {
                    told.count >= 6 && (told.radius - radius).abs() > 0.005 * radius + 2.0 * exact
                });
                if 4 * places.len() < group.len() || is_other {
                    return false;
                }
            }
        }
        // two thirds of the corners of true rounds do, and two fifths of those of squeezed ones
        2 * good >= all
    }

    /// The radius near `found` that all points lie on. A round number, when it fits as many points
    /// well
    fn fitting(
        &self,
        points: &[V3],
        facets: &[[V3; 3]],
        found: f64,
        Exactness { exact, noise }: Exactness,
    ) -> Option<f64> {
        let fits = |radius: f64| {
            self.touch_all(points, radius, exact) && self.lie_even(facets, radius, exact)
        };
        let (usual, tight) = (self.usual_gap(points, found), 1e-4 * found + 2.0 * noise);
        for step in [1.0, 0.5, 0.1, 0.05, 0.01, 0.001] {
            // facets leave the radius open by a few percent. Then whole and half mm that fit as well
            // are likely, and other numbers only when they are close
            let (good, reach) = if usual <= tight {
                (tight, 0.02)
            } else if step >= 0.5 {
                (usual, 0.025)
            } else {
                (1.25 * usual, 0.005)
            };
            let near = (found / step).round() * step;
            if near <= 0.0
                || (near - found).abs() > reach * found
                || self.usual_gap(points, near) > good
            {
                continue;
            }
            if fits(near) {
                return Some(near);
            }
        }
        fits(found).then_some(found)
    }
}

/// The radius that most points agree on, and how many do
#[derive(Clone, Copy)]
struct BallSize {
    count: usize,
    radius: f64,
}

impl BallSize {
    /// The corners that a cut left lie on the flat facets, and so nearer to the middle of the ball.
    /// So of the radii that lie close together, one of the larger ones is best: four of five are
    /// smaller. On coarse facets it was within 0.2 percent
    fn of(balls: &[RollingBall], points: &[V3]) -> Option<Self> {
        let mut radii: Vec<f64> = Vec::new();
        for &p in points {
            for at in balls.iter().filter_map(|b| b.through(p)) {
                let (way, width) = (p - at.middle, at.width());
                // near the ends a small error moves the radius far
                if angle_between(way, at.one) > 0.2 * width
                    && angle_between(way, at.two) > 0.2 * width
                {
                    radii.push(at.radius);
                }
            }
        }
        radii.sort_by(by_size);
        let (mut count, mut first, mut low) = (0, 0, 0);
        for high in 0..radii.len() {
            while radii[low] < 0.96 * radii[high] {
                low += 1;
            }
            if high - low + 1 > count {
                count = high - low + 1;
                first = low;
            }
        }
        (count > 0).then(|| Self {
            count,
            radius: radii[first + (4 * (count - 1)) / 5],
        })
    }
}

/// A corner of a facet: where it lies, and the middle of the ball that all of the facet lies on best
#[derive(Clone, Copy, Debug)]
struct RolledCorner {
    middle: V3,
    at: V3,
}

/// The corners in up to four regions along the way of the ball
fn regions(corners: &[RolledCorner], radius: f64) -> Vec<Vec<RolledCorner>> {
    let Some(start) = corners.first().map(|c| c.middle) else {
        return Vec::new();
    };
    let mut from = start;
    for c in corners {
        if (c.middle - start).len() > (from - start).len() {
            from = c.middle;
        }
    }
    let mut seeds = vec![from];
    while seeds.len() < 4 {
        let (mut far, mut best) = (0.0, from);
        for c in corners {
            let away = seeds.iter().map(|&s| (c.middle - s).len());
            let near = away.fold(f64::INFINITY, f64::min);
            if near > far {
                (far, best) = (near, c.middle);
            }
        }
        // the ball lies still there
        if far < 0.1 * radius {
            break;
        }
        seeds.push(best);
    }
    let mut out = vec![Vec::new(); seeds.len()];
    for c in corners {
        let mut near = 0;
        for i in 1..seeds.len() {
            if (c.middle - seeds[i]).len() < (c.middle - seeds[near]).len() {
                near = i;
            }
        }
        out[near].push(*c);
    }
    out
}

/// At most so many of the points, from all over
fn every_few(points: &[V3], most: usize) -> Vec<V3> {
    let step = 1 + points.len() / most;
    points.iter().step_by(step).copied().collect()
}

/// The middle of the three corners of a triangle
fn middle_of([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

impl Topology<'_> {
    fn sides_of(&self, f: FaceId) -> impl Iterator<Item = Side> {
        let triangles = self.faces()[f].triangles().iter();
        triangles.flat_map(|t| t.sides())
    }

    /// The face on the other side of a triangle side
    fn face_beyond(&self, h: Side) -> FaceId {
        self.face_of()[self.solid().pair()[h].triangle()]
    }

    /// Both ends of a triangle side
    fn tips_of(&self, h: Side) -> [V3; 2] {
        [h, h.after()].map(|h| self.solid().corner(h))
    }

    /// The surface of a face where the ball for a round beside it touches it. A round that was made
    /// on the flat facets of a cylinder rolls a little deeper than its surface
    fn on_facets(&self, round: FaceId, f: FaceId) -> Surface {
        let surface = self.faces()[f].surface();
        let Surface::Cylinder {
            axis,
            radius,
            hollow,
        } = surface
        else {
            return surface;
        };
        let (mut sum, mut count) = (0.0, 0);
        for h in self.sides_of(round).filter(|&h| self.face_beyond(h) == f) {
            for p in self.tips_of(h) {
                sum += axis.view(p).out - radius;
                count += 1;
            }
        }
        let off = if count == 0 {
            0.0
        } else {
            sum / f64::from(count)
        };
        // the rounding of a file is no facet
        if off.abs() <= 3.0 * self.solid().rounding() || off.abs() > 0.01 * radius {
            return surface;
        }
        Surface::Cylinder {
            axis,
            radius: radius + off,
            hollow,
        }
    }

    /// The largest facets of a face and some of the others, each with its three corners
    fn main_facets(&self, f: FaceId) -> Vec<[V3; 3]> {
        let s = self.solid();
        let triangles = self.faces()[f].triangles().iter();
        let mut order: Vec<_> = triangles.map(|&t| (-s.normal(t).len(), t)).collect();
        order.sort_by(by_key);
        let half = POINTS / 2;
        let step = 1 + order.len() / half;
        let few = order.iter().enumerate();
        few.filter(|(i, _)| *i < half || i.is_multiple_of(step))
            .map(|(_, &(_, t))| s.triangle(t))
            .collect()
    }
}

impl Rims<'_, '_> {
    /// The round that a face makes between those that it runs smoothly into, when a ball of one size
    /// touches all of its points
    pub(super) fn rolled_round(&self, f: FaceId) -> Option<RolledRound> {
        let mut beside: Vec<FaceId> = Vec::new();
        for r in self.of(f).iter().filter(|r| r.smooth) {
            if !self.surface(r.other).is_free() && !self.has_flush(&beside, r.other) {
                beside.push(r.other);
            }
        }
        if beside.len() < 2 || beside.len() > SIDES {
            return None;
        }
        let (t, s) = (self.t, self.t.solid());
        let sides: Vec<Surface> = beside.iter().map(|&b| t.on_facets(f, b)).collect();
        let noise = s.rounding();
        let exactness = Exactness {
            exact: (1.5 * noise).max(3e-5) + 2.0 * self.stray_of(f, &beside, &sides),
            noise,
        };
        let mut seen = HashSet::new();
        let points = t.sides_of(f).filter(|&h| seen.insert(s.corners()[h]));
        let points: Vec<V3> = points.map(|h| s.corner(h)).collect();
        let few = every_few(&points, POINTS);
        let facets = t.main_facets(f);
        let mut best: Option<(BallSize, Balls)> = None;
        for outside in [true, false] {
            let balls = Balls::between(&sides, outside);
            if let Some(size) = BallSize::of(&balls.0, &few)
                && best.as_ref().is_none_or(|(b, _)| size.count > b.count)
            {
                best = Some((size, balls));
            }
        }
        let (found, balls) = best?;
        let radius = balls.fitting(&few, &facets, found.radius, exactness)?;
        self.described(f, &balls, radius)
    }

    /// How far the corners between a round and the surfaces beside it lie from those surfaces at most
    fn stray_of(&self, round: FaceId, beside: &[FaceId], sides: &[Surface]) -> f64 {
        let mut most = 0.0_f64;
        for h in self.t.sides_of(round) {
            let other = self.t.face_beyond(h);
            if other == round {
                continue;
            }
            for (&b, side) in beside.iter().zip(sides) {
                if self.has_flush(&[b], other) {
                    for p in self.t.tips_of(h) {
                        most = most.max(side.gap_to(p));
                    }
                }
            }
        }
        most
    }

    /// The size and place of a round whose radius is known
    fn described(&self, f: FaceId, balls: &Balls, radius: f64) -> Option<RolledRound> {
        let s = self.t.solid();
        let face = self.face(f);
        let triangles = face.triangles().iter();
        let middles: Vec<V3> = triangles.map(|&t| middle_of(s.triangle(t))).collect();
        let turn = balls.mean_turn(&every_few(&middles, POINTS), radius)?;
        let from = self.middle_of_round(f, balls, &middles, radius);
        let NearBall { ball, at } = balls.near(from, radius)?;
        let mean = (at.one + at.two).unit();
        let is_one = balls.0.len() == 1;
        let way = if is_one {
            // the same middle as that of a named round: the mean of all triangles, seen along the
            // edge
            let mut sum: V2 = v2(0.0, 0.0);
            for (&t, &p) in face.triangles().iter().zip(&middles) {
                let Some(seen) = ball.of_size(p, radius) else {
                    continue;
                };
                let way = (p - seen.middle).unit() * s.normal(t).len();
                let (between, across) = (seen.one + seen.two, seen.one - seen.two);
                sum = v2(
                    sum.x + way.dot(between.unit()),
                    sum.y + way.dot(across.unit()),
                );
            }
            (mean * sum.x + (at.one - at.two).unit() * sum.y).unit()
        } else {
            mean
        };
        let axis = ball.shared_axis().filter(|_| is_one);
        Some(RolledRound {
            radius,
            inner: ball.outside,
            degrees: turn * 180.0 / PI,
            length: face.area() / (radius * turn),
            at: at.middle + way * radius,
            axis: axis.map(|a| a.direction.upward()),
        })
    }

    /// A place in the middle of a round. One that runs around something has its place on the same
    /// side in a file and in the part itself
    fn middle_of_round(&self, f: FaceId, balls: &Balls, middles: &[V3], radius: f64) -> V3 {
        let center = self.face(f).center();
        let mut best = middles[0];
        for &m in middles {
            if (m - center).len() < (best - center).len() {
                best = m;
            }
        }
        let around = balls.near(best, radius).filter(|n| !n.ball.is_straight());
        if let Some(axis) = around.and_then(|n| n.ball.shared_axis()) {
            let (seen, at) = (axis.view(center), axis.view(best));
            let way = if seen.out > 0.01 * at.out {
                seen.way
            } else {
                axis.direction.sides().0
            };
            return axis.at(at.along) + way * at.out;
        }
        if (best - center).len() <= 2.0 * radius {
            return best;
        }
        let side = v3(1.0, 0.0137, 0.0037);
        for &m in middles {
            if m.dot(side) > best.dot(side) {
                best = m;
            }
        }
        best
    }
}
