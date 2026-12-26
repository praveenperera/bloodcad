//! The part of a solid that can meet another one

use super::cross::Hit;
use super::seams::Kept;
use crate::bounds::Bounds;
use crate::ids::{Id, PointId, Side, Table, Triangle, id, three_sides};
use crate::solid::Solid;
use crate::tree::BoxTree;
use crate::trig::atan2;
use crate::vector::{ORIGIN, V3};

id! {
    /// A triangle of a [`Cutout`]
    NearTriangle
}
id! {
    /// One side of a triangle of a [`Cutout`]
    NearSide
}
id! {
    /// A point of a [`Cutout`]
    NearPoint
}
three_sides!(NearTriangle, NearSide);

/// The part of a solid that can meet another one, with numbers of its own
///
/// Triangles and points keep their order. So a rule that takes the lower of two numbers takes the
/// same one here as in the whole solid
#[derive(Debug)]
pub(super) struct Cutout {
    /// The number of each triangle in the whole solid
    pub(super) triangles: Table<NearTriangle, Triangle>,
    /// The number of each point in the whole solid
    pub(super) points: Table<NearPoint, PointId>,
    /// The number here of each point of the whole solid, unless it was left out
    place: Table<PointId, Option<NearPoint>>,
    pub(super) at: Table<NearPoint, V3>,
    pub(super) corners: Table<NearSide, NearPoint>,
    /// The same edge seen from the neighboring triangle, unless that one was left out
    pub(super) pair: Table<NearSide, Option<NearSide>>,
    /// The box around the whole solid
    pub(super) bounds: Bounds,
}

/// The error of a cross product of two sides, for sides of length 1
pub(super) const ROUNDING: f64 = 4e-15;

/// A side here whose edge a left-out triangle stands for
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Borrowed {
    /// The side of the left-out triangle
    pub(super) there: Side,
    pub(super) here: NearSide,
}

/// The ways out of the points of a cutout
pub(super) struct Outward {
    /// The normal of each point, weighted by the angle of each triangle of the whole solid around
    /// it
    pub(super) normals: Table<NearPoint, V3>,
    /// How much the flat that leans away most still looks along the normal, 1 if none leans
    ///
    /// A point has to move by one over this so that every flat around it moves by 1 or more
    pub(super) leanings: Table<NearPoint, f64>,
}

/// So many rounds bring the flats of a corner of 60 degrees to within a millionth
const EVEN_ROUNDS: usize = 24;

/// Whether a flat looks away from the normal by more than rounding
#[inline]
pub(super) fn is_stuck(leaning: f64) -> bool {
    leaning < -1e-9
}

impl Solid {
    /// The triangles whose boxes meet `room`, which can be open to one side. `bounds` is the box
    /// around the solid
    ///
    /// Those with all corners on one line come along from everywhere. Rounding decides which way
    /// they face, and only the clipper tells with which corner they start then
    pub(super) fn cutout(&self, bounds: Bounds, room: Bounds) -> Cutout {
        let count = self.triangle_count();
        let is_near = room.touches(bounds);
        let beyond: Table<PointId, u8> = if is_near {
            self.points().map(|&p| room.beyond(p))
        } else {
            Table::new()
        };
        // the box stays outside when all three corners lie beyond the same side
        let is_inside = |t: Triangle| {
            let [a, b, c] = t.sides().map(|h| beyond[self.corners()[h]]);
            a & b & c == 0
        };
        let triangles: Table<NearTriangle, Triangle> = self
            .triangles()
            .filter(|&t| is_near && is_inside(t) || self.is_line(t))
            .collect();
        if triangles.len() == count {
            return self.cutout_whole(bounds);
        }
        let mut is_used: Table<PointId, bool> = Table::filled(self.points().len(), false);
        for h in triangles.iter().flat_map(|t| t.sides()) {
            is_used[self.corners()[h]] = true;
        }
        let mut points: Table<NearPoint, PointId> = Table::new();
        let place = is_used
            .numbered()
            .map(|(v, &is)| is.then(|| points.push(v)))
            .collect::<Table<_, _>>();
        let mut number: Table<Triangle, Option<NearTriangle>> = Table::filled(count, None);
        for (i, &t) in triangles.numbered() {
            number[t] = Some(i);
        }
        let mut corners = Table::with_capacity(3 * triangles.len());
        let mut pair = Table::with_capacity(3 * triangles.len());
        for h in triangles.iter().flat_map(|t| t.sides()) {
            corners.push(place[self.corners()[h]].expect("the point of a near triangle"));
            let other = self.pair()[h];
            pair.push(number[other.triangle()].map(|t: NearTriangle| t.side(other.place())));
        }
        Cutout {
            at: points.map(|&v| self.points()[v]),
            triangles,
            points,
            place,
            corners,
            pair,
            bounds,
        }
    }

    pub(super) fn cutout_whole(&self, bounds: Bounds) -> Cutout {
        Cutout {
            triangles: self.triangles().collect(),
            points: self.points().ids().collect(),
            place: (0..self.points().len())
                .map(|v| Some(NearPoint::new(v)))
                .collect(),
            at: self.points().iter().copied().collect(),
            corners: self
                .corners()
                .iter()
                .map(|p| NearPoint::new(p.row()))
                .collect(),
            pair: self
                .pair()
                .iter()
                .map(|h| Some(NearSide::new(h.row())))
                .collect(),
            bounds,
        }
    }

    /// Whether the corners of a triangle lie on one line, up to rounding
    fn is_line(&self, t: Triangle) -> bool {
        let [a, b, c] = self.triangle(t);
        let (u, w) = (b - a, c - a);
        let n = u.cross(w);
        let reach = u.dot(u).max(w.dot(w));
        // the third side is at most twice as long as the longer one of these two
        n.dot(n) <= 16.0 * ROUNDING * ROUNDING * reach * reach
    }

