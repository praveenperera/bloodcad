//! A part as pieces of cubes, and the points that move them

use crate::lines::{FINE, Grid, Rows, Skin, add_up, beside};

/// What has less of a cube than this is left out
const CRUMB: f64 = 1e-3;

/// Stands for no number where one is looked up
const NONE: usize = usize::MAX;

/// A piece of material in a cube, along one of its lines. Both ends count from 0 to 1
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub line: usize,
    pub from: f64,
    pub to: f64,
}

/// The material in one cube that hangs together there. Two walls in one cube with a slot between them are two bits
///
/// `pieces` lie along `axis`. A cube that is full has none
#[derive(Debug, Clone, Copy)]
pub struct Bit {
    pub cell: [usize; 3],
    pub axis: usize,
    pub first: usize,
    pub last: usize,
    pub full: bool,
    pub share: f64,
}

/// A part as bits of cubes, and the numbers of the points that move them
///
/// The part moves by smooth waves, one around each point, three cubes wide in each direction (quadratic B-splines).
/// They follow a bent wall with a single cube across it. A wave that reaches into two walls which do not hang
/// together there counts once for each, or it would glue them
#[derive(Debug, Clone)]
pub struct Cubes {
    pub grid: Grid,
    /// How wide the narrowest slot is, in cubes, if one is narrower than a cube and at least about a cube deep
    pub slot: Option<f64>,
    pub bits: Vec<Bit>,
    pub pieces: Vec<Piece>,
    /// The bits in each cell of the grid, from `of_cell[c]` up to `of_cell[c + 1]`
    pub of_cell: Vec<usize>,
    /// Bits that go on into each other, from `link_from[b]` up to `link_from[b + 1]`
    pub link_from: Vec<usize>,
    pub links: Vec<usize>,
    /// 27 points for each bit
    pub points: Vec<usize>,
    /// Where each point lies in the lattice of points
    pub places: Vec<[usize; 3]>,
    /// How stiff each grain of a bit is as a share of solid plastic, from `solid_from[b]` up to `solid_from[b + 1]`. A bit without any
    /// is solid, and so are all of them before `lay_walls`
    pub solid: Vec<f64>,
    pub solid_from: Vec<usize>,
}

fn root(parent: &mut [usize], i: usize) -> usize {
    let mut k = i;
    while parent[k] != k {
        parent[k] = parent[parent[k]];
        k = parent[k];
    }
    k
}

impl Cubes {
    pub fn new(s: &Skin, size: f64) -> Cubes {
        let g = Grid::around(s, size);
        let n = g.cells();
        let along = [g.stretches(s, 0), g.stretches(s, 1), g.stretches(s, 2)];
        // each cube is measured along the lines that meet the most surface in it, since those know best how thick a wall is
        let mut met = vec![[0u8; 3]; n];
        let mut touched = vec![false; n];
        for axis in 0..3 {
            let (u, v) = beside(axis);
            let wide = g.count[u] * FINE;
            for t in &along[axis].all {
                let mut at = [0; 3];
                at[u] = t.line % wide / FINE;
                at[v] = t.line / wide / FINE;
                for x in [t.from, t.to] {
                    // a surface that lies on the side of a cube is no surface inside of it
                    if (x - x.round()).abs() < 1e-6 {
                        continue;
                    }
                    at[axis] = (x.max(0.0) as usize).min(g.count[axis] - 1);
                    let m = &mut met[g.cell(at)][axis];
                    *m = m.saturating_add(1);
                }
                if axis == 2 {
                    let from = (t.from - 1e-6).ceil().max(0.0) as usize;
                    let to = ((t.to + 1e-6).floor().max(0.0) as usize).min(g.count[2]);
                    for k in from..to {
                        at[2] = k;
                        touched[g.cell(at)] = true;
                    }
                }
            }
        }
        // `None` for a cube without any surface in it
        let axes: Vec<Option<usize>> = met
            .iter()
            .map(|m| {
                if *m == [0; 3] {
                    None
                } else if m[2] >= m[0] && m[2] >= m[1] {
                    Some(2)
                } else if m[0] >= m[1] {
                    Some(0)
                } else {
                    Some(1)
                }
            })
            .collect();
        let (start, all) = sorted_pieces(&g, &along, &axes);
        let slot = g.slot(&along);
        let mut c = Cubes {
            grid: g,
            slot,
            bits: Vec::new(),
            pieces: Vec::new(),
            of_cell: vec![0],
            link_from: vec![0],
            links: Vec::new(),
            points: Vec::new(),
            places: Vec::new(),
            solid: Vec::new(),
            solid_from: Vec::new(),
        };
        for k in 0..c.grid.count[2] {
            for j in 0..c.grid.count[1] {
                for i in 0..c.grid.count[0] {
                    let cell = [i, j, k];
                    let own = c.grid.cell(cell);
                    match axes[own] {
                        None => {
                            if touched[own] {
                                c.bits.push(Bit { cell, axis: 0, first: 0, last: 0, full: true, share: 1.0 });
                            }
                        }
                        Some(axis) => {
                            c.add_bits(cell, axis, &all[start[own]..start[own + 1]], &along);
                        }
                    }
                    c.of_cell.push(c.bits.len());
                }
            }
        }
        c.link(&along);
        c.number_points();
        c.without_crumbs()
    }

