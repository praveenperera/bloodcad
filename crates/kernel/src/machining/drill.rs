//! Round holes into a finished solid

use std::f64::consts::PI;

use super::error::{
    FeatureError,
    FeatureErrorKind::{Backwards, BadAngle, BadSize, Buried, Missed},
};
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::error::ShapeErrorKind::{Nothing, OutOfReach};
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Side, Triangle};
use crate::plane::{Direction, Plane};
use crate::primitive::{RoundOptions, cylinder};
use crate::solid::Solid;
use crate::solid::solid_angle;
use crate::surface::Surface;
use crate::sweep::stepped_rod;
use crate::tolerance::{LEVEL, REACH, SPECK, Tolerance};
use crate::trig::tan;
use crate::vector::{V2, V3, v2, v3};

/// How far a head reaches in front of a mouth that lies in the open, in mm
const IN_FRONT: f64 = 0.5;

/// The widening where a drill enters
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrillHead {
    /// None, the hole has one radius
    Plain,
    /// A flat step for the head of a cap screw
    Counterbore {
        /// The radius of the step
        radius: f64,
        /// How far down the step is
        depth: f64,
    },
    /// A cone for a flat head screw
    Countersink {
        /// The radius at the surface
        radius: f64,
        /// The full angle of the cone, usually 90
        degrees: f64,
    },
}

/// Where and how deep to drill
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrillOptions {
    /// The place of the mouth. Without a depth, any point on the axis of the hole
    pub at: V3,
    /// The way in which the drill moves, so down for a hole from the top of a part
    pub axis: Direction,
    /// The radius of the hole
    pub radius: f64,
    /// How deep, or `None` to go through the whole solid
    pub depth: Option<f64>,
    /// Widens the hole where the drill enters. It needs `at` to lie on the surface there
    pub head: DrillHead,
    /// How closely the facets follow the round wall
    pub tolerance: Tolerance,
}

impl DrillOptions {
    /// A plain hole through the whole solid
    pub fn through(at: V3, axis: Direction, radius: f64) -> Self {
        Self {
            at,
            axis,
            radius,
            depth: None,
            head: DrillHead::Plain,
            tolerance: Tolerance::STANDARD,
        }
    }

    /// Only a drill that goes through and has no head can start from outside
    fn starts_outside(&self) -> bool {
        self.depth.is_none() && self.head == DrillHead::Plain
    }

    fn widest(&self) -> f64 {
        match self.head {
            DrillHead::Plain => self.radius,
            DrillHead::Counterbore { radius, .. } | DrillHead::Countersink { radius, .. } => radius,
        }
    }

    /// How far down the head reaches, 0 without one
    fn foot(&self) -> f64 {
        match self.head {
            DrillHead::Plain => 0.0,
            DrillHead::Counterbore { depth, .. } => depth,
            DrillHead::Countersink { radius, degrees } => {
                (radius - self.radius) / tan(degrees * PI / 360.0)
            }
        }
    }

    fn check(&self) -> Result<(), FeatureError> {
        let is_size = |x: f64| x > SPECK && x <= REACH;
        if !is_size(self.radius) {
            return Err(BadSize.into());
        }
        if !self.at.is_in_reach() {
            return Err(super::FeatureErrorKind::Shape(OutOfReach).into());
        }
        if !self.depth.is_none_or(is_size) {
            return Err(BadSize.into());
        }
        // a step that is narrower than the facets are off would not be round
        let is_head = |x: f64| x > self.radius + self.tolerance.chord && x <= REACH;
        match self.head {
            DrillHead::Counterbore { radius, depth } if !(is_head(radius) && is_size(depth)) => {
                return Err(BadSize.into());
            }
            DrillHead::Countersink { radius, .. } if !is_head(radius) => {
                return Err(BadSize.into());
            }
            DrillHead::Countersink { degrees, .. } if !(10.0..=170.0).contains(&degrees) => {
                return Err(BadAngle.into());
            }
            _ => {}
        }
        // a head below the floor would make the hole deeper than it is asked to be
        if self.depth.is_some_and(|depth| self.foot() > depth + SPECK) {
            return Err(BadSize.into());
        }
        Ok(())
    }

