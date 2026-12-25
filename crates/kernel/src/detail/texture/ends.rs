//! Textures that go on past the end of a part, so that no rim is left there
//!
//! The tool reaches past the end, and there it may meet what lies behind it, such as the lid. It
//! may not meet a hole or the inside of a thin wall

use std::collections::HashSet;

use super::super::error::{DetailError, DetailErrorKind};
use super::super::tool::{Facing, REACH_OUT, Tool};
use super::{Ends, Layout, TextureEnd};
use crate::bounds::Bounds;
use crate::faces::FaceNumber;
use crate::ids::{Id, PointId, Table};
use crate::mesh::height_and_normal;
use crate::nearest::closest_on_triangle;
use crate::skin::turned::triangle_middle;
use crate::skin::{PICK, Span};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::vector::{V3, v2};

/// The least that the end of a part has to look the way that the surface goes on there, as a cosine
const OPEN_LEAN: f64 = 0.1;

/// The same for an end that does not meet the surface
const FAR_OPEN_LEAN: f64 = 0.5;

/// The most places along an open edge that are compared with the ends of the part. The way between
/// two of them is straight
const MOST_PLACES: usize = 1024;

/// An end of the part that looks inwards by more than this, as a cosine, may be the inside of a
/// hollow
const HOLLOW_LEAN: f64 = 0.05;

/// How far a surface goes on before a triangle counts as the inside of a hollow, in mm
const HOLLOW_GAP: f64 = 0.001;

/// An end that goes less along the axis than this, as a cosine, looks away from it
const LEAST_RISE: f64 = 0.05;

/// How much shorter a part may get at an open edge, in mm
const END_SLACK: f64 = 0.001;

/// How often the search for how far a tool can go past an end halves the way
const HALVES: usize = 12;

/// The open lower or upper edge of a texture
struct OpenEdge {
    /// Places along it
    at: Vec<V3>,
    /// The way on past each of them
    past: Vec<V3>,
    /// The way out of the part there
    out: Vec<V3>,
    /// How far before the edge the part may end
    reach: f64,
    /// Straight out of the end of the part, along the axis where the surface has one
    straight: V3,
}

/// The nearest place on an edge
#[derive(Clone, Copy)]
struct OpenPlace {
    /// How far a point is from it
    gap: f64,
    /// How far along the way on past it
    ahead: f64,
    past: V3,
    out: V3,
}

/// The open edges of a texture
#[derive(Default)]
pub(super) struct OpenEdges(Vec<OpenEdge>);

/// How far a point is from what a triangle has at a level along a direction or farther out
fn gap_above(p: V3, t: [V3; 3], way: V3, level: f64) -> f64 {
    let mut kept: Vec<V3> = Vec::with_capacity(4);
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let (from, to) = (a.dot(way) - level, b.dot(way) - level);
        if from >= 0.0 {
            kept.push(a);
        }
        if (from >= 0.0) != (to >= 0.0) {
            kept.push(a + (b - a) * (from / (from - to)));
        }
    }
    let [first, rest @ ..] = kept.as_slice() else {
        return f64::INFINITY;
    };
    rest.windows(2).fold(f64::INFINITY, |least, w| {
        let near = closest_on_triangle(p, [*first, w[0], w[1]]);
        least.min(near.distance_to(p))
    })
}

/// The surface under a texture or a grip
pub(in super::super) struct Rim {
    points: Vec<V3>,
    /// Whether a point of the part lies on the surface
    near: Table<PointId, bool>,
    /// For each face of the part, whether it has an edge in common with the surface
    beside: Table<FaceNumber, bool>,
}

impl OpenEdge {
    fn next_to(&self, p: V3) -> OpenPlace {
        let mut best = OpenPlace {
            gap: f64::INFINITY,
            ahead: 0.0,
            past: self.past[0],
            out: self.out[0],
        };
        for i in 1..self.at.len() {
            let from = self.at[i - 1];
            let way = self.at[i] - from;
            let long = way.dot(way);
            let share = if long > 0.0 {
                ((p - from).dot(way) / long).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = p - (from + way * share);
            if off.len() < best.gap {
                let near = if share < 0.5 { i - 1 } else { i };
                best = OpenPlace {
                    gap: off.len(),
                    ahead: off.dot(self.past[near]),
                    past: self.past[near],
                    out: self.out[near],
                };
            }
        }
        best
    }
}

impl Rim {
    pub(in super::super) fn new(part: &Solid, is_surface: impl Fn([V3; 3]) -> bool) -> Self {
        let mut near: Table<PointId, bool> = Table::filled(part.points().len(), false);
        for t in part.triangles().filter(|&t| is_surface(part.triangle(t))) {
            for h in t.sides() {
                near[part.corners()[h]] = true;
            }
        }
        let mut beside = Table::filled(part.face_count(), false);
        for t in part.triangles() {
            // all corners of a lid can lie on the rim, as if it belonged to the surface
            let on_rim = |h: &crate::ids::Side| near[part.corners()[*h]];
            if t.sides().iter().filter(|h| on_rim(h)).count() > 1 {
                beside[part.faces().of[t]] = true;
            }
        }
        let points = near
            .numbered()
            .filter(|(_, is_near)| **is_near)
            .map(|(p, _)| part.points()[p])
            .collect();
        Self {
            points,
            near,
            beside,
        }
    }

