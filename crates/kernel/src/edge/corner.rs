//! Corners where three or more chosen edges meet, and the patch that closes each

use std::collections::HashSet;

use crate::edge::blend::{contact_widths, set_backs};
use crate::edge::cut::{EdgeCut, Lean, ridge_over, tool_margin};
use crate::edge::error::Flaw;
use crate::edge::walk::SAME_FACE;
use crate::edge::work::{EdgeForm, EdgeShape, EdgeWork, OnSide, Turn};
use crate::gap::point_triangle_gap2;
use crate::ids::{Side, Triangle, id};
use crate::nearest::closest_on_segment;
use crate::plane::Direction;
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::topology::angle_between;
use crate::trig::hypot;
use crate::vector::{ORIGIN, V3};

id! {
    /// One of the corners that a tool closes with a patch
    CornerId
}

id! {
    /// One of the corners where outer and inner edges meet
    MixedId
}

/// The place of an edge at a corner patch
#[derive(Clone, Copy, Debug)]
pub(super) struct PatchPlace {
    pub(super) corner: CornerId,
    pub(super) edge: usize,
}

/// What closes a corner
#[derive(Clone, Debug)]
pub(super) enum Patch {
    /// A piece of a ball, or a flat for radius 0. `tip` is the outer corner of the tool
    ///
    /// At a wide corner the ball can leave an edge at a place behind the corner, where the edge
    /// does not go. `behind` has the section there for each such edge, and the tool goes on from it
    /// to the section where the edge begins
    Even {
        radius: f64,
        tip: V3,
        behind: Vec<Option<EdgeCut>>,
    },
    /// A free patch where no ball touches all faces, with the turn of each edge. `up` leads from the
    /// corner to the outer corner of a tool for outer edges
    Free { turns: Vec<Turn>, up: V3 },
}

/// Where three or more chosen edges meet
#[derive(Clone, Debug)]
pub(super) struct EdgeCorner {
    /// The sides that leave the corner, counterclockwise seen from outside
    pub(super) sides: Vec<Side>,
    /// The section where each edge meets the patch, seen along the edge away from the corner
    pub(super) cuts: Vec<EdgeCut>,
    /// The middle of the ball, in space. For a flat and a free patch the corner itself
    pub(super) center: V3,
    pub(super) patch: Patch,
}

/// The shape that all edges at one corner have
#[derive(Clone, Copy, Debug)]
enum EvenShape {
    Ball(f64),
    /// A flat with this width on both faces
    Flat(f64),
}

/// The edges and faces around a corner
struct Around {
    sides: Vec<Side>,
    /// The direction out of the face to the left of each edge
    normals: Vec<V3>,
    /// The direction in which each edge leaves the corner
    along: Vec<V3>,
}

/// So many steps are enough to find a corner, as each comes much closer than the one before
const STEPS_TO_CORNER: usize = 40;

/// The closest place that a search has seen
struct Closest {
    off: f64,
    at: V3,
}

impl Closest {
    fn none(at: V3) -> Self {
        Self {
            off: f64::INFINITY,
            at,
        }
    }

    fn see(&mut self, off: f64, at: V3) {
        if off < self.off {
            *self = Self { off, at };
        }
    }
}

impl EdgeCorner {
    /// Whether a point is as close to the corner as the rounds around it
    pub(super) fn reaches(&self, p: V3) -> bool {
        let reach = self
            .cuts
            .iter()
            .flat_map(|cut| [cut.left, cut.right].map(|v| (cut.at + v - self.center).len()))
            .fold(0.0, f64::max);
        (p - self.center).len() <= reach + SPECK
    }
}

