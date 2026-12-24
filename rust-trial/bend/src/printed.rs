//! How a part is printed, as far as that changes what it carries

use crate::cubes::{Bit, Cubes};
use crate::lines::{Skin, V3, add_up, dot, length, minus, plus, unit};
use crate::touch::nearest_on;

/// How wide a printed line is, and how thick the solid layers at the top and the bottom are together, in mm. Slicers come with
/// lines of 0.42 to 0.45 mm and four or five layers of 0.2 mm
const LINE: f64 = 0.42;
const LID: f64 = 0.8;
/// What slicers print when nobody says anything else, and so what counts here
const USUAL_WALLS: usize = 3;
const USUAL_FILLED: f64 = 0.15;

/// How much more strain a filling takes than solid plastic before it breaks, as its lines bend as well as stretch. Printed gyroid of PLA
/// takes 1.3 times as much at 15% (Polymers 18, 3004) and at least as much more at 21 to 54% (Biomimetics 11, 774)
const YIELDS: f64 = 1.25;

/// The way in which the layers of a part are stacked
#[derive(Debug, Clone, Copy)]
pub enum Up {
    Along(V3),
    /// Nothing says it, so the worst of x, y and z counts
    Unknown,
}

/// How a part is printed, as far as that changes what it carries
#[derive(Debug, Clone, Copy)]
pub struct Print {
    pub up: Up,
    /// Lines around the outline of each layer. `None` for `USUAL_WALLS`
    pub walls: Option<usize>,
    /// The share of the inside that is plastic. `None` for `USUAL_FILLED`
    pub filled: Option<f64>,
}

impl Up {
    pub fn ways(self) -> Vec<V3> {
        match self {
            Up::Along(up) => vec![unit(up)],
            Up::Unknown => vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }
}

impl Print {
    /// How thick the walls are together
    pub fn skin(&self) -> f64 {
        LINE * self.walls.unwrap_or(USUAL_WALLS) as f64
    }
    pub fn share(&self) -> f64 {
        self.filled.unwrap_or(USUAL_FILLED)
    }