    pub(in super::super) fn is_beside(&self, face: FaceNumber) -> bool {
        self.beside[face]
    }

    pub(in super::super) fn is_on_rim(&self, point: PointId) -> bool {
        self.near[point]
    }

    /// Whether the part ends with a triangle: close to an open edge, and looking the way that the
    /// surface goes on there
    ///
    /// Faces that do not meet the surface, such as the lid behind a bevel, have to look that way
    /// more clearly
    fn ends_part(&self, open: &OpenEdges, seen: Facing) -> bool {
        let least = if self.beside[seen.face] {
            OPEN_LEAN
        } else {
            FAR_OPEN_LEAN
        };
        open.0.iter().any(|e| {
            let near = seen.corners.map(|p| e.next_to(p));
            let fits = near.iter().all(|n| {
                n.gap <= 2.0 * e.reach && n.ahead >= -e.reach && n.past.dot(seen.normal) >= least
            });
            let looks_in = near.iter().any(|n| n.out.dot(seen.normal) < -HOLLOW_LEAN);
            fits && !(looks_in && self.is_hollow(seen.corners))
        })
    }

    /// Whether a triangle belongs to the inside of a hollow, as in a funnel, since some of the
    /// surface lies in front of it
    ///
    /// Nothing does at the end of a part, also where it was cut at an angle
    pub(in super::super) fn is_hollow(&self, [a, b, c]: [V3; 3]) -> bool {
        let (height, normal) = height_and_normal(a, b, c);
        if height <= SPECK {
            return false;
        }
        // the direction of a narrow triangle is only as good as its corners
        let lean = 4.0 * SPECK / height;
        self.points.iter().any(|&p| {
            let way = p - a;
            way.dot(normal) > HOLLOW_GAP + lean * way.len()
        })
    }
}

impl OpenEdges {
    /// Refuses a tool that meets more of the part than its surface and its ends, and one that comes
    /// out before an end
    pub(super) fn check(
        &self,
        tool: &Tool,
        part: &Solid,
        made: &Solid,
        is_surface: impl Fn([V3; 3]) -> bool,
    ) -> Result<(), DetailError> {
        let rim = Rim::new(part, &is_surface);
        tool.check_way(part, &is_surface, |seen| rim.ends_part(self, seen))?;
        // close to an open end the inside of a thin wall can pass for the end of the part, but a
        // hole does not
        if made.euler() != part.euler() || made.shell_count() != part.shell_count() {
            let place = self.break_out(tool, part, is_surface);
            return Err(DetailErrorKind::OffFace.at(place));
        }
        match self.shortened(&rim, part, made) {
            Some(place) => Err(DetailErrorKind::OffFace.at(place)),
            None => Ok(()),
        }
    }

    /// A corner at the end of a part that a cut took away, with nothing left beside it that reaches as
    /// far
    ///
    /// Where the wall is thinner than the cut is deep, that goes through the end into the hollow. It
    /// leaves no hole behind, but the rim gets lower
    fn shortened(&self, rim: &Rim, part: &Solid, made: &Solid) -> Option<V3> {
        let bits = |p: V3| [p.x, p.y, p.z].map(|x| (x + 0.0).to_bits());
        // the edge of the surface goes in any case
        let left: HashSet<_> = made.points().iter().map(|&p| bits(p)).collect();
        let surface: HashSet<_> = rim.points.iter().map(|&p| bits(p)).collect();
        let is_gone = |p: &V3| !left.contains(&bits(*p)) && !surface.contains(&bits(*p));
        let gone: Vec<V3> = part.points().iter().copied().filter(is_gone).collect();
        self.0.iter().find_map(|e| {
            let far = 2.0 * e.reach;
            let here: Vec<V3> = gone
                .iter()
                .copied()
                .filter(|&p| e.next_to(p).gap <= far)
                .collect();
            let level = |p: V3| p.dot(e.straight) - END_SLACK;
            let lowest = here.iter().fold(f64::INFINITY, |low, &p| low.min(level(p)));
            let near = Bounds::of(&here);
            let ends: Vec<[V3; 3]> = made
                .triangles()
                .map(|t| made.triangle(t))
                .filter(|t| t.iter().any(|&p| p.dot(e.straight) >= lowest))
                .filter(|t| Bounds::of(t).gap2(near) <= far * far)
                .collect();
            let goes_on = |p: V3| {
                ends.iter()
                    .any(|&t| gap_above(p, t, e.straight, level(p)) <= far)
            };
            here.into_iter().find(|&p| !goes_on(p))
        })
    }