    /// The ways out of the points of a cutout of this solid
    pub(super) fn outward(&self, c: &Cutout) -> Outward {
        let mut normals: Table<NearPoint, V3> = Table::filled(c.points.len(), ORIGIN);
        for (h, &p) in self.corners().numbered() {
            let Some(v) = c.place[p] else { continue };
            let at = self.corner(h);
            let u = self.corner(h.after()) - at;
            let w = self.corner(h.before()) - at;
            let n = u.cross(w);
            let angle = atan2(n.len(), u.dot(w));
            normals[v] = normals[v] + n.unit() * angle;
        }
        let normals = normals.map(|n| n.unit());
        let mut leanings: Table<NearPoint, f64> = Table::filled(c.points.len(), 1.0);
        self.each_flat(c, |v, up| {
            leanings[v] = leanings[v].min(normals[v].dot(up));
        });
        Outward { normals, leanings }
    }

    /// Goes over the triangles around the points of a cutout, with the direction of each
    fn each_flat(&self, c: &Cutout, mut look: impl FnMut(NearPoint, V3)) {
        for t in self.triangles() {
            let around = t.sides().map(|h| c.place[self.corners()[h]]);
            if around.iter().any(Option::is_some) {
                let up = self.normal(t).unit();
                around.into_iter().flatten().for_each(|v| look(v, up));
            }
        }
    }

    /// How far each point of a cutout moves so that no flat around it goes farther than 1, and each
    /// as close to 1 as that lets it
    ///
    /// `pushes` are the ways to start with. Those of points in `stuck` keep their direction. Up to
    /// three flats all go by 1, unless the point would have to go farther than 4
    pub(super) fn even_pushes(
        &self,
        c: &Cutout,
        mut pushes: Table<NearPoint, V3>,
        stuck: &Table<NearPoint, bool>,
    ) -> Table<NearPoint, V3> {
        let mut flats = Vec::new();
        self.each_flat(c, |v, up| flats.push((v, up)));
        // each step brings one flat to where it should be, and together they close in on the point
        // that fits all
        for _ in 0..EVEN_ROUNDS {
            for &(v, up) in &flats {
                if !stuck[v] {
                    pushes[v] = pushes[v] + up * (up.dot(up) - pushes[v].dot(up));
                }
            }
        }
        let pushes = pushes.map(|&d| d * (1.0 / (d.len() / 4.0).max(1.0)));
        let mut most: Table<NearPoint, f64> = Table::filled(pushes.len(), 1.0);
        for &(v, up) in &flats {
            most[v] = most[v].max(pushes[v].dot(up).abs());
        }
        pushes
            .numbered()
            .map(|(v, &d)| d * (1.0 / most[v]))
            .collect()
    }

    /// Whether some corner has no way outward
    pub(super) fn has_stuck_corner(&self) -> bool {
        self.outward(&self.cutout_whole(self.bounds()))
            .leanings
            .iter()
            .any(|&x| is_stuck(x))
    }
}

impl Cutout {
    /// The number that side `h` has in the whole solid
    #[inline]
    pub(super) fn side_in_whole(&self, h: NearSide) -> Side {
        self.triangles[h.triangle()].side(h.place())
    }

    /// Whether side `h` runs from the lower point number to the higher one. That is so for one of
    /// the two sides of an edge, and this one stands for it
    #[inline]
    pub(super) fn leads(&self, h: NearSide) -> bool {
        self.corners[h] < self.corners[h.after()]
    }

    /// Whether side `h` is the one that stands for its edge among those here
    #[inline]
    pub(super) fn stands(&self, h: NearSide) -> bool {
        self.pair[h].is_none() || self.leads(h)
    }

    /// Twice the area as a vector along the outward normal of triangle `t`, with its points moved
    /// to `at`
    pub(super) fn normal(&self, t: NearTriangle, at: &Table<NearPoint, V3>) -> V3 {
        let [a, b, c] = t.sides().map(|h| at[self.corners[h]]);
        (b - a).cross(c - a)
    }

    pub(super) fn tree(&self, grow: f64) -> BoxTree {
        let corners = self.corners.as_slice().as_chunks::<3>().0;
        BoxTree::new(
            corners
                .iter()
                .map(|t| Bounds::of(&t.map(|v| self.at[v])).grown(grow))
                .collect(),
        )
    }

    /// Which triangles come out of a Boolean as they went in. None of their edges was cut, nothing
    /// went through them, and they stay once
    pub(super) fn untouched(
        &self,
        kept: &Kept,
        cuts: &[Hit],
        pierces: &[Hit],
    ) -> Table<NearTriangle, bool> {
        let mut same: Table<NearTriangle, bool> = self
            .triangles
            .ids()
            .map(|t| kept.times[self.corners[t.side(0)]] == 1)
            .collect();
        for h in cuts {
            same[h.edge.triangle()] = false;
            if let Some(g) = self.pair[h.edge] {
                same[g.triangle()] = false;
            }
        }
        for h in pierces {
            same[h.face] = false;
        }
        same
    }

    /// The sides here whose edge a left-out triangle stands for, in the order of the sides there
    pub(super) fn borrowed(&self, whole: &Solid) -> Vec<Borrowed> {
        let mut found: Vec<Borrowed> = self
            .pair
            .numbered()
            .filter(|&(h, other)| other.is_none() && !self.leads(h))
            .map(|(here, _)| Borrowed {
                there: whole.pair()[self.side_in_whole(here)],
                here,
            })
            .collect();
        found.sort_unstable();
        found
    }
}
