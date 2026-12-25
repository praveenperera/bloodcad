//! Round and free surfaces that are rolled out flat

use std::f64::consts::PI;

use super::sheet::{SHEET_SAME, SplineSheet};
use super::surface::TrimmedSurface;
use super::way::{Both, Way};
use super::work::Work;
use crate::ids::{PointId, Table};
use crate::plane::Direction;
use crate::region::polygon_area;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, cos, hypot, sin, sin_cos_degrees};
use crate::vector::{V2, V3, v2, v3};

/// A round surface rolled out flat, about as large as it is, with the outside of the body in front
///
/// `x` goes around the axis and `y` along the side. On a ring `y` goes around the tube. A ball is
/// seen from one of its points instead, its pole, which lies outside of the face, so there is no
/// seam and no end. On a free surface they go along its u and its v
#[derive(Clone)]
pub(super) struct Roll {
    pub(super) surface: Rolled,
    /// The lines that open the surface, one across each way
    pub(super) cuts: Both<Option<f64>>,
}

#[derive(Clone)]
pub(super) enum Rolled {
    Side(RoundSide),
    Ball(Ball),
    Free(Box<SplineSheet>),
}

/// The side of a cylinder, a cone or a ring
#[derive(Clone, Copy)]
pub(super) struct RoundSide {
    kind: SideKind,
    /// The middle, or the tip of a cone
    from: V3,
    /// Around the axis from `x` to `y`
    x: V3,
    y: V3,
    z: V3,
    /// -1 where the material lies around the surface, so that the outside is still in front
    turn: f64,
    /// The radius that lengths along the flat `x` belong to
    wide: f64,
    /// How much shorter lengths along the flat `y` are than on the surface, so that a facet is about
    /// as wide as tall
    squat: f64,
}

#[derive(Clone, Copy)]
enum SideKind {
    Cylinder,
    Cone { sin: f64, cos: f64 },
    Torus { tube: f64 },
}

/// A ball as it looks from a point on it
#[derive(Clone, Copy)]
pub(super) struct Ball {
    center: V3,
    radius: f64,
    turn: f64,
    x: V3,
    y: V3,
    pole: V3,
}

/// A point where every `x` is the same place, and its `y`
#[derive(Clone, Copy)]
pub(super) struct Tip {
    pub(super) at: V3,
    pub(super) y: f64,
    /// The face lies above it and not below
    pub(super) above: bool,
}

/// An outline on the rolled out surface, with every point next to the one before
#[derive(Clone, Default)]
pub(super) struct RollRing {
    pub(super) ids: Vec<PointId>,
    pub(super) at: Vec<V2>,
    /// How often it goes around each way until it is back at its start
    pub(super) turns: Both<i64>,
}

fn turn_of(hollow: bool) -> f64 {
    if hollow { -1.0 } else { 1.0 }
}

impl RoundSide {
    /// The width of a facet through its height, both as large as the tolerance lets them be
    ///
    /// Facets that are as wide as tall would be needlessly many on a long pin or on a thin ring
    fn squatness(&self, rings: &[Vec<PointId>], points: &Table<PointId, V3>, t: Tolerance) -> f64 {
        let whole = 2.0 * PI;
        if let SideKind::Torus { tube } = self.kind {
            // a wide facet that bows out by more than a part of its height would lie crooked on the
            // ring
            let turn = whole / t.facets(tube, whole) as f64;
            let bow = (2.0 * tube * turn * turn / (self.wide + tube)).sqrt();
            let round = whole / t.facets(self.wide + tube, whole) as f64;
            return round.min(bow) * self.wide / (turn * tube);
        }
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for &i in rings.iter().flatten() {
            let y = self.flat(points[i]).y;
            low = low.min(y);
            high = high.max(y);
        }
        let width = whole * self.wide / t.facets(self.wide, whole) as f64;
        if high - low > width {
            width / (high - low)
        } else {
            1.0
        }
    }

    fn flat(&self, p: V3) -> V2 {
        let d = p - self.from;
        let (x, y, z) = (d.dot(self.x), d.dot(self.y), d.dot(self.z));
        let around = self.turn * self.wide * atan2(y, x);
        let out = hypot(x, y);
        let up = match self.kind {
            SideKind::Cylinder => z * self.squat,
            SideKind::Cone { sin, cos } => (z * cos + out * sin) * self.squat,
            SideKind::Torus { tube } => tube * self.squat * atan2(z, out - self.wide),
        };
        v2(around, up)
    }

