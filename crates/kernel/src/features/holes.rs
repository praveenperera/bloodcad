//! Round holes, with what is at both of their ends

use crate::plane::Axis;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::topology::FaceId;
use crate::vector::{ORIGIN, V3};

use super::passage::{Clearance, Opening, Passage};
use super::rims::{ConeEnds, End, WallEnd};
use super::walls::RoundWall;
use super::{FeatureKind, Find, HoleEnd, NEAR, Search, WHOLE};
use crate::order::by_key;

/// The end of a hole, where it is measured from, and the faces that belong to it
struct EndFind {
    end: HoleEnd,
    place: f64,
    faces: Vec<FaceId>,
}

impl EndFind {
    fn bare(end: HoleEnd, place: f64) -> Self {
        Self {
            end,
            place,
            faces: Vec::new(),
        }
    }
}

impl Solid {
    /// Whether a line from a point runs out of the box around the solid without touching it
    fn is_free_along(&self, from: V3, way: V3) -> bool {
        self.triangles().all(|t| {
            let [a, b, c] = self.triangle(t).map(|p| p - from);
            // the line passes a triangle on the same side of all its edges
            let sides = [a.cross(b), b.cross(c), c.cross(a)].map(|n| n.dot(way));
            let hits = sides.iter().all(|&x| x >= 0.0) || sides.iter().all(|&x| x <= 0.0);
            let n = self.normal(t);
            !(hits && a.dot(n) * way.dot(n) > 0.0)
        })
    }
}

impl Search<'_, '_> {
    pub(super) fn add_holes(&mut self, walls: &[RoundWall]) {
        let mut order: Vec<(f64, usize)> = walls
            .iter()
            .enumerate()
            .filter(|(_, w)| w.hollow && w.covered > WHOLE)
            .map(|(i, w)| (w.radius, i))
            .collect();
        // the narrow part of a stepped hole takes the wide one as its counterbore
        order.sort_by(by_key);
        for (_, i) in order {
            let w = &walls[i];
            if !self.is_free(w.faces[0]) {
                continue;
            }
            let ends = self.rims.wall_ends(&w.faces, w.axis);
            let low = self.hole_end(w, &ends.low, End::Low);
            let high = self.hole_end(w, &ends.high, End::High);
            // a drill comes from the side with the head, or from above
            let from_high = if low.end.is_open() != high.end.is_open() {
                high.end.is_open()
            } else if low.end.is_head() || high.end.is_head() {
                high.end.is_head()
            } else {
                w.axis.direction.upward() == w.axis.direction
            };
            let (mouth, floor, axis) = if from_high {
                (high, low, w.axis.direction.reversed())
            } else {
                (low, high, w.axis.direction)
            };
            let faces = [&w.faces[..], &mouth.faces, &floor.faces].concat();
            let (mut mouth_end, mut floor_end) = (mouth.end, floor.end);
            let mut way = Passage {
                at: w.axis.at(mouth.place),
                axis,
                depth: (mouth.place - floor.place).abs(),
            };
            let opening = Opening {
                walls: &w.faces,
                half: ORIGIN,
                room: w.radius,
                is_plain: true,
            };
            if mouth_end.is_open() && floor_end.is_open() {
                match self.way_through(way, opening) {
                    Clearance::Free => {}
                    Clearance::UpTo(short) => {
                        if short.axis != axis {
                            mouth_end = floor_end;
                        }
                        (floor_end, way) = (HoleEnd::Closed, short);
                    }
                    Clearance::Shut => (mouth_end, floor_end) = (HoleEnd::Closed, HoleEnd::Closed),
                }
            }
            self.add(Find {
                kind: FeatureKind::Hole {
                    radius: w.radius,
                    depth: way.depth,
                    mouth: mouth_end,
                    floor: floor_end,
                },
                at: way.at,
                axis: Some(way.axis),
                faces,
            });
        }
    }