impl EdgeWork<'_> {
    /// Fits a ball or a flat to a corner where all edges turn the same way, or a free patch
    ///
    /// Without a turn, outer and inner edges meet there
    pub(super) fn corner_at(self, h: Side, turn: Option<Turn>) -> Result<EdgeCorner, Flaw> {
        let s = self.solid;
        let sides: Vec<Side> = s.fan(h).filter(|&k| self.chosen[k]).collect();
        let n = sides.len();
        if n < 3 {
            return Err(Flaw::BadEdge);
        }
        for (i, &side) in sides.iter().enumerate() {
            // between two chosen edges there may be only one face
            let sector = s.sector(side, s.pair()[sides[(i + 1) % n]]);
            if sector.iter().any(|&k| k != side && !s.is_smooth(k)) {
                return Err(Flaw::BadEdge);
            }
        }
        if turn.is_some_and(|t| sides.iter().any(|&k| s.edge_bulge(k) * t.sign() <= 0.0)) {
            return Err(Flaw::BadEdge);
        }
        let around = Around {
            normals: sides.iter().map(|&k| s.unit_normal(k)).collect(),
            along: sides.iter().map(|&k| s.along(k)).collect(),
            sides,
        };
        let radii = self.radii_at(&around.sides)?;
        let shape = match (&radii, self.form) {
            (Some(radii), _) => radii
                .iter()
                .all(|&r| r == radii[0])
                .then_some(EvenShape::Ball(radii[0])),
            // on an edge with two sizes, every edge would have to know its own left
            (None, EdgeForm::All(EdgeShape::Flat { left, right })) if left == right => {
                Some(EvenShape::Flat(*left))
            }
            (None, _) => return Err(Flaw::BadEdge),
        };
        let wide = match &radii {
            Some(radii) => contact_widths(&around.normals, radii),
            None => vec![self.widest(); n],
        };
        if self.bends_near(&around, &wide) {
            return match (shape, turn) {
                (Some(shape), Some(turn)) => self.curved_corner(around, shape, turn),
                _ => Err(Flaw::BadEdge),
            };
        }
        let free = |around: Around, radii: Option<Vec<f64>>, turns| {
            let radii = radii.ok_or(Flaw::BadEdge)?;
            around.blended_corner(s.corner(h), &radii, turns)
        };
        let (Some(shape), Some(turn)) = (shape, turn) else {
            let turns = around.sides.iter().map(|&k| Turn::of(s.edge_bulge(k)));
            let turns = turns.collect();
            return free(around, radii, turns);
        };
        // the point one mm off all faces, which three of them fix
        let &[a, b, c, ..] = &around.normals[..] else {
            return Err(Flaw::BadEdge);
        };
        let d = a.dot(b.cross(c));
        if d.abs() < 1e-6 {
            return Err(Flaw::BadEdge);
        }
        let lift = (b.cross(c) + c.cross(a) + a.cross(b)) * (1.0 / d);
        if around
            .normals
            .iter()
            .any(|m| (m.dot(lift) - 1.0).abs() > 1e-6)
        {
            return free(around, radii, vec![turn; n]);
        }
        around.flat_corner(s.corner(h), lift, shape, turn)
    }

    /// Whether a face around a corner bends as near to it as the tool reaches. One that bends
    /// farther away counts as flat
    fn bends_near(self, around: &Around, wide: &[f64]) -> bool {
        let s = self.solid;
        let set = set_backs(&around.along, &around.normals, wide, 1.0);
        let reach = set
            .iter()
            .zip(wide)
            .fold(0.0, |most: f64, (&a, &b)| most.max(1.1 * hypot(a, b)));
        around
            .sides
            .iter()
            .zip(&around.normals)
            .any(|(&side, &normal)| {
                // the direction of a needle is no measure for the face, but its corners are
                let at = s.corner(side);
                self.face_from(side, reach).iter().any(|&t| {
                    s.triangle(t)
                        .iter()
                        .any(|&p| (p - at).dot(normal).abs() > 0.01 * self.tolerance.chord)
                })
            })
    }

    /// The triangles of the face to the left of a side that lie within `reach` of its start
    fn face_from(self, h: Side, reach: f64) -> Vec<Triangle> {
        let s = self.solid;
        let at = s.corner(h);
        let mut out = vec![h.triangle()];
        let mut seen = HashSet::from([h.triangle()]);
        let mut next = 0;
        while let Some(&t) = out.get(next) {
            next += 1;
            for k in t.sides() {
                let beside = s.pair()[k].triangle();
                if self.chosen[k]
                    || !s.is_smooth(k)
                    || point_triangle_gap2(at, s.triangle(beside)) > reach * reach
                {
                    continue;
                }
                if seen.insert(beside) {
                    out.push(beside);
                }
            }
        }
        out
    }

    /// Fits a ball or a flat to a corner where at least one of the faces is curved
    ///
    /// The faces have no planes to calculate with, so the place is found step by step, from the
    /// planes beside the contacts of the step before
    fn curved_corner(
        self,
        around: Around,
        shape: EvenShape,
        turn: Turn,
    ) -> Result<EdgeCorner, Flaw> {
        let s = self.solid;
        let turns = turn.sign();
        let at = s.corner(around.sides[0]);
        let n = around.sides.len();
        let place = CurvedPlace {
            solid: s,
            at,
            normals: &around.normals,
            edges: around
                .sides
                .iter()
                .map(|&k| s.points_along(&self.edge_from(k)))
                .collect(),
            faces: around
                .sides
                .iter()
                .map(|&k| self.face_from(k, 8.0 * self.widest()))
                .collect(),
            slack: self.tolerance.chord,
        };
        let (contacts, center) = match shape {
            EvenShape::Ball(radius) => {
                let center = place.ball_center(radius, turns)?;
                (place.ball_contacts(center, radius, turns)?, Some(center))
            }
            EvenShape::Flat(width) => {
                let contacts = (0..n).map(|i| {
                    let next = (i + 1) % n;
                    // the width is measured along the face, which may bend
                    let wide = [
                        self.straight_width(around.sides[i], true, width),
                        self.straight_width(around.sides[next], false, width),
                    ];
                    place.flat_contact([i, next], width, wide, turns)
                });
                (contacts.collect::<Result<_, _>>()?, None)
            }
        };
        let radius = match shape {
            EvenShape::Ball(radius) => radius,
            EvenShape::Flat(_) => 0.0,
        };
        let mut margin: f64 = 0.0;
        for (c, &normal) in contacts.iter().zip(&around.normals) {
            // a face that bulges between the edge and the contact has to stay below the tool
            let bend = angle_between(c.out, normal * turns);
            let wide = (c.touch - at).len();
            margin = margin.max(tool_margin(wide) + wide * bend / 3.0);
        }
        let mut cuts = Vec::with_capacity(n);
        for i in 0..n {
            let (own, before): (Contact, Contact) = (contacts[i], contacts[(i + n - 1) % n]);
            let edge = &place.edges[i];
            let leaving = around.along[i];
            // the section stands where the ball leaves the edge
            let (foot, along) = if let Some(center) = center {
                let way = before.out.cross(own.out).unit();
                let way = if way.dot(leaving) < 0.0 {
                    way * -1.0
                } else {
                    way
                };
                (edge_at_plane(edge, center, way)?.at, way)
            } else {
                let far = beside_edge(edge, own.touch);
                let near = beside_edge(edge, before.touch);
                let later = if (far - near).dot(leaving) > 0.0 {
                    far
                } else {
                    near
                };
                // the direction of the edge right there
                (later, edge_at_plane(edge, later, leaving)?.along)
            };
            if (foot - at).len() < SPECK {
                return Err(Flaw::BadEdge);
            }
            let (left, right) = (own.touch - foot, before.touch - foot);
            cuts.push(EdgeCut {
                at: foot,
                along,
                plane: along,
                left,
                right,
                center: center.map_or(ORIGIN, |c| c - foot),
                radius,
                left_out: left + own.out * margin,
                right_out: right + before.out * margin,
                ridge: ridge_over(own.out, before.out, margin),
                lean: Lean::Loose,
                beside: ORIGIN,
            });
        }
        let up = place.off_faces(margin * turns)?;
        Ok(EdgeCorner {
            sides: around.sides,
            cuts,
            center: center.unwrap_or(at),
            patch: Patch::Even {
                radius,
                tip: at + up,
                behind: vec![None; n],
            },
        })
    }

    /// How far the contact of a flat is from an edge in a straight line, in the middle of the edge
    /// that starts with side `h`
    fn straight_width(self, h: Side, is_left: bool, width: f64) -> f64 {
        let sides = self.edge_from(h);
        let k = sides[sides.len() / 2];
        let shape = EdgeShape::Flat {
            left: width,
            right: width,
        };
        let on = OnSide {
            side: k,
            way: 0.5,
            share: 0.5,
        };
        match self.with_shape(shape).cut_on(on, self.solid.along(k)) {
            Ok(cut) if is_left => cut.left.len(),
            Ok(cut) => cut.right.len(),
            Err(_) => width,
        }
    }
}

