//! Where two tools meet around a sharp corner with a curved edge
//!
//! Before the corner a tool works alone, and past it only where the other one works as well. The
//! border between both is the wall of the other edge, as that goes on past the corner. So close to
//! the corner a tool counts where it lies behind that wall or in the other tool, whatever the angle
//! between the edges and the sizes of both are

use crate::edge::cut::{AROUND, EdgeCut};
use crate::edge::error::Flaw;
use crate::edge::miter::{End, Onward};
use crate::edge::tool::{EdgePart, EdgeTool, TubeEnd};
use crate::edge::work::Turn;
use crate::ids::{Table, id};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{ORIGIN, V3};

/// The share of its size by which a tool that begins inside of another one is smaller there, so that
/// it never stands out over the facets of that
const INSIDE: f64 = 1e-3;

/// The faces that two edges at a corner do not share, seen from one of them
pub(super) struct CornerWalls {
    pub(super) own: Surface,
    pub(super) other: Surface,
    /// Whether its own one is on its left
    pub(super) is_left: bool,
}

id! {
    /// One end of an edge at such a corner
    CornerEndId
}

/// How an edge comes to a corner and goes on past it
pub(super) struct CornerWay<'a> {
    pub(super) on: Onward,
    pub(super) end: End,
    /// How far the tool reaches at least past the corner
    pub(super) past: f64,
    /// The width of the wider tool of the two
    pub(super) widest: f64,
    /// The last section
    pub(super) cut: &'a EdgeCut,
    pub(super) walls: CornerWalls,
    pub(super) turn: Turn,
    pub(super) tolerance: Tolerance,
}

/// The tube of an edge close to a corner
struct Near {
    rings: Vec<Vec<V3>>,
    /// The way past the corner, and the number of facets there
    past: f64,
    steps: usize,
}

/// What one edge does close to a corner
pub(super) struct CornerEnd {
    /// Its tool from where all of it lies behind the wall of the other edge to past the corner
    near: EdgePart,
    /// Its own wall: lines across the edge, from a little before the corner to past it
    wall: Vec<Vec<V3>>,
    /// The face that the other edge has for itself
    other: Surface,
    /// The direction in which the edge arrives
    along: V3,
    /// How far the tool reaches behind the wall of the other edge, measured along this one
    depth: f64,
}

/// What an edge does at its ends, in the order of its ends, and where it works alone between them
pub(super) struct CornerEnds {
    /// Without any where the parts at both ends meet
    pub(super) alone: Vec<Vec<V3>>,
    pub(super) ends: Vec<CornerEnd>,
}

/// The rings of a tube counted from one of its ends
struct FromEnd<'a> {
    rings: &'a [Vec<V3>],
    end: End,
}

impl FromEnd<'_> {
    fn ring(&self, i: usize) -> &[V3] {
        match self.end {
            End::Low => &self.rings[i],
            End::High => &self.rings[self.rings.len() - 1 - i],
        }
    }

    /// The ring at a place between two of them
    fn at(&self, place: f64) -> Vec<V3> {
        let i = place as usize;
        let share = place - i as f64;
        if share == 0.0 {
            return self.ring(i).to_vec();
        }
        between(self.ring(i), self.ring(i + 1), share)
    }

    fn len(&self) -> f64 {
        (self.rings.len() - 1) as f64
    }

    /// The first place from which a tube lies wholly behind a wall, if there is one
    fn first_behind(&self, is_behind: impl Fn(&[V3]) -> bool) -> Option<f64> {
        if is_behind(self.ring(0)) {
            return Some(0.0);
        }
        // a straight edge has only two rings, and both may lie at corners
        let parts = 8_usize.div_ceil(self.rings.len() - 1);
        let place = |k: usize| k as f64 / parts as f64;
        let next = (1..=parts * (self.rings.len() - 1)).find(|&k| is_behind(&self.at(place(k))))?;
        let (mut near, mut far) = (place(next - 1), place(next));
        for _ in 0..30 {
            let middle = 0.5 * (near + far);
            if is_behind(&self.at(middle)) {
                far = middle;
            } else {
                near = middle;
            }
        }
        // a ring close to another one would make slivers
        let (last, next) = (far.floor(), far.ceil());
        Some(if next - far < 0.05 {
            next
        } else {
            far.max(last + 0.05)
        })
    }
}

fn between(from: &[V3], to: &[V3], share: f64) -> Vec<V3> {
    from.iter()
        .zip(to)
        .map(|(&p, &q)| p + (q - p) * share)
        .collect()
}

/// The most that one ring lies from another
fn step(a: &[V3], b: &[V3]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(&p, &q)| (p - q).len())
        .fold(0.0, f64::max)
}