    /// The place where the tool comes out of a part farthest before an open end
    fn break_out(&self, tool: &Tool, part: &Solid, is_surface: impl Fn([V3; 3]) -> bool) -> V3 {
        let (mut best, mut least) = (part.points()[PointId::new(0)], f64::INFINITY);
        let Ok(shared) = part.intersect(&tool.solid) else {
            return best;
        };
        for t in shared.triangles() {
            let corners = shared.triangle(t);
            if shared.faces().of[t].index() >= part.face_count() || is_surface(corners) {
                continue;
            }
            let middle = triangle_middle(corners);
            let nearest = self.0.iter().map(|e| e.next_to(middle)).fold(
                None,
                |best: Option<OpenPlace>, near| match best {
                    Some(b) if b.gap <= near.gap => Some(b),
                    _ => Some(near),
                },
            );
            let ahead = nearest.map_or(0.0, |n| n.ahead);
            if ahead < least {
                least = ahead;
                best = middle;
            }
        }
        best
    }
}

impl Layout {
    /// How far past an open end the tool should reach, and how far before it the part may end
    fn open_reach(&self, y: f64, relief: f64, smooth: f64) -> f64 {
        // where the surface leans, the end of the part leans over the floor or away from it
        (relief + 2.0 * smooth.abs()) * (1.0 + self.ground.end_slope(y)) + PICK
    }

    /// How far the tool reaches past the open ends, below and above
    pub(super) fn past_ends(
        &self,
        ends: Ends<TextureEnd>,
        relief: f64,
        smooth: f64,
    ) -> Result<Ends<Option<f64>>, DetailError> {
        let half = 0.5 * self.size.y;
        let heights = Span {
            low: -relief,
            high: smooth,
        };
        let has_edge = Ends {
            low: self.cells.rise.has_low_edge(),
            high: self.cells.rise.has_high_edge(),
        };
        let past = |end: TextureEnd, has_edge: bool, y: f64| {
            if end == TextureEnd::Inside {
                return Ok(None);
            }
            if !has_edge {
                return Err(DetailErrorKind::OffFace.at(self.ground.middle(y)));
            }
            let goes = |away: f64| self.ground.goes_past(y, away, self.size.x, heights);
            let away = self.open_reach(y, relief, smooth);
            if goes(away) {
                return Ok(Some(away));
            }
            // a cone may end before that. An end that is square to its axis needs no more than this
            let least = relief * self.ground.end_slope(y) + PICK;
            let has_room = least < away && goes(least);
            if !has_room {
                return Err(DetailErrorKind::TooDeep.at(self.ground.middle(y)));
            }
            let (mut low, mut most) = (least, away);
            for _ in 0..HALVES {
                let middle = 0.5 * (low + most);
                if goes(middle) {
                    low = middle;
                } else {
                    most = middle;
                }
            }
            // not all the way to where it closes
            Ok(Some(least + 0.9 * (low - least)))
        };
        Ok(Ends {
            low: past(ends.low, has_edge.low, -half)?,
            high: past(ends.high, has_edge.high, half)?,
        })
    }

    pub(super) fn open_edges(&self, ends: Ends<TextureEnd>, relief: f64, smooth: f64) -> OpenEdges {
        let half = 0.5 * self.size.y;
        let count = self.cells.across.min(MOST_PLACES);
        let edge = |y: f64| {
            let on = if y < 0.0 {
                y - REACH_OUT
            } else {
                y + REACH_OUT
            };
            // every place lies on the same side of its end
            let middle = self.ground.over(v2(0.0, y), 0.0);
            let past = (self.ground.over(v2(0.0, on), 0.0) - middle).unit();
            let axis = self.ground.upright().way;
            let rise = past.dot(axis);
            let straight = if rise.abs() > LEAST_RISE {
                axis * rise.signum()
            } else {
                past
            };
            let mut edge = OpenEdge {
                straight,
                at: Vec::with_capacity(count + 1),
                past: Vec::with_capacity(count + 1),
                out: Vec::with_capacity(count + 1),
                reach: self.open_reach(y, relief, smooth),
            };
            for i in 0..=count {
                let x = self.size.x * (i as f64 / count as f64 - 0.5);
                let at = self.ground.over(v2(x, y), 0.0);
                edge.at.push(at);
                let out = self.ground.over(v2(x, y), REACH_OUT) - at;
                edge.out.push(out.unit());
                edge.past
                    .push((self.ground.over(v2(x, on), 0.0) - at).unit());
            }
            edge
        };
        let open = [(ends.low, -half), (ends.high, half)]
            .into_iter()
            .filter(|(end, _)| *end == TextureEnd::Open)
            .map(|(_, y)| edge(y));
        OpenEdges(open.collect())
    }
}
