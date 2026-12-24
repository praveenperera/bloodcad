//! The rounds that join the slabs of a layer at sharp edges and corners

use std::collections::HashSet;

use crate::edge::{CornerBall, edge_rows, swing, tube_through};
use crate::ids::{Side, Table};
use crate::offset::error::OffsetError;
use crate::offset::layer::{Layer, LayerSide};
use crate::offset::plan::{LayerPlan, PlaceId};
use crate::solid::Solid;
use crate::surface::beside::squared;
use crate::topology::angle_between;
use crate::trig::{acos, cos};
use crate::vector::{ORIGIN, V3};

/// A face at a smaller angle than this to an edge is almost along it, as a sine of 17 degrees
pub(super) const LEAST_LEAN: f64 = 0.3;

/// Where the slabs on both sides of an edge end at one of its points
#[derive(Clone, Copy, PartialEq, Eq)]
struct Gap {
    left: PlaceId,
    right: PlaceId,
}

/// What all sections along one edge have in common
#[derive(Clone, Copy)]
struct Profile {
    facets: usize,
    /// How far the wedge reaches into the slabs beside it
    lap: f64,
}

/// The sections of a wedge around the points of an edge
#[derive(Default)]
struct Row {
    rings: Vec<Vec<V3>>,
    edge: Vec<V3>,
}

/// The direction square to both ends of a section, about along the edge. `None` where they hardly
/// fix one
fn wedge_plane(from: V3, to: V3, along: V3) -> Option<V3> {
    let n = to.cross(from);
    let (size, share) = (from.len() * to.len(), n.dot(along));
    if n.len() < 0.1 * size || share.abs() < LEAST_LEAN * n.len() {
        return None;
    }
    Some((n * if share > 0.0 { 1.0 } else { -1.0 }).unit())
}

