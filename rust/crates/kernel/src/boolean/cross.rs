//! Finds where the edges of one solid pass through the triangles of another
//!
//! The method is the shadow test from Julian Smith's thesis "Towards robust inexact geometric
//! computation" (2009), which the Manifold library also uses. Each question compares two numbers
//! once, and the larger questions only combine those answers. Here every comparison is exact, so
//! all answers belong to one and the same pair of solids, and the result is closed and free of
//! crossings
//!
//! Faces that lie on each other, exactly or up to rounding, have no line where they cross. So the
//! questions are asked about one solid whose points moved by a hair along their normals, so that
//! faces that meet overlap in a union and come apart in the others. The places in the result come
//! from the solid as it was

use super::Operation;
use super::cutout::{Cutout, NearPoint, NearSide, NearTriangle, Outward, is_stuck};
use super::which::{Both, Which};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::exact::{Nudged, Sign, is_before, meet_plane, side_of_line, side_of_plane};
use crate::ids::{Id, Table};
use crate::solid::Solid;
use crate::tolerance::{HAIR, SPECK, WIDE_HAIR};
use crate::tree::BoxTree;
use crate::vector::{V3, v3};

/// The steps of a question about an edge or a point and a triangle
const PIERCE: usize = 16;

/// How far the solid that moves goes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hair {
    Fine,
    /// No flat may move by more than this, as it would close walls that a file can hold
    Wide,
}

impl Hair {
    pub(super) fn length(self) -> f64 {
        match self {
            Self::Fine => HAIR,
            Self::Wide => WIDE_HAIR,
        }
    }
}

/// Where a corner without a way outward goes along its normal
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stuck {
    /// Some of its flats move the wrong way
    Forward,
    /// They all tilt
    Stays,
    /// The other flats move the wrong way
    Back,
}

impl Stuck {
    fn hairs(self) -> f64 {
        match self {
            Self::Forward => 4.0,
            Self::Stays => 0.0,
            Self::Back => -4.0,
        }
    }
}

/// Which solid moves, and how far
#[derive(Clone, Copy, Debug)]
pub(super) struct Nudge {
    pub(super) mover: Which,
    pub(super) hair: Hair,
    pub(super) stuck: Stuck,
}

impl Nudge {
    /// Whether the solid that moves gets larger. Two solids that both keep what they share have to
    /// overlap, and a tool has to reach through the face that it ends on
    fn grows(self, op: Operation) -> bool {
        match op {
            Operation::Union => true,
            Operation::Cut => self.mover == Which::Second,
            Operation::Intersect => false,
        }
    }
}

/// Two solids, ready for questions about them
pub(super) struct Pairing {
    /// The parts of both that can meet each other
    pub(super) near: Both<Cutout>,
    /// The points of the solid that `nudge` names after they moved by its hair along their normals
    moved: Table<NearPoint, V3>,
    /// The points of both as all answers take them. Those that moved go on the same way by a tiny
    /// step, which settles exact ties
    corners: Both<Table<NearPoint, Nudged>>,
    nudge: Nudge,
}

/// A place where an edge passes through a triangle of the other solid
#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    /// The side that stands for the edge
    pub(super) edge: NearSide,
    pub(super) face: NearTriangle,
    /// The winding number at the start of the edge less the one at its end, for this triangle
    pub(super) change: i32,
    /// The place in the result
    pub(super) at: V3,
    /// The place with the hair
    pub(super) nudged: V3,
}

/// On which side of the line from `p` to `q` a point lies, seen from above, or `Zero` where
/// rounding could tell it wrong
fn clear_side([p, q, at]: [Nudged; 3]) -> Sign {
    // the numbers of the exact answers, as a side that contradicts them leaves the surface open
    let [p, q, at] = [p, q, at].map(Nudged::at);
    let one = (q.x - p.x) * (at.y - p.y);
    let two = (q.y - p.y) * (at.x - p.x);
    let doubt = 1e-14 * (one.abs() + two.abs());
    if one - two > doubt {
        Sign::Plus
    } else if two - one > doubt {
        Sign::Minus
    } else {
        Sign::Zero
    }
}