    /// The outline of the tool, from its axis around it and back, by the way from the mouth
    ///
    /// It has the radius of the hole from `start`, and that of the head from `above`
    fn outline(&self, start: f64, above: f64, end: f64) -> Vec<V2> {
        let r = self.radius;
        let has_shaft = above - start > SPECK;
        let mut side = vec![v2(0.0, start)];
        if self.head == DrillHead::Plain || has_shaft {
            side.push(v2(r, start));
        }
        if self.head != DrillHead::Plain && has_shaft {
            side.push(v2(r, above));
        }
        match self.head {
            DrillHead::Plain => {}
            DrillHead::Counterbore { radius, depth } => {
                side.extend([v2(radius, above), v2(radius, depth)]);
                if end - depth > SPECK {
                    side.push(v2(r, depth));
                }
            }
            DrillHead::Countersink { radius, .. } => {
                side.extend([v2(radius, above), v2(radius, 0.0), v2(r, self.foot())]);
            }
        }
        let foot = self.foot();
        // a hole that ends in its head has no part below it
        if self.head == DrillHead::Plain || end - foot > SPECK {
            side.extend([v2(r, end), v2(0.0, end)]);
        } else {
            side.push(v2(0.0, foot));
        }
        side
    }
}

/// Whether the axis of a drill was seen to go into the material at the mouth
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Seen,
    /// The mouth lies in the open, so the drill can still miss the solid
    Open,
}

impl Solid {
    /// Cuts a round hole
    ///
    /// On a slope or beside a wall, the drill also takes away what stands over the mouth. With a
    /// depth or a head, the axis has to enter the solid at the mouth. One that leaves it there
    /// fails with `Backwards`, and a mouth inside the solid, or an axis along its surface, with
    /// `Buried`. A hole that misses the solid fails with `Missed`, also when it does so only by its
    /// direction. A head that is wider than the hole by less than the tolerance, or that goes deeper
    /// than a hole with a depth, fails with `BadSize`
    pub fn drill(&self, options: &DrillOptions) -> Result<Self, FeatureError> {
        let o = options;
        o.check()?;
        let along = o.axis.vector();
        let heights = || self.points().iter().map(|&p| (p - o.at).dot(along));
        let low = heights().fold(f64::INFINITY, f64::min);
        let high = heights().fold(f64::NEG_INFINITY, f64::max);
        let entry = if o.starts_outside() {
            None
        } else {
            let round = self.gap_to_round(o.at, along, o.tolerance.chord.max(0.01));
            Some(self.check_mouth(o.at, along, 2.0 * round)?)
        };
        let end = o.depth.unwrap_or(high + 1.0);
        let place = Affine::onto(Plane::facing(o.at, o.axis)?);
        // material that is only behind the mouth is no reason to drill
        let ahead = if entry.is_none() { low - 1.0 } else { 0.0 };
        if end <= ahead {
            return Err(Missed.at(o.at));
        }
        // a drill that enters the solid at its mouth finds something there
        if entry == Some(Entry::Open) {
            let shaft = upright(o.widest(), ahead, end - ahead, o.tolerance)?;
            self.check_reached(&shaft.moved(place)?)?;
        }
        let above = match entry {
            None => low - 1.0,
            Some(_) => -self.standing_over(place, o.widest(), low, o.tolerance)?,
        };
        // a part that begins below the mouth is no reason to begin the shaft below the head
        let start = if o.depth.is_none() {
            above.min(low - 1.0)
        } else {
            above
        };
        let tool = stepped_rod(&o.outline(start, above, end), o.tolerance)?;
        self.machined_by(&tool.moved(place)?)
    }

    /// The share of all directions from a point that lead into the solid: 1 inside, 0 outside, a
    /// half on a face
    fn share_around(&self, p: V3) -> f64 {
        let sum: f64 = self
            .places()
            // seen from a point on it, a triangle has no side
            .filter(|&t| point_triangle_gap2(p, t) >= LEVEL * LEVEL)
            .map(|t| solid_angle(t, p))
            .sum();
        sum / (4.0 * PI)
    }

