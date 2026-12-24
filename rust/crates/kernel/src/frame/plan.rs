//! Points and bars that make sense together, and the balls and rods for them

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use super::error::FrameErrorKind::{
    Apart, BadBall, BadCount, BadRadius, Empty, NoLength, NoPoint, OutOfReach, PassesPoint,
    SameBar, SamePlace, SmallBall, UnusedPoint,
};
use super::{BarRadius, FrameError, rod};
use crate::bounds::Bounds;
use crate::gap::point_segment_gap2;
use crate::ids::{Id, Table, id};
use crate::plane::Direction;
use crate::primitive::{RingOptions, sphere};
use crate::solid::Solid;
use crate::tolerance::{REACH, Tolerance};
use crate::tree::BoxTree;
use crate::trig::cos;
use crate::vector::{V3, v3};

/// Two points closer than this are one place, in mm
const SPOT: f64 = 0.01;

/// How much larger than its thickest bar a ball is. The bars come out of it at a clear angle then
const BALL: f64 = 1.15;

/// The least that it has to be larger, between its facets
const LEAST_BALL: f64 = 1.05;

/// How far from the point a bar starts inside of its ball, in radii, so that two in one line do not
/// touch
const BAR_START: f64 = 0.25;

/// The balls are turned like this, as facets in line with those of an upright bar make hard work for
/// a Boolean
const BALL_TILT: V3 = v3(0.36, 0.48, 0.8);

id! {
    /// A point of a frame
    Joint
}

#[derive(Clone, Copy)]
struct Bar {
    from: Joint,
    to: Joint,
    radius: f64,
}

/// The ball around a point
#[derive(Clone, Copy)]
struct Ball {
    size: f64,
    /// The radius that its facets nowhere cut into
    inner: f64,
}

impl Ball {
    /// How far from its middle a ball covers a bar in full width
    fn covers(self, radius: f64) -> f64 {
        (self.inner * self.inner - radius * radius).sqrt()
    }
}

/// Bars that have a length, and points that all have a bar and lie apart from each other and from
/// other bars
pub(super) struct Plan {
    points: Table<Joint, V3>,
    bars: Vec<Bar>,
    spots: BoxTree,
}

impl Plan {
    pub(super) fn new(
        points: &[V3],
        bars: &[(usize, usize)],
        radius: BarRadius,
    ) -> Result<Self, FrameError> {
        if bars.is_empty() {
            return Err(Empty.into());
        }
        if let BarRadius::Each(all) = radius
            && all.len() != bars.len()
        {
            let (bars, radii) = (bars.len(), all.len());
            return Err(BadCount { bars, radii }.into());
        }
        if let Some(point) = points.iter().position(|p| !p.is_in_reach()) {
            return Err(OutOfReach { point }.into());
        }
        let points: Table<Joint, V3> = points.to_vec().into();
        let plan = Self {
            bars: bars_between(&points, bars, radius)?,
            spots: BoxTree::new(points.iter().map(|&p| Bounds::point(p)).collect()),
            points,
        };
        plan.check_places()?;
        Ok(plan)
    }

    fn ends(&self, bar: Bar) -> [V3; 2] {
        [self.points[bar.from], self.points[bar.to]]
    }

    /// Refuses points in one place, and bars that pass a point
    fn check_places(&self) -> Result<(), FrameError> {
        let (mut work, mut found) = (Vec::new(), Vec::new());
        let mut beside = |around: Bounds| -> Vec<Joint> {
            found.clear();
            self.spots
                .collect(around.grown(SPOT), &mut work, &mut found);
            found.iter().map(|&i| Joint::new(i as usize)).collect()
        };
        for (i, &p) in self.points.numbered() {
            let is_same = |&k: &Joint| k > i && (self.points[k] - p).len() < SPOT;
            if let Some(k) = beside(Bounds::point(p)).into_iter().find(is_same) {
                let (first, second) = (i.row(), k.row());
                return Err(SamePlace { first, second }.at(p));
            }
        }
        for (bar, &b) in self.bars.iter().enumerate() {
            let ends = self.ends(b);
            let is_passed = |&k: &Joint| {
                k != b.from && k != b.to && point_segment_gap2(self.points[k], ends) < SPOT * SPOT
            };
            let around = Bounds::point(ends[0]).with(ends[1]);
            if let Some(k) = beside(around).into_iter().find(is_passed) {
                let point = k.row();
                return Err(PassesPoint { bar, point }.at(self.points[k]));
            }
        }
        Ok(())
    }

    /// Whether bars lead from the first point to all others
    pub(super) fn is_linked(&self) -> bool {
        let mut beside: Table<Joint, Vec<Joint>> = Table::filled(self.points.len(), Vec::new());
        for b in &self.bars {
            beside[b.from].push(b.to);
            beside[b.to].push(b.from);
        }
        let mut is_reached = Table::filled(self.points.len(), false);
        let first = Joint::new(0);
        is_reached[first] = true;
        let mut work = vec![first];
        while let Some(p) = work.pop() {
            for &k in &beside[p] {
                if !is_reached[k] {
                    is_reached[k] = true;
                    work.push(k);
                }
            }
        }
        is_reached.iter().all(|&r| r)
    }

