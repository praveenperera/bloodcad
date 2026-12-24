//! Openings and blocks with upright walls

use crate::chosen::sorted_once;
use crate::plane::{Axis, Direction};
use crate::surface::Surface;
use crate::topology::{FaceId, FaceLoop, Topology};
use crate::vector::{ORIGIN, V3};

use super::rims::{Reach, from_zero};
use super::{FeatureKind, Find, OutlineShape, Search};

/// A flat wall as seen from above
struct FlatWall {
    /// The direction along it
    way: V3,
    length: f64,
}

/// What stands around an opening in a flat face, or around the foot of a block on it
struct WallRing {
    walls: Vec<FaceId>,
    /// Whether the walls start right at the face, without a rounded or cut edge between
    direct: bool,
    /// Whether more of the edge fills a corner than sticks out, as around a block
    post: bool,
}

impl Surface {
    /// Whether a wall runs along a direction
    fn is_upright(self, up: V3) -> bool {
        match self {
            Self::Flat { outward, .. } => outward.vector().dot(up).abs() < 0.01,
            Self::Cylinder { axis, .. } => axis.direction.vector().dot(up).abs() > 0.9999,
            _ => false,
        }
    }
}

impl Topology<'_> {
    /// The outline that upright walls make, and the middle of it. `None` when no wall is flat
    ///
    /// `mouth` is the line where they start, when no rounded edges lie between. Behind it a wall
    /// can go on wider, as that of a groove below the hole
    fn outline_shape(
        &self,
        walls: &[FaceId],
        up: Direction,
        mouth: Option<&[V3]>,
    ) -> Option<(OutlineShape, V3)> {
        let up = up.vector();
        let flat = |&w: &FaceId| {
            let Surface::Flat { outward, .. } = self.faces()[w].surface() else {
                return None;
            };
            let way = up.cross(outward.vector()).unit();
            let line = from_zero(Direction::of_unit(way));
            Some(FlatWall {
                way,
                length: self.reach_along(&[w], line).size(),
            })
        };
        let flats: Vec<FlatWall> = walls.iter().filter_map(flat).collect();
        let mut long = flats.first()?;
        for f in &flats {
            if f.length > long.length * 1.0001 {
                long = f;
            }
        }
        let (u, v) = (long.way, up.cross(long.way).unit());
        let [x, y] = [u, v].map(|way| match mouth {
            Some(line) => Reach::over(line.iter().map(|p| p.dot(way))),
            None => self.reach_along(walls, from_zero(Direction::of_unit(way))),
        });
        let middle = u * x.middle() + v * y.middle();
        let (length, width) = (x.size().max(y.size()), x.size().min(y.size()));
        let sides = flats.len();
        let is_square = |f: &FlatWall| {
            let along = f.way.dot(u).abs();
            along > 0.9999 || along < 0.01
        };
        if sides == 4 && flats.iter().all(is_square) {
            return Some((OutlineShape::Rectangle { width, length }, middle));
        }
        let is_even = |f: &FlatWall| (f.length - long.length).abs() < 0.01 + 0.01 * long.length;
        if sides >= 3 && sides != 4 && sides == walls.len() && flats.iter().all(is_even) {
            // the middle of the box is off for an odd number of sides
            let share = 1.0 / sides as f64;
            let sum = walls
                .iter()
                .fold(ORIGIN, |sum, &w| sum + self.faces()[w].center() * share);
            let center = sum - up * sum.dot(up);
            let gap = |&w: &FaceId| {
                let f = &self.faces()[w];
                (f.center() - center).dot(f.mean().unit()).abs()
            };
            let gaps: Vec<f64> = walls.iter().map(gap).collect();
            let first = gaps[0];
            if gaps
                .iter()
                .all(|g| (g - first).abs() < 0.005 + 0.01 * first)
            {
                let across = 2.0 * first;
                return Some((OutlineShape::Regular { sides, across }, center));
            }
        }
        let shape = OutlineShape::Other {
            sides,
            width,
            length,
        };
        Some((shape, middle))
    }
}

impl Search<'_, '_> {
    /// The upright walls along a walk around a flat face, when all of it has them
    fn walls_along(&self, around: &FaceLoop, up: V3) -> Option<WallRing> {
        let f = around.face();
        let mut walls: Vec<FaceId> = Vec::new();
        let mut direct = true;
        let rims = self.rims.of(f).iter();
        let rims: Vec<_> = rims.filter(|r| around.edges().contains(&r.edge)).collect();
        for r in &rims {
            if self.rims.surface(r.other).is_upright(up) {
                walls.push(r.other);
                continue;
            }
            direct = false;
            // a rounded or cut edge lies between the face and the wall
            if !self.is_softened(r.other) {
                return None;
            }
            let beyond = self.rims.of(r.other).iter().map(|next| next.other);
            walls.extend(beyond.filter(|&w| w != f && self.rims.surface(w).is_upright(up)));
        }
        let walls = sorted_once(walls);
        if walls.is_empty() || walls.iter().any(|&w| self.is_opening(w)) {
            return None;
        }
        Some(WallRing {
            walls,
            direct,
            post: self.rims.balance(rims) < 0.0,
        })
    }

    pub(super) fn add_pockets(&mut self) {
        for around in self.t().loops() {
            let Surface::Flat { outward, .. } = self.rims.surface(around.face()) else {
                continue;
            };
            let up = outward.vector();
            // the walk around the outside goes the other way
            if around.turned().dot(up) >= 0.0 {
                continue;
            }
            let Some(WallRing {
                walls,
                direct,
                post,
            }) = self.walls_along(&around, up)
            else {
                continue;
            };
            let mouth = direct.then(|| around.points());
            let Some((shape, middle)) = self.t().outline_shape(&walls, outward, mouth) else {
                continue;
            };
            let line = Axis {
                through: middle,
                direction: outward,
            };
            let ends = self.straight_ends(&walls, line);
            // it starts at the face around it, and ends behind the rounds at the far end of the walls
            let start = (around.points()[0] - middle).dot(up);
            let beside = walls.iter().flat_map(|&w| self.rims.of(w));
            let soft = beside.map(|r| r.other).filter(|&f| self.is_softened(f));
            let all: Vec<FaceId> = walls.iter().copied().chain(soft).collect();
            let reach = self.t().reach_along(&all, line);
            let at = line.at(start);
            let find = if post {
                let kind = FeatureKind::Post {
                    shape,
                    height: reach.high - start,
                };
                (kind, at, outward)
            } else {
                let depth = start - reach.low;
                let kind = FeatureKind::Pocket {
                    shape,
                    depth,
                    through: ends.through,
                };
                let axis = if ends.through {
                    ends.axis
                } else {
                    outward.reversed()
                };
                let is_from_below = ends.through && ends.axis.vector().dot(up) > 0.0;
                (kind, if is_from_below { at - up * depth } else { at }, axis)
            };
            let (kind, at, axis) = find;
            self.add(Find {
                kind,
                at,
                axis: Some(axis),
                faces: walls,
            });
        }
    }
}