    fn place(&self, at: V2) -> V3 {
        let angle = self.turn * at.x / self.wide;
        let way = self.x * cos(angle) + self.y * sin(angle);
        let along = at.y / self.squat;
        let (out, up) = match self.kind {
            SideKind::Cylinder => (self.wide, along),
            SideKind::Cone { sin, cos } => (along * sin, along * cos),
            SideKind::Torus { tube } => (
                self.wide + tube * cos(along / tube),
                tube * sin(along / tube),
            ),
        };
        self.from + way * out + self.z * up
    }

    /// How far a place is off the surface
    fn miss(&self, p: V3) -> f64 {
        let d = p - self.from;
        let (along, out) = (d.dot(self.z), hypot(d.dot(self.x), d.dot(self.y)));
        match self.kind {
            SideKind::Cylinder => (out - self.wide).abs(),
            SideKind::Cone { sin, cos } => (out * cos - along * sin).abs(),
            SideKind::Torus { tube } => (hypot(along, out - self.wide) - tube).abs(),
        }
    }

    /// The way out of the material, or none at the tip of a cone
    fn normal(&self, p: V3) -> Option<V3> {
        let d = p - self.from;
        let across = d - self.z * d.dot(self.z);
        // a corner of a file is never quite at the tip, and the way from there says nothing
        let is_tip = matches!(self.kind, SideKind::Cone { .. }) && d.len() <= SHEET_SAME;
        if is_tip || across.len() <= 1e-9 {
            return None;
        }
        let out = match self.kind {
            SideKind::Cylinder => across.unit(),
            SideKind::Cone { sin, cos } => across.unit() * cos - self.z * sin,
            SideKind::Torus { .. } => (d - across.unit() * self.wide).unit(),
        };
        Some(out * self.turn)
    }

    fn period(&self, way: Way) -> Option<f64> {
        match (way, self.kind) {
            (Way::X, _) => Some(2.0 * PI * self.wide),
            (Way::Y, SideKind::Torus { tube }) => Some(2.0 * PI * (tube * self.squat)),
            (Way::Y, _) => None,
        }
    }

    /// How many facets a cut takes between two places on it
    fn cut_facets(&self, way: Way, line: f64, long: f64, t: Tolerance) -> usize {
        let SideKind::Torus { tube } = self.kind else {
            return 1;
        };
        match way {
            Way::X => t.facets(tube, long / (tube * self.squat)),
            Way::Y => {
                let radius = self.wide + tube * cos(line / (tube * self.squat));
                t.facets(radius.max(1e-6), long / self.wide)
            }
        }
    }
}

impl Ball {
    /// The ball as it looks from another point on it
    fn seen_from(&self, pole: V3) -> Self {
        let (x, y) = Direction::of_unit(pole * -self.turn).sides();
        Self {
            x,
            y,
            pole,
            ..*self
        }
    }

    pub(super) fn turned_over(&self) -> Self {
        self.seen_from(self.pole * -1.0)
    }

    /// A point outside of a face, as far from its outlines as a few tries find
    fn far_pole(&self, rings: &[Vec<PointId>], points: &Table<PointId, V3>) -> V3 {
        if rings.is_empty() {
            return Direction::Z.vector();
        }
        let mut ways: Vec<V3> = (0..64)
            .map(|i| {
                let i = f64::from(i);
                let z = 1.0 - (2.0 * i + 1.0) / 64.0;
                let (sin, cos) = sin_cos_degrees(137.50776405 * i);
                v3((1.0 - z * z).sqrt() * cos, (1.0 - z * z).sqrt() * sin, z)
            })
            .collect();
        let unit = |i: PointId| (points[i] - self.center).unit();
        // a small gap in a nearly whole ball lies to the right of an outline
        for ring in rings {
            for i in (0..ring.len()).step_by(ring.len() / 16 + 1) {
                let (a, b) = (unit(ring[i]), unit(ring[(i + 1) % ring.len()]));
                ways.extend(
                    [0.5, 4.0]
                        .map(|far| (a + b) * 0.5 + (b - a).cross(a) * (far * self.turn))
                        .map(V3::unit),
                );
            }
        }
        let mut best = (-1.0, ways[0]);
        for way in ways {
            let seen = self.seen_from(way);
            let area = rings.iter().fold(0.0, |sum, ring| {
                let row: Vec<V2> = ring.iter().map(|&i| seen.flat(points[i])).collect();
                sum + polygon_area(&row)
            });
            let gap = rings
                .iter()
                .flatten()
                .fold(f64::INFINITY, |gap, &i| gap.min((unit(i) - way).len()));
            // from inside of the face it is what lies around the outlines, and they run the wrong
            // way
            if area > 0.0 && gap > best.0 {
                best = (gap, way);
            }
        }
        best.1
    }

