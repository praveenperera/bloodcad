//! Walks over the surface of a solid: from triangle to triangle around a corner, and along the line
//! where a plane cuts a face

use crate::ids::{Side, Table};
use crate::mesh::height_and_normal;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::vector::V3;

/// Neighboring facets that turn by more than this belong to different faces, as a cosine of 20
/// degrees
pub(crate) const SAME_FACE: f64 = 0.939_692_620_785_908_4;
/// An edge flatter than this cannot be rounded, as a sine of one degree
pub(crate) const FLAT_EDGE: f64 = 0.017;

/// The point halfway between two others
pub(crate) fn midway(a: V3, b: V3) -> V3 {
    (a + b) * 0.5
}

/// Where a trail is, the line on the surface where a plane cuts it
#[derive(Clone, Copy, Debug)]
pub(super) enum TrailSpot {
    /// At the start of a side
    Corner(Side),
    /// Between the two ends of a side
    Side(Side),
}

/// A plane that cuts a surface, with everything within rounding on it
#[derive(Clone, Copy, Debug)]
pub(super) struct CutPlane {
    pub(super) at: V3,
    pub(super) normal: V3,
    slack: f64,
}

impl CutPlane {
    pub(super) fn new(at: V3, normal: V3) -> Self {
        Self {
            at,
            normal,
            slack: 1e-9 * (1.0 + at.len()),
        }
    }

    #[inline]
    fn height(self, p: V3) -> f64 {
        let d = (p - self.at).dot(self.normal);
        if d.abs() <= self.slack { 0.0 } else { d }
    }
}

/// Where a plane has the sides that go around a corner counterclockwise
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Crossing {
    /// They run from its back to its front
    Rising,
    /// They run from its front to its back
    Falling,
}

impl Solid {
    /// Whether the two triangles at a side lie on one smooth face
    pub(crate) fn is_smooth(&self, h: Side) -> bool {
        self.unit_normal(h).dot(self.unit_normal(self.pair()[h])) >= SAME_FACE
    }

    /// The direction out of the triangle to the left of a side
    pub(crate) fn unit_normal(&self, h: Side) -> V3 {
        self.normal(h.triangle()).unit()
    }

    /// Sine of the turn at a side: positive where the solid bulges, negative at an inner edge
    pub(crate) fn bulge(&self, h: Side) -> f64 {
        self.unit_normal(h)
            .cross(self.unit_normal(self.pair()[h]))
            .dot(self.along(h))
    }

    /// The surface of the face to the left of a side
    pub(crate) fn surface_at(&self, h: Side) -> Surface {
        let faces = self.faces();
        faces.surfaces[faces.of[h.triangle()]]
    }

    /// The direction out of the material beside a point on a side, on the surface of the face to
    /// its left
    pub(crate) fn outward_at(&self, h: Side, p: V3) -> Option<V3> {
        let surface = self.surface_at(h);
        if !matches!(surface, Surface::Unknown { flat: true, .. }) {
            return surface.outward_beside(p).map(Direction::vector);
        }
        let [a, b, c] = self.triangle(h.triangle());
        let (height, normal) = height_and_normal(a, b, c);
        // a sliver has no direction
        (height > SPECK).then_some(normal)
    }

    /// The ways out of the material on both sides of a side between two faces, from their surfaces
    ///
    /// `None` when one is not known
    fn outward_beside(&self, h: Side) -> Option<[V3; 2]> {
        let of = &self.faces().of;
        let other = self.pair()[h];
        // most sides lie inside of one face
        if of[h.triangle()] == of[other.triangle()] {
            return None;
        }
        let middle = midway(self.corner(h), self.corner(h.after()));
        Some([self.outward_at(h, middle)?, self.outward_at(other, middle)?])
    }

    /// The turn from one surface to the other at a side, as a sine with the sign of `bulge`
    ///
    /// Where a flat angle hides between the facets of two round faces, only their surfaces tell.
    /// `None` when one is not known, or when they turn by more than a sine can tell
    fn true_bulge(&self, h: Side) -> Option<f64> {
        let [a, b] = self.outward_beside(h)?;
        if a.dot(b) <= 0.0 {
            return None;
        }
        // a tiny side may run across the edge, so it only gives the sign
        let turn = a.cross(b);
        Some(if turn.dot(self.along(h)) < 0.0 {
            -turn.len()
        } else {
            turn.len()
        })
    }

