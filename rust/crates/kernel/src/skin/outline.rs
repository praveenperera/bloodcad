//! The outer edge of a face, unrolled into a plane

use std::cmp::Ordering;
use std::f64::consts::{PI, TAU};

use super::{Base, Skin, SkinError, SkinErrorKind, Spot, Unrolled, half_turn};
use crate::affine::Affine2;
use crate::drawing::Drawing;
use crate::error::ShapeError;
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Side, Table, Triangle};
use crate::path::Loop;
use crate::plane::Direction;
use crate::region::{polygon_area, segment_gap};
use crate::solid::Solid;
use crate::tolerance::{JOIN, SPECK};
use crate::vector::{V2, V3, v2};

/// The outer edge of a flat, cylindrical or conical face, unrolled into a plane with true lengths
#[derive(Clone, Debug, PartialEq)]
pub struct FaceOutline {
    skin: Skin,
    outline: Loop,
}

/// Points this close to the cut on the far side, in radians, lie on it
const ON_CUT: f64 = 1e-6;

fn is_on_cut(sweep: f64) -> bool {
    (sweep - PI).abs() <= ON_CUT
}

impl FaceOutline {
    /// Where the outline lies on the part
    pub fn skin(&self) -> &Skin {
        &self.skin
    }

    /// The outer edge, counterclockwise from outside, around the place that was asked for. Openings
    /// in the face are left out
    pub fn outline(&self) -> &Loop {
        &self.outline
    }

    /// Stretches a drawing so that the square from (0, 0) to (1, 1) covers the box around the
    /// outline
    pub fn fitted(&self, d: &Drawing) -> Result<Drawing, ShapeError> {
        let b = self.outline.bounds();
        d.moved(Affine2 {
            x: v2(b.width(), 0.0),
            y: v2(0.0, b.height()),
            origin: b.low(),
        })
    }
}

/// The edges of a face as they lie around the place that was asked for
enum Rim {
    /// It closes on the unrolled surface
    Closed(Vec<V2>),
    /// It goes around the axis, and is cut open on the far side
    Around(Vec<Spot>),
}

impl Solid {
    /// Unrolls the outer edge of the face at a place
    ///
    /// `at` and `up` are those of [`Solid::skin_at`]. The place becomes the origin and `up` the y
    /// direction. A face that goes all the way around is cut open on the far side of the part, so
    /// a whole cylinder gives a rectangle and a whole cone a slice of a disk. Flat faces that share
    /// an edge in one plane count as one
    pub fn face_outline_at(&self, at: V3, up: Direction) -> Result<FaceOutline, SkinError> {
        // the edges are those of the surface that the skin follows
        if let Some(known) = self.known_at(at)? {
            return known.face_outline_at(at, up);
        }
        let skin = self.skin_at(at, up)?;
        let Base::Unrolls(shape) = skin.base else {
            return Err(SkinErrorKind::CannotUnroll.at(at));
        };
        let face = self.face_around(self.nearest_triangle(at));
        let here = shape.spot_of(at);
        let mut closed: Vec<V2> = Vec::new();
        let mut around: Vec<Vec<Spot>> = Vec::new();
        for points in self.rims_of(&face) {
            match shape.rim(&points, here, at)? {
                Rim::Around(path) => around.push(path),
                // the outer edge is the one that holds the most
                Rim::Closed(ring) => {
                    if closed.is_empty() || polygon_area(&ring) > polygon_area(&closed) {
                        closed = ring;
                    }
                }
            }
        }
        let ring = if around.is_empty() {
            closed
        } else {
            shape.sleeve(around)
        };
        Loop::polygon(&corners_of(&ring))
            .map(|outline| FaceOutline { skin, outline })
            .map_err(|e| SkinError::of(e, at))
    }

