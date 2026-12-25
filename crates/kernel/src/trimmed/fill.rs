//! The triangles of round and free faces, with new points inside where the surface needs them

use std::f64::consts::PI;

use super::TrimmedBody;
use super::error::{
    TrimmedError,
    TrimmedErrorKind::{self, BadOutlines, NoPlainSurface, Shape},
};
use super::flat::{flat_triangles, triangles_between};
use super::roll::{Ball, Roll, Rolled};
use super::surface::TrimmedSurface;
use super::unroll::Plan;
use super::way::Way;
use super::work::{Want, Work};
use crate::budget::{Limit, step};
use crate::error::ShapeErrorKind::TooFine;
use crate::faces::FaceNumber;
use crate::freeform::web::{Home, NEEDLE, Web};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::nearest::closest_on_segment;
use crate::plane::Direction;
use crate::region::{encloses, polygon_area, segment_gap, segment_way};
use crate::surface::Surface;
use crate::tolerance::{MOST_TRIANGLES, Tolerance};
use crate::trig::cos;
use crate::vector::{V2, V3, v2};

/// Lines inside of a round face may miss it by this many times what its edges may, as they would all
/// be split otherwise
pub(super) const INNER_SLACK: f64 = 1.3;

/// Facets beside a crease get no shorter than this many times the tolerance
const CREASE: f64 = 8.0;

/// Most triangles of one face
const MOST_OF_FACE: usize = MOST_TRIANGLES / 8;

/// How a face lies flat
pub(super) enum FaceShape {
    /// It is flat already, through a place and with a way out
    Flat(V3, Direction),
    Rolled(Roll),
}

/// A corner of the triangles on a round face
#[derive(Clone, Copy)]
struct Spot {
    p: V3,
    /// Where it lies flat
    at: V2,
    /// How far it is off the surface
    off: f64,
    /// The direction that the surface faces there. None at the tip of a cone
    out: Option<V3>,
}

/// The steps of a look at a triangle over a spline, and over any other surface
const SPLINE: usize = 128;
const PLAIN: usize = 32;

impl TrimmedBody {
    /// Finds the cuts of a round face, and puts points on its edges where a cut meets them
    pub(super) fn rolled(
        &self,
        face: FaceNumber,
        w: &mut Work,
    ) -> Result<FaceShape, TrimmedErrorKind> {
        let surface = &self.faces[face].surface;
        if let TrimmedSurface::Plain(Surface::Flat { through, outward }) = *surface {
            return Ok(FaceShape::Flat(through, outward));
        }
        let mut roll = Roll::new(surface, &self.rings(face, w), &w.points, w.tolerance)
            .ok_or(NoPlainSurface { face })?;
        if matches!(roll.surface, Rolled::Free(_)) {
            self.follow(face, &roll, w)?;
        }
        for _ in 0..10_000 {
            step(w.points.len())?;
            match roll.unrolled(face, &self.rings(face, w), w)? {
                Plan::Ready(_) => return Ok(FaceShape::Rolled(roll)),
                Plan::Wants(want) => {
                    if !w.put(self, face, want) {
                        break;
                    }
                }
            }
        }
        Err(BadOutlines { face })
    }

    /// Puts points on the edges of a face where its surface turns or bends away from them
    ///
    /// A twisted face does so along a straight edge, and no facet beside a long step fits both ends
    /// of it
    fn follow(&self, face: FaceNumber, r: &Roll, w: &mut Work) -> Result<(), Limit> {
        for _ in 0..16 {
            let mut wants = Vec::new();
            for ring in self.rings(face, w) {
                step(SPLINE * ring.len())?;
                let o = r.walked(&ring, &w.points);
                for (i, &at) in o.at.iter().enumerate() {
                    let (from, to) = (o.ids[i], o.ids[(i + 1) % o.ids.len()]);
                    let (p, q) = (w.points[from], w.points[to]);
                    if from == to || p.distance_to(q) <= CREASE * w.tolerance.chord {
                        continue;
                    }
                    let ends = [r.spot(p, at), r.spot(q, r.step_end(&o, i))];
                    if r.strays(ends, w.tolerance) {
                        wants.push(Want {
                            from,
                            to,
                            at: (p + q) * 0.5,
                        });
                    }
                }
            }
            if wants.is_empty() || w.points.len() + wants.len() > MOST_OF_FACE {
                break;
            }
            for want in wants {
                w.put_on_curve(self, face, want);
            }
        }
        Ok(())
    }
}