    /// Refuses a mouth where the axis does not go from air into the solid
    ///
    /// The facets of a round face lie a little beside the true one, so a mouth may be up to `reach`
    /// off the surface. The nearest place where both sides differ decides, because another part of
    /// the solid may be close
    fn check_mouth(&self, at: V3, along: V3, reach: f64) -> Result<Entry, FeatureError> {
        let mut step = 0.001;
        loop {
            let behind = self.share_around(at - along * step);
            let ahead = self.share_around(at + along * step);
            // a point on a wall beside the mouth counts as half inside
            if ahead > behind + 0.25 {
                return Ok(Entry::Seen);
            }
            if behind > ahead + 0.25 {
                return Err(Backwards.at(at));
            }
            // a half on both sides is an axis along the surface, which enters nothing
            if step >= reach {
                return if ahead > 0.25 {
                    Err(Buried.at(at))
                } else {
                    Ok(Entry::Open)
                };
            }
            step = (2.0 * step).min(reach);
        }
    }

    /// How far the drill has to start before the mouth to come from open air
    ///
    /// On a slope or beside a wall, material stands over the mouth and would close it. What hangs
    /// above without touching the mouth, such as the other arm of a bracket, is not in the way.
    /// `place` takes the z axis to the axis of the hole, and `low` is the start of the solid along
    /// it, which lies after a mouth in the open
    fn standing_over(
        &self,
        place: Affine,
        radius: f64,
        low: f64,
        tolerance: Tolerance,
    ) -> Result<f64, FeatureError> {
        let air = (1.0 - low).max(IN_FRONT);
        if low > -2.0 * LEVEL {
            return Ok(air);
        }
        let shaft = upright(radius, low - 1.0, 1.0 - low - LEVEL, tolerance)?;
        let over = match self.intersect(&shaft.moved(place)?) {
            Err(e) if e.kind == Nothing => return Ok(air),
            over => over?.proven_made()?,
        };
        let mut top: f64 = 0.0;
        let mut hanging = Vec::new();
        for piece in over.bodies()? {
            let heights = || {
                let up = |p: &V3| -(*p - place.origin).dot(place.z);
                piece.points().iter().map(up)
            };
            let least = heights().fold(f64::INFINITY, f64::min);
            if least < 4.0 * SPECK {
                top = heights().fold(top, f64::max);
            } else {
                hanging.push(least);
            }
        }
        // halfway to the next material above
        let next = hanging.into_iter().filter(|&h| h > top).fold(air, f64::min);
        Ok(f64::midpoint(top, next))
    }

    /// How far the true face may be from a point on its facets, measured along an axis
    ///
    /// It is at least `least` away in the direction of the face. An axis that leans to the face has
    /// further to go
    fn gap_to_round(&self, at: V3, along: V3, least: f64) -> f64 {
        let here = Bounds::point(at);
        let mut nearest = f64::INFINITY;
        let mut best = Triangle::new(0);
        for t in self.triangles() {
            let corners = self.triangle(t);
            if Bounds::of(&corners).gap2(here) >= nearest {
                continue;
            }
            let gap = point_triangle_gap2(at, corners);
            if gap < nearest {
                (nearest, best) = (gap, t);
            }
        }
        // a flat face is where its triangles are, also beside a round one
        let facet = match self.surface_at(best.side(0)) {
            Surface::Flat { .. } => Vec::new(),
            _ => self.facet(best),
        };
        let sides = || facet.iter().flat_map(|t| t.sides());
        // a flat face with sharp edges only, such as a plate full of holes, has none of these
        let bends: Vec<Side> = sides()
            .filter(|&h| self.is_smooth(h) && !self.is_level(h))
            .collect();
        let across = |h: Side, k: Side| {
            let wide = (self.corner(k) - self.corner(h)).cross(self.along(h));
            self.sag(h, wide.len())
        };
        let most = bends
            .iter()
            .flat_map(|&h| sides().map(move |k| across(h, k)))
            .fold(least, f64::max);
        most / self.normal(best).unit().dot(along).abs().max(0.1)
    }
}

/// A rod around the z axis that begins at a height
fn upright(
    radius: f64,
    from: f64,
    height: f64,
    tolerance: Tolerance,
) -> Result<Solid, FeatureError> {
    let options = RoundOptions {
        at: v3(0.0, 0.0, from),
        tolerance,
        ..RoundOptions::default()
    };
    Ok(cylinder(radius, height, options)?)
}