    /// The triangle that a place on the surface lies on
    pub(crate) fn nearest_triangle(&self, at: V3) -> Triangle {
        let first = Triangle::new(0);
        let gap = |t: Triangle| point_triangle_gap2(at, self.triangle(t));
        let nearest = |(best, least): (Triangle, f64), t: Triangle| {
            let gap = gap(t);
            if gap < least { (t, gap) } else { (best, least) }
        };
        self.triangles().fold((first, f64::INFINITY), nearest).0
    }

    /// Which triangles hang together with one in its face, or in others that go on in its plane
    fn face_around(&self, seed: Triangle) -> Table<Triangle, bool> {
        let of = &self.faces().of;
        let number = of[seed];
        let mut face = Table::filled(self.triangle_count(), false);
        face[seed] = true;
        let mut open = vec![seed];
        while let Some(t) = open.pop() {
            for h in t.sides() {
                let next = self.pair()[h].triangle();
                if !face[next] && (of[next] == number || self.goes_on(number, next)) {
                    face[next] = true;
                    open.push(next);
                }
            }
        }
        face
    }

    /// The closed lines around some triangles, with the triangles on their left
    fn rims_of(&self, face: &Table<Triangle, bool>) -> Vec<Vec<V3>> {
        let mut used: Table<Side, bool> = Table::filled(self.corners().len(), false);
        let mut rims = Vec::new();
        for first in self
            .triangles()
            .filter(|&t| face[t])
            .flat_map(Triangle::sides)
        {
            if used[first] || face[self.pair()[first].triangle()] {
                continue;
            }
            let mut points = Vec::new();
            let mut h = first;
            loop {
                used[h] = true;
                points.push(self.corner(h));
                h = h.after();
                while face[self.pair()[h].triangle()] {
                    h = self.pair()[h].after();
                }
                if h == first {
                    break;
                }
            }
            rims.push(points);
        }
        rims
    }
}

impl Unrolled {
    /// How an edge of the face lies on the unrolled surface. `here` is the spot of the place `at`
    fn rim(&self, points: &[V3], here: Spot, at: V3) -> Result<Rim, SkinError> {
        let tip = self.tip_in(points);
        let path = self.spots(points, tip);
        let (first, end) = (path[0].sweep, path[path.len() - 1].sweep);
        // the two sides at the tip of a cone can be any turn apart
        let turn = if tip.is_some() {
            0.0
        } else {
            end + half_turn(first - end) - first
        };
        if turn.abs() > PI {
            let path = cut_open(&path, turn).ok_or(SkinErrorKind::AcrossCut.at(at))?;
            return Ok(Rim::Around(path));
        }
        // the last side of a face that ends in a tip runs straight down to it, on its own turn
        let mut around = path.clone();
        if tip.is_some() {
            around.push(Spot {
                sweep: end,
                along: 0.0,
            });
        }
        // the same edge a whole turn further on is the same place, and only one of them surrounds
        // the origin
        let turns = [-TAU, TAU].into_iter().fold(0.0, |turns, by| {
            let seen = Spot {
                sweep: here.sweep - by,
                ..here
            };
            if surrounds(&around, seen) { by } else { turns }
        });
        let ring = path.iter().map(|s| {
            self.drawn(Spot {
                sweep: s.sweep + turns,
                ..*s
            })
        });
        Ok(Rim::Closed(ring.collect()))
    }

    /// The point of an edge at the tip of a cone, which has no turn of its own
    fn tip_in(&self, points: &[V3]) -> Option<usize> {
        match *self {
            Self::Cone { tip, .. } => points.iter().position(|&p| (p - tip).len() < SPECK),
            Self::Flat(_) | Self::Cylinder { .. } => None,
        }
    }

    /// The spots along an edge, without a jump on the far side. An edge through a tip starts there
    fn spots(&self, points: &[V3], tip: Option<usize>) -> Vec<Spot> {
        let n = points.len();
        let first = tip.map_or(0, |t| t + 1);
        let mut last = self.spot_of(points[first % n]).sweep;
        let mut spots = Vec::with_capacity(n);
        if tip.is_some() {
            spots.push(Spot {
                sweep: last,
                along: 0.0,
            });
        }
        for i in 0..n - spots.len() {
            let s = self.spot_of(points[(first + i) % n]);
            // a side of a face turns by less than half a turn
            last += half_turn(s.sweep - last);
            spots.push(Spot { sweep: last, ..s });
        }
        spots
    }

