//! What a hole with leaning walls takes away
//!
//! Every wall stands on a rail: a line or a circle that moves to the left as the hole gets deeper.
//! At depth zero the rails are the outline, and further down the outline offset by `w`. The inside of
//! the hole lies there, or its outside when the hole gets wider

use std::f64::consts::TAU;

use crate::budget::{Limit, check_triangles, step};
use crate::curve::{Curve, MEET};
use crate::drawing::offset::{CornerJoin, OFFSET_FIT, corner_turn, miter_tip};
use crate::error::{
    Place, ShapeError,
    ShapeErrorKind::{Nothing, SelfCrossing, StrayHole, TooFine, Touching, Unclear},
};
use crate::ids::{Id, PointId};
use crate::profile::{FACET_TIMES, Profile};
use crate::region::Region;
use crate::solid::Solid;
use crate::sweep::Soup;
use crate::tolerance::{JOIN, MOST_POINTS, MOST_TRIANGLES, SPECK, Tolerance};
use crate::trig::{atan2, sin_cos};
use crate::vector::{V2, v2};

/// Angles below this are no corner
const SMOOTH: f64 = 1e-7;

/// A wall that is shorter than this at the place where something ends is the one that ended, in mm
const ENDED: f64 = 1e-6;

/// Steps down that the walls are looked at when nothing ends. A wall that turns by more than half a
/// circle in one of them could not be followed
const STEPS: f64 = 16.0;

/// The line or circle that carries one wall at every depth
#[derive(Clone, Copy)]
enum Rail {
    /// Moves to the left by `speed` times the offset
    Line { at: V2, way: V2, speed: f64 },
    /// Shrinks by the offset when it runs counterclockwise, and grows by it otherwise
    Arc { center: V2, radius: f64, ccw: bool },
}

impl Rail {
    fn radius(self, w: f64) -> f64 {
        match self {
            Self::Arc {
                radius, ccw: true, ..
            } => radius - w,
            Self::Arc { radius, .. } => radius + w,
            Self::Line { .. } => 0.0,
        }
    }

    /// Which way the rail runs at a place on it, not of length 1 for circles
    fn heading(self, p: V2) -> V2 {
        match self {
            Self::Line { way, .. } => way,
            Self::Arc { center, ccw, .. } => (p - center).left() * if ccw { 1.0 } else { -1.0 },
        }
    }

    /// The length of a wall that spans so many mm of a line, or so much angle of a circle
    fn length(self, span: f64, w: f64) -> f64 {
        match self {
            Self::Line { .. } => span,
            Self::Arc { .. } => span * self.radius(w),
        }
    }

    /// The place where the way turns left from this rail into another one. There is at most one
    ///
    /// Booleans join points that are `MEET` apart, so an edge can miss its neighbor by as much. Rails
    /// that close count as touching
    fn crossing(self, next: Self, w: f64) -> Option<V2> {
        let places = match (self, next) {
            (
                Self::Line {
                    at: p,
                    way: d,
                    speed: s,
                },
                Self::Line {
                    at: q,
                    way: e,
                    speed: t,
                },
            ) => {
                let k = d.cross(e);
                if k <= 1e-12 {
                    return None;
                }
                let from = p + d.left() * (s * w);
                let gap = q + e.left() * (t * w) - from;
                let at = from + d * (gap.cross(e) / k);
                [at, at]
            }
            (Self::Arc { center: m, .. }, Self::Arc { center: n, .. }) => {
                let d = n - m;
                let (r, s) = (self.radius(w), next.radius(w));
                let far = d.len();
                if far <= JOIN {
                    return None;
                }
                let x = (far * far + r * r - s * s) / (2.0 * far);
                let y = r * r - x * x;
                let e = d * (1.0 / far);
                if y < 0.0 {
                    let miss = (far - r - s).max((r - s).abs() - far);
                    let nearest = m + e * if x > 0.0 { r } else { -r };
                    return (miss <= 2.0 * MEET).then_some(nearest);
                }
                [y.sqrt(), -y.sqrt()].map(|side| m + e * x + e.left() * side)
            }
            (Self::Line { at, way, speed }, Self::Arc { center, .. })
            | (Self::Arc { center, .. }, Self::Line { at, way, speed }) => {
                let round = if matches!(self, Self::Arc { .. }) {
                    self
                } else {
                    next
                };
                let from = at + way.left() * (speed * w);
                let to = center - from;
                let r = round.radius(w);
                let far = way.cross(to).abs();
                let y = r * r - far * far;
                if y < 0.0 {
                    let nearest = from + way * way.dot(to);
                    return (far - r <= 2.0 * MEET).then_some(nearest);
                }
                [y.sqrt(), -y.sqrt()].map(|side| from + way * (way.dot(to) + side))
            }
        };
        let turn = |p: V2| self.heading(p).cross(next.heading(p));
        let [first, second] = places;
        let best = if turn(second) > turn(first) {
            second
        } else {
            first
        };
        (turn(best) >= 0.0).then_some(best)
    }
}