impl Pairing {
    /// `near` holds the parts of the two solids `whole` that can meet each other
    ///
    /// Every flat has to move by a hair or more, but at a needle a point would have to move far for
    /// that, so 4 hairs are the most
    pub(super) fn new(
        whole: Both<&Solid>,
        near: Both<Cutout>,
        op: Operation,
        nudge: Nudge,
    ) -> Self {
        let (s, c) = (whole[nudge.mover], &near[nudge.mover]);
        let Outward { normals, leanings } = s.outward(c);
        let grow = if nudge.grows(op) { 1.0 } else { -1.0 };
        let stuck = leanings.map(|&x| is_stuck(x));
        let mut pushes: Table<NearPoint, V3> = normals
            .numbered()
            .map(|(v, &n)| {
                n * if stuck[v] {
                    nudge.stuck.hairs()
                } else {
                    1.0 / leanings[v].max(0.25)
                }
            })
            .collect();
        if nudge.hair == Hair::Wide {
            pushes = s.even_pushes(c, pushes, &stuck);
        }
        let moved: Table<NearPoint, V3> =
            c.at.numbered()
                .map(|(v, &p)| p + pushes[v] * (grow * nudge.hair.length()))
                .collect();
        let corners = Both::from(|which| {
            if which == nudge.mover {
                let all = moved.numbered();
                all.map(|(v, &p)| Nudged::moving(p, normals[v] * grow))
                    .collect()
            } else {
                near[which].at.map(|&p| Nudged::still(p))
            }
        });
        Self {
            near,
            moved,
            corners,
            nudge,
        }
    }

    /// The points of one solid with the hair
    pub(super) fn places(&self, which: Which) -> &Table<NearPoint, V3> {
        if which == self.nudge.mover {
            &self.moved
        } else {
            &self.near[which].at
        }
    }

    #[inline]
    fn nudged(&self, which: Which, v: NearPoint) -> Nudged {
        self.corners[which][v]
    }

    /// The two ends of the edge at side `h`, in the same order from both sides
    #[inline]
    fn ends(&self, which: Which, h: NearSide) -> [NearPoint; 2] {
        let corners = &self.near[which].corners;
        let (a, b) = (corners[h], corners[h.after()]);
        if a < b { [a, b] } else { [b, a] }
    }

    #[inline]
    fn face_corners(&self, which: Which, t: NearTriangle) -> [Nudged; 3] {
        t.sides()
            .map(|h| self.nudged(which, self.near[which].corners[h]))
    }

    /// How often the edge at side `h` of the other solid passes above point `v` of solid `own` in
    /// plan, 1 if it heads for larger x and -1 for smaller. For a point of the first solid the edge
    /// has to have the larger y, and for one of the second the smaller
    fn over(&self, own: Which, v: NearPoint, h: NearSide) -> i32 {
        let at = self.nudged(own, v);
        let [from, to] = self
            .ends(own.other(), h)
            .map(|p| self.nudged(own.other(), p));
        let s = match own {
            Which::First => i32::from(is_before(at, to)) - i32::from(is_before(at, from)),
            Which::Second => i32::from(is_before(from, at)) - i32::from(is_before(to, at)),
        };
        if s == 0 {
            return 0;
        }
        let side = side_of_line(from, to, at).count() * s;
        let counts = match own {
            Which::First => side < 0,
            Which::Second => side > 0,
        };
        if counts { s } else { 0 }
    }

    /// How the edge at side `a` of the first solid crosses below the one at side `b` of the second,
    /// seen from above
    fn crossed(&self, a: NearSide, b: NearSide) -> i32 {
        let [from_a, to_a] = self.ends(Which::First, a);
        let [from_b, to_b] = self.ends(Which::Second, b);
        let s = self.over(Which::First, to_a, b) - self.over(Which::First, from_a, b)
            + self.over(Which::Second, to_b, a)
            - self.over(Which::Second, from_b, a);
        if s == 0 {
            return 0;
        }
        let side = side_of_plane(
            self.nudged(Which::First, from_a),
            self.nudged(Which::First, to_a),
            self.nudged(Which::Second, to_b),
            self.nudged(Which::Second, from_b),
        );
        if side.count() * s < 0 { s } else { 0 }
    }

    /// How often triangle `t` of the other solid lies above point `v` of solid `own`, or below it
    /// for a point of the second. 1 if the triangle looks up and -1 if it looks down
    fn above(&self, own: Which, v: NearPoint, t: NearTriangle) -> i32 {
        let other = own.other();
        let is_first = own == Which::First;
        let s = t.sides().into_iter().fold(0, |s, h| {
            let o = self.over(own, v, h);
            if is_first == self.near[other].leads(h) {
                s - o
            } else {
                s + o
            }
        });
        if s == 0 {
            return 0;
        }
        let [a, b, c] = self.face_corners(other, t);
        // the plane of the corners sees the point from above when this is negative
        let side = side_of_plane(a, b, c, self.nudged(own, v)).count() * s;
        let counts = if is_first { side > 0 } else { side < 0 };
        if counts { s } else { 0 }
    }

