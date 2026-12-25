//! The closed surfaces of a mesh

use std::f64::consts::PI;
use std::sync::Arc;

use rustc_hash::FxHashMap;

use crate::contact::Groups;
use crate::mesh::{Mesh, Triangle};
use crate::point::{Bounds, Point};
use crate::tree::Tree;
use crate::trig::atan2;

/// The closed surfaces of a mesh. A body has one that faces outward and one more for each hollow inside
#[derive(Clone, Debug)]
pub(super) struct Skins {
    /// At least one
    pub all: Vec<Skin>,
    /// The surface of each triangle
    of: Vec<u32>,
    /// The numbers of the triangles, those of one surface beside each other
    sorted: Vec<u32>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Skin {
    pub volume: f64,
    /// The ways through it
    pub tunnels: i64,
    /// One of its triangles
    first: u32,
    /// Its place among the sorted ones
    from: u32,
    to: u32,
}

impl Skin {
    pub(super) fn is_body(&self) -> bool {
        self.volume > 0.0
    }
}

/// Which triangle goes on beyond each side, and which of its own sides that is
pub(super) type Beyond = Vec<(u32, u32)>;

/// All sides that go from one corner to another
#[derive(Clone, Copy)]
struct Same {
    last: u32,
    count: u32,
}

/// The triangle that goes on beyond each side, through the material when more than two meet at an edge. Bodies that touch
/// there stay apart. Nothing when some edge has more triangles on one side than on the other
pub(super) fn beyond(mesh: &Mesh) -> Option<Beyond> {
    let triangles = mesh.triangles();
    let mut sides: FxHashMap<(u32, u32), Same> = FxHashMap::default();
    sides.reserve(3 * triangles.len());
    // the side before each one with the same ends
    let mut before: Vec<Option<u32>> = Vec::with_capacity(3 * triangles.len());
    for t in triangles {
        for k in 0..3 {
            let own = before.len() as u32;
            let same = sides.entry((t.ids[k], t.ids[(k + 1) % 3])).or_insert(Same {
                last: own,
                count: 0,
            });
            before.push((same.count > 0).then_some(same.last));
            *same = Same {
                last: own,
                count: same.count + 1,
            };
        }
    }
    let mut out = Vec::with_capacity(before.len());
    for t in triangles {
        for k in 0..3 {
            let ends = (t.ids[k], t.ids[(k + 1) % 3]);
            let other = sides.get(&(ends.1, ends.0))?;
            if sides.get(&ends)?.count != other.count {
                return None;
            }
            let best = if other.count == 1 {
                other.last
            } else {
                next_through(triangles, &before, t, k, other.last)
            };
            out.push((best / 3, best % 3));
        }
    }
    Some(out)
}

/// The first of several sides that is met when a face turns around its own side `k` through the material
fn next_through(
    triangles: &[Triangle],
    before: &[Option<u32>],
    t: &Triangle,
    k: usize,
    last: u32,
) -> u32 {
    let along = t.at[(k + 1) % 3] - t.at[k];
    let own = t.at[(k + 2) % 3] - t.at[k];
    let side = own - along * (own.dot(along) / along.dot(along));
    let inward = -t.cross();
    let (mut best, mut least) = (last, f64::INFINITY);
    let mut next = Some(last);
    while let Some(at) = next {
        let far = triangles[at as usize / 3].at[(at as usize % 3 + 2) % 3] - t.at[k];
        let turn = atan2(far.dot(inward) / inward.len(), far.dot(side) / side.len());
        let turn = if turn <= 0.0 { turn + 2.0 * PI } else { turn };
        if turn < least {
            (best, least) = (at, turn);
        }
        next = before[at as usize];
    }
    best
}

impl Mesh {
    /// The holes that go through its closed surfaces, all together. Nothing for a mesh with open edges
    ///
    /// Bodies that touch at a corner do not count as one that has a hole
    pub fn tunnels(&self) -> Option<i64> {
        Skins::of(self).map(|s| s.tunnels())
    }
}

impl Skins {
    /// Splits a mesh into its closed surfaces, or gives nothing when it has open edges
    pub(super) fn of(mesh: &Mesh) -> Option<Self> {
        let triangles = mesh.triangles();
        let n = triangles.len();
        let beyond = beyond(mesh)?;
        let mut parent = Groups::new(n);
        // corners of triangles around one point of one surface. Two cones that touch at their tips have two such points
        let mut fan = Groups::new(3 * n);
        for (own, &(j, l)) in (0..).zip(&beyond) {
            let (i, k) = (own / 3, own % 3);
            parent.join(i, j);
            fan.join(own, 3 * j + (l + 1) % 3);
            fan.join(3 * i + (k + 1) % 3, 3 * j + l);
        }
        let roots = parent.finish();
        let mut number = vec![0; n];
        let mut all: Vec<Skin> = Vec::new();
        for (i, &root) in (0..).zip(&roots) {
            if root == i {
                number[i as usize] = all.len() as u32;
                all.push(Skin {
                    volume: 0.0,
                    tunnels: 0,
                    first: i,
                    from: 0,
                    to: 0,
                });
            }
        }
        let of: Vec<u32> = roots.iter().map(|&r| number[r as usize]).collect();
        let mut points = vec![0_i64; all.len()];
        for (i, root) in (0..).zip(fan.finish()) {
            points[of[i as usize / 3] as usize] += i64::from(root == i);
        }
        for (t, &s) in triangles.iter().zip(&of) {
            let s = &mut all[s as usize];
            let [a, b, c] = t.at.map(|p| p - triangles[s.first as usize].at[0]);
            s.volume += a.dot(b.cross(c)) / 6.0;
            s.to += 1;
        }
        let mut from = 0;
        for (s, points) in all.iter_mut().zip(points) {
            // points - edges + triangles is 2 for a ball, and 2 less for each way through
            s.tunnels = 1 - (points - i64::from(s.to) / 2) / 2;
            (s.from, s.to, from) = (from, from + s.to, from + s.to);
        }
        let mut sorted: Vec<u32> = (0..n as u32).collect();
        sorted.sort_by_key(|&t| of[t as usize]);
        Some(Self { all, of, sorted })
    }