/// Where a wall starts
#[derive(Clone, Copy)]
enum Joint {
    /// Moves straight, from `at` by `by` times the offset
    Slides { at: V2, by: V2 },
    /// Where its rail crosses the one of the wall before it
    Crosses,
}

/// A wall at one offset
#[derive(Clone, Copy)]
struct Wall {
    joint: Joint,
    start: V2,
    /// Its length along a line, or its angle around a circle
    span: f64,
}

/// The walls of a loop at one offset, one place for each rail. A wall that has run out is `None`, and
/// at least one is left
#[derive(Clone)]
struct Pose {
    w: f64,
    walls: Vec<Option<Wall>>,
}

/// How finely the walls are built
#[derive(Clone, Copy)]
struct DraftFit {
    chord: f64,
    /// Two levels are one when their offsets differ by this or less, as walls between them would be
    /// no longer than `SPECK` along their slope
    same: f64,
    /// Whether the hole gets wider. Its loops run the other way around, so that its walls move to the
    /// left all the same
    wider: bool,
}

impl Pose {
    /// The walls that stand, with the numbers of their rails
    fn standing(&self) -> impl Iterator<Item = (usize, Wall)> {
        self.walls
            .iter()
            .enumerate()
            .filter_map(|(i, w)| w.map(|w| (i, w)))
    }

    /// The first wall that stands from rail `i` on
    fn next(&self, i: usize) -> (usize, Wall) {
        let n = self.walls.len();
        (i..i + n)
            .find_map(|k| self.walls[k % n].map(|w| (k % n, w)))
            .expect("the last wall is never taken away")
    }

    /// Where wall `i` starts, or where it ended
    fn place(&self, i: usize) -> V2 {
        self.next(i).1.start
    }

    /// The walls further down. `None` when one of them has run out before
    fn at(&self, rails: &[Rail], w: f64) -> Option<Self> {
        let mut next = Self {
            w,
            walls: self.walls.clone(),
        };
        let (mut last, _) = self.standing().last()?;
        for (i, wall) in self.standing() {
            let start = match wall.joint {
                Joint::Slides { at, by } => at + by * w,
                Joint::Crosses => rails[last].crossing(rails[i], w)?,
            };
            next.walls[i] = Some(Wall { start, ..wall });
            last = i;
        }
        for (i, wall) in self.standing() {
            let from = next.place(i);
            let to = next.place(i + 1);
            let span = match rails[i] {
                Rail::Line { way, .. } => way.dot(to - from),
                Rail::Arc { center, ccw, .. } => {
                    if rails[i].radius(w) <= 0.0 {
                        return None;
                    }
                    let (a, b) = (from - center, to - center);
                    let turn = atan2(a.cross(b), a.dot(b)) * if ccw { 1.0 } else { -1.0 };
                    // of all angles that lead there, the one closest to that of the wall above
                    turn + TAU * ((wall.span - turn) / TAU).round()
                }
            };
            let is_left = span > 0.0;
            if !is_left {
                return None;
            }
            if let Some(w) = &mut next.walls[i] {
                w.span = span;
            }
        }
        Some(next)
    }

