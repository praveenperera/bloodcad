//! How far thin material goes on around a pinch, and whether it gets wide anywhere

use std::collections::{HashMap, HashSet};

use super::between::Between;
use super::sides::{Sides, Wall};
use super::{FACING, PinchSearch, SAME, ThinExtent, ThinPlace};
use crate::budget::{Limit, step};
use crate::ids::Triangle;
use crate::vector::{V2, v2};

/// Pairs that touch where both are thin are of one piece of thin material. This walks through those
/// pieces, each only as far as an answer needs it
pub(super) struct Extents<'a> {
    sides: &'a Sides<'a>,
    pairs: &'a [Between],
    /// The heights at which each pair is thin
    reaches: &'a [[f64; 2]],
    /// The pairs of each wall
    by_wall: HashMap<Wall, Vec<usize>>,
    /// What is thin over less than this, in mm, can be a crest or a foot
    rim: f64,
    below: f64,
    known: Vec<Option<Known>>,
}

/// What an earlier walk has found about the material of a pair
#[derive(Clone, Copy)]
enum Known {
    /// It gets wide on its way down, up or both, and nobody asked for more
    Opens([bool; 2]),
    All(ThinExtent),
}

impl<'a> Extents<'a> {
    pub(super) fn new(
        sides: &'a Sides<'a>,
        pairs: &'a [Between],
        reaches: &'a [[f64; 2]],
        PinchSearch { below, rim, .. }: PinchSearch<'_>,
    ) -> Self {
        let mut by_wall: HashMap<Wall, Vec<usize>> = HashMap::new();
        for (i, pair) in pairs.iter().enumerate() {
            for wall in pair.walls {
                by_wall.entry(wall).or_default().push(i);
            }
        }
        Self {
            sides,
            pairs,
            reaches,
            by_wall,
            rim,
            below,
            known: vec![None; pairs.len()],
        }
    }

    /// Whether the thin material of these pairs gets wide at all, for which their own ends mostly do
    pub(super) fn of_ridge(&mut self, from: &[usize]) -> Result<ThinExtent, Limit> {
        self.walk(from, false)
    }

    /// The same, and whether it is only a crest or a foot
    pub(super) fn of_waist(&mut self, from: &[usize]) -> Result<ThinExtent, Limit> {
        self.walk(from, true)
    }

    fn walk(&mut self, from: &[usize], asks_height: bool) -> Result<ThinExtent, Limit> {
        let mut seen: HashSet<usize> = from.iter().copied().collect();
        let mut all: Vec<usize> = from.to_vec();
        let mut reach = [f64::INFINITY, f64::NEG_INFINITY];
        let mut opens = [false; 2];
        // those that are at hand come first, as their own ends say enough for most
        for &i in from {
            reach = joined(reach, self.reaches[i]);
            opens = either(opens, self.opens(i));
        }
        let is_wall = |opens: [bool; 2], reach: [f64; 2]| {
            opens == [true; 2] || opens != [false; 2] && reach[1] - reach[0] >= self.rim
        };
        let is_enough = |opens: [bool; 2], reach: [f64; 2]| {
            is_wall(opens, reach) || !asks_height && opens != [false; 2]
        };
        let mut next = 0;
        while next < all.len() && !is_enough(opens, reach) {
            let i = all[next];
            next += 1;
            match self.known[i] {
                Some(Known::Opens(known)) => opens = either(opens, known),
                Some(Known::All(ThinExtent::Wall)) => return Ok(ThinExtent::Wall),
                // it has been walked through to its end, with all that is here
                Some(Known::All(known)) => return Ok(known),
                None => {}
            }
            for j in self.beside(i)? {
                if seen.insert(j) {
                    reach = joined(reach, self.reaches[j]);
                    opens = either(opens, self.opens(j));
                    all.push(j);
                }
            }
        }
        let found = if is_wall(opens, reach) {
            Known::All(ThinExtent::Wall)
        } else if next < all.len() {
            Known::Opens(opens)
        } else {
            let stands = [
                !opens[0] && self.stands(&all, 0)?,
                !opens[1] && self.stands(&all, 1)?,
            ];
            Known::All(match (opens != [false; 2], stands) {
                (false, [false, false]) => ThinExtent::Whole(self.widest(&all)),
                _ if reach[1] - reach[0] >= self.rim => ThinExtent::Wall,
                // a sub-micron seam sliver sandwiched between solid above and below lies on one
                // level and is no wall
                (false, [true, true]) if reach[1] - reach[0] < 1e-3 => ThinExtent::Foot(reach),
                (false, [true, true]) => ThinExtent::Wall,
                (true, [true, _] | [_, true]) => ThinExtent::Foot(reach),
                _ => ThinExtent::Crest(reach),
            })
        };
        for i in all {
            self.known[i] = Some(found);
        }
        Ok(match found {
            Known::All(extent) => extent,
            Known::Opens(_) => ThinExtent::Wall,
        })
    }