    fn flat(&self, p: V3) -> V2 {
        let u = (p - self.center).unit();
        let k = 2.0 * self.radius / (1.0 - u.dot(self.pole)).max(1e-12);
        v2(k * u.dot(self.x), k * u.dot(self.y))
    }

    fn place(&self, at: V2) -> V3 {
        let (x, y) = (at.x / (2.0 * self.radius), at.y / (2.0 * self.radius));
        let s = x * x + y * y;
        let way = self.x * (2.0 * x) + self.y * (2.0 * y) + self.pole * (s - 1.0);
        self.center + way * (self.radius / (s + 1.0))
    }

    /// The outline of half of the ball, and the same points for the other half
    pub(super) fn rim(&self, w: &mut Work) -> Vec<PointId> {
        let count = w.tolerance.facets(self.radius, 2.0 * PI).max(4);
        (0..count)
            .map(|i| {
                let (sin, cos) = sin_cos_degrees(360.0 * i as f64 / count as f64);
                let at = v2(2.0 * self.radius * cos, 2.0 * self.radius * sin);
                w.points.push(self.place(at))
            })
            .collect()
    }
}

impl From<Rolled> for Roll {
    fn from(surface: Rolled) -> Self {
        Self {
            surface,
            cuts: Both::default(),
        }
    }
}

impl Roll {
    /// None for a surface that is not round
    pub(super) fn new(
        surface: &TrimmedSurface,
        rings: &[Vec<PointId>],
        points: &Table<PointId, V3>,
        tolerance: Tolerance,
    ) -> Option<Self> {
        if let Some(sheet) = surface.sheet(tolerance) {
            return Some(Rolled::Free(Box::new(sheet)).into());
        }
        let (kind, axis, hollow, wide) = match surface.record() {
            Surface::Cylinder {
                axis,
                radius,
                hollow,
            } => (SideKind::Cylinder, axis, hollow, radius),
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let (sin, cos) = sin_cos_degrees(degrees);
                let most = rings.iter().flatten().fold(1e-3f64, |most, &i| {
                    most.max(
                        (points[i] - axis.through)
                            .cross(axis.direction.vector())
                            .len(),
                    )
                });
                (SideKind::Cone { sin, cos }, axis, hollow, most)
            }
            Surface::Torus {
                axis,
                ring_radius,
                tube_radius: tube,
                hollow,
            } => (SideKind::Torus { tube }, axis, hollow, ring_radius),
            Surface::Sphere {
                center,
                radius,
                hollow,
            } => {
                let (x, y) = Direction::Z.sides();
                let ball = Ball {
                    center,
                    radius,
                    turn: turn_of(hollow),
                    x,
                    y,
                    pole: Direction::Z.vector(),
                };
                let ball = ball.seen_from(ball.far_pole(rings, points));
                return Some(Rolled::Ball(ball).into());
            }
            Surface::Flat { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => return None,
        };
        let (x, y) = axis.direction.sides();
        let side = RoundSide {
            kind,
            from: axis.through,
            x,
            y,
            z: axis.direction.vector(),
            turn: turn_of(hollow),
            wide,
            squat: 1.0,
        };
        let squat = side.squatness(rings, points, tolerance);
        Some(Rolled::Side(RoundSide { squat, ..side }).into())
    }

    /// The length once around, or none where the surface has ends
    pub(super) fn period(&self, way: Way) -> Option<f64> {
        match &self.surface {
            Rolled::Side(r) => r.period(way),
            Rolled::Ball(_) => None,
            Rolled::Free(s) => s.period(way),
        }
    }

    /// Where a place of the body lies on the rolled out surface. A free one finds it faster with a
    /// guess that is `near`
    pub(super) fn flat(&self, p: V3, near: Option<V2>) -> V2 {
        match &self.surface {
            Rolled::Side(r) => r.flat(p),
            Rolled::Ball(b) => b.flat(p),
            Rolled::Free(s) => s.flat(s.nearest(p, near.map(|at| s.unflat(at)))),
        }
    }

    /// The place on the surface
    pub(super) fn place(&self, at: V2) -> V3 {
        match &self.surface {
            Rolled::Side(r) => r.place(at),
            Rolled::Ball(b) => b.place(at),
            Rolled::Free(s) => s.at(s.unflat(at)).at,
        }
    }

    /// How far a place is off a round surface, and nothing for a free one
    pub(super) fn miss(&self, p: V3) -> f64 {
        match &self.surface {
            Rolled::Side(r) => r.miss(p),
            Rolled::Ball(b) => ((p - b.center).len() - b.radius).abs(),
            Rolled::Free(_) => 0.0,
        }
    }

