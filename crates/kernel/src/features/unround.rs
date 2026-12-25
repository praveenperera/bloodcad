//! Rounds and chamfers turned back into sharp edges

mod joined;
mod strips;

use crate::heal::RemoveError;
use crate::ids::{PointId, Table, Triangle};
use crate::moments::Moments;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::FaceId;
use crate::trig::sin;
use crate::vector::{ORIGIN, V3, v3};

use super::rims::Rims;
use super::rolled::{OFF, RollingBall};
use super::rounds::LEAST_TURN;
use crate::order::by_key;
use joined::{FacetFill, Joined, SharpEdges};

pub(super) use strips::{StripSides, Strips};

/// So many times its radius the sides of a round may be away from the edge that it replaced. 4 is a
/// turn of 152 degrees
const SPIKE: f64 = 4.0;

/// The faces at a point of a rim
#[derive(Clone, Debug, Default)]
struct RimPlace {
    /// Those that it is on
    own: Vec<FaceId>,
    /// Their triangles there
    beside: Vec<Triangle>,
    /// The other sides of the strips there
    across: Vec<FaceId>,
    /// Those that may be the other side, where one strip runs along several edges
    maybe: Vec<FaceId>,
    /// The radius of the round there
    ball: Option<f64>,
}

/// Where the faces that stay end at the strips
struct StripRims<'r, 't, 's> {
    rims: &'r Rims<'t, 's>,
    /// The sides of each face along the strips
    lines: Table<FaceId, Vec<[PointId; 2]>>,
    at: Table<PointId, RimPlace>,
    slack: f64,
}

/// Where the place lies at which a ball touches a face
#[derive(Clone, Copy, Debug)]
struct RimTouch {
    /// How far it is from the rim of that face
    gap: f64,
    /// The nearest point of the rim
    near: PointId,
    /// The point where the rim ends before the place
    end: Option<PointId>,
}

/// Where a point of a rim goes, and the faces that meet there
struct RimCorner {
    to: V3,
    on: Vec<FaceId>,
}

/// A solid without some rounds
pub(super) struct Sharpened {
    pub(super) solid: Solid,
    /// The middle of each piece of the edges that came back
    pub(super) edges: Vec<V3>,
    /// How long these edges are together, in mm
    pub(super) length: f64,
    /// A point whose new edge is too far away for one that was rounded
    spike: Option<V3>,
}

impl Sharpened {
    /// The solid with its sharp edges
    ///
    /// The sides of a round that turns nearly back meet far away in a spike, which is no edge that
    /// was rounded, so this fails with `NoEdge`
    pub(super) fn into_edges(self) -> Result<Solid, RemoveError> {
        match self.spike {
            Some(p) => Err(RemoveError::NoEdge(p)),
            None => Ok(self.solid),
        }
    }
}

fn add_once(all: &mut Vec<FaceId>, f: FaceId) {
    if !all.contains(&f) {
        all.push(f);
    }
}

impl Rims<'_, '_> {
    /// Takes strips between faces away and lets the faces beside them meet again
    ///
    /// `gone` marks the triangles of the strips: rounds, chamfers and the corners where several
    /// meet. Each point of their rims moves to the place where the surfaces beside the strip meet.
    /// The other triangles only get longer, so nothing is cut. Fails with `NoEdge` when these
    /// surfaces do not meet nearby, or when something else than such strips is marked
    pub(super) fn sharpened(&self, gone: &Table<Triangle, bool>) -> Result<Sharpened, RemoveError> {
        let s = self.t.solid();
        let strips = Strips::new(self, gone)?;
        let rims = self.rims_of_strips(&strips, gone);
        let mut joined = SharpEdges::new(s);
        let mut spike = None;
        for (h, &back) in s.pair().numbered() {
            if gone[h.triangle()] || !gone[back.triangle()] {
                continue;
            }
            for v in [s.corners()[h], s.corners()[h.after()]] {
                if joined.has(v) {
                    continue;
                }
                let corner = rims.within_rims(v, rims.corner_of(v)?);
                if let Some(radius) = rims.at[v].ball
                    && (corner.to - s.points()[v]).len() > SPIKE * radius
                {
                    spike.get_or_insert(s.points()[v]);
                }
                joined.add(v, corner, 2.0 * rims.slack);
            }
        }
        // facets that stay as they are bring the wall back as it was. Where that leaves a fold, they
        // bend around the new edge
        let Joined {
            solid,
            edges,
            length,
        } = joined
            .closed(self.t, gone, rims.slack, FacetFill::Whole)
            .or_else(|_| joined.closed(self.t, gone, rims.slack, FacetFill::Bent))?;
        Ok(Sharpened {
            solid,
            edges,
            length,
            spike,
        })
    }