/// Whether an edge comes to the same wall at both of its ends
fn has_one_wall(ways: &[CornerWay<'_>]) -> bool {
    matches!(ways, [a, b] if a.walls.other.is_unchanged(b.walls.other))
}

/// Divides the tube of an edge into what it does alone and what comes at the corners at its ends
///
/// `ways` has one for each of these, from the low end to the high one
pub(super) fn corner_ends(
    rings: &[Vec<V3>],
    ways: &[CornerWay<'_>],
    surface: Surface,
) -> Result<CornerEnds, Flaw> {
    let total = (rings.len() - 1) as f64;
    let mut places = Vec::with_capacity(ways.len());
    for way in ways {
        match way.place(rings) {
            Some(place) => places.push(place),
            // the wall of the other corner may hold what this one does not
            None if ways.len() > 1 => places.push(total),
            None => return Err(Flaw::TooLarge),
        }
    }
    let is_joined = places.iter().sum::<f64>() > 0.98 * total;
    if is_joined {
        if ways.len() < 2 {
            return Err(Flaw::TooLarge);
        }
        // an edge that comes back to the same corner crosses itself there unless it is in two
        places.fill(0.5 * total);
    }
    let nears: Vec<Near> = ways
        .iter()
        .zip(&places)
        .map(|(way, &place)| way.near(rings, place))
        .collect();
    let mut ends = Vec::with_capacity(ways.len());
    for (way, near) in ways.iter().zip(&nears) {
        // behind both walls has to be room for all that is cut by both
        let is_cut_twice = is_joined && !has_one_wall(ways);
        let depth = nears
            .iter()
            .filter(|other| is_cut_twice || std::ptr::eq(*other, near))
            .map(|other| way.depth_behind(other.rings.iter().flatten()))
            .fold(0.0, f64::max);
        ends.push(CornerEnd {
            near: hidden_tube(&near.rings, surface)?,
            wall: way.wall(near)?,
            other: way.walls.other,
            along: way.on.along,
            depth,
        });
    }
    let mut alone = Vec::new();
    if !is_joined {
        let (mut low, mut high) = (0.0, total);
        for (way, &place) in ways.iter().zip(&places) {
            match way.end {
                End::Low => low = place,
                End::High => high = total - place,
            }
        }
        let tube = FromEnd {
            rings,
            end: End::Low,
        };
        alone.push(tube.at(low));
        alone.extend(
            rings
                .iter()
                .enumerate()
                .filter(|&(i, _)| (i as f64) > low && (i as f64) < high)
                .map(|(_, ring)| ring.clone()),
        );
        alone.push(tube.at(high));
    }
    Ok(CornerEnds { alone, ends })
}

impl CornerWay<'_> {
    fn overlap(&self) -> f64 {
        (0.5 * self.cut.width()).min(0.05)
    }

    /// Where the tube lies wholly behind the wall of the other edge, counted from this end
    fn place(&self, rings: &[Vec<V3>]) -> Option<f64> {
        let tube = FromEnd {
            rings,
            end: self.end,
        };
        tube.first_behind(|ring| {
            ring.iter().all(|&p| {
                let height = self.walls.other.height_over(p);
                height.is_none_or(|height| height * self.turn.sign() > -SPECK)
            })
        })
    }

    /// The tube from a little before a place to past the corner
    fn near(&self, rings: &[Vec<V3>], place: f64) -> Near {
        let tube = FromEnd {
            rings,
            end: self.end,
        };
        let corner = tube.ring(0);
        let i = (place as usize).min(rings.len() - 2);
        let left = i as f64 + 1.0 - place;
        let more = self.overlap() / step(tube.ring(i), tube.ring(i + 1)).max(SPECK);
        let mut start = tube.at((place + more.min(0.5 * left)).min(tube.len()));
        let hub = start[start.len() - AROUND + 1];
        for p in &mut start {
            *p = *p + (hub - *p) * INSIDE;
        }
        let off = 1.1 * self.widest + 2.0 * self.cut.margin();
        let past = self
            .on
            .way_clear(corner, (self.walls.other, self.turn), off, self.past);
        let steps = self.on.steps(self.tolerance, corner, past);
        let mut near = vec![start, tube.at(place)];
        let passed = place.ceil() as usize;
        near.extend((0..passed).rev().map(|k| tube.ring(k).to_vec()));
        near.extend((1..=steps).map(|k| self.on.ring_at(corner, past * k as f64 / steps as f64)));
        if self.end == End::Low {
            near.reverse();
        }
        Near {
            rings: near,
            past,
            steps,
        }
    }

    /// How far points reach behind a wall at the corner, measured along the edge
    fn depth_behind<'a>(&self, points: impl Iterator<Item = &'a V3>) -> f64 {
        let (wall, turn) = (self.walls.other, self.turn);
        let slope = wall
            .outward_beside(self.on.at)
            .map_or(1.0, |out| out.vector().dot(self.on.along).abs());
        // behind a wall that bends the way along the edge is longer than the height says
        let behind = |&p: &V3| {
            let height = wall.height_over(p).unwrap_or(0.0) * turn.sign();
            (height / slope.max(0.05)).max((self.on.at - p).dot(self.on.along))
        };
        points.map(behind).fold(0.0, f64::max)
    }

    /// Lines on the wall that the edge has for itself, across the edge: a little before the corner,
    /// at it, and one step farther than the tool with the same facets
    fn wall(&self, near: &Near) -> Result<Vec<Vec<V3>>, Flaw> {
        let walls = &self.walls;
        let cut = self.cut;
        let wall = walls.own;
        let [left, right] = cut.contacts();
        let contact = if walls.is_left { left } else { right };
        // it has to reach over the tool of the other edge, which may be wider
        let reach = 4.0 * self.widest;
        let up = (contact - cut.at).unit();
        let is_straight = [-reach, reach].iter().all(|&by| {
            wall.height_over(cut.at + up * by)
                .is_none_or(|h| h.abs() < SPECK)
        });
        // the corner itself lies on facets, a little beside the one of the surfaces
        let here = self.corner_over(up, 0.0)?;
        let row = |half: i32| -> Result<Vec<(V3, f64)>, Flaw> {
            (-half..=half)
                .map(|k| {
                    let height = reach * f64::from(k) / f64::from(half);
                    let p = cut.at + up * height;
                    let p = if is_straight { p } else { onto(wall, p) };
                    let ahead = self.corner_over(up, height)? - here;
                    Ok((p, if ahead.abs() < SPECK { 0.0 } else { ahead }))
                })
                .collect()
        };
        let mut steps = near.steps;
        let mut own = row(if is_straight { 1 } else { 8 })?;
        // over an edge that leans the corner is at another place at each height
        if own.iter().any(|(_, ahead)| *ahead != 0.0) {
            steps *= 2;
            let facet = near.past / steps as f64;
            let mut half = 16;
            own = row(half)?;
            while half < 256 && own.windows(2).any(|w| (w[0].1 - w[1].1).abs() > facet) {
                half *= 2;
                own = row(half)?;
            }
        }
        // before the corner nothing of this wall may show, so it lies in the solid there
        let depth = self.tolerance.chord.min(0.5 * cut.margin());
        let before = own.iter().map(|&(p, ahead)| {
            let at = onto(
                wall,
                self.on.moved(p, ahead) - self.on.along * self.overlap(),
            );
            let out = wall.outward_beside(at).map_or(ORIGIN, |out| out.vector());
            at + out * (depth * self.turn.sign())
        });
        let mut rows = vec![before.collect()];
        rows.extend((0..=steps + 1).map(|k| {
            let share = k as f64 / steps as f64;
            own.iter()
                .map(|&(p, ahead)| {
                    let by = near.past * share + ahead * (1.0 - share).max(0.0);
                    self.on.moved(p, by)
                })
                .collect()
        }));
        Ok(rows)
    }

    /// How far past the corner on the face the own wall meets the one of the other edge, `height`
    /// mm over the edge
    ///
    /// Only the tools need this place, so farther up it stays where it is over the tools
    fn corner_over(&self, up: V3, height: f64) -> Result<f64, Flaw> {
        let tools = 1.2 * self.widest;
        let p = self.cut.at + up * height.clamp(-tools, tools);
        let p = onto(self.walls.own, p);
        // above zero before the corner
        let behind = |by: f64| {
            let height = self.walls.other.height_over(self.on.moved(p, by));
            height.map(|height| height * self.turn.sign())
        };
        let Some(first) = behind(0.0) else {
            return Ok(0.0);
        };
        if first == 0.0 {
            return Ok(0.0);
        }
        let way = first.signum();
        let (mut near, mut far) = (0.0, 0.05 * self.widest);
        while behind(way * far).is_some_and(|b| b * way > 0.0) {
            near = far;
            far *= 1.5;
            if far > 10.0 * self.widest {
                return Err(Flaw::TooLarge);
            }
        }
        for _ in 0..40 {
            let middle = 0.5 * (near + far);
            if behind(way * middle).is_some_and(|b| b * way > 0.0) {
                near = middle;
            } else {
                far = middle;
            }
        }
        Ok(way * far)
    }
}