    /// Whether a pair gets wide on its way down, and on its way up
    fn opens(&self, i: usize) -> [bool; 2] {
        [0, 1].map(|end| {
            let h = self.reaches[i][end];
            if h == self.pairs[i].heights[end] {
                return false;
            }
            // diagonal triangles on opposite sides of one wall can stop overlapping along the wall
            // while the wall itself is still thin; only a real widening across the wall opens it
            let walls = self.pairs[i].walls;
            let near = self.sides.near(walls, h);
            let way = near.ends[1] - near.ends[0];
            match walls {
                [Wall::Face(a), Wall::Face(b)] => {
                    let across = (-way.dot(self.sides.level(a))).max(way.dot(self.sides.level(b)));
                    across >= near.width - 1e-4
                }
                [Wall::Face(a), Wall::Corner(_)] => {
                    -way.dot(self.sides.level(a)) >= near.width - 1e-4
                        || self.is_sharp_end(a, near.ends[0], h)
                }
                [Wall::Corner(_), Wall::Face(b)] => {
                    way.dot(self.sides.level(b)) >= near.width - 1e-4
                        || self.is_sharp_end(b, near.ends[1], h)
                }
                [Wall::Corner(_), Wall::Corner(_)] => true,
            }
        })
    }

    /// Whether `pt` on the slice of `face` at `height` lies at a sharp bend rather than a smooth
    /// triangulation split of the same wall
    fn is_sharp_end(&self, face: Triangle, pt: V2, height: f64) -> bool {
        let solid = self.sides.solid;
        let own = self.sides.level(face);
        let pair = solid.pair();
        let continues_smoothly = face.sides().into_iter().any(|h| {
            let (a, b) = (solid.corner(h), solid.corner(h.after()));
            if a.z == b.z {
                return false;
            }
            let at = self.sides.slice(Wall::Corner(h), height)[0];
            if at.distance_to(pt) > 1e-4 {
                return false;
            }
            let other = pair[h].triangle();
            self.sides.normals[other].is_some_and(|n| own.dot(n) >= FACING)
        });
        !continues_smoothly
    }

    /// The pairs that touch a pair where both are thin
    fn beside(&self, i: usize) -> Result<Vec<usize>, Limit> {
        let (pair, reach) = (&self.pairs[i], self.reaches[i]);
        let mut out = Vec::new();
        for height in reach {
            self.through(pair, height, &mut out)?;
        }
        // and those next to it at the heights between, if it is thin at the edge that they share
        for k in 0..2 {
            let across = pair.walls[1 - k];
            for (wall, edge) in self.sides.next_to(pair.walls[k]) {
                let Some(j) = self.find(wall, across) else {
                    continue;
                };
                let both = [
                    self.reaches[j][0].max(reach[0]),
                    self.reaches[j][1].min(reach[1]),
                ];
                if both[0] < both[1] && self.sides.is_thin_at(edge, across, both, self.below) {
                    out.push(j);
                }
            }
        }
        out.retain(|&j| self.reaches[j][0] <= reach[1] && self.reaches[j][1] >= reach[0]);
        Ok(out)
    }

    /// The pairs that touch both ends of the thinnest place of a pair at a height
    fn through(&self, pair: &Between, height: f64, out: &mut Vec<usize>) -> Result<(), Limit> {
        let near = self.sides.near(pair.walls, height);
        let [first, second] = [0, 1].map(|k| {
            let at = near.ends[k].at_height(height);
            self.sides.touching(pair.walls[k], at).walls
        });
        let second: HashSet<Wall> = second.into_iter().collect();
        for wall in first {
            let own = self.by_wall.get(&wall).map_or(&[][..], Vec::as_slice);
            step(own.len())?;
            out.extend(own.iter().copied().filter(|&j| {
                let [one, two] = self.pairs[j].walls;
                second.contains(if one == wall { &two } else { &one })
            }));
        }
        Ok(())
    }

    fn find(&self, one: Wall, two: Wall) -> Option<usize> {
        let own = self.by_wall.get(&one)?;
        let is_it = |&j: &usize| self.pairs[j].walls.contains(&two);
        own.iter().copied().find(is_it)
    }

    /// Whether thin material that does not get wide on its way down, for an `end` of 0, or up, comes to
    /// something there that is, such as a ridge at the floor of the pocket beside it
    fn stands(&self, all: &[usize], end: usize) -> Result<bool, Limit> {
        let up = [-1.0, 1.0][end];
        for &i in all {
            let pair = &self.pairs[i];
            let height = pair.heights[end];
            if !self.sides.counts(height - SAME) {
                continue;
            }
            let mut on = Vec::new();
            self.through(pair, height, &mut on)?;
            let goes_on = |&j: &usize| self.reaches[j][end] * up > height * up + SAME;
            if on.iter().any(goes_on) {
                continue;
            }
            let inside = pair.place(self.sides, pair.inside_of(height)).at;
            let at = v2(inside.x, inside.y).at_height(height);
            if !self.sides.is_air_beyond(at, up) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The widest place of thin material, at the end of one of its pairs
    fn widest(&self, all: &[usize]) -> ThinPlace {
        all.iter()
            .map(|&i| &self.pairs[i])
            .flat_map(|p| p.heights.map(|h| p.place(self.sides, p.inside_of(h))))
            .max_by(|a, b| a.width.total_cmp(&b.width))
            .expect("a walk starts at some pair")
    }
}

fn either(a: [bool; 2], b: [bool; 2]) -> [bool; 2] {
    [a[0] || b[0], a[1] || b[1]]
}

fn joined(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].min(b[0]), a[1].max(b[1])]
}