impl FaceShape {
    /// The triangles between the outlines of a face
    pub(super) fn triangles(
        &self,
        face: FaceNumber,
        rings: &[Vec<PointId>],
        w: &mut Work,
    ) -> Result<Vec<[PointId; 3]>, TrimmedError> {
        match self {
            &Self::Flat(through, outward) => {
                Ok(flat_triangles((through, outward), face, rings, &w.points)?)
            }
            Self::Rolled(roll) => match &roll.surface {
                Rolled::Ball(ball) if rings.is_empty() => whole_ball(ball, face, w),
                _ => Ok(roll.triangles(face, rings, w)?),
            },
        }
    }
}

/// The triangles of a ball without an outline, as two halves with one rim
fn whole_ball(
    ball: &Ball,
    face: FaceNumber,
    w: &mut Work,
) -> Result<Vec<[PointId; 3]>, TrimmedError> {
    let mut rim = ball.rim(w);
    let mut out = Roll::from(Rolled::Ball(*ball)).triangles(face, &[rim.clone()], w)?;
    rim.reverse();
    out.extend(Roll::from(Rolled::Ball(ball.turned_over())).triangles(face, &[rim], w)?);
    Ok(out)
}

impl Tolerance {
    fn twice(self) -> Self {
        Self {
            chord: 2.0 * self.chord,
            step: 2.0 * self.step,
        }
    }
}

/// A face whose triangles are not all there yet
struct Filling<'a> {
    roll: &'a Roll,
    tolerance: Tolerance,
    web: Web,
    spots: Table<PointId, Spot>,
    /// The neighbors of every corner that is on an outline. Those come first
    rim: Table<PointId, [PointId; 2]>,
}

impl Roll {
    /// The corner at a place that is known both ways
    ///
    /// On a free surface it is the place on the surface itself. An edge may miss that by more than
    /// the tolerance, and facets between points on both would lean ever more the smaller they get
    fn spot(&self, p: V3, at: V2) -> Spot {
        if let Rolled::Free(s) = &self.surface {
            let (p, out) = s.faced(s.unflat(at));
            return Spot {
                p,
                at,
                off: 0.0,
                out,
            };
        }
        Spot {
            p,
            at,
            off: self.miss(p),
            out: self.normal(p, at),
        }
    }

    /// The triangles between the outlines of the face
    fn triangles(
        &self,
        face: FaceNumber,
        rings: &[Vec<PointId>],
        w: &mut Work,
    ) -> Result<Vec<[PointId; 3]>, TrimmedErrorKind> {
        let mut own = self.clone();
        let Plan::Ready(flat) = own.unrolled(face, rings, w)? else {
            return Err(BadOutlines { face });
        };
        let outer: Vec<&[V2]> = flat
            .iter()
            .map(|o| o.at.as_slice())
            .filter(|at| polygon_area(at) > 0.0)
            .collect();
        let loops: Vec<Vec<V2>> = flat
            .iter()
            .map(|o| {
                if polygon_area(&o.at) > 0.0 {
                    o.at.clone()
                } else {
                    own.home(&o.at, &outer)
                }
            })
            .collect();
        // the numbers of the points on the surface in the body
        let mut ids: Table<PointId, PointId> = flat.iter().flat_map(|o| &o.ids).copied().collect();
        let mut rim: Table<PointId, [PointId; 2]> = Table::new();
        for l in &loops {
            let (first, n) = (rim.len(), l.len());
            rim.extend((0..n).map(|i| [i + n - 1, i + 1].map(|k| PointId::new(first + k % n))));
        }
        let at: Table<PointId, V2> = loops.iter().flatten().copied().collect();
        let corners = triangles_between(loops, face)?;
        let mut web = Web::over(at, corners.into_flattened().into());
        web.open_needles();
        let spots = ids
            .iter()
            .zip(web.at.iter())
            .map(|(&i, &at)| own.spot(w.points[i], at))
            .collect();
        let mut filling = Filling {
            roll: &own,
            tolerance: w.tolerance,
            web,
            spots,
            rim,
        };
        filling.fill(|p| {
            ids.push(w.points.push(p));
        })?;
        let web = filling.web;
        Ok(web
            .triangles()
            .map(|t| web.ids(t).map(|c| ids[c]))
            .collect())
    }