    /// Whether nothing takes away from the wall further down, as in the gap at a corner
    fn grows(&self, rails: &[Rail], i: usize, wall: Wall) -> bool {
        let (Joint::Slides { by: a, .. }, Joint::Slides { by: b, .. }) =
            (wall.joint, self.next(i + 1).1.joint)
        else {
            return false;
        };
        match rails[i] {
            Rail::Line { way, .. } => way.dot(b - a) >= 0.0,
            Rail::Arc { ccw, .. } => !ccw,
        }
    }

    /// The walls after the ones that ran out here are gone. Fails when nothing or no clear outline is
    /// left
    fn pruned(&self, rails: &[Rail], join: CornerJoin, fit: DraftFit) -> Result<Self, ShapeError> {
        let length = |i: usize, wall: Wall| rails[i].length(wall.span, self.w);
        let gone: Vec<(usize, Wall)> = self
            .standing()
            .filter(|&(i, wall)| length(i, wall) <= ENDED && !self.grows(rails, i, wall))
            .collect();
        let Some(&(_, first)) = gone.first() else {
            // the last walls may close up like the two sides of a lens, which is over before their
            // length is
            let left: f64 = self.standing().map(|(i, wall)| length(i, wall)).sum();
            return Err(if left <= 100.0 * SPECK {
                Nothing.into()
            } else {
                Unclear.in_sketch(self.place(0))
            });
        };
        let mut rest = self.clone();
        for &(i, _) in &gone {
            rest.walls[i] = None;
        }
        if rest.standing().next().is_none() {
            return Err(Nothing.into());
        }
        for &(i, _) in &gone {
            let (after, wall) = rest.next(i);
            rest.walls[after] = Some(Wall {
                joint: Joint::Crosses,
                ..wall
            });
        }
        // where the walls beside it only touch at this very depth, rounding may keep them apart
        for more in [0.0, 1e-12, 1e-9] {
            let Some(found) = rest.at(rails, self.w + more) else {
                continue;
            };
            // a circle can also meet its new neighbor on its far side, where the outline has never been
            let jumps =
                |&(i, wall): &(usize, Wall)| (found.place(i) - wall.start).len() > fit.chord;
            if !gone.iter().any(jumps) {
                return Ok(found);
            }
        }
        // round corners keep every wall as far from the outline as the others, so the hole closes up
        // here. Other corners can leave a step beside them
        Err(match join {
            CornerJoin::Round => Nothing.into(),
            CornerJoin::Bevel | CornerJoin::Miter => Unclear.in_sketch(first.start),
        })
    }
}

/// One loop of the outline: its rails, and its walls from top to bottom
struct Track {
    rails: Vec<Rail>,
    poses: Vec<Pose>,
}

