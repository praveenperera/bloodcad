//! What a part has in each cell of the lattice, cut exactly at its surface
//!
//! Material in one cell that does not hang together there is two bits, such as the walls beside a
//! slot. Each bit moves on its own, so the two sides of a slot are never glued, however narrow it is

use bloodcad_kernel::{V3, in_parallel};

use crate::bend::lattice::{Cell, EDGES, Frame, Lattice, crossing};
use crate::bend::skin::Skin;

/// Less of a cell than this is rounding
const NOTHING: f64 = 1e-13;

/// Integrals over the volume of one corner's share times another one's, in the order of `PAIRS`
pub(crate) type Moments = [f64; 10];

/// Where the product of the shares of corners `i` and `j` stands in [`Moments`]
pub(crate) const PAIRS: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 4, 5, 6], [2, 5, 7, 8], [3, 6, 8, 9]];

/// Material in one cell that hangs together there
#[derive(Clone, Debug)]
pub(crate) struct Bit {
    pub(crate) cell: u32,
    pub(crate) volume: f64,
    pub(crate) moments: Moments,
}

/// A piece of a triangle of the surface in one cell. Its corners are shares of those of the cell
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub(crate) triangle: u32,
    pub(crate) bit: u32,
    pub(crate) outline: Vec<[f64; 4]>,
    /// For each corner, the side of the triangle that the outline follows up to the next one, or
    /// [`CUT`] along a face of the cell
    pub(crate) sides: Vec<u8>,
}

/// The side of an outline that only the cell makes
pub(crate) const CUT: u8 = 3;

/// All bits of a part, and which of them go on into each other
#[derive(Clone, Debug)]
pub(crate) struct Bits {
    pub(crate) all: Vec<Bit>,
    /// The bits of each cell, from `of_cell[c]` up to `of_cell[c + 1]`
    pub(crate) of_cell: Vec<u32>,
    pub(crate) pieces: Vec<Piece>,
    /// The pieces of each cell, from `pieces_of[c]` up to `pieces_of[c + 1]`
    pub(crate) pieces_of: Vec<u32>,
    /// Two bits that go on into each other, with the face between them: the corner of the first
    /// one's cell, and that of the second one's, that the face lacks
    pub(crate) links: Vec<[(u32, u8); 2]>,
    /// The bit around each corner of each cell that lies in the material
    pub(crate) at_corner: Vec<[Option<u32>; 4]>,
}

/// The surface runs so close to a corner of the lattice that rounding decides. Another turn of the
/// lattice helps
#[derive(Clone, Copy, Debug)]
pub(crate) struct TooClose;

/// Where a side of a piece comes from
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rim {
    /// From this side of the triangle
    Side(u8),
    /// From the face of the cell that lacks this corner
    Face(u8),
}

type Outline = Vec<([f64; 4], Rim)>;

/// The part of a triangle that lies in the cell, with each corner's rim up to the next one
fn clipped(corners: [[f64; 4]; 3]) -> Outline {
    let mut now: Outline = (0..3).map(|j| (corners[j], Rim::Side(j as u8))).collect();
    for k in 0..4 {
        if now.iter().all(|(p, _)| p[k] >= 0.0) {
            continue;
        }
        let mut next = Outline::with_capacity(now.len() + 1);
        for (i, &(a, rim)) in now.iter().enumerate() {
            let (b, _) = now[(i + 1) % now.len()];
            let meet = || {
                // from the same end for both ways, so that neighbors get the same place
                let (p, q) = if a[k] < b[k] { (a, b) } else { (b, a) };
                let t = p[k] / (p[k] - q[k]);
                let mut at = std::array::from_fn(|i| p[i] + (q[i] - p[i]) * t);
                at[k] = 0.0;
                at
            };
            match (a[k] >= 0.0, b[k] >= 0.0) {
                (true, true) => next.push((a, rim)),
                (true, false) => next.extend([(a, rim), (meet(), Rim::Face(k as u8))]),
                (false, true) => next.push((meet(), rim)),
                (false, false) => {}
            }
        }
        now = next;
        if now.len() < 3 {
            return Outline::new();
        }
    }
    now
}

/// Groups of numbers that belong together
pub(crate) struct Groups(Vec<u32>);

impl Groups {
    pub(crate) fn new(count: usize) -> Self {
        Self((0..count as u32).collect())
    }

    pub(crate) fn first_of(&mut self, mut n: usize) -> usize {
        while self.0[n] as usize != n {
            self.0[n] = self.0[self.0[n] as usize];
            n = self.0[n] as usize;
        }
        n
    }