    fn hole_end(&self, w: &RoundWall, seen: &WallEnd, at: End) -> EndFind {
        let is_closed = self.rims.is_closed(seen);
        let place = seen.place;
        let plain = if is_closed {
            HoleEnd::Closed
        } else {
            HoleEnd::Open
        };
        let plain = EndFind::bare(plain, place);
        let Some(rim) = self.rims.longest(seen, &w.faces) else {
            return plain;
        };
        let way = w.axis.direction.vector();
        let next = rim.other;
        match self.rims.surface(next) {
            Surface::Flat { outward, .. } => {
                if outward.vector().dot(way).abs() < 0.999 {
                    plain
                } else if is_closed {
                    let end = self.narrower_step(w, next).unwrap_or(HoleEnd::Flat);
                    EndFind::bare(end, place)
                } else {
                    self.counterbore(w, next, place, at).unwrap_or(plain)
                }
            }
            Surface::Cone {
                axis,
                degrees,
                hollow,
            } => {
                if !hollow || !w.axis.is_same_line(axis, w.radius) {
                    return plain;
                }
                // it can lead into the wall of the hole, or out of it
                let ConeEnds { small, large } = self.rims.cone_ends(next, axis, degrees);
                let narrows = (small.along - large.along) * axis.direction.vector().dot(way) > 0.0;
                if narrows != (at == End::High) {
                    return self.countersink(w, next, degrees, at);
                }
                if small.out > 0.01 * w.radius {
                    let end = HoleEnd::Narrower {
                        radius: small.out,
                        open: self.is_open_beyond(next, w.axis, at),
                    };
                    return EndFind::bare(end, place);
                }
                EndFind {
                    end: HoleEnd::Pointed {
                        degrees: 2.0 * degrees,
                    },
                    place,
                    faces: vec![next],
                }
            }
            // a hole into a hollow ball opens there, and only its floor bulges away from it
            Surface::Sphere { center, hollow, .. } => {
                let off = (center - w.axis.through).dot(way) - place;
                if hollow && off * at.sign() < 0.05 * w.radius {
                    EndFind {
                        end: HoleEnd::Ball,
                        place,
                        faces: vec![next],
                    }
                } else {
                    plain
                }
            }
            // the round between the wall and a floor, or the one at a mouth
            Surface::Torus { hollow, .. } if rim.smooth => {
                let end = if hollow { HoleEnd::Flat } else { HoleEnd::Open };
                EndFind::bare(end, self.t().reach_along(&[next], w.axis).at(at))
            }
            // nobody knows the shape there, but the hole can go on behind it
            Surface::Free | Surface::Unknown { .. } => {
                // beside the axis, where the line meets no corner of the facets
                let from = w.axis.at(place) + w.axis.direction.sides().0 * (0.0137 * w.radius);
                if is_closed && self.t().solid().is_free_along(from, way * at.sign()) {
                    EndFind::bare(HoleEnd::Open, place)
                } else {
                    plain
                }
            }
            Surface::Torus { .. } | Surface::Cylinder { .. } | Surface::Turned { .. } => plain,
        }
    }

    /// The end of a hole where a cone leads out of it
    fn countersink(&self, w: &RoundWall, cone: FaceId, degrees: f64, at: End) -> EndFind {
        let rims = self.rims.of(cone).iter();
        let corners = rims.flat_map(|r| self.rims.edge(r).points());
        let radius = corners.fold(w.radius, |most, &p| most.max(w.axis.view(p).out));
        let ends = self.rims.wall_ends(&[cone], w.axis);
        EndFind {
            end: HoleEnd::Countersink {
                radius,
                degrees: 2.0 * degrees,
            },
            place: ends.at(at).place,
            faces: vec![cone],
        }
    }