    fn rims_of_strips(
        &self,
        strips: &Strips,
        gone: &Table<Triangle, bool>,
    ) -> StripRims<'_, '_, '_> {
        let (t, s) = (self.t, self.t.solid());
        let mut is_rim: Table<PointId, bool> = Table::filled(s.points().len(), false);
        for (h, &v) in s.corners().numbered() {
            is_rim[v] |= gone[h.triangle()];
        }
        let mut at = Table::filled(s.points().len(), RimPlace::default());
        let mut lines = Table::filled(t.faces().len(), Vec::new());
        for (h, &v) in s.corners().numbered().filter(|(_, v)| is_rim[**v]) {
            let f = t.face_of()[h.triangle()];
            let place: &mut RimPlace = &mut at[v];
            if !gone[h.triangle()] {
                add_once(&mut place.own, f);
                place.beside.push(h.triangle());
                if gone[s.pair()[h].triangle()] {
                    lines[f].push([v, s.corners()[h.after()]]);
                }
                continue;
            }
            place.ball = strips.radius[f].or(place.ball);
            match &strips.sides[f] {
                StripSides::Both(sides) => {
                    sides.iter().for_each(|&a| add_once(&mut place.across, a))
                }
                StripSides::Some(sides) => {
                    sides.iter().for_each(|&a| add_once(&mut place.maybe, a))
                }
            }
        }
        StripRims {
            rims: self,
            lines,
            at,
            slack: 1e-6 * (1.0 + s.bounds().size().len()) + 4.0 * s.rounding(),
        }
    }
}