    pub(crate) fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.first_of(a), self.first_of(b));
        self.0[a.max(b)] = a.min(b) as u32;
    }
}

/// Six times the volume of a tetrahedron from corner 0 of the cell, as a share of that of the cell
fn cone([a, b, c]: [&[f64; 4]; 3]) -> f64 {
    a[1] * (b[2] * c[3] - b[3] * c[2]) - a[2] * (b[1] * c[3] - b[3] * c[1])
        + a[3] * (b[1] * c[2] - b[2] * c[1])
}

/// Adds the integrals over a tetrahedron from corner 0 of the cell, for a cell of volume 1
fn add_cone(m: &mut Moments, corners: [&[f64; 4]; 3], sign: f64) {
    let v = cone(corners) * sign / 20.0;
    let start = [1.0, 0.0, 0.0, 0.0];
    let all = [&start, corners[0], corners[1], corners[2]];
    let sum: [f64; 4] = std::array::from_fn(|k| all.iter().map(|p| p[k]).sum());
    for i in 0..4 {
        for j in i..4 {
            let own: f64 = all.iter().map(|p| p[i] * p[j]).sum();
            m[PAIRS[i][j]] += v * (own + sum[i] * sum[j]);
        }
    }
}

/// The volume from its integrals, as all shares add up to 1
pub(crate) fn volume_of(m: &Moments) -> f64 {
    let mut sum = 0.0;
    for row in PAIRS {
        for at in row {
            sum += m[at];
        }
    }
    sum
}

/// Integrals over a whole cell of volume 1
const WHOLE: Moments = {
    let (own, other) = (0.1, 0.05);
    [own, other, other, other, own, other, other, own, other, own]
};

/// What one cell has in it
struct Content {
    /// For a cell of volume 1
    bits: Vec<Moments>,
    /// Each with the faces of the cell that a side of it lies in
    pieces: Vec<(Piece, u8)>,
    /// The bits around the corners of the cell that lie in the material
    at_corner: [Option<u32>; 4],
}