impl Track {
    /// The rails of a closed loop out of lines and circular arcs, and its walls at the start
    fn new(curves: &[Curve], join: CornerJoin) -> Self {
        let n = curves.len();
        let mut rails = Vec::with_capacity(n);
        let mut walls = Vec::with_capacity(n);
        let mut add = |rail: Rail, joint: Joint, start: V2, span: f64| {
            rails.push(rail);
            walls.push(Some(Wall { joint, start, span }));
        };
        for (i, &c) in curves.iter().enumerate() {
            let before = curves[(i + n - 1) % n];
            let corner = c.from_point();
            let (h, k) = (before.heading(1.0), c.heading(0.0));
            let (a, b) = (h.left(), k.left());
            let slides = |by: V2| Joint::Slides { at: corner, by };
            let is_corner = (b - a).len() > SMOOTH;
            let mut joint = slides(b);
            if is_corner && corner_turn(before, c) > 0.0 {
                joint = Joint::Crosses;
            } else if is_corner {
                // the walls beside a corner that points into the hole part, and others fill the gap
                let tip = match join {
                    CornerJoin::Miter => miter_tip(h, k),
                    CornerJoin::Round | CornerJoin::Bevel => None,
                };
                let line = |way: V2, speed: f64| Rail::Line {
                    at: corner,
                    way,
                    speed,
                };
                if join == CornerJoin::Round {
                    let gap = Rail::Arc {
                        center: corner,
                        radius: 0.0,
                        ccw: false,
                    };
                    add(gap, slides(a), corner, atan2(b.cross(a), a.dot(b)).abs());
                } else if let Some(tip) = tip {
                    add(line(h, 1.0), slides(a), corner, 0.0);
                    add(line(k, 1.0), slides(tip), corner, 0.0);
                } else {
                    let way = (b - a) * (1.0 / (b - a).len());
                    add(line(way, a.dot(way.left())), slides(a), corner, 0.0);
                }
            }
            match c {
                Curve::Arc {
                    center,
                    u,
                    v,
                    sweep,
                    ..
                } => {
                    let round = Rail::Arc {
                        center,
                        radius: u.len(),
                        ccw: u.cross(v) * sweep > 0.0,
                    };
                    add(round, joint, corner, sweep.abs());
                }
                Curve::Line { .. } | Curve::Bezier { .. } => {
                    let flat = Rail::Line {
                        at: corner,
                        way: k,
                        speed: 1.0,
                    };
                    add(flat, joint, corner, (c.to_point() - corner).len());
                }
            }
        }
        Self {
            rails,
            poses: vec![Pose { w: 0.0, walls }],
        }
    }

    /// Follows the walls down to the offset `depth`
    fn follow(&mut self, depth: f64, join: CornerJoin, fit: DraftFit) -> Result<(), ShapeError> {
        let mut now = self.poses[0].clone();
        // every round either goes a step down or ends a wall
        for _ in 0..self.rails.len() + 64 {
            step(self.rails.len())?;
            if now.w >= depth {
                return Ok(());
            }
            let to = if depth - now.w < depth / (STEPS - 1.0) {
                depth
            } else {
                now.w + depth / STEPS
            };
            if let Some(next) = now.at(&self.rails, to) {
                now = next;
                // straight walls need no points in between
                if to < depth {
                    continue;
                }
            } else {
                now = self.end_of(now, to)?.pruned(&self.rails, join, fit)?;
            }
            self.step_to(now.clone(), fit)?;
        }
        Err(Unclear.in_sketch(now.place(0)))
    }

    /// The walls where the first of them runs out, above the offset `high`
    fn end_of(&self, from: Pose, mut high: f64) -> Result<Pose, Limit> {
        let mut last = from;
        for _ in 0..100 {
            step(self.rails.len())?;
            let w = 0.5 * (last.w + high);
            if w <= last.w || w >= high {
                break;
            }
            match last.at(&self.rails, w) {
                Some(p) => last = p,
                None => high = w,
            }
        }
        Ok(last)
    }

    /// Adds the walls at the offset of `to`, and as many between them and the last ones as the bent
    /// edges between walls need
    fn step_to(&mut self, to: Pose, fit: DraftFit) -> Result<(), ShapeError> {
        let mut stack = vec![to];
        while let Some(next) = stack.pop() {
            step(self.rails.len())?;
            let a = &self.poses[self.poses.len() - 1];
            let middle = if next.w - a.w > 4.0 * fit.same {
                a.at(&self.rails, 0.5 * (a.w + next.w))
            } else {
                None
            };
            if let Some(middle) = middle {
                let off = |(i, wall): (usize, Wall)| {
                    (middle.place(i) - (wall.start + next.place(i)) * 0.5).len()
                };
                if a.standing().map(off).fold(0.0, f64::max) > fit.chord / 2.0 {
                    stack.push(next);
                    stack.push(middle);
                    continue;
                }
            }
            if next.w - a.w > fit.same {
                self.poses.push(next);
                continue;
            }
            // an arm with parallel sides closes up everywhere at once
            let closes = |(i, wall): (usize, Wall)| (wall.start - next.place(i)).len() > fit.chord;
            if a.standing().any(closes) {
                return Err(Nothing.into());
            }
            // the first walls stay at the top
            let w = if self.poses.len() == 1 { 0.0 } else { next.w };
            self.poses.pop();
            self.poses.push(Pose { w, ..next });
        }
        Ok(())
    }