    /// Splits what is in a cube into what hangs together
    fn add_bits(&mut self, cell: [usize; 3], axis: usize, own: &[Piece], along: &[Rows; 3]) {
        let mut parent: Vec<usize> = (0..own.len()).collect();
        let (u, v) = beside(axis);
        let slot = own.windows(2).any(|w| w[0].line == w[1].line);
        for i in 0..own.len() {
            for j in 0..i {
                let (p, q) = if own[i].line < own[j].line { (own[i], own[j]) } else { (own[j], own[i]) };
                let way = if q.line - p.line == FINE {
                    v
                } else if q.line - p.line == 1 && p.line / FINE == q.line / FINE {
                    u
                } else {
                    continue;
                };
                let (low, high) = (p.from.max(q.from), p.to.min(q.to));
                if low >= high {
                    continue;
                }
                // beside a slanted slot, pieces from both sides of it may lie side by side. They hang together only where a line across
                // goes through material from one to the other. Where no such line meets both, only a slot in sight parts them
                let mut through = !slot;
                for k in 0..FINE {
                    let at = self.grid.combs[axis][cell[axis]].at[k];
                    if at < low || at > high {
                        continue;
                    }
                    let mut place = [0; 3];
                    place[axis] = k;
                    place[u] = p.line % FINE;
                    place[v] = p.line / FINE;
                    let comb = &self.grid.combs[way][cell[way]];
                    let base = cell[way] as f64;
                    through = along[way].covers(
                        self.grid.line_of(way, cell, place),
                        base + comb.at[place[way]],
                        base + comb.at[place[way] + 1],
                    );
                    if through {
                        break;
                    }
                }
                if !through {
                    continue;
                }
                let (x, y) = (root(&mut parent, i), root(&mut parent, j));
                parent[x] = y;
            }
        }
        for r in 0..own.len() {
            if root(&mut parent, r) != r {
                continue;
            }
            let (first, mut share) = (self.pieces.len(), 0.0);
            for i in 0..own.len() {
                if root(&mut parent, i) != r {
                    continue;
                }
                let p = own[i];
                self.pieces.push(p);
                share += (p.to - p.from) * self.stands_for(cell, axis, p);
            }
            if share < CRUMB {
                self.pieces.truncate(first);
                continue;
            }
            let full = share > 1.0 - 1e-6;
            if full {
                self.pieces.truncate(first);
            }
            self.bits.push(Bit { cell, axis, first, last: self.pieces.len(), full, share });
        }
    }

    /// Whether two bits touch on the side between their cubes, which are neighbors along `way`: some line goes through that side
    /// out of one into the other. `a` comes first
    fn touch(&self, a: Bit, b: Bit, way: usize, along: &[Rows; 3]) -> bool {
        if a.full && b.full {
            return true;
        }
        let (u, v) = beside(way);
        let side = a.cell[way] as f64 + 1.0;
        let combs = &self.grid.combs[way];
        // from the last line of one to the first line of the other, or a slanted slot could slip through between them
        let from = if a.full || a.axis == way { side - 1e-6 } else { side - 1.0 + combs[a.cell[way]].at[FINE - 1] };
        let to = if b.full || b.axis == way { side + 1e-6 } else { side + combs[b.cell[way]].at[0] };
        (0..FINE * FINE).any(|k| {
            let mut place = [0; 3];
            place[u] = k % FINE;
            place[v] = k / FINE;
            self.reaches(a, way, place, true)
                && self.reaches(b, way, place, false)
                && along[way].covers(self.grid.line_of(way, a.cell, place), from, to)
        })
    }

    /// Whether a bit has material at the start or the end of its cube along `way`, on the line at this place
    fn reaches(&self, b: Bit, way: usize, place: [usize; 3], end: bool) -> bool {
        if b.full {
            return true;
        }
        let (u, v) = beside(b.axis);
        let mut at = place;
        // seen from another direction, the line of the bit that is nearest to that side
        at[way] = if end { FINE - 1 } else { 0 };
        let line = at[v] * FINE + at[u];
        let high = self.grid.combs[b.axis][b.cell[b.axis]].at[at[b.axis]];
        self.pieces[b.first..b.last].iter().filter(|p| p.line == line).any(|p| {
            if b.axis == way {
                if end { p.to > 1.0 - 1e-6 } else { p.from < 1e-6 }
            } else {
                p.from <= high && high <= p.to
            }
        })
    }

