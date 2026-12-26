//! Holes with two half circles as ends, and those that run out of the part

use std::collections::HashSet;

use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::topology::{EdgeKind, FaceId, Topology};
use crate::vector::V3;

use super::passage::{Clearance, Opening, Passage};
use super::rims::{End, Reach};
use super::{FeatureKind, Find, NEAR, Search};

/// A round end between two flat walls
#[derive(Clone, Copy)]
struct HalfRound {
    face: FaceId,
    axis: Axis,
    radius: f64,
    walls: [FaceId; 2],
}

/// The depth and direction of a hole with upright walls
#[derive(Clone, Copy)]
pub(super) struct StraightEnds {
    pub(super) way: Passage,
    pub(super) through: bool,
}

impl Topology<'_> {
    /// How far a flat face reaches along `way`, before and behind a place. Only what lies less than
    /// `inside` above or below the line counts
    fn reach_beside(&self, face: FaceId, from: V3, way: V3, up: Direction, inside: f64) -> Reach {
        let up = up.vector();
        let level = way - up * way.dot(up);
        let mut all = Reach {
            low: 0.0,
            high: 0.0,
        };
        let mut add = |x: f64| all = all.with(Reach { low: x, high: x });
        for &t in self.faces()[face].triangles() {
            let places = self.solid().triangle(t).map(|p| {
                let d = p - from;
                let x = d.dot(level);
                (x, d.dot(up) - x * way.dot(up))
            });
            for i in 0..3 {
                let ((x, high), (next, other)) = (places[i], places[(i + 1) % 3]);
                if high.abs() <= inside {
                    add(x);
                }
                // where the side goes through the upper and the lower line
                for line in [inside, -inside] {
                    if (high > line) != (other > line) {
                        add(x + (next - x) * (line - high) / (other - high));
                    }
                }
            }
        }
        all
    }
}

impl Search<'_, '_> {
    /// The two flat faces that a part of a cylinder runs into along its axis
    fn smooth_walls(&self, f: FaceId, axis: Axis) -> Option<[FaceId; 2]> {
        let mut out: Vec<FaceId> = Vec::new();
        for r in self.rims.of(f) {
            let is_flat = matches!(self.rims.surface(r.other), Surface::Flat { .. });
            if !r.smooth || out.contains(&r.other) || !is_flat {
                continue;
            }
            if let EdgeKind::Straight { along } = self.rims.edge(r).kind()
                && along.vector().dot(axis.direction.vector()).abs() > 0.99
            {
                out.push(r.other);
            }
        }
        out.sort_unstable();
        out.try_into().ok()
    }

    fn outward(&self, flat: FaceId) -> Option<V3> {
        match self.rims.surface(flat) {
            Surface::Flat { outward, .. } => Some(outward.vector()),
            _ => None,
        }
    }

    /// The half circles that can be the end of a slot
    fn half_rounds(&self) -> Vec<HalfRound> {
        let mut half = Vec::new();
        for (face, f) in self.t().faces().numbered() {
            let Surface::Cylinder {
                axis,
                radius,
                hollow: true,
            } = f.surface()
            else {
                continue;
            };
            let turn = self.t().covered_around(&[face], axis);
            if !self.is_free(face) || (turn - 180.0).abs() > 8.0 {
                continue;
            }
            let Some(walls) = self.smooth_walls(face, axis) else {
                continue;
            };
            // between walls that come closer to each other, a slot would have no one width
            if let [Some(one), Some(two)] = walls.map(|w| self.outward(w))
                && (one + two).len() < 1e-3
            {
                half.push(HalfRound {
                    face,
                    axis,
                    radius,
                    walls,
                });
            }
        }
        half
    }

    pub(super) fn add_slots(&mut self) {
        // each half circle waits for its partner between the same two walls
        let half = self.half_rounds();
        let mut done: HashSet<usize> = HashSet::new();
        for (i, h) in half.iter().enumerate() {
            if done.contains(&i) {
                continue;
            }
            // a slot around the corner of a box has its ends in two sides of it
            let is_partner = |k: usize| {
                let o = &half[k];
                let across = o
                    .axis
                    .direction
                    .vector()
                    .cross(h.axis.direction.vector())
                    .len();
                !done.contains(&k)
                    && o.walls == h.walls
                    && (o.radius - h.radius).abs() < 1e-3 + 1e-3 * h.radius
                    && across < 0.01
            };
            // where several fit, the last one closes the slot
            let Some(k) = (i + 1..half.len()).rfind(|&k| is_partner(k)) else {
                self.add_open_slot(h);
                continue;
            };
            done.insert(k);
            let across = h.axis.leveled(half[k].axis.through) - h.axis.through;
            let faces = vec![h.face, h.walls[0], h.walls[1], half[k].face];
            let line = Axis {
                through: h.axis.through + across * 0.5,
                direction: h.axis.direction,
            };
            let opening = Opening {
                walls: &faces,
                half: across * 0.5,
                room: h.radius,
                is_plain: true,
            };
            let hole = self.straight_ends(&faces, line);
            let StraightEnds { way, through } = self.up_to_a_bar(hole, opening);
            self.add(Find {
                kind: FeatureKind::Slot {
                    width: 2.0 * h.radius,
                    length: 2.0 * h.radius + across.len(),
                    depth: way.depth,
                    through,
                    open: false,
                },
                at: way.at,
                axis: Some(way.axis),
                faces,
            });
        }
    }