    /// The place where an edge of solid `own` passes through a triangle of the other one
    fn pierce(&self, own: Which, edge: NearSide, face: NearTriangle) -> Option<Hit> {
        let other = own.other();
        let corners = &self.near[own].corners;
        let (from, to) = (corners[edge], corners[edge.after()]);
        if self.passes_beside(own, [from, to], face) {
            return None;
        }
        let along = self.above(own, from, face) - self.above(own, to, face);
        let mut change = match own {
            Which::First => along,
            Which::Second => -along,
        };
        for h in face.sides() {
            let c = match own {
                Which::First => self.crossed(edge, h),
                Which::Second => self.crossed(h, edge),
            };
            change -= if self.near[other].leads(h) { c } else { -c };
        }
        if change == 0 {
            return None;
        }
        let nudged = meet_plane(
            self.nudged(own, from),
            self.nudged(own, to),
            self.face_corners(other, face),
        );
        Some(Hit {
            edge,
            face,
            change,
            at: self.settled(own, edge, face, nudged),
            nudged,
        })
    }

    /// Whether the edge between two points clearly lies beside a triangle of the other solid, seen
    /// from above
    ///
    /// Then the exact questions would all cancel out. A no leaves it to them
    fn passes_beside(&self, own: Which, ends: [NearPoint; 2], face: NearTriangle) -> bool {
        let [a, b] = ends.map(|v| self.nudged(own, v));
        let at = self.face_corners(own.other(), face);
        (0..3).any(|i| {
            let (p, q, tip) = (at[i], at[(i + 1) % 3], at[(i + 2) % 3]);
            let outside = match clear_side([p, q, tip]) {
                Sign::Plus => Sign::Minus,
                Sign::Minus => Sign::Plus,
                Sign::Zero => return false,
            };
            clear_side([p, q, a]) == outside && clear_side([p, q, b]) == outside
        })
    }

    /// The crossing `at` as it is without the hair
    ///
    /// An edge that lies in the face crosses it nowhere without the hair. Then the crossing stays
    /// where it is along the edge, but on the edge as it was. One that nearly lies in the face
    /// crosses it somewhere else, and other edges around it do too. There the place with the hair
    /// fits them better
    fn settled(&self, own: Which, edge: NearSide, face: NearTriangle, at: V3) -> V3 {
        let hair = self.nudge.hair.length();
        let still = |which: Which, h: NearSide| {
            let c = &self.near[which];
            c.at[c.corners[h]]
        };
        let g = face.sides().map(|h| still(own.other(), h));
        let (from, to) = (still(own, edge), still(own, edge.after()));
        let up = (g[1] - g[0]).cross(g[2] - g[0]).unit();
        let low = (from - g[0]).dot(up);
        let high = (to - g[0]).dot(up);
        let d = to - from;
        let t = low / (low - high);
        let there = if t < 0.5 {
            from + d * t
        } else {
            to + d * (high / (low - high))
        };
        // the hair moves the crossing farther along an edge that meets the face at a small angle.
        // That edge still crosses there when both of its ends are well off the face
        let is_clear = low * high < 0.0 && low.abs().min(high.abs()) > 1000.0 * hair;
        if (there - at).len() <= if is_clear { 10000.0 } else { 100.0 } * hair {
            return there;
        }
        let (starts, ends) = (low.abs() <= 0.01 * hair, high.abs() <= 0.01 * hair);
        // an edge that starts on the face and leaves it crosses there, however flat it leaves
        if starts && high.abs() > 100.0 * hair {
            return from;
        }
        if ends && low.abs() > 100.0 * hair {
            return to;
        }
        if !starts || !ends {
            return at;
        }
        // cleaning joins points closer than a speck, whichever is right. So next to an end of the
        // edge or the border of the face the crossing takes that place
        let along = (at - from).dot(d.unit()).clamp(0.0, d.len());
        if along <= SPECK {
            return from;
        }
        if along >= d.len() - SPECK {
            return to;
        }
        for i in 0..3 {
            let inward = up.cross(g[(i + 1) % 3] - g[i]).unit();
            if (at - g[i]).dot(inward).abs() > SPECK {
                continue;
            }
            let start = (from - g[i]).dot(inward);
            let spot = from + d * (start / (start - (to - g[i]).dot(inward)));
            if (spot - at).len() <= 1000.0 * hair {
                return spot;
            }
        }
        from + d.unit() * along
    }