impl Content {
    fn of(s: &Skin, l: &Lattice, c: &Cell, is_glued: bool) -> Result<Self, TooClose> {
        let inside = c.corners.map(|n| l.corners[n as usize].is_inside);
        let places = l.places(c);
        let frame = Frame::new(places);
        let mut pieces: Vec<(u32, Outline)> = Vec::new();
        for &t in &c.triangles {
            let outline = clipped(s.places(t).map(|p| frame.shares(p)));
            if !outline.is_empty() {
                pieces.push((t, outline));
            }
        }
        if pieces.is_empty() {
            if inside != [inside[0]; 4] {
                return Err(TooClose);
            }
            let bits = if inside[0] { vec![WHOLE] } else { Vec::new() };
            return Ok(Self {
                bits,
                pieces: Vec::new(),
                at_corner: inside.map(|is| is.then_some(0)),
            });
        }
        let count = pieces.len();
        let of_triangle = |t: u32| pieces.iter().position(|(own, _)| *own == t);
        // the pieces, and then the four corners
        let mut groups = Groups::new(count + 4);
        for (n, (t, outline)) in pieces.iter().enumerate() {
            for (_, rim) in outline {
                if let Rim::Side(j) = rim {
                    let other = s.beside[*t as usize][*j as usize];
                    if let Some(other) = of_triangle(other) {
                        groups.join(n, other);
                    }
                }
            }
        }
        // along each edge, material and air take turns
        let mut last_edge: Vec<[(f64, usize); 2]> = Vec::new();
        for [i, j] in EDGES {
            let is_forward = c.corners[i] < c.corners[j];
            let (from, to) = if is_forward { (i, j) } else { (j, i) };
            let mut met: Vec<(f64, usize)> = Vec::new();
            for (n, (t, _)) in pieces.iter().enumerate() {
                if let Some(at) = crossing(s, *t, places[from], places[to]) {
                    met.push((if is_forward { at } else { 1.0 - at }, n));
                }
            }
            met.sort_by(|a, b| a.0.total_cmp(&b.0));
            if inside[i] ^ inside[j] ^ (met.len() % 2 == 1) {
                return Err(TooClose);
            }
            if inside[i] {
                met.insert(0, (0.0, count + i));
            }
            if inside[j] {
                met.push((1.0, count + j));
            }
            for &[a, b] in met.as_chunks::<2>().0 {
                groups.join(a.1, b.1);
                if [i, j] == [2, 3] {
                    last_edge.push([a, b]);
                }
            }
        }
        // what closes a bit are its pieces, and its shares of the faces of the cell. Seen from
        // corner 0 and, within the face beyond it, from corner 1, only these sides count
        let mut sums = vec![Moments::default(); count + 4];
        let beyond = [0.0, 1.0, 0.0, 0.0];
        for (n, (_, outline)) in pieces.iter().enumerate() {
            let own = groups.first_of(n);
            for i in 1..outline.len() - 1 {
                let corners = [&outline[0].0, &outline[i].0, &outline[i + 1].0];
                add_cone(&mut sums[own], corners, frame.sign);
            }
            for (i, (p, rim)) in outline.iter().enumerate() {
                if *rim == Rim::Face(0) {
                    let q = &outline[(i + 1) % outline.len()].0;
                    add_cone(&mut sums[own], [&beyond, q, p], frame.sign);
                }
            }
        }
        for [a, b] in last_edge {
            let own = groups.first_of(a.1);
            let at = |x: f64| [0.0, 0.0, 1.0 - x, x];
            add_cone(&mut sums[own], [&beyond, &at(a.0), &at(b.0)], 1.0);
        }
        // a surface that closes nothing off is a hole in what is around it
        let volumes: Vec<f64> = sums.iter().map(volume_of).collect();
        let is_first: Vec<bool> = (0..count + 4).map(|n| groups.first_of(n) == n).collect();
        for n in (0..count).filter(|&n| is_first[n] && volumes[n] < -NOTHING) {
            let around = around_hole(s, &places, &pieces, &inside, &mut groups, n, &volumes);
            groups.join(n, around.ok_or(TooClose)?);
        }
        let mut joined = vec![Moments::default(); count + 4];
        for (n, sum) in sums.iter().enumerate() {
            let own = if is_glued { 0 } else { groups.first_of(n) };
            for (to, x) in joined[own].iter_mut().zip(sum) {
                *to += x;
            }
        }
        let mut numbers = vec![None; count + 4];
        let mut bits = Vec::new();
        for (n, m) in joined.into_iter().enumerate() {
            let volume = volume_of(&m);
            if !(-1e-9..=1.0 + 1e-9).contains(&volume) {
                return Err(TooClose);
            }
            if volume > NOTHING {
                numbers[n] = Some(bits.len() as u32);
                bits.push(m);
            }
        }
        let mut number = |n: usize| {
            let own = if is_glued { 0 } else { groups.first_of(n) };
            numbers[own]
        };
        let at_corner = std::array::from_fn(|k| inside[k].then(|| number(count + k)).flatten());
        let mut out = Vec::new();
        for (n, (t, outline)) in pieces.into_iter().enumerate() {
            let Some(bit) = number(n) else { continue };
            let faces = outline.iter().fold(0, |all, (_, rim)| match rim {
                Rim::Face(k) => all | 1 << k,
                Rim::Side(_) => all,
            });
            let side = |rim| match rim {
                Rim::Side(j) => j,
                Rim::Face(_) => CUT,
            };
            let (outline, sides) = outline.into_iter().map(|(p, rim)| (p, side(rim))).unzip();
            let piece = Piece {
                triangle: t,
                bit,
                outline,
                sides,
            };
            out.push((piece, faces));
        }
        Ok(Self {
            bits,
            pieces: out,
            at_corner,
        })
    }
}

/// The group whose material lies around a hole that touches no edge of the cell
fn around_hole(
    s: &Skin,
    places: &[V3; 4],
    pieces: &[(u32, Outline)],
    inside: &[bool; 4],
    groups: &mut Groups,
    hole: usize,
    volumes: &[f64],
) -> Option<usize> {
    let middle = |outline: &Outline| {
        let mut at = V3::default();
        for (p, _) in outline {
            for k in 0..4 {
                at = at + places[k] * (p[k] / outline.len() as f64);
            }
        }
        at
    };
    let count = pieces.len();
    // from the surface of the hole into the material, straight to something else that is known
    let targets: Vec<(usize, V3)> = (0..4)
        .filter(|&k| inside[k])
        .map(|k| (count + k, places[k]))
        .chain(pieces.iter().enumerate().map(|(n, (_, o))| (n, middle(o))))
        .collect();
    let own: Vec<usize> = (0..count).filter(|&n| groups.first_of(n) == hole).collect();
    for &n in own.iter().take(12) {
        let from = middle(&pieces[n].1);
        let out = s.normal(pieces[n].0);
        for &(target, to) in &targets {
            let group = groups.first_of(target);
            if group == hole || volumes[group] <= NOTHING || out.dot(to - from) >= 0.0 {
                continue;
            }
            let is_free = pieces
                .iter()
                .enumerate()
                .all(|(m, (t, _))| m == n || m == target || crossing(s, *t, from, to).is_none());
            let faces_us = target >= count || s.normal(pieces[target].0).dot(to - from) > 0.0;
            if is_free && faces_us {
                return Some(group);
            }
        }
    }
    // with a single bit around, there is no doubt
    let mut others = (0..count + 4).filter(|&n| volumes[n] > NOTHING);
    let only = others.next()?;
    others.next().is_none().then_some(only)
}