    /// Refuses a joined frame in several bodies
    pub(super) fn check_joined(&self, made: &Solid) -> Result<(), FrameError> {
        let bodies = made.bodies()?;
        if bodies.len() == 1 {
            return Ok(());
        }
        let first = self.points[Joint::new(0)];
        for b in bodies.iter().filter(|b| b.contains(first)) {
            if let Some((i, &p)) = self.points.numbered().find(|(_, p)| !b.contains(**p)) {
                return Err(Apart { point: i.row() }.at(p));
            }
        }
        Ok(())
    }

    /// The balls of all points, each large enough for its thickest bar
    fn balls(
        &self,
        ball: Option<f64>,
        tolerance: Tolerance,
    ) -> Result<Table<Joint, Ball>, FrameError> {
        let mut thickest = Table::filled(self.points.len(), 0.0f64);
        for b in &self.bars {
            for p in [b.from, b.to] {
                thickest[p] = thickest[p].max(b.radius);
            }
        }
        let size_for = |(p, &r): (Joint, &f64)| {
            // facets are closest to the middle between their corners, along both ways around the ball
            let facets = tolerance.facets(ball.unwrap_or(BALL * r), TAU);
            let flat = cos(PI / facets as f64);
            let size = ball.unwrap_or(BALL * r / (flat * flat));
            let least = LEAST_BALL * r / (flat * flat);
            let own = Ball {
                size,
                inner: size * flat * flat,
            };
            (p, least, own)
        };
        let balls: Vec<(Joint, f64, Ball)> = thickest.numbered().map(size_for).collect();
        // all balls have one size, so the point that needs the largest one tells what works
        let small = balls
            .iter()
            .filter(|(_, least, own)| own.size < *least)
            .reduce(|worst, next| if next.1 > worst.1 { next } else { worst });
        if let Some(&(p, least, _)) = small {
            let point = p.row();
            return Err(SmallBall { point, least }.at(self.points[p]));
        }
        Ok(balls.into_iter().map(|(_, _, own)| own).collect())
    }

    /// The balls and bars, with those that are close together in space also close in the list. So
    /// the joins of neighbors stay small for as long as they can
    pub(super) fn pieces(
        &self,
        ball: Option<f64>,
        tolerance: Tolerance,
    ) -> Result<Vec<Solid>, FrameError> {
        if ball.is_some_and(|size| !(size > 0.0 && size <= REACH)) {
            return Err(BadBall.into());
        }
        let balls = self.balls(ball, tolerance)?;
        let order: Vec<Joint> = self
            .spots
            .order
            .iter()
            .map(|&i| Joint::new(i as usize))
            .collect();
        let mut rank = Table::filled(order.len(), 0usize);
        for (i, &p) in order.iter().enumerate() {
            rank[p] = i;
        }
        let mut starting: Table<Joint, Vec<Bar>> = Table::filled(order.len(), Vec::new());
        for &b in &self.bars {
            let first = if rank[b.from] < rank[b.to] {
                b.from
            } else {
                b.to
            };
            starting[first].push(b);
        }
        let axis = Direction::new(BALL_TILT)?;
        let mut out = Vec::with_capacity(self.points.len() + self.bars.len());
        for p in order {
            let options = RingOptions {
                at: self.points[p],
                axis,
                tolerance,
            };
            out.push(sphere(balls[p].size, options)?);
            for &b in &starting[p] {
                let [from, to] = self.ends(b);
                let way = to - from;
                let start = way.unit() * (BAR_START * b.radius);
                // what is longer than this is also longer than both starts
                let hidden = balls[b.from].covers(b.radius) + balls[b.to].covers(b.radius);
                if way.len() > hidden {
                    out.push(rod(from + start, to - start, b.radius, tolerance)?);
                }
            }
        }
        Ok(out)
    }
}

/// The bars, each with two ends of its own and a radius, and no point left without one
fn bars_between(
    points: &Table<Joint, V3>,
    bars: &[(usize, usize)],
    radius: BarRadius,
) -> Result<Vec<Bar>, FrameError> {
    let mut is_used = Table::filled(points.len(), false);
    let mut seen: HashMap<(Joint, Joint), usize> = HashMap::new();
    let mut out = Vec::with_capacity(bars.len());
    for (bar, &(from, to)) in bars.iter().enumerate() {
        for point in [from, to] {
            if point >= points.len() {
                return Err(NoPoint { bar, point }.into());
            }
        }
        let (from, to) = (Joint::new(from), Joint::new(to));
        is_used[from] = true;
        is_used[to] = true;
        if from == to {
            return Err(NoLength { bar }.at(points[from]));
        }
        let middle = (points[from] + points[to]) * 0.5;
        if let Some(first) = seen.insert((from.min(to), from.max(to)), bar) {
            return Err(SameBar { first, second: bar }.at(middle));
        }
        let radius = match radius {
            BarRadius::Even(r) => r,
            BarRadius::Each(all) => all[bar],
        };
        if !(radius > SPOT && radius <= REACH) {
            return Err(BadRadius { bar }.at(middle));
        }
        out.push(Bar { from, to, radius });
    }
    match is_used.numbered().find(|(_, is_used)| !**is_used) {
        Some((p, _)) => Err(UnusedPoint { point: p.row() }.at(points[p])),
        None => Ok(out),
    }
}