    /// Every crossing of an edge of solid `own` with a triangle of the other, in the order of the
    /// edges
    ///
    /// `tree` holds the triangles of the other solid. Its boxes are a little too large, so a pair
    /// that rounding could turn into a crossing is always looked at
    pub(super) fn hits(&self, own: Which, tree: &BoxTree) -> Result<Vec<Hit>, Limit> {
        let near = &self.near[own];
        let places = self.places(own);
        let mut hits = Vec::new();
        let (mut stack, mut found) = (Vec::new(), Vec::new());
        for h in near.corners.ids() {
            if !near.leads(h) {
                continue;
            }
            let (from, to) = (places[near.corners[h]], places[near.corners[h.after()]]);
            found.clear();
            // the box of a long edge that runs at an angle holds much that the edge passes at a
            // distance
            tree.collect_unless(
                Bounds::of(&[from, to]),
                |i| tree.nodes[i].bounds.is_passed_by(from, to),
                &mut stack,
                &mut found,
            );
            step(1 + PIERCE * found.len())?;
            // in order, so that the result does not depend on how the tree was built
            found.sort_unstable();
            hits.extend(
                found
                    .iter()
                    .filter_map(|&f| self.pierce(own, h, NearTriangle::new(f as usize))),
            );
        }
        Ok(hits)
    }

    /// How many times the other solid surrounds each point of solid `own`. `tree` holds the
    /// triangles of the other
    ///
    /// The number changes along an edge by nothing but its crossings, exactly as counted. So one
    /// search for each connected piece is enough, and the rest follows from point to point. Points
    /// outside of the box around the other solid need no search
    pub(super) fn winding(
        &self,
        own: Which,
        tree: &BoxTree,
        hits: &[Hit],
    ) -> Result<Table<NearPoint, i32>, Limit> {
        let near = &self.near[own];
        let at = self.places(own);
        let mut change: Table<NearSide, i32> = Table::filled(near.corners.len(), 0);
        for h in hits {
            change[h.edge] += h.change;
        }
        let edges = EdgesAround::new(near);
        let mut result: Table<NearPoint, i32> = Table::filled(at.len(), 0);
        let mut known: Table<NearPoint, bool> = Table::filled(at.len(), false);
        let (mut stack, mut found, mut work) = (Vec::new(), Vec::new(), Vec::new());
        // the hair moves a point by 4 of its lengths at most
        let around = self.near[own.other()]
            .bounds
            .grown(8.0 * self.nudge.hair.length());
        for searches in [false, true] {
            for start in at.ids() {
                if known[start] {
                    continue;
                }
                if searches {
                    result[start] = self.winding_at(own, start, tree, &mut stack, &mut found);
                    step(1 + PIERCE * found.len())?;
                } else if around.touches(Bounds::point(at[start])) {
                    continue;
                }
                known[start] = true;
                work.push(start);
                while let Some(v) = work.pop() {
                    for &h in edges.around(v) {
                        let (from, to) = (near.corners[h], near.corners[h.after()]);
                        let (beyond, value) = if from == v {
                            (to, result[v] - change[h])
                        } else {
                            (from, result[v] + change[h])
                        };
                        if !known[beyond] {
                            known[beyond] = true;
                            result[beyond] = value;
                            work.push(beyond);
                        }
                    }
                }
            }
        }
        Ok(result)
    }

    /// The same for one point from nothing but the triangles above or below it
    fn winding_at(
        &self,
        own: Which,
        v: NearPoint,
        tree: &BoxTree,
        stack: &mut Vec<u32>,
        found: &mut Vec<u32>,
    ) -> i32 {
        let at = self.places(own)[v];
        // the first solid looks up and the second looks down, as in the crossing test
        let probe = match own {
            Which::First => Bounds {
                low: at,
                high: v3(at.x, at.y, f64::INFINITY),
            },
            Which::Second => Bounds {
                low: v3(at.x, at.y, f64::NEG_INFINITY),
                high: at,
            },
        };
        found.clear();
        tree.collect(probe, stack, found);
        let sum = found.iter().fold(0, |sum, &f| {
            sum + self.above(own, v, NearTriangle::new(f as usize))
        });
        match own {
            Which::First => sum,
            Which::Second => -sum,
        }
    }
}

/// One side for every edge, listed at both of its ends
struct EdgesAround {
    first: Vec<u32>,
    sides: Vec<NearSide>,
}

impl EdgesAround {
    fn new(near: &Cutout) -> Self {
        let standing = || near.corners.ids().filter(|&h| near.stands(h));
        let ends = |h: NearSide| [near.corners[h], near.corners[h.after()]];
        let mut first = vec![0u32; near.at.len() + 1];
        for v in standing().flat_map(ends) {
            first[v.row() + 1] += 1;
        }
        for v in 0..near.at.len() {
            first[v + 1] += first[v];
        }
        let mut next = first.clone();
        let mut sides = vec![NearSide::new(0); first[near.at.len()] as usize];
        for h in standing() {
            for v in ends(h) {
                sides[next[v.row()] as usize] = h;
                next[v.row()] += 1;
            }
        }
        Self { first, sides }
    }

    fn around(&self, v: NearPoint) -> &[NearSide] {
        &self.sides[self.first[v.row()] as usize..self.first[v.row() + 1] as usize]
    }
}

#[cfg(test)]
mod tests;