/// The point of a surface close to another point, which stays where the surface is not known
fn onto(wall: Surface, p: V3) -> V3 {
    let mut at = p;
    for _ in 0..4 {
        if let (Some(height), Some(out)) = (wall.height_over(at), wall.outward_beside(at)) {
            at = at - out.vector() * height;
        }
    }
    at
}

impl CornerEnd {
    /// What lies behind the wall of this edge, as far as the other one needs it
    fn behind(&self, other: &Self) -> Result<EdgePart, Flaw> {
        let deep = 1.5 * other.depth + 0.1;
        let back = other.along * -deep;
        // once the wall runs along the other edge, nothing lies behind it any more
        let side = self.along.cross(back).unit();
        let turns = |w: &[Vec<V3>]| {
            let mut steps = w[0].iter().zip(&w[1]).map(|(&p, &q)| (q - p).unit());
            steps.all(|step| step.cross(back.unit()).dot(side) > 1e-3)
        };
        let past = &self.wall[1..];
        let rows = 1 + past.windows(2).take_while(|w| turns(w)).count();
        let ways: Vec<V3> = (0..=rows)
            .map(|k| {
                // the other edge may bend to this side on its way, where all lies in the solid
                if k == 0 {
                    back - self.along * deep
                } else {
                    back
                }
            })
            .collect();
        EdgeTool::behind_wall(&self.wall[..=rows], &ways)
    }
}