    /// The facets of every wall, the same at all levels
    fn facets(&self, tolerance: Tolerance, times: usize) -> Vec<usize> {
        let mut counts = vec![1; self.rails.len()];
        let mut has_few = false;
        for q in &self.poses {
            for (i, wall) in q.standing() {
                let r = self.rails[i].radius(q.w);
                if r > JOIN {
                    counts[i] = tolerance.facets(r, wall.span).max(counts[i]);
                }
            }
            has_few |= q.standing().count() < 3;
        }
        for (n, rail) in counts.iter_mut().zip(&self.rails) {
            if let Rail::Arc { .. } = rail {
                // the last one or two walls of a loop still need three points
                *n = (*n).max(if has_few { 3 } else { 1 }) * times;
            }
        }
        counts
    }

    /// Adds the walls of the loop, and its points at every level to `floors`
    fn build(
        &self,
        plan: &DraftPlan,
        counts: &[usize],
        soup: &mut Soup,
        floors: &mut [Vec<Vec<PointId>>],
    ) -> Result<(), ShapeError> {
        let DraftPlan { levels, lean, fit } = plan;
        let sum: usize = counts.iter().sum();
        check_triangles(2 * sum * (levels.len() - 1))?;
        if sum > MOST_POINTS || 2 * sum * levels.len() > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        let mut above: Vec<PointId> = Vec::new();
        let mut at = 0;
        for (&level, floor) in levels.iter().zip(floors) {
            step(sum)?;
            while self
                .poses
                .get(at + 1)
                .is_some_and(|p| p.w <= level + fit.same)
            {
                at += 1;
            }
            let own = &self.poses[at];
            let pose = if (own.w - level).abs() <= fit.same {
                own.clone()
            } else {
                own.at(&self.rails, level)
                    .ok_or_else(|| Unclear.in_sketch(own.place(0)))?
            };
            // one number per facet of every rail. Facets without length repeat that of the next wall
            let mut here: Vec<Option<PointId>> = Vec::with_capacity(sum);
            for ((&rail, wall), &n) in self.rails.iter().zip(&pose.walls).zip(counts) {
                let wall = wall.filter(|x| rail.length(x.span, pose.w) > SPECK);
                here.extend((0..n).map(|j| {
                    let p = facet_place(rail, wall?, j, n);
                    Some(soup.points.push(p.at_height(-level / lean)))
                }));
            }
            let mut loop_ids: Vec<PointId> = here.iter().flatten().copied().collect();
            let mut next = *loop_ids.first().ok_or(Nothing)?;
            let mut here: Vec<PointId> = here
                .into_iter()
                .rev()
                .map(|id| {
                    next = id.unwrap_or(next);
                    next
                })
                .collect();
            here.reverse();
            for i in 0..above.len() {
                let j = (i + 1) % above.len();
                soup.quad(if fit.wider {
                    [above[i], above[j], here[j], here[i]]
                } else {
                    [here[i], here[j], above[j], above[i]]
                });
            }
            above = here;
            if fit.wider {
                loop_ids.reverse();
            }
            floor.push(loop_ids);
        }
        Ok(())
    }
}

/// Where facet `j` of `n` starts on a wall
fn facet_place(rail: Rail, wall: Wall, j: usize, n: usize) -> V2 {
    if j == 0 {
        return wall.start;
    }
    let share = wall.span * j as f64 / n as f64;
    match rail {
        Rail::Line { way, .. } => wall.start + way * share,
        Rail::Arc { center, ccw, .. } => {
            let (s, c) = sin_cos(share * if ccw { 1.0 } else { -1.0 });
            let u = wall.start - center;
            center + u * c + u.left() * s
        }
    }
}

/// What all loops of a hole have in common
struct DraftPlan {
    /// The offsets at which they have points, from zero down to the bottom
    levels: Vec<f64>,
    /// How much the offset grows per mm of depth
    lean: f64,
    fit: DraftFit,
}