impl Bits {
    /// Cuts every cell of the lattice at the surface
    ///
    /// `is_glued` takes all material in one cell as one bit, which is wrong for a part with slots.
    /// Tests use it to see that this mistake is caught
    pub(crate) fn new(s: &Skin, l: &Lattice, is_glued: bool) -> Result<Self, TooClose> {
        let chunks: Vec<&[Cell]> = l.cells.chunks(256).collect();
        let contents = in_parallel(&chunks, |cells| {
            let each = cells.iter().map(|c| Content::of(s, l, c, is_glued));
            each.collect::<Result<Vec<Content>, TooClose>>()
        });
        let mut out = Self {
            all: Vec::new(),
            of_cell: vec![0],
            pieces: Vec::new(),
            pieces_of: vec![0],
            links: Vec::new(),
            at_corner: Vec::new(),
        };
        // the faces between cells by their corners, with what touches them on the first side
        let mut faces: Faces = Faces::new();
        let mut n = 0;
        for content in contents {
            for content in content? {
                let c = &l.cells[n];
                let volume = Frame::new(l.places(c)).volume;
                let first = out.all.len() as u32;
                out.link(&mut faces, c, &content, first);
                out.all.extend(content.bits.iter().map(|m| Bit {
                    cell: n as u32,
                    volume: volume_of(m) * volume,
                    moments: m.map(|x| x * volume),
                }));
                let pieces = content.pieces.into_iter();
                out.pieces.extend(pieces.map(|(piece, _)| Piece {
                    bit: first + piece.bit,
                    ..piece
                }));
                out.at_corner
                    .push(content.at_corner.map(|b| b.map(|b| first + b)));
                out.of_cell.push(out.all.len() as u32);
                out.pieces_of.push(out.pieces.len() as u32);
                n += 1;
            }
        }
        let volume = out.all.iter().map(|b| b.volume).sum::<f64>();
        if ((volume - s.volume()) / s.volume()).abs() > 1e-9 {
            return Err(TooClose);
        }
        Ok(out)
    }

    fn link(&mut self, faces: &mut Faces, c: &Cell, content: &Content, first: u32) {
        for lacks in 0..4u8 {
            let mut touching: Vec<(Touch, u32)> = Vec::new();
            for (piece, faces) in &content.pieces {
                if faces >> lacks & 1 == 1 {
                    touching.push((Touch::Triangle(piece.triangle), first + piece.bit));
                }
            }
            let mut corners = [0; 3];
            let own = (0..4).filter(|&k| k != usize::from(lacks));
            for (to, k) in corners.iter_mut().zip(own) {
                *to = c.corners[k];
                if let Some(bit) = content.at_corner[k] {
                    touching.push((Touch::Corner(c.corners[k]), first + bit));
                }
            }
            corners.sort_unstable();
            let Some((other, there)) = faces.remove(&corners) else {
                faces.insert(corners, (lacks, touching));
                continue;
            };
            let from = self.links.len();
            for (touch, a) in &there {
                for (own, b) in &touching {
                    if touch == own {
                        let link = [(*a, other), (*b, lacks)];
                        if !self.links[from..].contains(&link) {
                            self.links.push(link);
                        }
                    }
                }
            }
        }
    }

    /// The bit around a place in a cell, or none in the air
    pub(crate) fn around(&self, s: &Skin, l: &Lattice, cell: usize, at: V3) -> Option<u32> {
        let own = self.of_cell[cell]..self.of_cell[cell + 1];
        if own.is_empty() {
            return None;
        }
        let c = &l.cells[cell];
        let to = l.places(c)[0];
        let mut first: Option<(f64, u32)> = None;
        let mut is_inside = l.corners[c.corners[0] as usize].is_inside;
        for &t in &c.triangles {
            if let Some(x) = crossing(s, t, at, to) {
                is_inside = !is_inside;
                if first.is_none_or(|(least, _)| x < least) {
                    first = Some((x, t));
                }
            }
        }
        if !is_inside {
            return None;
        }
        if own.len() == 1 {
            return Some(own.start);
        }
        let Some((_, t)) = first else {
            return self.at_corner[cell][0];
        };
        let pieces = self.pieces_of[cell] as usize..self.pieces_of[cell + 1] as usize;
        let mut pieces = self.pieces[pieces].iter();
        pieces.find(|p| p.triangle == t).map(|p| p.bit)
    }