    /// The way out of the material at a place that is known both ways, or none at the tip of a cone
    pub(super) fn normal(&self, p: V3, at: V2) -> Option<V3> {
        match &self.surface {
            Rolled::Side(r) => r.normal(p),
            Rolled::Ball(b) => Some((p - b.center).unit() * b.turn),
            Rolled::Free(s) => s.normal(s.unflat(at)),
        }
    }

    /// The tip of a cone, or the poles of a free surface
    pub(super) fn tips(&self) -> Vec<Tip> {
        match &self.surface {
            Rolled::Side(RoundSide {
                kind: SideKind::Cone { .. },
                from: at,
                ..
            }) => vec![Tip {
                at: *at,
                y: 0.0,
                above: true,
            }],
            Rolled::Side(_) | Rolled::Ball(_) => Vec::new(),
            Rolled::Free(s) => {
                let low = s.poles.low.map(|at| Tip {
                    at,
                    y: 0.0,
                    above: true,
                });
                let high = s.poles.high.map(|at| Tip {
                    at,
                    y: s.top(),
                    above: false,
                });
                low.into_iter().chain(high).collect()
            }
        }
    }

    /// Whether the surface has no end anywhere, as a ring
    pub(super) fn is_closed(&self) -> bool {
        match &self.surface {
            Rolled::Side(r) => matches!(r.kind, SideKind::Torus { .. }),
            Rolled::Ball(_) => false,
            Rolled::Free(s) => s.closed.x && (s.closed.y || self.tips().len() == 2),
        }
    }

    /// Follows an outline over the rolled out surface
    pub(super) fn walked(&self, ring: &[PointId], points: &Table<PointId, V3>) -> RollRing {
        let n = ring.len();
        let around = self.period(Way::X);
        let over = self.period(Way::Y);
        let tips = self.tips();
        let tip_at = |i: PointId| {
            let is_at = |t: &&Tip| points[i].distance_to(t.at) <= SHEET_SAME;
            tips.iter().find(is_at)
        };
        let Some(first) = ring.iter().position(|&i| tip_at(i).is_none()) else {
            return RollRing {
                ids: ring.to_vec(),
                at: vec![V2::default(); n],
                turns: Both::default(),
            };
        };
        let mut out = RollRing::default();
        let start = self.flat(points[ring[first]], None);
        let mut last = start;
        let mut tip: Option<(PointId, &Tip)> = None;
        for i in 0..=n {
            let id = ring[(first + i) % n];
            if let Some(t) = tip_at(id) {
                out.ids.push(id);
                out.at.push(v2(last.x, t.y));
                tip = Some((id, t));
                continue;
            }
            let mut p = self.flat(points[id], Some(last));
            if let Some(length) = around {
                let turns = (last.x - p.x) / length;
                p.x += length
                    * match tip {
                        // the face lies in front of the tip, so an outline through it turns forward
                        // there
                        Some((_, t)) if t.above => (turns + 1e-9).floor() + 1.0,
                        Some(_) => (turns - 1e-9).ceil() - 1.0,
                        None => turns.round(),
                    };
            }
            if let Some(length) = over {
                p.y += length * ((last.y - p.y) / length).round();
            }
            if let Some((id, t)) = tip.take() {
                out.ids.push(id);
                out.at.push(v2(p.x, t.y));
            }
            last = p;
            if i < n {
                out.ids.push(id);
                out.at.push(p);
            }
        }
        let turns = |length: Option<f64>, way: f64| length.map_or(0, |l| (way / l).round() as i64);
        out.turns = Both {
            x: turns(around, last.x - start.x),
            y: turns(over, last.y - start.y),
        };
        out
    }

    /// Where the step from point `i` of an outline leads
    pub(super) fn step_end(&self, o: &RollRing, i: usize) -> V2 {
        if let Some(&next) = o.at.get(i + 1) {
            return next;
        }
        let by = |way: Way| o.turns[way] as f64 * self.period(way).unwrap_or(0.0);
        v2(o.at[0].x + by(Way::X), o.at[0].y + by(Way::Y))
    }

    /// New points on a cut between two places of it, where it bends
    pub(super) fn seam(
        &self,
        way: Way,
        line: f64,
        [from, to]: [f64; 2],
        w: &mut Work,
    ) -> Vec<PointId> {
        let pieces = match &self.surface {
            Rolled::Free(s) => return s.seam(way, line, [from, to], w),
            Rolled::Ball(_) => 1,
            Rolled::Side(r) => r.cut_facets(way, line, to - from, w.tolerance),
        };
        (1..pieces)
            .map(|i| {
                let along = from + (to - from) * i as f64 / pieces as f64;
                w.points.push(self.place(way.place(line, along)))
            })
            .collect()
    }
}