impl Around {
    /// The ball or flat at a corner of flat faces. `lift` leads from the corner to the point one mm
    /// off all of them
    fn flat_corner(
        self,
        at: V3,
        lift: V3,
        shape: EvenShape,
        turn: Turn,
    ) -> Result<EdgeCorner, Flaw> {
        let Self {
            sides,
            normals,
            along,
        } = self;
        let n = sides.len();
        let turns = turn.sign();
        let (radius, center) = match shape {
            EvenShape::Ball(radius) => (radius, lift * (-radius * turns)),
            EvenShape::Flat(_) => (0.0, ORIGIN),
        };
        let touch: Vec<V3> = match shape {
            EvenShape::Ball(_) => normals
                .iter()
                .map(|&m| center + m * (radius * turns))
                .collect(),
            EvenShape::Flat(width) => (0..n)
                .map(|i| {
                    let a = normals[i].cross(along[i]);
                    let b = along[(i + 1) % n].cross(normals[i]);
                    let t = (width - width * a.dot(b)) / along[i].dot(b);
                    along[i] * t + a * width
                })
                .collect(),
        };
        let margin = touch
            .iter()
            .map(|t| tool_margin(t.len()))
            .fold(0.0, f64::max);
        let tip = lift * (margin * turns);
        let mut cuts = Vec::with_capacity(n);
        let mut behind = Vec::with_capacity(n);
        for i in 0..n {
            let before = (i + n - 1) % n;
            let far = |v: V3| v.dot(along[i]);
            // the section stands where the ball leaves the edge
            let set = if radius > 0.0 {
                far(center)
            } else {
                far(touch[i]).max(far(touch[before]))
            };
            let shift = along[i] * set;
            let (na, nb) = (normals[i] * turns, normals[before] * turns);
            let (left, right) = (touch[i] - shift, touch[before] - shift);
            let cut = EdgeCut {
                at: at + shift,
                along: along[i],
                plane: along[i],
                left,
                right,
                center: center - shift,
                radius,
                left_out: left + na * margin,
                right_out: right + nb * margin,
                ridge: ridge_over(na, nb, margin),
                lean: Lean::Loose,
                beside: ORIGIN,
            };
            // the edge has to begin past the corner and past the tip over it
            let least = far(tip).max(0.0);
            if set > least {
                cuts.push(cut);
                behind.push(None);
            } else {
                cuts.push(cut.square_at(at + along[i] * (least + margin)));
                behind.push(Some(cut));
            }
        }
        Ok(EdgeCorner {
            sides,
            cuts,
            center: at + center,
            patch: Patch::Even {
                radius,
                tip: at + tip,
                behind,
            },
        })
    }