impl StripRims<'_, '_, '_> {
    fn point(&self, v: PointId) -> V3 {
        self.rims.t.solid().points()[v]
    }

    /// Where the ball of the round at a point touches a face beside it
    fn touch(&self, v: PointId, f: FaceId) -> Option<RimTouch> {
        let at = &self.at[v];
        let radius = at.ball?;
        let p = self.point(v);
        let mut best: Option<RimTouch> = None;
        for &o in &at.own {
            for outside in [true, false] {
                let ball = RollingBall {
                    one: self.rims.surface(o),
                    two: self.rims.surface(f),
                    outside,
                };
                if !ball.gap(p, radius).is_some_and(|gap| gap <= OFF) {
                    continue;
                }
                let Some(place) = ball.of_size(p, radius) else {
                    continue;
                };
                let touch = place.middle + place.two * radius;
                for &[a, b] in &self.lines[f] {
                    let (from, way) = (self.point(a), self.point(b) - self.point(a));
                    let along = (touch - from).dot(way) / way.dot(way);
                    let gap = (touch - (from + way * along.clamp(0.0, 1.0))).len();
                    if best.is_none_or(|least| gap < least.gap) {
                        best = Some(RimTouch {
                            gap,
                            near: if along < 0.5 { a } else { b },
                            end: if along <= 0.0 {
                                Some(a)
                            } else if along >= 1.0 {
                                Some(b)
                            } else {
                                None
                            },
                        });
                    }
                }
            }
        }
        best
    }

    fn walls(&self, v: PointId, faces: &[FaceId]) -> Vec<Surface> {
        faces.iter().map(|&f| self.wall_at(v, f)).collect()
    }

    fn meeting(&self, v: PointId, on: Vec<FaceId>) -> Result<RimCorner, RemoveError> {
        let to = meeting(&self.walls(v, &on), self.point(v), self.slack)?;
        Ok(RimCorner { to, on })
    }

    fn with(&self, on: &[FaceId], f: FaceId) -> Vec<FaceId> {
        [on, &[f]].concat()
    }

    /// The faces that a point ends on for sure: its own, and the other side of each strip there
    fn sure_at(&self, v: PointId) -> Vec<FaceId> {
        let at = &self.at[v];
        let mut on: Vec<FaceId> = Vec::new();
        for &f in &at.own {
            if !self.rims.has_flush(&on, f) {
                on.push(f);
            }
        }
        for &a in &at.across {
            // a face that a strip was fitted to can end before the point, where the next one goes on
            // from it
            let mut next = a;
            let mut least = self.touch(v, a).map_or(f64::INFINITY, |own| own.gap);
            for &b in at.across.iter().chain(&at.maybe) {
                let runs_on = || self.rims.of(a).iter().any(|r| r.smooth && r.other == b);
                if let Some(other) = self.touch(v, b)
                    && other.gap < least
                    && runs_on()
                {
                    (next, least) = (b, other.gap);
                }
            }
            if !self.rims.has_flush(&on, next) {
                on.push(next);
            }
        }
        on
    }

    /// Where a point of a rim goes, and the faces that meet there
    fn corner_of(&self, v: PointId) -> Result<RimCorner, RemoveError> {
        let from = self.point(v);
        let on = self.sure_at(v);
        let sure = self.walls(v, &on);
        // faces that run smoothly into each other have no edge between them
        let is_bent = sure
            .iter()
            .any(|&a| sure.iter().any(|&b| !a.touches(b, from)));
        let more: Vec<FaceId> = self.at[v]
            .maybe
            .iter()
            .copied()
            .filter(|&f| !self.rims.has_flush(&on, f))
            .collect();
        if is_bent {
            // where two walls meet, their edge goes on to what the round ran along
            let mut nearest: Option<(f64, FaceId)> = None;
            for &f in &more {
                if let Some(near) = self.touch(v, f)
                    && nearest.is_none_or(|(least, _)| near.gap < least)
                {
                    nearest = Some((near.gap, f));
                }
            }
            if let Some((_, f)) = nearest
                && let Ok(corner) = self.meeting(v, self.with(&on, f))
            {
                return Ok(corner);
            }
        }
        if is_bent || more.is_empty() {
            return self.meeting(v, on);
        }
        let mut found: Vec<(f64, FaceId)> = Vec::new();
        let mut held: Vec<(f64, FaceId)> = Vec::new();
        for &f in &more {
            let Ok(corner) = self.meeting(v, self.with(&on, f)) else {
                continue;
            };
            let surface = self.rims.surface(f);
            if sure.iter().any(|a| a.touches(surface, corner.to)) {
                continue;
            }
            found.push(((corner.to - from).len(), f));
            if let Some(near) = self.touch(v, f) {
                held.push((near.gap, f));
            }
        }
        // past the end of a wall, its surface can be nearer than the next wall
        if !held.is_empty() {
            found = held;
        }
        found.sort_by(by_key);
        let Some(&(least, first)) = found.first() else {
            return Err(RemoveError::NoEdge(from));
        };
        // the point where two rounds meet lies equally far from both edges
        let near = found.iter().filter(|x| x.0 <= least * 1.001 + self.slack);
        let all: Vec<FaceId> = on.iter().copied().chain(near.map(|x| x.1)).collect();
        self.meeting(v, all)
            .or_else(|_| self.meeting(v, self.with(&on, first)))
    }

    /// The corner, or that where a wall ends when the round went on beyond it
    fn within_rims(&self, v: PointId, found: RimCorner) -> RimCorner {
        let at = &self.at[v];
        let mut all = found.on.clone();
        for &f in found.on.iter().filter(|f| !at.own.contains(f)) {
            let Some(near) = self.touch(v, f) else {
                continue;
            };
            let Some(end) = near.end else { continue };
            // the corners of facets lie a little beside the wall
            if near.gap <= self.slack + 0.005 * at.ball.unwrap_or(0.0) {
                continue;
            }
            for &o in &self.at[end].own {
                if !self.rims.has_flush(&all, o) {
                    all.push(o);
                }
            }
        }
        if all.len() == found.on.len() {
            return found;
        }
        self.meeting(v, all).unwrap_or(found)
    }

    /// What a point beside a strip lies on: the surface of a wall, or one of its flat facets
    ///
    /// A round can have finer steps than the wall that it ends on. Then its rim has points in the
    /// middle of a facet of the wall, and the edge comes back only when they stay on that facet. A
    /// point on the other rim goes to the facet of the one across from it
    fn wall_at(&self, v: PointId, f: FaceId) -> Surface {
        let surface = self.rims.surface(f);
        if !matches!(surface, Surface::Cylinder { .. } | Surface::Cone { .. }) {
            return surface;
        }
        let own = if self.at[v].own.contains(&f) {
            v
        } else if let Some(near) = self.touch(v, f) {
            near.near
        } else {
            return surface;
        };
        let (t, s) = (self.rims.t, self.rims.t.solid());
        let from = s.points()[own];
        if surface.passes(from, self.slack) {
            return surface;
        }
        let facets = || {
            let beside = self.at[own].beside.iter().copied();
            beside.filter(|&k| t.face_of()[k] == f)
        };
        let larger = |a: Triangle, b: Triangle| {
            if s.normal(b).len() > s.normal(a).len() {
                b
            } else {
                a
            }
        };
        let Some(largest) = facets().reduce(larger) else {
            return surface;
        };
        let outward = s.normal(largest).unit();
        // on a ridge between two facets the point belongs to both
        let is_off = |p: V3| (p - from).dot(outward).abs() > self.slack;
        if facets().any(|k| s.triangle(k).into_iter().any(is_off)) {
            return surface;
        }
        Surface::Flat {
            through: from,
            outward: Direction::of_unit(outward),
        }
    }
}

