//! The bodies of a mesh, the hollow spaces in them, and the bodies that are inside out

use bloodcad_kernel::{Bounds, V3};
use rustc_hash::FxHashMap;

use super::{Mesh, bounds_of};

/// A hollow space inside a mesh without a way out
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cavity {
    pub volume: f64,
    pub bounds: Bounds,
}

/// Which way a closed shell faces
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    /// The outside of a body
    Outward,
    /// The wall of a hollow space inside a body
    Cavity,
    /// Inside out, with no material around it
    Inward,
}

/// Triangles that hang together. The volume is negative if they face inward
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shell {
    pub volume: f64,
    pub bounds: Bounds,
    pub facing: Facing,
}

impl Shell {
    fn faces_inward(&self) -> bool {
        let long = self.bounds.size().len();
        // a sheet with two sides encloses nothing but rounding
        self.volume < -1e-12 * long * long * long
    }
}

/// The shells of a mesh, and the number of the shell of each triangle
#[derive(Clone, Debug)]
pub(crate) struct Shells {
    pub list: Vec<Shell>,
    pub of: Vec<u32>,
}

impl Shells {
    pub fn of(m: &Mesh) -> Self {
        // shells that meet in a point count as one, so that each is closed if the mesh is
        let mut groups = Groups::new(m.points.len());
        for &[a, b, c] in &m.corners {
            groups.join(a, b);
            groups.join(a, c);
        }
        let mut known: FxHashMap<u32, u32> = FxHashMap::default();
        let mut shells = Self {
            list: Vec::new(),
            of: Vec::with_capacity(m.corners.len()),
        };
        let mut from = Vec::new();
        for (corners, places) in m.corners.iter().zip(m.triangles()) {
            let k = *known.entry(groups.root(corners[0])).or_insert_with(|| {
                from.push(places[0]);
                shells.list.push(Shell {
                    volume: 0.0,
                    bounds: Bounds::NONE,
                    facing: Facing::Outward,
                });
                shells.list.len() as u32 - 1
            });
            let [a, b, c] = places.map(|p| p - from[k as usize]);
            let shell = &mut shells.list[k as usize];
            shell.volume += a.dot(b.cross(c)) / 6.0;
            shell.bounds = shell.bounds.join(bounds_of(places));
            shells.of.push(k);
        }
        // an open surface has no inside
        if m.open_edges() == 0 {
            shells.find_inward(m);
        }
        shells
    }

    /// Tells cavities from bodies that are inside out, by the material around them
    fn find_inward(&mut self, m: &Mesh) {
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); self.list.len()];
        for (t, &k) in self.of.iter().enumerate() {
            if self.list[k as usize].faces_inward() {
                members[k as usize].push(t);
            }
        }
        if members.iter().all(Vec::is_empty) {
            return;
        }
        let columns = Columns::of(m);
        for (k, members) in members.iter().enumerate() {
            if members.is_empty() {
                continue;
            }
            // places where two shells touch are uncertain, so most of a few places decide
            let asked = members.iter().step_by((members.len() / 9).max(1));
            let count = asked.len();
            let inside = asked.filter(|&&t| {
                let [a, b, c] = m.triangle(t);
                columns.depth(m, &self.of, k as u32, (a + b + c) * (1.0 / 3.0)) > 0
            });
            self.list[k].facing = if 2 * inside.count() > count {
                Facing::Cavity
            } else {
                Facing::Inward
            };
        }
    }

    /// The sealed hollow spaces, the largest first
    ///
    /// They cannot be seen from outside, and nothing that is in them can be taken out
    pub fn cavities(&self) -> Vec<Cavity> {
        let inner = self.list.iter().filter(|s| s.facing == Facing::Cavity);
        let mut list: Vec<Cavity> = inner
            .map(|s| Cavity {
                volume: -s.volume,
                bounds: s.bounds,
            })
            .collect();
        list.sort_by(|a, b| b.volume.total_cmp(&a.volume));
        list
    }

    /// The largest body that is inside out
    pub fn inward(&self) -> Option<&Shell> {
        // the first of several that are equal
        let inward = self.list.iter().filter(|s| s.facing == Facing::Inward);
        inward.min_by(|a, b| a.volume.total_cmp(&b.volume))
    }
}

/// Triangles by where they are seen from above, to find those over a place
struct Columns {
    low: V3,
    cell: f64,
    wide: usize,
    /// Where the triangles of each cell start in the list
    start: Vec<usize>,
    list: Vec<u32>,
}

/// The most entries in the lists of all cells, for so many triangles
fn most_in_cells(triangles: usize) -> usize {
    4 * triangles + 4_000_000
}

