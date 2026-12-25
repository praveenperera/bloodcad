//! Sharp corners between two chosen edges whose tools do not meet in a plane

use crate::affine::Affine;
use crate::edge::error::Flaw;
use crate::edge::walk::{SAME_FACE, midway};
use crate::edge::ways::STEADY;
use crate::edge::work::{EdgeChain, EdgeWork, Passing, Turn};
use crate::ids::{Side, Table, id};
use crate::plane::{Axis, Direction};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::V3;

id! {
    /// One of the miters
    MiterId
}

/// The circle that an edge goes on along
#[derive(Clone, Copy, Debug)]
struct Circling {
    axis: Axis,
    /// The angle in degrees for each mm at the end of the edge
    rate: f64,
}

/// How an edge goes on past its end, on the same two faces
#[derive(Clone, Copy, Debug)]
pub(super) struct Onward {
    pub(super) at: V3,
    /// The direction in which the edge arrives at its end
    pub(super) along: V3,
    /// Without a circle it goes on straight
    around: Option<Circling>,
}

/// A sharp corner between two chosen edges, where at least one of them is curved, or where they
/// differ in size or in the lean of their faces
///
/// The section of a curved edge changes on its way around the corner, and those of unlike edges do
/// not fit together. So the tools of the two edges do not meet in a plane. Each goes on past the
/// corner on its own two faces instead
#[derive(Clone, Copy, Debug)]
pub(super) struct EdgeMiter {
    pub(super) at: V3,
    /// Whether the two only work together where both reach, as around the outer corner of a boss.
    /// Otherwise each does all of its work
    pub(super) is_shared: bool,
    /// The way past the corner that the tools need, as a multiple of their width
    pub(super) reach: f64,
    /// How far from the corner one tool can still take away what the other one left, in the same
    /// measure
    pub(super) crossed: f64,
    /// Whether the face that both edges have in common is on their left
    pub(super) is_common_left: bool,
    walls: MiterWalls,
}

/// The faces that two edges at a miter do not share
#[derive(Clone, Copy, Debug)]
struct MiterWalls {
    arriving: MiterWall,
    leaving: MiterWall,
}

/// The wall of one edge at a miter. Those of both are of the same kind
#[derive(Clone, Copy, Debug)]
pub(super) enum MiterWall {
    /// Both edges are straight there and all faces flat. This is the direction out of it
    Flat(V3),
    /// Something is curved there
    Bent(Surface),
}

/// Which end of a chain is meant
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Low,
    High,
}

/// The end of a chain at a miter
#[derive(Clone, Copy, Debug)]
pub(super) struct MiterEnd {
    pub(super) miter: MiterId,
    pub(super) on: Onward,
}

impl Onward {
    /// Past the end `at` in a straight line, or along a circle
    fn circle(at: V3, along: V3, axis: Axis, rate: f64) -> Self {
        Self {
            at,
            along,
            around: Some(Circling { axis, rate }),
        }
    }

    /// A point that goes along with the edge by some mm
    pub(super) fn moved(&self, p: V3, by: f64) -> V3 {
        match self.around {
            Some(Circling { axis, rate }) => Affine::turn(rate * by, axis).point(p),
            None => p + self.along * by,
        }
    }

    /// How far a point can move on in a direction before it is close to the axis that the edge runs
    /// around
    pub(super) fn room(&self, p: V3, way: V3) -> f64 {
        let Some(Circling { axis, .. }) = self.around else {
            return f64::INFINITY;
        };
        let from = axis.away(p);
        let inward = -from.unit().dot(way);
        if inward <= 0.0 {
            f64::INFINITY
        } else {
            0.9 * from.len() / inward
        }
    }

    /// The rings of a section that goes on past a miter, from `from` to `to` mm behind it
    pub(super) fn rings(
        &self,
        tolerance: Tolerance,
        points: &[V3],
        (from, to): (f64, f64),
    ) -> Vec<Vec<V3>> {
        let n = self.steps(tolerance, points, to - from);
        (0..=n)
            .map(|i| self.ring_at(points, from + (to - from) * i as f64 / n as f64))
            .collect()
    }