    /// The closed surfaces that face outward, each of which is a solid of its own
    pub(super) fn bodies(&self) -> usize {
        self.all.iter().filter(|s| s.is_body()).count()
    }

    pub(super) fn tunnels(&self) -> i64 {
        self.all.iter().map(|s| s.tunnels).sum()
    }

    /// The numbers of the triangles of a surface
    fn triangles_of(&self, k: usize) -> &[u32] {
        let s = &self.all[k];
        &self.sorted[s.from as usize..s.to as usize]
    }

    /// The corners of the triangles in some of the surfaces, in the order of the mesh
    pub(super) fn corners(&self, mesh: &Mesh, which: &[usize]) -> Vec<[Point; 3]> {
        let mut is_wanted = vec![false; self.all.len()];
        for &k in which {
            is_wanted[k] = true;
        }
        mesh.triangles()
            .iter()
            .zip(&self.of)
            .filter(|&(_, &s)| is_wanted[s as usize])
            .map(|(t, _)| t.at)
            .collect()
    }

    /// Whether a surface alone goes around a place
    pub(super) fn is_around(&self, mesh: &Mesh, k: usize, p: Point) -> bool {
        let triangles = mesh.triangles();
        let own = self.triangles_of(k);
        let bounds = own.iter().fold(Bounds::NOTHING, |all, &t| {
            all.join(triangles[t as usize].bounds)
        });
        bounds.holds(p) && {
            let own: Arc<[Triangle]> = own.iter().map(|&t| triangles[t as usize]).collect();
            Tree::of(own).turns(p) > 0
        }
    }

    /// The smallest body around a hollow, which owns it
    pub(super) fn owner(&self, mesh: &Mesh, hollow: usize) -> Option<usize> {
        let p = mesh.triangles()[self.all[hollow].first as usize].at[0];
        let mut owner: Option<usize> = None;
        for (b, s) in self.all.iter().enumerate().filter(|(_, s)| s.is_body()) {
            if owner.is_none_or(|o| s.volume < self.all[o].volume) && self.is_around(mesh, b, p) {
                owner = Some(b);
            }
        }
        owner
    }

    /// The largest triangle of each closed surface. One body of a solid may lie inside of another solid while the rest of
    /// them do not, so each of them has to be looked at
    pub(super) fn faces(&self, mesh: &Mesh) -> Vec<Triangle> {
        let mut out: Vec<(f64, u32)> = self.all.iter().map(|s| (0.0, s.first)).collect();
        for (i, (t, &s)) in (0..).zip(mesh.triangles().iter().zip(&self.of)) {
            let size = t.cross().len();
            let best = &mut out[s as usize];
            if size > best.0 {
                *best = (size, i);
            }
        }
        out.iter()
            .map(|&(_, i)| mesh.triangles()[i as usize])
            .collect()
    }
}