    /// Joins the edges of a face that goes all the way around, cut open on the far side
    ///
    /// With one edge, the face ends in the tip of a cone
    fn sleeve(&self, mut edges: Vec<Vec<Spot>>) -> Vec<V2> {
        edges.sort_by(|a, b| {
            if a[0].along < b[0].along {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        });
        let mut ring: Vec<V2> = match edges.as_slice() {
            [_] => vec![self.drawn(Spot {
                sweep: 0.0,
                along: 0.0,
            })],
            [first, ..] => first.iter().map(|&s| self.drawn(s)).collect(),
            [] => Vec::new(),
        };
        if let Some(last) = edges.last() {
            ring.extend(last.iter().rev().map(|&s| self.drawn(s)));
        }
        ring
    }
}

/// Whether an edge goes around a spot
fn surrounds(path: &[Spot], s: Spot) -> bool {
    let next = path.iter().cycle().skip(1);
    path.iter().zip(next).fold(false, |inside, (a, b)| {
        let crosses = (a.along > s.along) != (b.along > s.along)
            && s.sweep < a.sweep + (b.sweep - a.sweep) * (s.along - a.along) / (b.along - a.along);
        inside != crosses
    })
}

/// Starts an edge that goes around at the far side of the part, and lets it run from minus to plus
/// half a turn
///
/// `None` for an edge that winds back and forth across the far side, since it has no such start
fn cut_open(path: &[Spot], turn: f64) -> Option<Vec<Spot>> {
    let n = path.len();
    let sign = turn.signum();
    // twice around from the point nearest to the front, which keeps the start away from the cut
    let front = (0..n).fold(0, |best, i| {
        if half_turn(path[i].sweep).abs() < half_turn(path[best].sweep).abs() {
            i
        } else {
            best
        }
    });
    let base = path[front].sweep - half_turn(path[front].sweep);
    let line: Vec<Spot> = (front..front + 2 * n)
        .map(|i| {
            let whole = (i / n) as f64;
            Spot {
                sweep: (path[i % n].sweep - base + whole * turn) * sign,
                along: path[i % n].along,
            }
        })
        .collect();
    let i = line.windows(2).position(|w| w[1].sweep >= PI - ON_CUT)?;
    let (a, b) = (line[i], line[i + 1]);
    let share = ((PI - a.sweep) / (b.sweep - a.sweep)).clamp(0.0, 1.0);
    let along = a.along + (b.along - a.along) * share;
    let mut out = Vec::with_capacity(n + 2);
    let mut start = i + 1;
    if is_on_cut(b.sweep) {
        // a side along the cut belongs to neither end
        while line.get(start + 1).is_some_and(|s| is_on_cut(s.sweep)) {
            start += 1;
        }
    } else {
        out.push(Spot { sweep: -PI, along });
    }
    for s in line.get(start..i + 1 + n)? {
        let sweep = s.sweep - TAU;
        if sweep.abs() > PI + ON_CUT {
            return None;
        }
        out.push(Spot {
            sweep: sweep.clamp(-PI, PI),
            along: s.along,
        });
    }
    out.push(Spot { sweep: PI, along });
    if sign < 0.0 {
        for s in &mut out {
            s.sweep = -s.sweep;
        }
    }
    if out[0].sweep > 0.0 {
        out.reverse();
    }
    Some(out)
}

/// Leaves out the points where a straight side was only divided
fn corners_of(points: &[V2]) -> Vec<V2> {
    let mut kept: Vec<V2> = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let last = kept.last().copied().unwrap_or(points[points.len() - 1]);
        if segment_gap(p, last, points[(i + 1) % points.len()]) > JOIN {
            kept.push(p);
        }
    }
    kept
}