    /// Whether a straight line between two points of the surface leaves it too far, or its ends face
    /// too different ways
    fn strays(&self, [a, b]: [Spot; 2], t: Tolerance) -> bool {
        // the edges around already use up the tolerance, and points on them may be off the surface
        let most = INNER_SLACK * t.chord + a.off.max(b.off);
        let least = cos((INNER_SLACK * t.step).min(PI));
        let turns = |m: Option<V3>, n: Option<V3>| m.zip(n).is_some_and(|(m, n)| m.dot(n) < least);
        let Rolled::Free(s) = &self.surface else {
            return self.miss((a.p + b.p) * 0.5) > most || turns(a.out, b.out);
        };
        // one with a crease faces two ways however close one looks
        let is_short = a.p.distance_to(b.p) <= CREASE * t.chord;
        // a free surface can lie on both sides of a line, and turn there and back
        [0.5, 0.25, 0.75].into_iter().any(|part| {
            let (p, out) = s.faced(s.unflat(a.at + (b.at - a.at) * part));
            p.distance_to(closest_on_segment(p, a.p, b.p)) > most
                || !is_short && (turns(a.out, out) || turns(b.out, out))
        })
    }

    /// Whether a facet leans against the surface although its corners lie on it, and its first side
    /// is its longest
    fn is_crooked(&self, [a, b, c]: [Spot; 3], t: Tolerance) -> bool {
        let long = a.p.distance_to(b.p);
        if long < b.p.distance_to(c.p) || long < c.p.distance_to(a.p) {
            return false;
        }
        let n = (b.p - a.p).cross(c.p - a.p);
        // nobody sees how a facet lies that is thinner than the tolerance
        let is_thin = if matches!(self.surface, Rolled::Free(_)) {
            n.len() <= INNER_SLACK * long * t.chord || long <= CREASE * t.chord
        } else {
            n.len() <= long * t.chord
        };
        if is_thin {
            return false;
        }
        let least = cos((2.0 * t.step).min(PI / 3.0));
        let up = n.unit();
        [a, b, c]
            .iter()
            .any(|s| s.out.is_some_and(|m| up.dot(m) < least))
    }

    /// A hole moved by whole turns into the outline around it
    fn home(&self, hole: &[V2], outer: &[&[V2]]) -> Vec<V2> {
        let after = |i: usize| hole[(i + 1) % hole.len()];
        let long = (0..hole.len()).fold(0, |long, i| {
            if after(i).distance_to(hole[i]) > after(long).distance_to(hole[long]) {
                i
            } else {
                long
            }
        });
        let p = (hole[long] + after(long)) * 0.5;
        let turns = [0.0, 1.0, -1.0, 2.0, -2.0];
        let [x, y] = [Way::X, Way::Y].map(|way| self.period(way).unwrap_or(0.0));
        let by = turns
            .into_iter()
            .flat_map(|i| turns.map(|j| v2(i * x, j * y)))
            .find(|&by| outer.iter().any(|o| encloses(o, p + by)))
            .unwrap_or_default();
        hole.iter().map(|&q| q + by).collect()
    }
}