impl Layer<'_> {
    /// Adds the rounds at all sharp edges and corners
    pub(super) fn wedges(self, p: &LayerPlan, out: &mut Vec<Solid>) -> Result<(), OffsetError> {
        let s = self.solid;
        let spec = self.spec;
        let arcs: Table<Side, bool> = s.corners().ids().map(|h| self.is_arc(h)).collect();
        let facets = arcs.marked().fold(1, |most, h| {
            let turn = angle_between(s.normal(h.triangle()), s.normal(self.beyond(h)));
            most.max(spec.tolerance.facets(spec.depth, turn))
        });
        // points where a ball has to join more than the two ends of a chain
        let mut balls = Vec::new();
        let gap_at_start = |k: Side| Gap {
            left: p.at_start(k),
            right: p.at_end(s.pair()[k]),
        };
        let gap_at_end = |k: Side| Gap {
            left: p.at_end(k),
            right: p.at_start(s.pair()[k]),
        };
        for c in edge_rows(s, &arcs).ok_or(OffsetError::BadEdge)? {
            // where an edge bends or fades out, the slabs end in twisted sides, and the wedge has
            // to reach over the twist
            let twist = |k: Side| (p.far[p.at_start(k)] - p.far[p.at_end(k)]).len();
            let both = c.sides.iter().flat_map(|&h| [h, s.pair()[h]]);
            let lap = both.fold(spec.lap, |lap, k| lap.max(twist(k)));
            let profile = Profile {
                facets,
                // up to here all of the wedge is within the depth of the edge
                lap: lap.min(0.5 * spec.depth),
            };
            // rings along the chain, two for each side. A new row starts where the slabs beside it
            // change
            let mut rows: Vec<Row> = Vec::new();
            let mut end = None;
            for &k in &c.sides {
                let start = gap_at_start(k);
                if end != Some(start) {
                    if !rows.is_empty() {
                        balls.push(k);
                    }
                    rows.push(Row {
                        rings: vec![self.wedge_ring(p, k, start, s.corner(k), profile)],
                        edge: vec![s.corner(k)],
                    });
                }
                let gap = gap_at_end(k);
                end = Some(gap);
                let next = s.corner(k.after());
                if let Some(row) = rows.last_mut() {
                    row.rings.push(self.wedge_ring(p, k, gap, next, profile));
                    row.edge.push(next);
                }
            }
            let (first, last) = (c.sides[0], c.sides[c.sides.len() - 1]);
            let comes_back = end == Some(gap_at_start(first));
            // a chain that comes back to its start is a ring without ends
            let is_whole = c.is_closed && rows.len() == 1 && comes_back;
            // both ends are the same section, also after the wedge is cut in halves
            if is_whole && let [row] = &mut rows[..] {
                let n = row.rings.len();
                row.rings[n - 1] = row.rings[0].clone();
            }
            for row in &rows {
                self.wedge(&row.rings, &row.edge, is_whole, out)?;
            }
            if !c.is_closed {
                let ends = [first, s.pair()[last]].into_iter();
                balls.extend(ends.filter(|&h| s.fan(h).filter(|&k| arcs[k]).count() > 1));
            } else if !comes_back {
                balls.push(first);
            }
        }
        let mut done = HashSet::new();
        for h in balls {
            if done.insert(s.corners()[h]) {
                out.push(self.corner_ball(p, h, &arcs, facets)?);
            }
        }
        Ok(())
    }

    /// One wedge through a row of rings around the points of an edge, in halves where a whole one
    /// would run into itself
    fn wedge(
        self,
        rings: &[Vec<V3>],
        edge: &[V3],
        is_whole: bool,
        out: &mut Vec<Solid>,
    ) -> Result<(), OffsetError> {
        match tube_through(rings, is_whole).map_err(OffsetError::from) {
            Ok(made) => {
                out.push(made);
                return Ok(());
            }
            Err(e) if !e.is_tangled() => return Err(e),
            Err(_) => {}
        }
        let base: Vec<[V3; 3]> = edge.windows(2).map(|w| [w[0], w[1], w[1]]).collect();
        if let Some(made) = self.spec.convex_piece(&rings.concat(), &base)? {
            out.push(made);
            return Ok(());
        }
        if rings.len() == 2 {
            return Err(self.spec.refusal());
        }
        let half = rings.len() / 2;
        self.wedge(&rings[..=half], &edge[..=half], false, out)?;
        self.wedge(&rings[half..], &edge[half..], false, out)
    }

    /// How far wedges and corners reach through the surface
    ///
    /// A plate stands on the surface, and nothing takes off what goes through it
    fn dig(self) -> f64 {
        if self.spec.skin > 0.0 {
            self.spec.lap
        } else {
            0.0
        }
    }

    /// The section of a wedge at a point: the arc from the left slab to the right one, and back
    /// below both, where it reaches into them
    fn wedge_ring(self, p: &LayerPlan, h: Side, gap: Gap, at: V3, profile: Profile) -> Vec<V3> {
        let s = self.solid;
        let Profile { facets, lap } = profile;
        let along = s.along(h);
        let (left, right) = (p.far[gap.left], p.far[gap.right]);
        let mut out: Vec<V3> = (0..=facets)
            .map(|i| at + self.wedge_swing([left, right], along, i, facets))
            .collect();
        // the whole section stays in one plane, also where the layer ends in line with the face
        // beyond
        let square = wedge_plane(left, right, along).unwrap_or(along);
        let into_left = s.unit_normal(h).cross(square).unit() * lap;
        let into_right = square.cross(s.unit_normal(s.pair()[h])).unit() * lap;
        out.push(at + right * 0.5 + into_right);
        out.push(at + (into_left + into_right) * (0.5 * self.dig() / lap));
        out.push(at + left * 0.5 + into_left);
        out
    }

    /// Steps around the edge, always at the same distance from it and in the plane of both ends
    fn wedge_swing(self, [from, to]: [V3; 2], along: V3, i: usize, n: usize) -> V3 {
        let turn = self.round_step(squared(from, along), squared(to, along), i, n);
        if let Some(square) = wedge_plane(from, to, along) {
            return turn - along * (turn.dot(square) / along.dot(square));
        }
        let (a, b) = (from.dot(along), to.dot(along));
        let t = i as f64 / n as f64;
        turn + along * (a + (b - a) * t)
    }

    /// The `i`-th of `n` even steps around an edge, seen along it
    ///
    /// A slab that ends at a slant goes on straight beyond the edge. The round starts where it is
    /// square to the edge
    fn round_step(self, from: V3, to: V3, i: usize, n: usize) -> V3 {
        let d = self.spec.depth;
        let (a, b) = (from.len(), to.len());
        if i == 0 || i == n || a.max(b) <= d * (1.0 + 1e-6) {
            return swing(from, to, i, n, 1.0);
        }
        let angle = angle_between(from, to);
        let turned = angle * i as f64 / n as f64;
        // how far each slab goes on, as an angle, and how far away its far side is in this
        // direction
        let (first, last) = (acos(d / a.max(d)), acos(d / b.max(d)));
        let at_first = d / cos((first - turned).max(0.0));
        let at_last = d / cos((last - angle + turned).max(0.0));
        let size = if first + last > angle {
            at_first.min(at_last)
        } else {
            at_first.max(at_last)
        };
        swing(from.unit(), to.unit(), i, n, 1.0) * size
    }

    /// A ball at a corner of a plate, without its part on the other side of the surface
    ///
    /// Any other layer meets the solid again, which leaves nothing of that part
    fn ball_beside(self, ball: Solid) -> Solid {
        if self.spec.skin > 0.0 {
            return ball;
        }
        let made = match self.spec.side {
            LayerSide::Outside => ball.cut(self.solid),
            LayerSide::Inside => ball.intersect(self.solid),
        };
        made.unwrap_or(ball)
    }

    /// Fills the corner between three or more wedges with a piece of a ball, or with a whole ball
    fn corner_ball(
        self,
        p: &LayerPlan,
        h: Side,
        arcs: &Table<Side, bool>,
        facets: usize,
    ) -> Result<Solid, OffsetError> {
        let s = self.solid;
        let at = s.corner(h);
        let sides: Vec<Side> = s.fan(h).filter(|&k| arcs[k]).collect();
        let is_whole = s.fan(h).all(|k| arcs[k] || self.is_joined(k));
        let n = sides.len();
        if !is_whole || n < 3 {
            return Ok(self.ball_beside(self.ball_at(at)?));
        }
        let ways: Vec<V3> = sides.iter().map(|&k| p.far[p.place(k)]).collect();
        let arcs = (0..n).map(|i| {
            let ends = [ways[(i + n - 1) % n], ways[i]];
            (1..facets)
                .map(|k| at + self.wedge_swing(ends, s.along(sides[i]), k, facets))
                .collect()
        });
        let sum = ways.iter().fold(ORIGIN, |sum, &way| sum + way);
        let ball = CornerBall {
            center: at,
            radius: self.spec.depth,
            touch: ways.iter().map(|&way| at + way).collect(),
            arcs: arcs.collect(),
            // the tip lies a little behind the corner, so that the piece overlaps the wedges
            tip: at - sum.unit() * self.dig(),
        };
        Ok(ball.solid()?)
    }
}