    /// How deep the solid skin reaches behind a surface with this way out. Lines follow the outline of each layer, so they are as thick
    /// as they are wide only in an upright wall
    pub fn depth(&self, out: V3) -> f64 {
        let wall = self.skin();
        let mut least = f64::INFINITY;
        for up in self.up.ways() {
            let flat = dot(out, up).abs().min(1.0);
            least = least.min((LID * flat).max(wall * (1.0 - flat * flat).sqrt()));
        }
        least
    }
}

/// The solid skin behind one triangle: how deep it is, its way out, its middle and how far its corners are from that
struct Hide {
    deep: f64,
    out: V3,
    mid: V3,
    wide: f64,
}

impl Cubes {
    /// Tells how much of each place in the material is solid: everything near the surface, and only `soft` behind it. That is how stiff the
    /// inside is as a share of solid plastic
    pub fn lay_walls(&mut self, s: &Skin, p: &Print, soft: f64) {
        if soft >= 1.0 {
            return;
        }
        let size = self.grid.size;
        // half of the way through a cube from corner to corner
        let half = 0.8661 * size;
        let mut hides = Vec::new();
        let mut near = Vec::new();
        for t in 0..s.count() {
            let (p0, p1, p2) = (s.corner(t, 0), s.corner(t, 1), s.corner(t, 2));
            let out = unit(s.out(t));
            let deep = p.depth(out);
            let third = [p0[0] / 3.0, p0[1] / 3.0, p0[2] / 3.0];
            let mid = plus(plus(third, p1, 1.0 / 3.0), p2, 1.0 / 3.0);
            let wide = length(minus(p0, mid)).max(length(minus(p1, mid))).max(length(minus(p2, mid)));
            hides.push(Hide { deep, out, mid, wide });
            let reach = deep + half;
            let (mut from, mut to) = ([0; 3], [0; 3]);
            for k in 0..3 {
                from[k] = self.grid.index(k, p0[k].min(p1[k]).min(p2[k]) - deep);
                to[k] = self.grid.index(k, p0[k].max(p1[k]).max(p2[k]) + deep);
            }
            for k in from[2]..=to[2] {
                for j in from[1]..=to[1] {
                    for i in from[0]..=to[0] {
                        let cell = self.grid.cell([i, j, k]);
                        if self.of_cell[cell] == self.of_cell[cell + 1] {
                            continue;
                        }
                        let mid = [i as f64 + 0.5, j as f64 + 0.5, k as f64 + 0.5];
                        let at = plus(self.grid.low, mid, size);
                        if dot(minus(at, p0), out).abs() > reach
                            || length(minus(at, nearest_on(at, p0, p1, p2))) > reach
                        {
                            continue;
                        }
                        near.push((cell, t));
                    }
                }
            }
        }
        let mut start = vec![0; self.grid.cells() + 1];
        for &(cell, _) in &near {
            start[cell + 1] += 1;
        }
        add_up(&mut start);
        let mut next = start.clone();
        let mut of = vec![0; near.len()];
        for (cell, t) in near {
            of[next[cell]] = t;
            next[cell] += 1;
        }

        self.solid_from = vec![0];
        for b in 0..self.bits.len() {
            let bit = self.bits[b];
            let cell = self.grid.cell(bit.cell);
            let all = &of[start[cell]..start[cell + 1]];
            let first = self.solid.len();
            if !self.behind_one(s, bit, all, &hides) {
                for g in self.grains(bit) {
                    let at = self.place(b, g.at);
                    let mut most = 0.0f64;
                    for &t in all {
                        let h = &hides[t];
                        // the share of this grain that lies in the skin, as if it were a small box
                        let box_ = size
                            * (h.out[0].abs() * g.wide[0] + h.out[1].abs() * g.wide[1] + h.out[2].abs() * g.wide[2]);
                        let reach = h.deep + box_ / 2.0;
                        if dot(minus(at, h.mid), h.out).abs() > reach || length(minus(at, h.mid)) > reach + h.wide {
                            continue;
                        }
                        most = most.max(0.5 + (h.deep - s.far_from(at, t)) / box_);
                        if most >= 1.0 {
                            break;
                        }
                    }
                    self.solid.push(soft + (1.0 - soft) * most.min(1.0));
                }
                // a cube that is all skin needs no list
                if !self.solid[first..].iter().any(|&x| x < 1.0 - 1e-9) {
                    self.solid.truncate(first);
                }
            }
            self.solid_from.push(self.solid.len());
        }
    }

    /// How solid each grain of a bit is, or nothing if all of them are
    pub fn solid_of(&self, b: usize) -> &[f64] {
        if self.solid_from.is_empty() { &[] } else { &self.solid[self.solid_from[b]..self.solid_from[b + 1]] }
    }

    /// How hard a strain is on a grain of a bit, as a share of what it would be in solid plastic
    pub fn feels(&self, b: usize, grain: usize) -> f64 {
        let solid = self.solid_of(b);
        if solid.is_empty() {
            return 1.0;
        }
        // a grain that is half skin counts as skin, as the most strained place in it is the surface
        1.0 / (1.0 + (YIELDS - 1.0) * (1.0 - 2.0 * solid[grain]).max(0.0))
    }

    /// Whether a whole cube lies in the skin behind a single triangle, as most cubes of a thin wall do
    fn behind_one(&self, s: &Skin, b: Bit, all: &[usize], hides: &[Hide]) -> bool {
        let size = self.grid.size;
        let low = plus(self.grid.low, b.cell.map(|x| x as f64), size);
        all.iter().any(|&t| {
            !(hides[t].deep < 0.9 * size)
                && (0..8).all(|q| {
                    let corner = [(q % 2) as f64, (q / 2 % 2) as f64, (q / 4) as f64];
                    !(s.far_from(plus(low, corner, size), t) > hides[t].deep)
                })
        })
    }

    /// How much of the part lies behind its skin, as a share of all of it
    pub fn inside(&self) -> f64 {
        let (mut all, mut behind) = (0.0, 0.0);
        for b in 0..self.bits.len() {
            all += self.bits[b].share;
            let solid = self.solid_of(b);
            if solid.is_empty() {
                continue;
            }
            for (g, x) in self.grains(self.bits[b]).iter().zip(solid) {
                if *x < 0.5 {
                    behind += g.share;
                }
            }
        }
        if all > 0.0 { behind / all } else { 0.0 }
    }
}