impl DraftPlan {
    /// The walls of all loops at all levels, closed at the top and bottom
    fn solid(
        &self,
        tracks: &[Track],
        tolerance: Tolerance,
        times: usize,
    ) -> Result<Solid, ShapeError> {
        let mut soup = Soup::default();
        let mut floors: Vec<Vec<Vec<PointId>>> = vec![Vec::new(); self.levels.len()];
        for t in tracks {
            t.build(self, &t.facets(tolerance, times), &mut soup, &mut floors)?;
        }
        for (i, floor) in floors.iter().enumerate() {
            let flat: Vec<Vec<V2>> = floor
                .iter()
                .map(|l| {
                    let places = l.iter().map(|&id| soup.points[id]);
                    places.map(|p| v2(p.x, p.y)).collect()
                })
                .collect();
            let start = flat[0][0];
            // a loop that meets itself or another one has come apart into several, or has closed up. A
            // hole that is not inside has passed through the outline
            let area = Region::new(flat).map_err(|e| match (e.kind, e.place) {
                (SelfCrossing | StrayHole, Some(Place::Sketch(p))) => Touching.in_sketch(p),
                (SelfCrossing | StrayHole, _) => Touching.in_sketch(start),
                _ => e,
            })?;
            let is_top = i == 0;
            if !is_top && i + 1 < floors.len() {
                continue;
            }
            let ids: Vec<PointId> = floor.iter().flatten().copied().collect();
            for t in area.triangles()? {
                let [a, b, c] = t.map(|p| ids[p.row()]);
                soup.triangle(if is_top { [a, b, c] } else { [c, b, a] });
            }
        }
        let s = Solid::from_triangles(soup.points, soup.triangles, None)?;
        // walls that ran through each other on the way and apart again
        match s.self_crossing()? {
            Some(at) => Err(Touching.in_sketch(v2(at.x, at.y))),
            None => Ok(s),
        }
    }
}

impl Profile {
    /// The body that a hole with leaning walls takes away, below the x-y plane
    ///
    /// At the depth `z` it is the outline offset inward by `z` times `lean`, or outward when `lean` is
    /// negative
    pub(super) fn drafted(
        &self,
        depth: f64,
        lean: f64,
        join: CornerJoin,
        tolerance: Tolerance,
    ) -> Result<Solid, ShapeError> {
        let wider = lean < 0.0;
        let lean = lean.abs();
        let fit = DraftFit {
            chord: tolerance.chord,
            same: SPECK * lean / (1.0 + lean * lean).sqrt(),
            wider,
        };
        let mut tracks = Vec::with_capacity(self.loops().len());
        for outline in self.loops() {
            let mut arcs: Vec<Curve> = Vec::new();
            let turned;
            let l = if wider {
                turned = outline.reversed();
                &turned
            } else {
                outline
            };
            for c in l.curves() {
                arcs.extend(c.as_arcs(OFFSET_FIT.max(tolerance.chord / 10.0))?);
            }
            let mut track = Track::new(&arcs, join);
            track.follow(depth * lean, join, fit)?;
            tracks.push(track);
        }
        // all loops need their points at the same depths
        let mut all: Vec<f64> = tracks.iter().flat_map(|t| &t.poses).map(|p| p.w).collect();
        all.sort_by(f64::total_cmp);
        let mut levels: Vec<f64> = Vec::with_capacity(all.len());
        for w in all {
            if levels.last().is_none_or(|last| w - last > fit.same) {
                levels.push(w);
            }
        }
        if let Some(last) = levels.last_mut() {
            *last = depth * lean;
        }
        let plan = DraftPlan { levels, lean, fit };
        // walls that come closer than the chord can cross as facets, although they stay apart
        let mut first: Option<ShapeError> = None;
        for times in FACET_TIMES {
            let e = match plan.solid(&tracks, tolerance, times) {
                Ok(made) => return Ok(made),
                Err(e) => first.unwrap_or(e),
            };
            if e.kind != Touching {
                return Err(e);
            }
            first = Some(e);
        }
        Err(first.unwrap_or(Nothing.into()))
    }
}