impl Columns {
    fn of(m: &Mesh) -> Self {
        let b = m.bounds();
        let wide = (m.corners.len() as f64).sqrt().clamp(1.0, 256.0) as usize;
        let grid = |wide: usize| Self {
            low: b.low,
            cell: b.size().x.max(b.size().y).max(1e-9) / wide as f64,
            wide,
            start: Vec::new(),
            list: Vec::new(),
        };
        let mut out = grid(wide);
        // large triangles lie over very many cells, so they get fewer and larger ones. With one cell
        // each triangle counts once
        let most = most_in_cells(m.corners.len());
        while out.wide > 1 && out.count(m) > most {
            out = grid(out.wide / 2);
        }
        let mut start = vec![0; out.wide * out.wide + 1];
        for places in m.triangles() {
            out.cells_under(places)
                .for_each(|cell| start[cell + 1] += 1);
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut next = start.clone();
        let mut list = vec![0; start[start.len() - 1]];
        for (t, places) in m.triangles().enumerate() {
            for cell in out.cells_under(places) {
                list[next[cell]] = t as u32;
                next[cell] += 1;
            }
        }
        Self { start, list, ..out }
    }

    /// The first and the last cell below a triangle in each direction
    fn span_of(&self, triangle: [V3; 3]) -> [[usize; 2]; 2] {
        let b = bounds_of(triangle);
        [self.cell_of(b.low), self.cell_of(b.high)]
    }

    /// How many entries the lists of all cells have together
    fn count(&self, m: &Mesh) -> usize {
        let cells = m.triangles().map(|places| {
            let [[x0, y0], [x1, y1]] = self.span_of(places);
            (x1 - x0 + 1) * (y1 - y0 + 1)
        });
        cells.sum()
    }

    fn cells_under(&self, triangle: [V3; 3]) -> impl Iterator<Item = usize> + use<> {
        let [[x0, y0], [x1, y1]] = self.span_of(triangle);
        let wide = self.wide;
        (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| y * wide + x))
    }

    fn cell_of(&self, p: V3) -> [usize; 2] {
        let last = (self.wide - 1) as f64;
        [p.x - self.low.x, p.y - self.low.y]
            .map(|d| (d / self.cell).floor().clamp(0.0, last) as usize)
    }

    /// How many bodies are around a place, less the cavities there. The shell `but` does not count
    fn depth(&self, m: &Mesh, of: &[u32], but: u32, p: V3) -> i64 {
        let [x, y] = self.cell_of(p);
        let i = y * self.wide + x;
        let mut sum = 0;
        for &t in &self.list[self.start[i]..self.start[i + 1]] {
            if of[t as usize] == but {
                continue;
            }
            let q = m.triangle(t as usize);
            let sides = [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])];
            if sides.iter().filter(|(a, b)| passes(*a, *b, p)).count() % 2 == 0 {
                continue;
            }
            let n = (q[1] - q[0]).cross(q[2] - q[0]);
            // the triangle over or under the place, by the side of its plane that the place is on
            if n.z != 0.0 && (p - q[0]).dot(n) / n.z < 0.0 {
                sum += if n.z > 0.0 { 1 } else { -1 };
            }
        }
        sum
    }
}

/// Whether a ray along x from a place passes a line, seen from above
///
/// Both triangles at an edge get the same answer, so a place on the edge is in exactly one of them
fn passes(one: V3, two: V3, p: V3) -> bool {
    if (one.y > p.y) == (two.y > p.y) {
        return false;
    }
    let (a, b) = if one.y < two.y {
        (one, two)
    } else {
        (two, one)
    };
    (b.x - a.x) * (p.y - a.y) > (p.x - a.x) * (b.y - a.y)
}

/// Points in groups that grow together. The lowest number of a group stands for it
struct Groups(Vec<u32>);

impl Groups {
    fn new(points: usize) -> Self {
        Self((0..points as u32).collect())
    }

    /// The root of a point's group. Shortens the way there for the next time
    fn root(&mut self, mut at: u32) -> u32 {
        let parent = &mut self.0;
        while parent[at as usize] != at {
            parent[at as usize] = parent[parent[at as usize] as usize];
            at = parent[at as usize];
        }
        at
    }

    fn join(&mut self, a: u32, b: u32) {
        let (p, q) = (self.root(a), self.root(b));
        self.0[p.max(q) as usize] = p.min(q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{at, block};

    #[test]
    fn wide_triangles_over_each_other_take_little_memory() {
        // three thousand plates, each with four triangles that lie over all cells
        let mut h = block(at(0.0, 0.0, -10.0), at(100.0, 100.0, -1.0))
            .with_cavity(at(40.0, 40.0, -7.0), at(60.0, 60.0, -4.0));
        for i in 0..3000 {
            let low = f64::from(i) * 0.02;
            h.block(at(0.0, 0.0, low), at(100.0, 100.0, low + 0.01));
        }
        let m = h.mesh().unwrap();
        let columns = Columns::of(&m);
        assert!(columns.wide > 1 && columns.list.len() <= most_in_cells(m.corners.len()));
        let cavities = Shells::of(&m).cavities();
        assert_eq!(cavities.len(), 1);
        assert!((cavities[0].volume - 1200.0).abs() < 1e-6);
    }
}