    /// Whether a way leads out of a part at the narrow end of a cone, through the hole that begins
    /// there
    fn is_open_beyond(&self, cone: FaceId, axis: Axis, at: End) -> bool {
        let ends = self.rims.wall_ends(&[cone], axis);
        let end = ends.at(at);
        if self.rims.is_closed(end) {
            // a floor can hold a narrower hole
            return end.touching.iter().any(|r| {
                let is_flat = matches!(self.rims.surface(r.other), Surface::Flat { .. });
                let mut beside = self.rims.of(r.other).iter();
                is_flat && beside.any(|n| n.convex && self.leads_out(n.other, axis) == Some(true))
            });
        }
        let next = self.rims.longest(end, &[cone]);
        next.and_then(|rim| self.leads_out(rim.other, axis))
            .unwrap_or(true)
    }

    /// Whether the hole with this wall on the axis goes through. Narrow holes come first in the
    /// search, so they are known
    fn leads_out(&self, wall: FaceId, axis: Axis) -> Option<bool> {
        let Surface::Cylinder {
            axis: line,
            radius,
            hollow: true,
        } = self.rims.surface(wall)
        else {
            return None;
        };
        let kind = self.kind_at(wall)?;
        if line.is_same_line(axis, radius) {
            kind.goes_through()
        } else {
            None
        }
    }

    /// The narrower hole on the same axis that begins in the flat floor of a wide one
    fn narrower_step(&self, w: &RoundWall, floor: FaceId) -> Option<HoleEnd> {
        let beside = self.rims.of(floor).iter().filter(|r| r.convex);
        // narrow holes come first in the search, so they are known
        beside.filter_map(|r| self.owner[r.other]).find_map(|i| {
            let Find { kind, at, axis, .. } = &self.finds[i];
            let FeatureKind::Hole {
                radius,
                depth,
                mouth,
                floor: end,
            } = *kind
            else {
                return None;
            };
            let line = Axis {
                through: *at,
                direction: (*axis)?,
            };
            if !w.axis.is_same_line(line, w.radius) {
                return None;
            }
            // it can come from the other side of the part
            let center = self.rims.face(floor).center();
            let from = (center - *at).dot(line.direction.vector());
            let near = if from.abs() <= (from - depth).abs() {
                mouth
            } else {
                end
            };
            let radius = match near {
                HoleEnd::Counterbore { radius, .. } | HoleEnd::Countersink { radius, .. } => radius,
                _ => radius,
            };
            Some(HoleEnd::Narrower {
                radius,
                open: mouth.is_open() && end.is_open(),
            })
        })
    }

    /// The wider hole that ends in the flat face around a narrow one
    fn counterbore(&self, w: &RoundWall, floor: FaceId, place: f64, at: End) -> Option<EndFind> {
        let hollow_at = |f: FaceId| match self.rims.surface(f) {
            Surface::Cylinder {
                axis,
                radius,
                hollow: true,
            } if w.axis.is_same_line(axis, w.radius) => Some(radius),
            _ => None,
        };
        let beside = self.rims.of(floor);
        for r in beside {
            if r.convex || !self.is_free(r.other) {
                continue;
            }
            let Some(radius) = hollow_at(r.other).filter(|&size| size > w.radius) else {
                continue;
            };
            // a cut can part the wall
            let mut wall: Vec<FaceId> = Vec::new();
            for other in beside.iter().map(|o| o.other) {
                let is_same = |size: f64| (size - radius).abs() < NEAR;
                if !wall.contains(&other) && hollow_at(other).is_some_and(is_same) {
                    wall.push(other);
                }
            }
            if self.t().covered_around(&wall, w.axis) < WHOLE {
                continue;
            }
            let ends = self.rims.wall_ends(&wall, w.axis);
            let far = ends.at(at);
            if self.rims.is_closed(far) {
                continue;
            }
            wall.push(floor);
            return Some(EndFind {
                end: HoleEnd::Counterbore {
                    radius,
                    depth: (far.place - place).abs(),
                },
                place: far.place,
                faces: wall,
            });
        }
        None
    }
}
