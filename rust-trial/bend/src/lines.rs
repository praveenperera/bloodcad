//! The surface of a part, the cubes over it, and the lines that tell how much material each cube has

pub type V3 = [f64; 3];

/// The surface of a part: three corners for each triangle, seen from outside against the clock, in mm
#[derive(Debug, Clone)]
pub struct Skin {
    pub corners: Vec<V3>,
    pub low: V3,
    pub high: V3,
    pub volume: f64,
    pub area: f64,
}

impl Skin {
    /// Takes three corners for each triangle. `None` without any volume
    pub fn new(corners: Vec<V3>) -> Option<Skin> {
        if corners.len() < 12 || !corners.len().is_multiple_of(3) {
            return None;
        }
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for p in &corners {
            for k in 0..3 {
                if !p[k].is_finite() {
                    return None;
                }
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let (mut volume, mut area) = (0.0, 0.0);
        for t in corners.as_chunks::<3>().0 {
            let (a, b, c) = (minus(t[0], low), minus(t[1], low), minus(t[2], low));
            volume += dot(a, cross(b, c)) / 6.0;
            area += length(cross(minus(b, a), minus(c, a))) / 2.0;
        }
        (volume > 0.0).then_some(Skin { corners, low, high, volume, area })
    }

    /// How many triangles it has
    pub fn count(&self) -> usize {
        self.corners.len() / 3
    }

    pub fn corner(&self, t: usize, k: usize) -> V3 {
        self.corners[3 * t + k]
    }

    /// The way out of a triangle, as long as its area is large
    pub fn out(&self, t: usize) -> V3 {
        let c = cross(minus(self.corner(t, 1), self.corner(t, 0)), minus(self.corner(t, 2), self.corner(t, 0)));
        [c[0] / 2.0, c[1] / 2.0, c[2] / 2.0]
    }

    /// The lines in each layer along one axis
    fn combs(&self, axis: usize, low: f64, size: f64, count: usize) -> Vec<Comb> {
        let mut faces: Vec<Vec<(f64, f64)>> = vec![Vec::new(); count];
        for t in self.corners.as_chunks::<3>().0 {
            let out = cross(minus(t[1], t[0]), minus(t[2], t[0]));
            let area = length(out);
            if !(out[axis].abs() > 0.9999 * area) {
                continue;
            }
            let x = (t[0][axis] - low) / size;
            let layer = (x.max(0.0) as usize).min(count - 1);
            let at = x - layer as f64;
            if !(0.01..=0.99).contains(&at) {
                continue;
            }
            let mut known = false;
            for f in &mut faces[layer] {
                if (f.0 - at).abs() < 0.01 {
                    f.1 += area;
                    known = true;
                }
            }
            if !known {
                faces[layer].push((at, area));
            }
        }
        faces
            .iter_mut()
            .map(|f| {
                // three stretches are the most that six lines can fill, so the largest faces count
                f.sort_by(|a, b| b.1.total_cmp(&a.1));
                let cuts: Vec<f64> = f.iter().take(2).map(|x| x.0).collect();
                Comb::between(&cuts)
            })
            .collect()
    }
}

pub fn minus(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn plus(a: V3, b: V3, s: f64) -> V3 {
    [a[0] + s * b[0], a[1] + s * b[1], a[2] + s * b[2]]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> V3 {
    let l = length(a);
    if l > 0.0 { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0; 3] }
}

/// Places and weights that add up polynomials up to the 5th power on 0 to 1 without an error
pub const SHORT_AT: [f64; 3] = [0.112_701_665_379_258_31, 0.5, 0.887_298_334_620_741_7];
pub const SHORT_WEIGHT: [f64; 3] = [0.277_777_777_777_777_8, 0.444_444_444_444_444_4, 0.277_777_777_777_777_8];
/// The same up to the 3rd power, with half of the weight each
const PAIR_AT: [f64; 2] = [0.211_324_865_405_187_13, 0.788_675_134_594_812_9];
/// Lines through each cube along each side
pub const FINE: usize = 6;

/// Where the lines go through one layer of cubes, from 0 to 1, and how much of the layer each of them stands for
#[derive(Debug, Clone, Copy)]
pub struct Comb {
    pub at: [f64; FINE],
    pub share: [f64; FINE],
}

impl Comb {
    /// The lines of a layer that flat faces cut in up to three stretches. Each stretch has places that add up a smooth
    /// stress well, so a wall counts for as thick as it is, wherever it lies in its cubes
    fn between(cuts: &[f64]) -> Comb {
        let mut out = Comb { at: [0.0; FINE], share: [0.0; FINE] };
        let mut ends = vec![0.0];
        if cuts.is_empty() {
            ends.push(0.5);
        }
        ends.extend_from_slice(cuts);
        ends.push(1.0);
        ends.sort_by(f64::total_cmp);
        let mut k = 0;
        for e in ends.windows(2) {
            let (from, long) = (e[0], e[1] - e[0]);
            if ends.len() == 3 {
                for q in 0..3 {
                    out.at[k] = from + long * SHORT_AT[q];
                    out.share[k] = long * SHORT_WEIGHT[q];
                    k += 1;
                }
            } else {
                for q in 0..2 {
                    out.at[k] = from + long * PAIR_AT[q];
                    out.share[k] = long / 2.0;
                    k += 1;
                }
            }
        }
        out
    }
}

/// Cubes of one size that cover the part
#[derive(Debug, Clone)]
pub struct Grid {
    pub low: V3,
    pub size: f64,
    pub count: [usize; 3],
    pub combs: [Vec<Comb>; 3],
}

/// The other two axes, in the order in which lines along this one are counted
pub fn beside(axis: usize) -> (usize, usize) {
    ((axis + 1) % 3, (axis + 2) % 3)
}

/// A piece of material on a line, both ends counted in cubes from the start of the grid
#[derive(Debug, Clone, Copy)]
pub struct Stretch {
    pub line: usize,
    pub from: f64,
    pub to: f64,
}

/// Where one line along an axis goes through a triangle. `way` is 1 where it enters the part and -1 where it leaves
#[derive(Debug, Clone, Copy)]
struct Hit {
    line: usize,
    at: f64,
    way: i64,
}

/// Which side of a line through two points a third one lies on. Both triangles at an edge get the same number, with
/// the other sign, so that no line slips through between them
#[inline]
fn side(a: [f64; 2], b: [f64; 2], x: f64, y: f64) -> f64 {
    if a[0] < b[0] || a[0] == b[0] && a[1] < b[1] {
        let s = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        if s == 0.0 { 1e-300 } else { s }
    } else {
        let s = (a[0] - b[0]) * (y - b[1]) - (a[1] - b[1]) * (x - b[0]);
        if s == 0.0 { -1e-300 } else { -s }
    }
}

/// All material on the lines along one axis, line after line. Those of a line go from `start[line]` up to `start[line + 1]`
#[derive(Debug)]
pub struct Rows {
    pub all: Vec<Stretch>,
    pub start: Vec<usize>,
}

impl Rows {
    /// Whether a line lies in the material all the way from one place to another
    pub fn covers(&self, line: usize, from: f64, to: f64) -> bool {
        self.all[self.start[line]..self.start[line + 1]].iter().any(|s| s.from <= from && s.to >= to)
    }
}

/// Turns how many there are of each into where each of them starts
pub fn add_up(start: &mut [usize]) {
    for i in 1..start.len() {
        start[i] += start[i - 1];
    }
}

impl Grid {
    /// The cubes end where the part does if they can, and otherwise stick out as far on both sides
    pub fn around(s: &Skin, size: f64) -> Grid {
        let (mut low, mut count) = ([0.0; 3], [0; 3]);
        let combs = std::array::from_fn(|k| {
            let long = s.high[k] - s.low[k];
            count[k] = ((long / size - 0.02).ceil().max(1.0) as usize).max(1);
            low[k] = (s.low[k] + s.high[k] - count[k] as f64 * size) / 2.0;
            s.combs(k, low[k], size, count[k])
        });
        Grid { low, size, count, combs }
    }

    pub fn cells(&self) -> usize {
        self.count[0] * self.count[1] * self.count[2]
    }
    pub fn cell(&self, at: [usize; 3]) -> usize {
        (at[2] * self.count[1] + at[1]) * self.count[0] + at[0]
    }
    /// The cube at a place, or the outermost one next to it
    pub fn index(&self, k: usize, x: f64) -> usize {
        (((x - self.low[k]) / self.size).floor().max(0.0) as usize).min(self.count[k] - 1)
    }

    /// The number of the line along an axis that goes through this place in a cube, counted in lines
    pub fn line_of(&self, axis: usize, cell: [usize; 3], place: [usize; 3]) -> usize {
        let (u, v) = beside(axis);
        (cell[v] * FINE + place[v]) * self.count[u] * FINE + cell[u] * FINE + place[u]
    }

    /// Where a line lies along an axis, counted in cubes
    #[inline]
    fn line_place(&self, axis: usize, i: usize) -> f64 {
        (i / FINE) as f64 + self.combs[axis][i / FINE].at[i % FINE]
    }
    /// The first line that is not before a place
    fn line_after(&self, axis: usize, x: f64) -> usize {
        if x <= 0.0 {
            return 0;
        }
        let all = self.count[axis] * FINE;
        let mut i = (x.floor() as usize * FINE).min(all);
        while i < all && self.line_place(axis, i) < x {
            i += 1;
        }
        i
    }

    pub fn stretches(&self, s: &Skin, axis: usize) -> Rows {
        let (u, v) = beside(axis);
        let (nu, nv) = (self.count[u] * FINE, self.count[v] * FINE);
        let mut hits: Vec<Hit> = Vec::new();
        for t in s.corners.as_chunks::<3>().0 {
            let mut p = [[0.0; 2]; 3];
            let mut z = [0.0; 3];
            for k in 0..3 {
                let q = t[k];
                p[k] = [(q[u] - self.low[u]) / self.size, (q[v] - self.low[v]) / self.size];
                z[k] = (q[axis] - self.low[axis]) / self.size;
            }
            let whole = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
            if whole == 0.0 {
                continue;
            }
            let (a, b) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
            let (c, d) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
            // a line right on an edge has to be tried with both of its triangles, as `side` gives it to only one of them
            let (first, last) = (self.line_after(u, a - 1e-9), self.line_after(u, b + 1e-9));
            let (low, high) = (self.line_after(v, c - 1e-9), self.line_after(v, d + 1e-9));
            for j in low..high {
                let y = self.line_place(v, j);
                for i in first..last {
                    let x = self.line_place(u, i);
                    let (e, f, h) = (side(p[1], p[2], x, y), side(p[2], p[0], x, y), side(p[0], p[1], x, y));
                    if !(e > 0.0 && f > 0.0 && h > 0.0 || e < 0.0 && f < 0.0 && h < 0.0) {
                        continue;
                    }
                    let sum = e + f + h;
                    let at = if sum != 0.0 { (e * z[0] + f * z[1] + h * z[2]) / sum } else { z[0] };
                    // a triangle that faces along the axis is where the line leaves
                    hits.push(Hit { line: j * nu + i, at, way: if whole > 0.0 { -1 } else { 1 } });
                }
            }
        }
        let mut start = vec![0; nu * nv + 1];
        for h in &hits {
            start[h.line + 1] += 1;
        }
        add_up(&mut start);
        let mut next = start.clone();
        let mut sorted = vec![Hit { line: 0, at: 0.0, way: 0 }; hits.len()];
        for h in hits {
            let mut k = next[h.line];
            next[h.line] += 1;
            while k > start[h.line] && sorted[k - 1].at > h.at {
                sorted[k] = sorted[k - 1];
                k -= 1;
            }
            sorted[k] = h;
        }
        let mut out: Vec<Stretch> = Vec::new();
        let mut deep = 0;
        let mut from = 0.0;
        for i in 0..sorted.len() {
            let h = sorted[i];
            if i == 0 || sorted[i - 1].line != h.line {
                deep = 0;
            }
            if deep <= 0 && deep + h.way > 0 {
                from = h.at;
            }
            if deep > 0 && deep + h.way <= 0 && h.at > from {
                out.push(Stretch { line: h.line, from, to: h.at });
            }
            deep += h.way;
        }
        let mut own = vec![0; nu * nv + 1];
        for t in &out {
            own[t.line + 1] += 1;
        }
        add_up(&mut own);
        Rows { all: out, start: own }
    }
}