impl Surface {
    /// Whether two surfaces run in the same direction at a place on both
    fn touches(self, b: Self, p: V3) -> bool {
        match (self.round_gap(p), b.round_gap(p)) {
            (Some(a), Some(b)) => {
                a.way.cross(b.way).len() < sin(LEAST_TURN * std::f64::consts::PI / 180.0)
            }
            _ => false,
        }
    }
}

/// The place near `from` that lies on all of the surfaces
fn meeting(surfaces: &[Surface], from: V3, slack: f64) -> Result<V3, RemoveError> {
    let no_edge = RemoveError::NoEdge(from);
    if surfaces.len() < 2 {
        return Err(no_edge);
    }
    let mut p = from;
    for _ in 0..60 {
        let mut pull = Moments::default();
        let mut right = ORIGIN;
        let mut off = 0.0_f64;
        for s in surfaces {
            let gap = s.round_gap(p).ok_or(no_edge)?;
            pull.add(gap.way, 1.0);
            right = right - gap.way * gap.off;
            off = off.max(gap.off.abs());
        }
        if off <= 1e-12 * (1.0 + p.len()) {
            break;
        }
        // a little weight on staying keeps the point from sliding along the edge
        for way in [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)] {
            pull.add(way, 1e-6);
        }
        p = p + pull.solve(right).ok_or(no_edge)?;
        if !p.is_in_reach() {
            return Err(no_edge);
        }
    }
    if surfaces.iter().all(|s| s.passes(p, slack)) {
        Ok(p)
    } else {
        Err(no_edge)
    }
}