/// All ends of edges at corners with something curved
#[derive(Default)]
pub(super) struct Corners {
    ends: Table<CornerEndId, CornerEnd>,
    /// The other end of the same edge, where the parts at both meet
    joined: Table<CornerEndId, Option<CornerEndId>>,
}

impl Corners {
    /// Adds the ends of one edge, and whether the parts at both of them meet
    pub(super) fn add(&mut self, own: Vec<CornerEnd>, is_joined: bool) -> Vec<CornerEndId> {
        let ids: Vec<CornerEndId> = own.into_iter().map(|end| self.ends.push(end)).collect();
        for &id in &ids {
            self.joined
                .push(ids.iter().copied().find(|&other| is_joined && other != id));
        }
        ids
    }

    /// What all edges take away or fill close to corners, for the pairs of ends that meet at one
    pub(super) fn parts(self, pairs: &[[CornerEndId; 2]]) -> Result<Vec<EdgePart>, Flaw> {
        // where an edge has room at a corner, for the end that needs it
        let mut rooms: Table<CornerEndId, Option<Solid>> = self.ends.iter().map(|_| None).collect();
        let mut meets: Table<CornerEndId, Option<CornerEndId>> =
            Table::filled(self.ends.len(), None);
        let mut backs = Vec::new();
        for &pair in pairs {
            // what both do is a part of one of them, and that is the one that knows a second corner
            let [a, b] = if self.joined[pair[1]].is_some() {
                [pair[1], pair[0]]
            } else {
                pair
            };
            meets[a] = Some(b);
            meets[b] = Some(a);
            let for_a = self.ends[b].behind(&self.ends[a])?;
            let for_b = self.ends[a].behind(&self.ends[b])?;
            backs.extend(for_a.backs.iter().chain(&for_b.backs));
            rooms[a] = Some(for_a.solid.union(&self.ends[b].near.solid)?);
            rooms[b] = Some(for_b.solid);
        }
        let mut parts = Vec::with_capacity(self.ends.len());
        for (i, end) in self.ends.numbered() {
            let own = rooms[i].as_ref().ok_or(Flaw::BadEdge)?;
            let solid = match self.joined[i] {
                None => end.near.solid.intersect(own)?,
                Some(mate) if end.other.is_unchanged(self.ends[mate].other) => {
                    // along one and the same wall, what the other tool does at the far corner may
                    // reach over the middle
                    let far = meets[mate].ok_or(Flaw::BadEdge)?;
                    let room = own.union(&self.ends[far].near.solid)?;
                    end.near.solid.intersect(&room)?
                }
                Some(mate) => {
                    let other = rooms[mate].as_ref().ok_or(Flaw::BadEdge)?;
                    end.near.solid.intersect(own)?.intersect(other)?
                }
            };
            backs.extend(&end.near.backs);
            parts.push(EdgePart {
                solid,
                lids: Vec::new(),
                backs: std::mem::take(&mut backs),
            });
        }
        Ok(parts)
    }
}

/// A solid tube through rings of the same size. Neither its back nor its ends may show
fn hidden_tube(rings: &[Vec<V3>], surface: Surface) -> Result<EdgePart, Flaw> {
    let mut t = EdgeTool::default();
    let round = t.name(surface);
    let mut last = Vec::new();
    for points in rings {
        let ring = t.ring_after(points, &last, SPECK);
        if last.is_empty() {
            t.hidden_cap(&ring, TubeEnd::Start, round);
        } else {
            t.tube(&last, &ring, round);
        }
        last = ring;
    }
    t.hidden_cap(&last, TubeEnd::Finish, round);
    t.finished()
}