    /// Whether two sides, one after the other, are pieces of one smooth curve
    ///
    /// Two known surfaces that meet at an angle always meet in one, even where a tight bend has few
    /// facets
    pub(crate) fn is_one_curve(&self, h: Side, k: Side) -> bool {
        let of = &self.faces().of;
        let pair = self.pair();
        // in a sharp crotch the surfaces turn by more than a right angle
        let is_edge = |h| {
            self.outward_beside(h)
                .is_some_and(|[a, b]| a.dot(b) <= 0.0 || a.cross(b).len() >= FLAT_EDGE)
        };
        of[h.triangle()] == of[k.triangle()]
            && of[pair[h].triangle()] == of[pair[k].triangle()]
            && is_edge(h)
            && is_edge(k)
    }

    /// Whether both faces beside a side go on beside another one that leaves its end
    pub(crate) fn faces_go_on(&self, h: Side, k: Side) -> bool {
        let pair = self.pair();
        self.face_goes_on(h, k) && self.face_goes_on(pair[k], pair[h])
    }

    /// Whether the face to the left of a side goes on without an edge to the left of another one,
    /// which leaves the corner where the first one arrives
    ///
    /// The surfaces tell. Where one is not known, as in a solid from a file, the facets around the
    /// corner have to
    fn face_goes_on(&self, a: Side, b: Side) -> bool {
        let faces = self.faces();
        let [f, g] = [a, b].map(|h| faces.of[h.triangle()]);
        if f == g {
            return true;
        }
        let at = self.corner(b);
        let outward = [f, g].map(|f| faces.surfaces[f].outward_beside(at).map(Direction::vector));
        if let [Some(a), Some(b)] = outward {
            return a.dot(b) > 0.0 && a.cross(b).len() < FLAT_EDGE;
        }
        let between = self.sector(b, a);
        between.into_iter().skip(1).all(|k| self.runs_on(k))
    }

    /// Whether the surface goes on over a side without an edge
    pub(crate) fn runs_on(&self, h: Side) -> bool {
        self.is_smooth(h) && self.true_bulge(h).is_none_or(|turn| turn.abs() < FLAT_EDGE)
    }

    /// Sine of the turn at a side like `bulge`, from the surfaces where the facets turn by little
    pub(crate) fn edge_bulge(&self, h: Side) -> f64 {
        let known = if self.is_smooth(h) {
            self.true_bulge(h)
        } else {
            None
        };
        known.unwrap_or_else(|| self.bulge(h))
    }

    /// The direction of a side
    pub(crate) fn along(&self, h: Side) -> V3 {
        (self.corner(h.after()) - self.corner(h)).unit()
    }

    /// The sides that leave the start of `h`, counterclockwise seen from outside, beginning with
    /// `h`
    pub(crate) fn fan(&self, h: Side) -> impl Iterator<Item = Side> {
        std::iter::successors(Some(h), move |k| {
            Some(self.pair()[k.before()]).filter(|&k| k != h)
        })
    }

    /// The sides that leave a corner, from `first` counterclockwise up to the triangle left of
    /// `last`
    pub(super) fn sector(&self, first: Side, last: Side) -> Vec<Side> {
        let mut out = Vec::new();
        for k in self.fan(first) {
            out.push(k);
            if k.triangle() == last.triangle() {
                break;
            }
        }
        out
    }

    /// The first spot of a trail that leaves a corner over the given sides, listed counterclockwise
    pub(super) fn leave_corner(
        &self,
        sector: &[Side],
        plane: CutPlane,
        crossing: Crossing,
    ) -> Option<TrailSpot> {
        sector.iter().find_map(|&k| {
            let b = plane.height(self.corner(k.after()));
            let c = plane.height(self.corner(k.before()));
            if b == 0.0 {
                return Some(TrailSpot::Corner(k.after()));
            }
            if c == 0.0 {
                return Some(TrailSpot::Corner(k.before()));
            }
            let is_between = match crossing {
                Crossing::Rising => b < 0.0 && c > 0.0,
                Crossing::Falling => b > 0.0 && c < 0.0,
            };
            is_between.then(|| TrailSpot::Side(k.after()))
        })
    }