    /// A section that has gone on by some mm
    pub(super) fn ring_at(&self, points: &[V3], by: f64) -> Vec<V3> {
        points.iter().map(|&p| self.moved(p, by)).collect()
    }

    /// How many facets a section needs on its way
    pub(super) fn steps(&self, tolerance: Tolerance, points: &[V3], way: f64) -> usize {
        self.around.map_or(1, |Circling { axis, rate }| {
            let far = points
                .iter()
                .map(|&p| axis.away(p).len())
                .fold(0.0, f64::max);
            let sweep = way * rate.abs() * std::f64::consts::PI / 180.0;
            tolerance.facets(far.max(SPECK), sweep)
        })
    }

    /// How far a section has to go on until all of it lies `off` in front of a wall
    ///
    /// The search begins at `least` and ends once the edge has turned by a right angle, as it may
    /// never come that far
    pub(super) fn way_clear(
        &self,
        points: &[V3],
        (wall, turn): (Surface, Turn),
        off: f64,
        least: f64,
    ) -> f64 {
        let most = self
            .around
            .map_or(100.0 * (least + off), |c| 90.0 / c.rate.abs());
        let is_clear = |by: f64| {
            points.iter().all(|&p| {
                wall.height_over(self.moved(p, by))
                    .is_none_or(|height| -height * turn.sign() >= off)
            })
        };
        let mut by = least.min(most);
        while by < most && !is_clear(by) {
            by = (1.2 * by).min(most);
        }
        by
    }

    /// How far each point has to go on along the edge to the plane through its end with this normal
    pub(super) fn ways_onto(&self, points: &[V3], normal: V3) -> Result<Vec<f64>, Flaw> {
        let slope = self.along.dot(normal);
        if slope.abs() < 0.02 {
            return Err(Flaw::BadEdge);
        }
        Ok(points
            .iter()
            .map(|&p| (self.at - p).dot(normal) / slope)
            .collect())
    }
}

impl EdgeMiter {
    /// The wall of an edge that arrives at the miter with its high end, or leaves it with its low one
    pub(super) fn wall_of(&self, end: End) -> MiterWall {
        self.wall_past(match end {
            End::Low => End::High,
            End::High => End::Low,
        })
    }

    /// The wall of the other edge behind the end of one that arrives at the miter with its high
    /// end, or that leaves it with its low one
    pub(super) fn wall_past(&self, end: End) -> MiterWall {
        match end {
            End::Low => self.walls.arriving,
            End::High => self.walls.leaving,
        }
    }
}

impl Solid {
    /// How a chain goes on past the end of side `h`, which arrives there
    ///
    /// `before` are the sides of the chain before it, the nearest one first
    fn onward(&self, h: Side, before: &[Side], reach: f64) -> Onward {
        let per_mm = 180.0 / std::f64::consts::PI;
        let at = self.corner(h.after());
        let along = self.along(h);
        let (one, other) = (self.surface_at(h), self.surface_at(self.pair()[h]));
        if let Some(axis) = one.common_axis(other) {
            let out = axis.away(at);
            let way = axis.direction.vector().cross(out);
            if out.len() > 1e-6 && way.unit().dot(along).abs() > SAME_FACE {
                let turns = if way.dot(along) > 0.0 { 1.0 } else { -1.0 };
                let rate = turns * 180.0 / std::f64::consts::PI / out.len();
                return Onward::circle(at, way.unit() * turns, axis, rate);
            }
        }
        // the faces do not tell, so take the circle through the last part of the edge
        let mut points = vec![self.corner(h)];
        let mut last = h;
        for &k in before {
            let is_far = (points[points.len() - 1] - at).len() >= reach;
            if is_far || self.along(k).dot(self.along(last)) < SAME_FACE {
                break;
            }
            points.push(self.corner(k));
            last = k;
        }
        let far = points[points.len() - 1];
        let middle = points[(points.len() - 1) / 2];
        let chord = at - far;
        let straight = Onward {
            at,
            along: chord.unit(),
            around: None,
        };
        if points.len() < 3 {
            return straight;
        }
        let (a, b) = (at - middle, middle - far);
        let turn = b.cross(a);
        // nearer to a straight line than any point is known
        if turn.len() < 1e-6 * a.len() * b.len() + SPECK * chord.len() {
            return straight;
        }
        let up = turn.unit();
        let radius = a.len() * b.len() * chord.len() / (2.0 * turn.len());
        // the center is square to the middle of the chord, on the side that the edge turns to
        let side = if a.dot(b) < 0.0 { -1.0 } else { 1.0 };
        let lift = (radius * radius - chord.dot(chord) / 4.0).max(0.0).sqrt() * side;
        let center = midway(at, far) + up.cross(chord.unit()) * lift;
        let axis = Axis {
            through: center,
            direction: Direction::of_unit(up),
        };
        Onward::circle(at, up.cross(at - center).unit(), axis, per_mm / radius)
    }