    /// A corner where rounds of different radii meet, or more of them than one ball can touch
    ///
    /// Each round stops where the ones beside it need room. A smooth patch between them goes on in
    /// the direction of every round and every face that it meets
    fn blended_corner(self, at: V3, radii: &[f64], turns: Vec<Turn>) -> Result<EdgeCorner, Flaw> {
        let Self {
            sides,
            normals,
            along,
        } = self;
        let n = sides.len();
        let wide = contact_widths(&normals, radii);
        let is_mixed = turns.iter().any(|&x| x != turns[0]);
        // where the patch goes up along some edges and down along others it needs more room to bend
        let set = set_backs(&along, &normals, &wide, if is_mixed { 1.0 } else { 0.5 });
        let margin = set
            .iter()
            .zip(&wide)
            .map(|(&a, &b)| tool_margin(hypot(a, b)))
            .fold(0.0, f64::max);
        let cuts = (0..n)
            .map(|i| {
                let before = (i + n - 1) % n;
                let sign = turns[i].sign();
                let (na, nb) = (normals[i] * sign, normals[before] * sign);
                let left = normals[i].cross(along[i]) * wide[i];
                let right = along[i].cross(normals[before]) * wide[i];
                EdgeCut {
                    at: at + along[i] * set[i],
                    along: along[i],
                    plane: along[i],
                    left,
                    right,
                    center: left - na * radii[i],
                    radius: radii[i],
                    left_out: left + na * margin,
                    right_out: right + nb * margin,
                    ridge: ridge_over(na, nb, margin),
                    lean: Lean::Loose,
                    beside: ORIGIN,
                }
            })
            .collect();
        let up = if is_mixed {
            ORIGIN
        } else {
            let plane = |i: usize| (normals[i], margin);
            planes_meet([plane(0), plane(1), plane(2)]).ok_or(Flaw::BadEdge)?
        };
        Ok(EdgeCorner {
            sides,
            cuts,
            center: at,
            patch: Patch::Free { turns, up },
        })
    }
}