    /// A slot that runs out of the part. Its round end tells how deep it is, since its walls can go
    /// around a corner behind it
    fn add_open_slot(&mut self, h: &HalfRound) {
        let HalfRound {
            face,
            axis,
            radius,
            walls,
        } = *h;
        let Some(left) = self.outward(walls[0]) else {
            return;
        };
        let up = axis.direction.vector();
        let way = left.cross(up).unit();
        // both ends at the axis, and how they rise from there in a plate that leans
        let here = self.ends_on(face, axis);
        let beside = self.ends_on(
            face,
            Axis {
                through: axis.through + way,
                ..axis
            },
        );
        let rise = (beside.low - here.low + beside.high - here.high) / 2.0;
        // as far as both walls go at the height of the round end, since one may end earlier
        let start = axis.at(here.middle());
        let inside = 0.49 * here.size();
        let along = way + up * rise;
        let runs = walls.map(|w| {
            let t = self.t();
            t.reach_beside(w, start, along, axis.direction, inside)
        });
        let ahead = runs[0].high.min(runs[1].high);
        let behind = -runs[0].low.max(runs[1].low);
        let is_ahead = ahead > behind;
        let open = if is_ahead { End::High } else { End::Low };
        if self.is_closed_off(walls, axis, way, runs.map(|r| r.at(open))) {
            return;
        }
        // the round end is a part of its length too
        let middle = if is_ahead {
            (ahead - radius) / 2.0
        } else {
            (radius - behind) / 2.0
        };
        let line = Axis {
            through: axis.through + way * middle,
            ..axis
        };
        let mut hole = self.straight_ends(&[face], line);
        let ends = self.ends_on(face, line);
        let mouth = if hole.way.axis.vector().dot(up) > 0.0 {
            ends.low
        } else {
            ends.high
        };
        hole.way.at = line.at(mouth);
        hole.way.depth = ends.size();
        let length = radius + ahead.max(behind);
        // a short one is only as wide as its length where its middle is
        let opening = Opening {
            walls: &[face, walls[0], walls[1]],
            half: way * (length * 0.5 - radius).max(0.0),
            room: radius.min(length * 0.5),
            is_plain: true,
        };
        let StraightEnds { way, through } = self.up_to_a_bar(hole, opening);
        self.add(Find {
            kind: FeatureKind::Slot {
                width: 2.0 * radius,
                length,
                depth: way.depth,
                through,
                open: true,
            },
            at: way.at,
            axis: Some(way.axis),
            faces: vec![face, walls[0], walls[1]],
        });
    }

    /// Where a round wall ends on a line beside its axis, as if the flat faces at its ends went on
    /// that far
    fn ends_on(&self, f: FaceId, line: Axis) -> Reach {
        Reach {
            low: self.row_end(&[f], line, End::Low).1,
            high: self.row_end(&[f], line, End::High).1,
        }
    }

    /// Whether something stands at the end of both walls, each with its own way from the axis along
    /// `way`. A pocket with one round side has that
    fn is_closed_off(&self, walls: [FaceId; 2], axis: Axis, way: V3, runs: [f64; 2]) -> bool {
        walls.iter().zip(runs).all(|(&w, run)| {
            let is_there = |p: &V3| ((*p - axis.through).dot(way) - run).abs() < NEAR;
            let mut rims = self.rims.of(w).iter();
            rims.any(|r| !r.convex && self.rims.edge(r).points().iter().all(is_there))
        })
    }

    pub(super) fn straight_ends(&self, walls: &[FaceId], line: Axis) -> StraightEnds {
        let ends = self.rims.wall_ends(walls, line);
        let [low, high] = [&ends.low, &ends.high].map(|end| self.rims.is_closed(end));
        let from_high = if low == high {
            line.direction.upward() == line.direction
        } else {
            low
        };
        let (mouth, axis) = if from_high {
            (ends.high.place, line.direction.reversed())
        } else {
            (ends.low.place, line.direction)
        };
        StraightEnds {
            way: Passage {
                at: line.at(mouth),
                axis,
                depth: ends.high.place - ends.low.place,
            },
            through: !low && !high,
        }
    }

    /// The hole as deep as a tool gets, which is not through it when something stands across
    pub(super) fn up_to_a_bar(&self, hole: StraightEnds, opening: Opening<'_>) -> StraightEnds {
        if !hole.through {
            return hole;
        }
        let (way, through) = match self.way_through(hole.way, opening) {
            Clearance::Free => (hole.way, true),
            Clearance::UpTo(short) => (short, false),
            Clearance::Shut => (hole.way, false),
        };
        StraightEnds { way, through }
    }
}