    /// The surface to the left of a side. Where nobody recorded it, that is the plane of the triangle
    fn wall_at(&self, h: Side) -> Surface {
        match self.surface_at(h) {
            Surface::Free | Surface::Unknown { .. } => Surface::Flat {
                through: self.corner(h),
                outward: Direction::of_unit(self.unit_normal(h)),
            },
            known => known,
        }
    }

    /// Whether a chain has a sharp corner between two sides that follow each other
    pub(super) fn turns_sharply(&self, into: Side, out: Side) -> bool {
        if self.is_one_curve(into, out) {
            return false;
        }
        let heads_on = self.along(into).dot(self.along(out)) >= SAME_FACE
            || self.heading(out).dot(self.heading(self.pair()[into])) <= -SAME_FACE;
        !heads_on || !self.faces_go_on(into, out)
    }
}

/// A part of a chain between two miters, or between one and an end
struct Piece {
    from: usize,
    count: usize,
    low: Option<MiterId>,
    high: Option<MiterId>,
}

impl EdgeWork<'_> {
    /// The miter between two sides that follow each other, if the corner is sharp and their
    /// sections meet in no plane
    ///
    /// `is_bent` tells whether an edge has a bend close to the corner
    fn miter_at(
        self,
        Passing { into, out }: Passing,
        is_bent: bool,
        turn: Turn,
    ) -> Option<EdgeMiter> {
        let s = self.solid;
        if !s.turns_sharply(into, out) {
            return None;
        }
        let (back, off) = (s.pair()[into], s.pair()[out]);
        let is_bent = is_bent
            || [into, back, out, off]
                .iter()
                .any(|&h| s.surface_at(h).is_round());
        if !is_bent && self.meets_halfway(back, out) {
            return None;
        }
        // on one side of the edges there is a single face, and on the other an edge that is not
        // chosen
        let edges_in = |first: Side, last: Side| {
            let mut sector = s.sector(first, last);
            sector.retain(|&k| k != first && !s.runs_on(k));
            sector
        };
        let left = edges_in(out, into);
        let right = edges_in(back, off);
        let is_common_left = left.is_empty();
        let across = match (&left[..], &right[..]) {
            (&[k], []) | ([], &[k]) => k,
            _ => return None,
        };
        // the angle between the two edges in the face that they share
        let cos = (-s.along(into).dot(s.along(out))).clamp(-1.0, 1.0);
        let sin = (1.0 - cos * cos).sqrt();
        if sin < 0.02 {
            return None;
        }
        let is_shared = s.edge_bulge(across) * turn.sign() < 0.0;
        let reach = if is_shared {
            (1.0 + cos) / sin
        } else {
            (-(cos / sin)).max(0.0)
        };
        let (arriving, leaving) = if is_common_left {
            (back, off)
        } else {
            (into, out)
        };
        let wall = |h: Side| {
            if is_bent {
                MiterWall::Bent(s.wall_at(h))
            } else {
                MiterWall::Flat(s.unit_normal(h))
            }
        };
        let walls = MiterWalls {
            arriving: wall(arriving),
            leaving: wall(leaving),
        };
        Some(EdgeMiter {
            at: s.corner(out),
            is_shared,
            reach,
            crossed: (1.0 + cos) / sin,
            is_common_left,
            walls,
        })
    }

    /// The chains, divided at all miters
    pub(super) fn mitered(
        self,
        chains: Vec<EdgeChain>,
    ) -> (Vec<EdgeChain>, Table<MiterId, EdgeMiter>) {
        let mut miters = Table::default();
        let mut out = Vec::with_capacity(chains.len());
        for c in chains {
            // the places where a new piece begins, with the miter there
            let starts = self.miters_along(&c, &mut miters);
            if starts.is_empty() {
                out.push(c);
            } else {
                let parts = pieces_between(&c, &starts);
                out.extend(parts.iter().map(|piece| self.part_of(&c, piece)));
            }
        }
        (out, miters)
    }

    /// The miters along a chain, each with the number of the side that leaves it
    fn miters_along(
        self,
        c: &EdgeChain,
        miters: &mut Table<MiterId, EdgeMiter>,
    ) -> Vec<(usize, MiterId)> {
        let s = self.solid;
        let n = c.sides.len();
        // whether the edge bends at the end of a side
        let bends = |i: usize| {
            let (into, out) = (c.sides[i], c.sides[(i + 1) % n]);
            (c.is_closed || i + 1 < n)
                && !s.turns_sharply(into, out)
                && s.along(into).dot(s.along(out)) < 1.0 - 1e-9
        };
        let mut starts = Vec::new();
        for i in usize::from(!c.is_closed)..n {
            let is_bent =
                i >= 2 && bends(i - 2) || c.is_closed && bends((i + n - 2) % n) || bends(i);
            if let Some(m) = self.miter_at(c.beside(i), is_bent, c.turn) {
                starts.push((i, miters.push(m)));
            }
        }
        starts
    }

    fn part_of(self, c: &EdgeChain, piece: &Piece) -> EdgeChain {
        let s = self.solid;
        let reach = STEADY * self.tolerance.chord;
        let n = c.sides.len();
        let &Piece {
            from,
            count,
            low,
            high,
        } = piece;
        let sides: Vec<Side> = (0..count).map(|i| c.sides[(from + i) % n]).collect();
        let share = (0..=count)
            .map(|i| {
                if c.is_closed {
                    i as f64 / count as f64
                } else {
                    c.share[from + i]
                }
            })
            .collect();
        let forward: Vec<Side> = sides[..count - 1].iter().rev().copied().collect();
        let backward: Vec<Side> = sides.iter().map(|&h| s.pair()[h]).collect();
        EdgeChain {
            is_closed: false,
            turn: c.turn,
            share,
            low: low.map(|miter| MiterEnd {
                miter,
                on: s.onward(backward[0], &backward[1..], reach),
            }),
            high: high.map(|miter| MiterEnd {
                miter,
                on: s.onward(sides[count - 1], &forward, reach),
            }),
            sides,
        }
    }
}

