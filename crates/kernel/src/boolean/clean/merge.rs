//! Moves a point onto a neighbor

use super::Workshop;
use crate::budget::{Limit, step};
use crate::ids::{Side, Triangle};
use crate::mesh::height_and_normal;
use crate::vector::V3;

/// Why a point may move to the end of an edge
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Slide {
    /// It stays in the planes of all triangles around it
    InPlane,
    /// The way is too short to see
    Speck,
}

impl Workshop<'_> {
    /// Moves the start of side `h` onto its end, if the surface keeps its shape and stays closed
    pub(super) fn merge(&mut self, h: Side, why: Slide) -> Result<bool, Limit> {
        let g = self.pair[h];
        if g.triangle() == h.triangle() {
            // a triangle folded onto itself. Its third side starts and ends in one point, and only
            // taking that one away closes the surface behind it
            let third = if h.after() == g {
                h.before()
            } else {
                h.after()
            };
            return Ok(why == Slide::Speck && self.merge(third, Slide::Speck)?);
        }
        if why == Slide::InPlane && self.is_corner_beside(h) {
            return Ok(false);
        }
        let fan = self.fan(h);
        step(fan.len())?;
        let Some(way) = self.way_in_shape(h, &fan, why) else {
            return Ok(false);
        };
        if why == Slide::InPlane && !(self.keeps_open(h, &fan)? && self.keeps_borders(h, &fan)) {
            return Ok(false);
        }
        // an in-plane slide lets every survivor sweep over the whole fan's area, so all survivors
        // take the fan's maximum drift. A speck merge adds `way` to each surviving triangle
        match why {
            Slide::InPlane => {
                let Some(far) = self.moved_on(fan.iter().map(|&k| k.triangle()), way) else {
                    return Ok(false);
                };
                for &k in &fan {
                    self.strayed[k.triangle()] = far;
                }
            }
            Slide::Speck => {
                let (th, tg) = (h.triangle(), g.triangle());
                // a triangle can appear twice in `fan` when two of its corners already meet
                let mut staying: Vec<Triangle> = Vec::with_capacity(fan.len());
                for &k in &fan {
                    let t = k.triangle();
                    if t != th && t != tg && !staying.contains(&t) {
                        staying.push(t);
                    }
                }
                if self.moved_on(staying.iter().copied(), way).is_none() {
                    return Ok(false);
                }
                for t in staying {
                    self.strayed[t] += way;
                }
            }
        }
        self.close_edge(h, &fan, why)?;
        Ok(true)
    }

    /// How far the surface moves when the start of `h` goes to the end. None when a triangle around
    /// that point turns over or leaves its plane
    fn way_in_shape(&self, h: Side, fan: &[Side], why: Slide) -> Option<f64> {
        let g = self.pair[h];
        let goal = self.at(h.after());
        let mut way: f64 = match why {
            Slide::InPlane => 0.0,
            Slide::Speck => self.edge(h).len(),
        };
        let is_kept = fan.iter().all(|&k| {
            let here = self.at(k);
            let (b, c) = (self.at(k.after()), self.at(k.before()));
            let (height, normal) = height_and_normal(here, b, c);
            let is_thin = height <= self.speck;
            if why == Slide::InPlane && !is_thin {
                let off = normal.dot(goal - here).abs();
                way = way.max(off);
                if off > self.level {
                    return false;
                }
            }
            if k.triangle() == h.triangle() || k.triangle() == g.triangle() {
                return true;
            }
            if why == Slide::Speck && !is_thin && self.bends(k.triangle(), goal) {
                return false;
            }
            // a sliver has no direction to compare with. It may only follow a move too small to see
            if is_thin {
                return why == Slide::Speck;
            }
            let (new_height, new_normal) = height_and_normal(goal, b, c);
            new_height > self.speck && new_normal.dot(normal) > 0.0
        });
        is_kept.then_some(way)
    }

    /// Whether the surface does not pinch when the start of `h` goes to the end
    ///
    /// The two ends may share only the tips of the two triangles that go away. A tip with three
    /// neighbors would be left with two
    fn keeps_open(&self, h: Side, fan: &[Side]) -> Result<bool, Limit> {
        let g = self.pair[h];
        let end = |k: &Side| self.corners[k.after()];
        let beyond = self.fan(g);
        let mut shared = 0;
        for k in &beyond {
            step(fan.len())?;
            shared += fan.iter().filter(|m| end(m) == end(k)).count();
        }
        Ok(shared == 2 && self.fan(h.before()).len() > 3 && self.fan(g.before()).len() > 3)
    }

    /// Takes the triangles at side `h` away, and gives the other triangles around its start the
    /// point at its end
    fn close_edge(&mut self, h: Side, fan: &[Side], why: Slide) -> Result<(), Limit> {
        let g = self.pair[h];
        let end = self.corners[h.after()];
        for &k in fan {
            self.set_corner(k, end);
        }
        self.gone[h.triangle()] = true;
        self.gone[g.triangle()] = true;
        // the two other sides of a flat triangle lie on each other. The triangles may share more
        // than one edge, so follow each live side through them until the next live one. Every step
        // uses up one of the four dead sides, so this ends
        let live: Vec<Side> = [h.after(), h.before(), g.after(), g.before()]
            .map(|k| self.pair[k])
            .into_iter()
            .filter(|k| !self.gone[k.triangle()])
            .collect();
        let across: Vec<Side> = live
            .iter()
            .map(|&k| {
                let mut far = self.pair[k];
                while self.gone[far.triangle()] {
                    let base = if far.triangle() == h.triangle() { h } else { g };
                    let beside = if far == base.after() {
                        base.before()
                    } else {
                        base.after()
                    };
                    far = self.pair[beside];
                }
                far
            })
            .collect();
        for (&k, &far) in live.iter().zip(&across) {
            self.pair_up(k, far);
        }
        self.rouse_around(fan);
        for &k in &live {
            self.mark(k);
            self.rouse(k);
            self.rouse(k.after());
        }
        // an edge around a neck that has no width leaves two fans at the point, so the surface
        // parts there
        let mut around: Vec<Side> = Vec::new();
        for &k in &live {
            let from = if self.corners[k] == end { k } else { k.after() };
            if around.is_empty() {
                around = self.fan(from);
            }
            if self.corners[from] == end && !around.contains(&from) {
                self.renumber(from);
            }
        }
        if why == Slide::Speck {
            for &k in &live {
                self.untangle(k, self.speck)?;
            }
        }
        Ok(())
    }

    /// Whether a triangle around the start of `h` clearly faces away from its end, so that the
    /// start cannot move there
    ///
    /// A quick answer for most points. A no leaves the question open
    fn is_corner_beside(&mut self, h: Side) -> bool {
        let way = self.edge(h);
        // the sides of a hub with thousands of neighbors come up soon after each other, and mostly
        // have the same answer
        let last = self.witness;
        if self.corners[last] == self.corners[h]
            && !self.gone[last.triangle()]
            && self.faces_away(last, way)
        {
            return true;
        }
        let mut k = h;
        let mut steps = 0;
        loop {
            if self.faces_away(k, way) {
                if steps > 16 {
                    self.witness = k;
                }
                return true;
            }
            steps += 1;
            k = self.pair[k].after();
            if k == h {
                return false;
            }
        }
    }

    /// Whether the triangle of side `k` is wider than a speck and leaves the start of the side at
    /// more than a level from where `way` leads. Both with some room for rounding
    fn faces_away(&self, k: Side, way: V3) -> bool {
        let here = self.at(k);
        let b = self.at(k.after()) - here;
        let c = self.at(k.before()) - here;
        let n = b.cross(c);
        let square = n.dot(n);
        let off = n.dot(way);
        let longest = b.dot(b).max(c.dot(c)).max((b - c).dot(b - c));
        square > 1.01 * self.speck * self.speck * longest
            && off * off > 1.01 * self.level * self.level * square
    }

    /// Whether the point at the start of `h` can move to its end without changing a border between
    /// faces
    ///
    /// `fan` holds the sides that leave the point. It may lie inside of a face, or on a straight
    /// piece of border that runs along `h`
    fn keeps_borders(&self, h: Side, fan: &[Side]) -> bool {
        let borders: Vec<Side> = fan
            .iter()
            .copied()
            .filter(|&k| self.face[k.triangle()] != self.face[self.pair[k].triangle()])
            .collect();
        let other = match borders[..] {
            [] => return true,
            [a, b] if a == h => b,
            [a, b] if b == h => a,
            _ => return false,
        };
        let far = self.at(other.after());
        let along = self.at(h.after()) - far;
        (self.at(h) - far).cross(along).len() <= self.level * along.len()
    }
}

#[cfg(test)]
mod ties;