    /// The first spot of a trail that leaves the middle of a side over the triangle of that side
    pub(super) fn leave_side(&self, h: Side, plane: CutPlane) -> TrailSpot {
        let tip = plane.height(self.corner(h.before()));
        if tip == 0.0 {
            return TrailSpot::Corner(h.before());
        }
        let is_ahead = (self.corner(h) - plane.at).dot(plane.normal) > 0.0;
        TrailSpot::Side(if (tip > 0.0) == is_ahead {
            h.after()
        } else {
            h.before()
        })
    }

    /// Follows the cut of a plane over one face, from the place through which the plane goes
    ///
    /// `barred` marks the sides that no trail may cross, besides those between two faces
    pub(super) fn trail(
        &self,
        first: Option<TrailSpot>,
        plane: CutPlane,
        length: f64,
        barred: &Table<Side, bool>,
    ) -> Vec<V3> {
        let mut out = vec![plane.at];
        let mut last = plane.at;
        let mut spot = first;
        let mut way = 0.0;
        for _ in 0..self.corners().len() {
            let Some(now) = spot else { break };
            let here = match now {
                TrailSpot::Corner(h) => self.corner(h),
                TrailSpot::Side(h) => {
                    let (p, q) = (self.corner(h), self.corner(h.after()));
                    let (a, b) = (plane.height(p), plane.height(q));
                    p + (q - p) * (a / (a - b))
                }
            };
            let step = here - last;
            if step.len() > plane.slack {
                out.push(here);
                last = here;
                way += step.len();
            }
            if way >= length {
                break;
            }
            let is_barred = |h: Side| barred[h] || !self.is_smooth(h);
            spot = match now {
                TrailSpot::Side(h) if is_barred(h) => None,
                TrailSpot::Side(h) => Some(self.trail_over(self.pair()[h], plane)),
                TrailSpot::Corner(h) => self.trail_past(h, here, step.unit(), plane, is_barred),
            };
        }
        out
    }

    /// Where a trail that enters a triangle over side `g` leaves it
    fn trail_over(&self, g: Side, plane: CutPlane) -> TrailSpot {
        let tip = g.before();
        let d = plane.height(self.corner(tip));
        if d == 0.0 {
            TrailSpot::Corner(tip)
        } else if (d > 0.0) != (plane.height(self.corner(g)) > 0.0) {
            // the side of the new triangle whose ends lie on both sides of the plane
            TrailSpot::Side(tip)
        } else {
            TrailSpot::Side(g.after())
        }
    }

    /// Where a trail goes on that comes to the corner `here`, at the start of `h`
    fn trail_past(
        &self,
        h: Side,
        here: V3,
        heading: V3,
        plane: CutPlane,
        is_barred: impl Fn(Side) -> bool,
    ) -> Option<TrailSpot> {
        let mut spot = None;
        let mut is_at_edge = false;
        let mut best = 0.0;
        for k in self.fan(h) {
            is_at_edge |= is_barred(k);
            let (p, q) = (self.corner(k.after()), self.corner(k.before()));
            let (b, c) = (plane.height(p), plane.height(q));
            // a crease that runs on along the plane belongs to both faces beside it
            let (ahead, next) = if b == 0.0 {
                (self.along(k).dot(heading), TrailSpot::Corner(k.after()))
            } else if b > 0.0 && c < 0.0 || b < 0.0 && c > 0.0 {
                let there = p + (q - p) * (b / (b - c));
                (
                    (there - here).unit().dot(heading),
                    TrailSpot::Side(k.after()),
                )
            } else {
                continue;
            };
            if ahead > best + 1e-12 {
                best = ahead;
                spot = Some(next);
            }
        }
        if is_at_edge && best < 1.0 - 1e-9 {
            None
        } else {
            spot
        }
    }

    /// The points along some sides, one after the other
    pub(super) fn points_along(&self, sides: &[Side]) -> Vec<V3> {
        sides
            .iter()
            .map(|&h| self.corner(h))
            .chain(sides.last().map(|h| self.corner(h.after())))
            .collect()
    }
}