fn pieces_between(c: &EdgeChain, starts: &[(usize, MiterId)]) -> Vec<Piece> {
    let n = c.sides.len();
    let mut pieces = Vec::with_capacity(starts.len() + 1);
    let (first, at_first) = starts[0];
    if !c.is_closed {
        pieces.push(Piece {
            from: 0,
            count: first,
            low: None,
            high: Some(at_first),
        });
    }
    for (i, &(from, m)) in starts.iter().enumerate() {
        let (count, high) = match starts.get(i + 1) {
            Some(&(to, next)) => (to - from, Some(next)),
            None if c.is_closed => (first + n - from, Some(at_first)),
            None => (n - from, None),
        };
        pieces.push(Piece {
            from,
            count,
            low: Some(m),
            high,
        });
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surface::beside::squared;
    use crate::vector::v3;

    #[test]
    fn a_section_goes_on_around_the_axis_of_its_edge() {
        let axis = Axis {
            through: v3(0.0, 0.0, 0.0),
            direction: Direction::of_unit(v3(0.0, 0.0, 1.0)),
        };
        let quarter = 5.0 * std::f64::consts::PI;
        let on = Onward::circle(v3(10.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), axis, 90.0 / quarter);
        let moved = on.moved(v3(10.0, 0.0, 2.0), quarter);
        assert!((moved - v3(0.0, 10.0, 2.0)).len() < 1e-12, "{moved:?}");
        assert!((squared(moved, axis.direction.vector()).len() - 10.0).abs() < 1e-12);
        let room = on.room(v3(10.0, 0.0, 0.0), v3(-1.0, 0.0, 0.0));
        assert!((room - 9.0).abs() < 1e-12, "{room}");
    }
}