    /// Finds which bits go on into each other
    fn link(&mut self, along: &[Rows; 3]) {
        let mut pairs = Vec::new();
        for a in 0..self.bits.len() {
            let at = self.bits[a].cell;
            for way in 0..3 {
                if at[way] + 1 == self.grid.count[way] {
                    continue;
                }
                let mut next = at;
                next[way] += 1;
                let cell = self.grid.cell(next);
                for b in self.of_cell[cell]..self.of_cell[cell + 1] {
                    if self.touch(self.bits[a], self.bits[b], way, along) {
                        pairs.push((a, b));
                    }
                }
            }
        }
        self.take_links(&pairs);
    }

    fn take_links(&mut self, pairs: &[(usize, usize)]) {
        let mut from = vec![0; self.bits.len() + 1];
        for &(a, b) in pairs {
            from[a + 1] += 1;
            from[b + 1] += 1;
        }
        add_up(&mut from);
        let mut next = from.clone();
        let mut links = vec![0; 2 * pairs.len()];
        for &(a, b) in pairs {
            links[next[a]] = b;
            next[a] += 1;
            links[next[b]] = a;
            next[b] += 1;
        }
        self.links = links;
        self.link_from = from;
    }

    /// The bits that go on into this one
    pub fn linked(&self, b: usize) -> &[usize] {
        &self.links[self.link_from[b]..self.link_from[b + 1]]
    }

    /// Gives each bit its 27 points
    fn number_points(&mut self) {
        let n = self.grid.count.map(|x| x + 2);
        let all = n[0] * n[1] * n[2];
        let many = self.bits.len();
        let mut start = vec![0; all + 1];
        for b in &self.bits {
            for q in 0..27 {
                start[lattice(n, b, q) + 1] += 1;
            }
        }
        add_up(&mut start);
        let mut next = start.clone();
        let mut who = vec![0; 27 * many];
        for b in 0..many {
            for q in 0..27 {
                let k = lattice(n, &self.bits[b], q);
                who[next[k]] = 27 * b + q;
                next[k] += 1;
            }
        }
        self.places = Vec::new();
        self.points = vec![0; 27 * many];
        // where a bit stands in the list of the point at hand
        let mut stand = vec![NONE; many];
        let mut parent: Vec<usize> = Vec::new();
        for k in 0..all {
            let (from, to) = (start[k], start[k + 1]);
            if from == to {
                continue;
            }
            parent.clear();
            for i in from..to {
                parent.push(i - from);
                stand[who[i] / 27] = i - from;
            }
            for i in from..to {
                for &l in self.linked(who[i] / 27) {
                    let other = stand[l];
                    if other == NONE {
                        continue;
                    }
                    let (x, y) = (root(&mut parent, i - from), root(&mut parent, other));
                    parent[x] = y;
                }
            }
            let place = [k % n[0], k / n[0] % n[1], k / n[0] / n[1]];
            // the roots get their numbers in order, and the others look theirs up
            for i in from..to {
                if parent[i - from] == i - from {
                    self.points[who[i]] = self.places.len();
                    self.places.push(place);
                }
            }
            for i in from..to {
                let r = root(&mut parent, i - from);
                self.points[who[i]] = self.points[who[from + r]];
            }
            for i in from..to {
                stand[who[i] / 27] = NONE;
            }
        }
    }

    /// Where the line of a piece lies along another axis, from 0 to 1 in its cube
    #[inline]
    pub fn lies(&self, b: Bit, p: Piece, axis: usize) -> f64 {
        let (u, _) = beside(b.axis);
        self.grid.combs[axis][b.cell[axis]].at[if axis == u { p.line % FINE } else { p.line / FINE }]
    }
    /// How much of the cube the line of a piece stands for
    #[inline]
    fn stands_for(&self, cell: [usize; 3], axis: usize, p: Piece) -> f64 {
        let (u, v) = beside(axis);
        self.grid.combs[u][cell[u]].share[p.line % FINE] * self.grid.combs[v][cell[v]].share[p.line / FINE]
    }

    /// Which bits hang together, by a number for each
    pub fn bodies(&self) -> Vec<usize> {
        let mut of = vec![NONE; self.bits.len()];
        let mut count = 0;
        for first in 0..of.len() {
            if of[first] != NONE {
                continue;
            }
            let mut next = vec![first];
            of[first] = count;
            while let Some(b) = next.pop() {
                for &o in self.linked(b) {
                    if of[o] == NONE {
                        of[o] = count;
                        next.push(o);
                    }
                }
            }
            count += 1;
        }
        of
    }