impl Filling<'_> {
    /// Adds points until every triangle follows the surface, and tells each to `add`
    fn fill(&mut self, mut add: impl FnMut(V3)) -> Result<(), TrimmedErrorKind> {
        let is_free = matches!(self.roll.surface, Rolled::Free(_));
        let one = if is_free { SPLINE } else { PLAIN };
        let mut steps: Vec<Side> = self.web.corners.ids().collect();
        // triangles that nobody has compared with all of the surface over them
        let mut fresh: Vec<Triangle> = Vec::new();
        let mut is_fresh: Table<Triangle, bool> = Table::new();
        self.web.touched = self.web.triangles().collect();
        loop {
            step(one)?;
            if is_free {
                is_fresh.extend(vec![false; self.web.triangle_count() - is_fresh.len()]);
                for &t in &self.web.touched {
                    if !std::mem::replace(&mut is_fresh[t], true) {
                        fresh.push(t);
                    }
                }
            }
            self.web.touched.clear();
            let wanted = if let Some(h) = steps.pop() {
                self.middle_wanted(h).map(|at| (Home::On(h), at))
            } else if let Some(t) = fresh.pop() {
                is_fresh[t] = false;
                self.bump_wanted(t)
            } else {
                return Ok(());
            };
            let Some((home, at)) = wanted else { continue };
            if self.web.triangle_count() > MOST_OF_FACE {
                return Err(Shape(TooFine));
            }
            let p = self.roll.place(at);
            add(p);
            self.spots.push(self.roll.spot(p, at));
            self.web.add(home, at);
            steps.extend(self.web.touched.iter().flat_map(|t| t.sides()));
        }
    }

    /// The corners of a triangle, from the start of one of its sides on
    fn spots_from(&self, h: Side) -> [Spot; 3] {
        [h, h.after(), h.before()].map(|h| self.spots[self.web.corners[h]])
    }

    /// The middle of step `h`, if the surface leaves that step or its triangle
    fn middle_wanted(&self, h: Side) -> Option<V2> {
        let g = self.web.pair[h]?;
        let [a, b, c] = self.spots_from(h);
        let twice = self.tolerance.twice();
        let hugs = [h, g].iter().any(|&h| self.hugs_rim(h, twice.chord));
        let t = if hugs { twice } else { self.tolerance };
        if !self.roll.strays([a, b], t) && !self.roll.is_crooked([a, b, c], t) {
            return None;
        }
        let middle = (a.at + b.at) * 0.5;
        let p = self.roll.place(middle);
        // beside an edge that cannot follow the surface the same places would come up without end
        let is_there = self
            .beside([h, g], middle)
            .any(|at| self.roll.place(at).distance_to(p) <= self.tolerance.chord);
        (!is_there).then_some(middle)
    }

    /// The place where a free surface leaves triangle `t` the most, although it stays close to its
    /// three sides
    fn bump_wanted(&self, t: Triangle) -> Option<(Home, V2)> {
        let Rolled::Free(s) = &self.roll.surface else {
            return None;
        };
        let chord = self.tolerance.chord;
        let corners = self.spots_from(t.side(0));
        // beside an edge that cannot follow the surface the same places would come up without end
        let hugs = [0, 1]
            .iter()
            .any(|&k| self.hugs_rim(t.side(k), 2.0 * chord));
        let slack = if hugs { 1.4 } else { 1.0 };
        let most = slack * INNER_SLACK * chord;
        let at = s.hidden(corners.map(|c| c.at), corners.map(|c| c.p), most)?;
        for h in t.sides() {
            let [from, to, _] = self.web.places(h);
            if segment_gap(at, from, to) <= NEEDLE * from.distance_to(to) {
                // only the edges put points on the outline
                return self.web.pair[h].map(|_| (Home::On(h), at));
            }
        }
        Some((Home::Inside(t), at))
    }

    /// The corners beside a step, and the places nearest to `p` on the outline around the four
    /// corners
    fn beside(&self, step: [Side; 2], p: V2) -> impl Iterator<Item = V2> {
        let corner = |h: Side| self.web.corners[h];
        let [h, g] = step;
        let across = [h.before(), g.before()].map(corner);
        let around = [across[0], across[1], corner(h), corner(h.after())];
        let on_rim = around.into_iter().flat_map(move |c| {
            let ends = self.rim.get(c).copied().into_iter().flatten();
            ends.map(move |o| p - segment_way(p, self.web.at[c], self.web.at[o]))
        });
        across.into_iter().map(|c| self.web.at[c]).chain(on_rim)
    }

    /// Whether step `h` belongs to a triangle that is no higher than `most` over a step of the
    /// outline
    ///
    /// Only the edges split those. A part of a line that just follows the surface can leave it twice
    /// as far as the whole does, so ever more points beside it would not help
    fn hugs_rim(&self, h: Side, most: f64) -> bool {
        [h.after(), h.before()].into_iter().any(|k| {
            let [a, b, c] = self.spots_from(k);
            self.web.pair[k].is_none() && c.p.distance_to(closest_on_segment(c.p, a.p, b.p)) <= most
        })
    }
}