    /// How much of its cell a bit fills
    pub(crate) fn share(&self, l: &Lattice, b: usize) -> f64 {
        let cell = &l.cells[self.all[b].cell as usize];
        self.all[b].volume / Frame::new(l.places(cell)).volume
    }
}

type Faces = std::collections::HashMap<[u32; 3], (u8, Vec<(Touch, u32)>)>;

/// Something in a face between two cells that both of them see
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Touch {
    Corner(u32),
    Triangle(u32),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bend::skin::Turn;
    use bloodcad_kernel::{BoxPosition, RoundOptions, Solid, block, cylinder, v3};

    /// Bits, links, and bodies that hang together over the links
    fn cut(solid: &Solid, size: f64, rounds: u8) -> (Bits, Lattice, usize) {
        let s = Skin::new(solid, Turn::number(0));
        let mut l = Lattice::new(&s, size);
        l.refine_all(&s, rounds);
        let bits = Bits::new(&s, &l, false).unwrap();
        let mut groups = Groups::new(bits.all.len());
        for [a, b] in &bits.links {
            groups.join(a.0 as usize, b.0 as usize);
        }
        let bodies = (0..bits.all.len()).filter(|&n| groups.first_of(n) == n);
        let bodies = bodies.count();
        (bits, l, bodies)
    }

    fn boxed(size: V3, center: V3) -> Solid {
        block(size, BoxPosition::Center(center)).unwrap()
    }

    #[test]
    fn a_box_keeps_its_volume_and_its_balance() {
        let solid = boxed(v3(10.0, 6.0, 1.3), v3(3.0, 2.0, 1.0));
        for (size, rounds) in [(5.0, 0), (2.0, 1), (3.0, 4)] {
            let (bits, l, bodies) = cut(&solid, size, rounds);
            let turn = Turn::number(0);
            let mut middle = V3::default();
            for b in &bits.all {
                let places = l.places(&l.cells[b.cell as usize]);
                for (row, at) in PAIRS.iter().zip(places) {
                    let much: f64 = row.iter().map(|&k| b.moments[k]).sum();
                    middle = middle + at * (much / 78.0);
                }
            }
            assert!((turn.back(middle) - v3(3.0, 2.0, 1.0)).len() < 1e-9);
            assert_eq!(bodies, 1);
        }
    }

    #[test]
    fn a_slot_parts_the_walls_beside_it_and_ends_where_it_ends() {
        // two plates that a bridge at one end holds together, with a slot of 0.02 mm between them
        let whole = boxed(v3(20.0, 4.0, 2.02), v3(0.0, 0.0, 0.0));
        let slot = boxed(v3(18.0, 5.0, 0.02), v3(2.0, 0.0, 0.0));
        let (_, _, bodies) = cut(&whole.cut(&slot).unwrap(), 3.0, 0);
        assert_eq!(bodies, 1);
        let through = boxed(v3(30.0, 5.0, 0.02), v3(2.0, 0.0, 0.0));
        let (bits, _, bodies) = cut(&whole.cut(&through).unwrap(), 3.0, 0);
        assert_eq!(bodies, 2);
        assert!((bits.all.iter().map(|b| b.volume).sum::<f64>() - 160.0).abs() < 1e-6);
    }

    #[test]
    fn a_hole_that_no_edge_of_the_lattice_meets_is_a_hole() {
        // most of these thin holes pass between the corners of the lattice
        let mut solid = boxed(v3(12.0, 12.0, 8.0), v3(0.0, 0.0, 4.0));
        for k in 0..5 {
            let options = RoundOptions {
                at: v3(2.1 * f64::from(k) - 4.0, 1.3 * f64::from(k) - 3.0, -1.0),
                ..RoundOptions::default()
            };
            let pin = cylinder(0.15, 10.0, options).unwrap();
            solid = solid.cut(&pin).unwrap();
        }
        let hollow = boxed(v3(0.1, 0.1, 0.1), v3(5.0, -5.0, 2.0));
        let solid = solid.cut(&hollow).unwrap();
        let (bits, _, bodies) = cut(&solid, 4.0, 0);
        assert_eq!(bodies, 1);
        assert!((bits.all.iter().map(|b| b.volume).sum::<f64>() - solid.volume()).abs() < 1e-6);
    }
}
