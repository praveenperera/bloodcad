//! The cylinders of a solid, and those that stand on their own: bosses and arcs

use crate::plane::Axis;
use crate::surface::Surface;
use crate::topology::{FaceId, Topology};

use super::rims::{Reach, Rims, WallEnd};
use super::{FeatureKind, Find, Search, WHOLE};

/// Faces of one cylinder that lie side by side
#[derive(Clone, Debug)]
pub(super) struct RoundWall {
    pub(super) axis: Axis,
    pub(super) radius: f64,
    pub(super) hollow: bool,
    /// At least one
    pub(super) faces: Vec<FaceId>,
    /// How far it reaches along its axis
    pub(super) reach: Reach,
    /// How much of the circle it covers, in degrees
    pub(super) covered: f64,
}

impl RoundWall {
    /// Whether another piece of a cylinder is a part of this one that a cut took off
    fn takes(&self, p: &Self, rounding: f64) -> bool {
        if self.hollow != p.hollow
            || (self.radius - p.radius).abs() > 1e-3 + 1e-3 * self.radius
            || !self.axis.is_same_line(p.axis, self.radius)
        {
            return false;
        }
        // over a long wall, a small angle leads far away
        let near = (0.01 * self.radius).max(0.01);
        let [one, two] = [p.reach.low, p.reach.high].map(|x| self.axis.view(p.axis.at(x)));
        if one.out > near || two.out > near {
            return false;
        }
        // a gap between two walls can be a thin floor
        let Reach { low, high } = self.reach;
        let slack = 1e-9 * (1.0 + high.abs() + low.abs()) + rounding;
        one.along.min(two.along) < high + slack && one.along.max(two.along) > low - slack
    }
}

impl Topology<'_> {
    /// The cylinders of a solid, where faces that a cut parted come together again
    pub(super) fn round_walls(&self) -> Vec<RoundWall> {
        // a part can have moved since its surfaces were found, and no floor is that thin
        let rounding = self.solid().rounding().clamp(1e-5, 1e-3);
        let mut out: Vec<RoundWall> = Vec::new();
        for (id, f) in self.faces().numbered() {
            let Surface::Cylinder {
                axis,
                radius,
                hollow,
            } = f.surface()
            else {
                continue;
            };
            let piece = RoundWall {
                axis,
                radius,
                hollow,
                faces: vec![id],
                reach: self.reach_along(&[id], axis),
                covered: 0.0,
            };
            if let Some(home) = out.iter_mut().find(|w| w.takes(&piece, rounding)) {
                // another direction or point of the axis counts from elsewhere
                home.reach = home.reach.with(self.reach_along(&[id], home.axis));
                home.faces.push(id);
            } else {
                out.push(piece);
            }
        }
        for w in &mut out {
            w.covered = self.covered_around(&w.faces, w.axis);
        }
        out
    }
}

impl Rims<'_, '_> {
    /// Whether a boss grows out of something at an end, straight or over a round
    fn stands(&self, end: &WallEnd, walls: &[FaceId]) -> bool {
        let Some(r) = self.longest(end, walls) else {
            return false;
        };
        let is_round = matches!(self.surface(r.other), Surface::Torus { hollow: true, .. });
        is_round && r.smooth || self.is_closed(end) && !r.smooth
    }
}

impl Search<'_, '_> {
    pub(super) fn add_bosses(&mut self, walls: &[RoundWall]) {
        for w in walls {
            if w.hollow || w.covered <= WHOLE || !self.is_free(w.faces[0]) {
                continue;
            }
            let ends = self.rims.wall_ends(&w.faces, w.axis);
            let [low, high] = [&ends.low, &ends.high].map(|end| self.rims.stands(end, &w.faces));
            let direction = w.axis.direction;
            let from_low = if low == high {
                direction.upward() == direction
            } else {
                low
            };
            let (foot, axis) = if from_low {
                (ends.low.place, direction)
            } else {
                (ends.high.place, direction.reversed())
            };
            self.add(Find {
                kind: FeatureKind::Boss {
                    radius: w.radius,
                    height: ends.high.place - ends.low.place,
                },
                at: w.axis.at(foot),
                axis: Some(axis),
                faces: w.faces.clone(),
            });
        }
    }

    pub(super) fn add_arcs(&mut self, walls: &[RoundWall]) {
        for w in walls {
            let is_left = |f: &FaceId| self.is_free(*f);
            let faces: Vec<FaceId> = w.faces.iter().copied().filter(is_left).collect();
            // a drawn curve can consist of hundreds of short arcs that run into each other
            let runs_on = |f: &FaceId| {
                self.rims.of(*f).iter().any(|r| {
                    let is_round = matches!(self.rims.surface(r.other), Surface::Cylinder { .. });
                    r.smooth && !w.faces.contains(&r.other) && is_round
                })
            };
            if faces.is_empty() || w.covered < 10.0 && faces.iter().any(runs_on) {
                continue;
            }
            let reach = self.t().reach_along(&faces, w.axis);
            let up = w.axis.direction.upward();
            let foot = if up == w.axis.direction {
                reach.low
            } else {
                reach.high
            };
            self.add(Find {
                kind: FeatureKind::Arc {
                    radius: w.radius,
                    degrees: self.t().covered_around(&faces, w.axis),
                    height: reach.size(),
                    hollow: w.hollow,
                },
                at: w.axis.at(foot),
                axis: Some(up),
                faces,
            });
        }
    }
}