/// Where a round or flat touches a face, and the way out of the material there, or into it at an
/// inner corner
#[derive(Clone, Copy)]
struct Contact {
    touch: V3,
    out: V3,
}

/// The neighborhood of a corner with curved faces
struct CurvedPlace<'a> {
    solid: &'a Solid,
    at: V3,
    normals: &'a [V3],
    /// The points along each edge from the corner on
    edges: Vec<Vec<V3>>,
    /// The triangles of each face near the corner
    faces: Vec<Vec<Triangle>>,
    slack: f64,
}

impl CurvedPlace<'_> {
    /// The vector from the corner to the point that lies this far off the first three faces
    fn off_faces(&self, by: f64) -> Result<V3, Flaw> {
        let plane = |i: usize| (self.normals[i], by);
        planes_meet([plane(0), plane(1), plane(2)]).ok_or(Flaw::BadEdge)
    }

    fn ball_center(&self, radius: f64, turns: f64) -> Result<V3, Flaw> {
        let mut best = Closest::none(self.at);
        let mut ball = self.at + self.off_faces(-radius * turns)?;
        for _ in 0..STEPS_TO_CORNER {
            let mut off: f64 = 0.0;
            let mut away = Vec::with_capacity(self.faces.len());
            for face in &self.faces {
                let (foot, out) = self.solid.nearest_of(face, ball);
                let gap = (foot - ball) * turns;
                // a ball that is still beyond the face has to come back
                let way = if gap.dot(out) > SPECK {
                    gap.unit()
                } else {
                    out
                };
                off = off.max((gap.dot(way) - radius).abs());
                away.push((way, (gap.dot(way) - radius) * turns));
            }
            best.see(off, ball);
            if off < 1e-9 {
                break;
            }
            let step = planes_meet([away[0], away[1], away[2]]).ok_or(Flaw::TooLarge)?;
            ball = ball + step * (radius / step.len().max(SPECK)).min(1.0);
        }
        if best.off > self.slack {
            return Err(Flaw::TooLarge);
        }
        Ok(best.at)
    }

    fn ball_contacts(&self, center: V3, radius: f64, turns: f64) -> Result<Vec<Contact>, Flaw> {
        let contact = |face: &Vec<Triangle>| {
            let (foot, out) = self.solid.nearest_of(face, center);
            let way = (foot - center).unit() * turns;
            // where the ball only reaches the border of a face, the face is too narrow
            if way.dot(out) < SAME_FACE {
                return Err(Flaw::TooLarge);
            }
            Ok(Contact {
                touch: center + way * (radius * turns),
                out: way * turns,
            })
        };
        self.faces.iter().map(contact).collect()
    }

    /// The corner of a flat on the face between two edges, which it touches this wide off each
    fn flat_contact(
        &self,
        [i, next]: [usize; 2],
        width: f64,
        wide: [f64; 2],
        turns: f64,
    ) -> Result<Contact, Flaw> {
        let face = &self.faces[i];
        let leaving = |edge: &[V3]| (edge[1] - self.at).unit();
        let into = (leaving(&self.edges[i]) + leaving(&self.edges[next])).unit();
        let mut p = self.at + into * width;
        let mut best = Closest::none(p);
        for _ in 0..STEPS_TO_CORNER {
            let (foot, out) = self.solid.nearest_of(face, p);
            let a = p - beside_edge(&self.edges[i], p);
            let b = p - beside_edge(&self.edges[next], p);
            let off = (foot - p)
                .len()
                .max((a.len() - wide[0]).abs())
                .max((b.len() - wide[1]).abs());
            best.see(off, p);
            if off < 1e-9 || a.len() < SPECK || b.len() < SPECK {
                break;
            }
            let step = planes_meet([
                (out, (foot - p).dot(out)),
                (a.unit(), wide[0] - a.len()),
                (b.unit(), wide[1] - b.len()),
            ]);
            let step = step.ok_or(Flaw::TooLarge)?;
            p = p + step * (width / step.len().max(SPECK)).min(1.0);
        }
        if best.off > self.slack {
            return Err(Flaw::TooLarge);
        }
        Ok(Contact {
            touch: best.at,
            out: self.solid.nearest_of(face, best.at).1 * turns,
        })
    }
}