    /// Leaves out what hangs together with nothing and is smaller than one cube, such as a sliver in a corner that no line
    /// connects with the rest. Points that only such bits have go too
    fn without_crumbs(mut self) -> Cubes {
        let body = self.bodies();
        let many = self.bits.len();
        let mut much = vec![0.0; many];
        for b in 0..many {
            much[body[b]] += self.bits[b].share;
        }
        let most = much.iter().fold(0.0f64, |a, &m| a.max(m));
        let keep: Vec<bool> = body.iter().map(|&b| much[b] >= most.min(1.0)).collect();
        if !keep.contains(&false) {
            return self;
        }
        let mut bits = Vec::new();
        let mut name = vec![0; many];
        let mut of_cell = vec![0];
        for w in self.of_cell.windows(2) {
            for b in w[0]..w[1] {
                if keep[b] {
                    name[b] = bits.len();
                    bits.push(self.bits[b]);
                }
            }
            of_cell.push(bits.len());
        }
        let mut pairs = Vec::new();
        for a in (0..many).filter(|&a| keep[a]) {
            for &b in self.linked(a) {
                if a < b {
                    pairs.push((name[a], name[b]));
                }
            }
        }
        self.bits = bits;
        self.of_cell = of_cell;
        self.take_links(&pairs);
        self.number_points();
        self
    }
}

/// The pieces of each cube along its own axis, sorted by cube. Those of a cube go from `start[c]` up to `start[c + 1]`
fn sorted_pieces(g: &Grid, along: &[Rows; 3], axes: &[Option<usize>]) -> (Vec<usize>, Vec<Piece>) {
    let mut start = vec![0; axes.len() + 1];
    each_piece(g, along, axes, |c, _| start[c + 1] += 1);
    add_up(&mut start);
    let mut all = vec![Piece { line: 0, from: 0.0, to: 0.0 }; start[axes.len()]];
    let mut next = start.clone();
    each_piece(g, along, axes, |c, p| {
        all[next[c]] = p;
        next[c] += 1;
    });
    (start, all)
}

fn each_piece(g: &Grid, along: &[Rows; 3], axes: &[Option<usize>], mut take: impl FnMut(usize, Piece)) {
    for axis in 0..3 {
        let (u, v) = beside(axis);
        let wide = g.count[u] * FINE;
        for t in &along[axis].all {
            let mut at = [0; 3];
            at[u] = t.line % wide / FINE;
            at[v] = t.line / wide / FINE;
            let line = t.line / wide % FINE * FINE + t.line % wide % FINE;
            let last = (t.to.max(0.0).ceil() as usize).min(g.count[axis]);
            for k in t.from.max(0.0).floor() as usize..last {
                at[axis] = k;
                let c = g.cell(at);
                if axes[c] != Some(axis) {
                    continue;
                }
                let (from, to) = ((t.from - k as f64).max(0.0), (t.to - k as f64).min(1.0));
                if !(to - from > 1e-6) {
                    continue;
                }
                take(c, Piece { line, from, to });
            }
        }
    }
}

impl Grid {
    /// The narrowest slot, seen along the lines that cross it. A groove that is much shallower than a cube or the edge of a
    /// large round hole takes less than half of a row of cubes, and is none
    fn slot(&self, along: &[Rows; 3]) -> Option<f64> {
        let mut out: Option<f64> = None;
        for axis in 0..3 {
            let (u, v) = beside(axis);
            // how much of the row lies on such lines, and how wide the gaps are on average
            let mut rows = vec![(0.0, 0.0); self.count[u] * self.count[v]];
            let wide = self.count[u] * FINE;
            for line in 0..wide * self.count[v] * FINE {
                let mut least = 1.0f64;
                let own = &along[axis].all[along[axis].start[line]..along[axis].start[line + 1]];
                for w in own.windows(2) {
                    let gap = w[1].from - w[0].to;
                    // bodies that touch have no slot between them
                    if gap > 1e-6 {
                        least = least.min(gap);
                    }
                }
                if least == 1.0 {
                    continue;
                }
                let (i, j) = (line % wide / FINE, line / wide / FINE);
                let share = self.combs[u][i].share[line % wide % FINE] * self.combs[v][j].share[line / wide % FINE];
                let row = &mut rows[j * self.count[u] + i];
                row.0 += share;
                row.1 += share * least;
            }
            for (much, wide) in rows {
                if much >= 0.5 {
                    let w = wide / much;
                    out = Some(out.map_or(w, |o| o.min(w)));
                }
            }
        }
        out
    }
}

/// The place of one of the 27 points around a bit, counted through the whole lattice
fn lattice(n: [usize; 3], b: &Bit, q: usize) -> usize {
    ((b.cell[2] + q / 9) * n[1] + b.cell[1] + q / 3 % 3) * n[0] + b.cell[0] + q % 3
}