impl Solid {
    /// The point of some triangles that is nearest to `p`, and the direction out of the material
    /// there
    pub(super) fn nearest_of(&self, triangles: &[Triangle], p: V3) -> (V3, V3) {
        let mut best = (ORIGIN, Direction::Z.vector());
        let mut least = f64::INFINITY;
        for &t in triangles {
            let corners = self.triangle(t);
            let gap = point_triangle_gap2(p, corners);
            if gap >= least {
                continue;
            }
            least = gap;
            let [a, b, c] = corners;
            let n = self.normal(t).unit();
            let mut foot = p - n * (p - a).dot(n);
            for q in [
                closest_on_segment(p, a, b),
                closest_on_segment(p, b, c),
                closest_on_segment(p, c, a),
            ] {
                if (p - q).dot(p - q) <= gap * (1.0 + 1e-12) {
                    foot = q;
                }
            }
            best = (foot, n);
        }
        best
    }
}

/// The point where three planes meet, each given by a unit vector and the height along it. `None`
/// if they meet in no single point
pub(super) fn planes_meet([(a, x), (b, y), (c, z)]: [(V3, f64); 3]) -> Option<V3> {
    let d = a.dot(b.cross(c));
    let sum = b.cross(c) * x + c.cross(a) * y + a.cross(b) * z;
    (d.abs() >= 1e-6).then(|| sum * (1.0 / d))
}

/// The nearest point of an edge that leaves a corner. In front of the corner it goes on straight
fn beside_edge(edge: &[V3], p: V3) -> V3 {
    let first = (edge[1] - edge[0]).unit();
    let ahead = edge[0] + first * (p - edge[0]).dot(first).min(0.0);
    edge.windows(2)
        .map(|w| closest_on_segment(p, w[0], w[1]))
        .fold(ahead, |best, q| {
            if (p - q).len() < (p - best).len() {
                q
            } else {
                best
            }
        })
}

/// A place on an edge, and the direction of the edge there
struct OnEdge {
    at: V3,
    along: V3,
}

/// The place where an edge first crosses a plane through `p`
fn edge_at_plane(edge: &[V3], p: V3, n: V3) -> Result<OnEdge, Flaw> {
    for w in edge.windows(2) {
        let (a, b) = ((w[0] - p).dot(n), (w[1] - p).dot(n));
        if b < 0.0 {
            continue;
        }
        if a > 0.0 {
            return Err(Flaw::TooLarge);
        }
        return Ok(OnEdge {
            at: w[0] + (w[1] - w[0]) * (-a / (b - a).max(1e-12)),
            along: (w[1] - w[0]).unit(),
        });
    }
    Err(Flaw::TooLarge)
}
