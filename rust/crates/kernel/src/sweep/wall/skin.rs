//! The surface that a wall keeps its distance to

use super::ring::sides;
use super::{WALL_SMOOTH, WallSide};
use crate::bounds::Bounds;
use crate::gap::point_triangle_gap2;
use crate::ids::{Id, Table, id};
use crate::nearest::closest_on_triangle;
use crate::tolerance::JOIN;
use crate::tree::{BoxTree, TreeKind};
use crate::vector::{ORIGIN, V3};

/// How wide a flat face has to be at least, in walls, so that the wall behind its corners is beside
/// it. That is enough for a corner of 30 degrees
const WALL_PAST: f64 = 4.0;

id! {
    /// A run of sides between two sharp corners, all along the path
    RunId
}

/// A triangle of the old surface, and how far along the path it is
#[derive(Clone, Copy)]
struct Patch {
    at: [V3; 3],
    along: f64,
}

/// One face with its search tree
struct WallFacets {
    patches: Vec<Patch>,
    tree: BoxTree,
}

/// The old surface as triangles, with both open ends drawn out a little
///
/// Each run of sides between two sharp corners has a tree of its own, since the wall behind one face
/// can be close to another one. A path that comes back beside itself is another surface further than
/// `near` along it. A flat face goes on past its corners, so that the wall behind it is measured
/// straight across, also in a slot that the wall fills
pub(super) struct WallSkin {
    faces: Table<RunId, WallFacets>,
    /// The face of each side
    pub(super) face_of: Vec<RunId>,
    /// How far along the path each ring is
    along: Vec<f64>,
    near: f64,
    closed: bool,
}

/// The way in a plane in which the distance to a face grows, as much of it as shows there, and how
/// much is missing
#[derive(Clone, Copy)]
pub(super) struct WallPull {
    way: V3,
    pub(super) miss: f64,
}

impl WallPull {
    /// The step that brings the distance to one face right
    pub(super) fn alone(self) -> V3 {
        self.way * (self.miss / self.way.dot(self.way).max(1e-3))
    }

    /// The step that brings the distances to two faces right
    pub(super) fn with(self, b: Self, normal: V3) -> V3 {
        let turn = self.way.cross(b.way).dot(normal);
        // faces that are almost one count as one
        if turn.abs() < 0.05 * self.way.len() * b.way.len() {
            return if self.miss > b.miss {
                self.alone()
            } else {
                b.alone()
            };
        }
        b.way.cross(normal) * (self.miss / turn) + normal.cross(self.way) * (b.miss / turn)
    }
}

/// A place beside ring `k` that is measured to the face of one side
#[derive(Clone, Copy)]
pub(super) struct Beside {
    pub(super) p: V3,
    pub(super) side: usize,
    pub(super) k: usize,
}

/// The rings of the surface with those that go on beyond its open ends, and how far along each is
struct LongRings {
    rings: Vec<Vec<V3>>,
    along: Vec<f64>,
}

impl LongRings {
    fn new(rows: &[Vec<V3>], along: &[f64], thickness: f64, closed: bool) -> Self {
        // at an end the foot of the wall can lie past the end plane
        let beyond = |from: &[V3], to: &[V3]| {
            if closed {
                Vec::new()
            } else {
                beyond(from, to, thickness)
            }
        };
        let last = rows.len() - 1;
        let mut rings = beyond(&rows[1], &rows[0]);
        rings.reverse();
        let mut places = vec![along[0]; rings.len()];
        rings.extend(rows.iter().cloned());
        places.extend(along);
        rings.extend(beyond(&rows[last - 1], &rows[last]));
        places.resize(rings.len(), along[last]);
        Self {
            rings,
            along: places,
        }
    }
}

/// Goes straight on from one ring to the next and beyond, in steps as long as the last one
fn beyond(from: &[V3], to: &[V3], thickness: f64) -> Vec<Vec<V3>> {
    let step = |(&a, &b): (&V3, &V3)| b - a;
    let least = from
        .iter()
        .zip(to)
        .map(step)
        .fold(f64::INFINITY, |least, s| least.min(s.len()));
    let steps = (thickness / least.max(thickness / 50.0)).ceil();
    let size = (thickness / (steps * least.max(1e-9))).max(1.0);
    (1..=steps as usize)
        .map(|k| {
            from.iter()
                .zip(to)
                .map(|(&a, &b)| b + (b - a) * (size * k as f64))
                .collect()
        })
        .collect()
}

/// Whether the wall goes around the outside of a corner
fn opens(ring: &[V3], i: usize, side: WallSide) -> bool {
    let n = ring.len();
    let normal = ring[1..].windows(2).fold(ORIGIN, |sum, w| {
        sum + (w[0] - ring[0]).cross(w[1] - ring[0])
    });
    let (a, b) = (ring[i] - ring[(i + n - 1) % n], ring[(i + 1) % n] - ring[i]);
    a.cross(b).dot(normal) * side.signed() < 0.0
}

/// The two triangles between a side and the same one in the next ring, over the shorter diagonal
fn halves([a, b, c, d]: [V3; 4]) -> [[V3; 3]; 2] {
    if (a - c).len() <= (b - d).len() {
        [[a, b, c], [a, c, d]]
    } else {
        [[a, b, d], [b, c, d]]
    }
}

/// Sides of a ring in a row, by the first one and how many
#[derive(Clone, Copy)]
struct Run {
    from: usize,
    count: usize,
}

impl Run {
    /// Whether the sides lie on one line in every ring
    fn is_flat(self, rows: &[Vec<V3>]) -> bool {
        let n = rows[0].len();
        self.count < n
            && rows.iter().all(|r| {
                let whole = r[(self.from + self.count) % n] - r[self.from];
                (0..self.count).all(|j| {
                    let i = (self.from + j) % n;
                    let side = r[(i + 1) % n] - r[i];
                    side.dot(whole) >= (1.0 - 1e-9) * side.len() * whole.len()
                })
            })
    }
}

/// The corners that are sharp in any ring, which part two faces
fn sharp_corners(rows: &[Vec<V3>]) -> Vec<usize> {
    let n = rows[0].len();
    let is_sharp = |i: &usize| {
        rows.iter().any(|r| {
            let (a, b) = (r[*i] - r[(i + n - 1) % n], r[(i + 1) % n] - r[*i]);
            a.dot(b) < WALL_SMOOTH * a.len() * b.len()
        })
    };
    (0..n).filter(is_sharp).collect()
}

/// The sides of each face, and the face of each side
fn runs_between(sharp: &[usize], n: usize) -> (Vec<Run>, Vec<RunId>) {
    let parts = sharp.len();
    if parts == 0 {
        return (vec![Run { from: 0, count: n }], vec![RunId::new(0); n]);
    }
    let face_of = (0..n)
        .map(|i| RunId::new(sharp.partition_point(|&c| c <= i) % parts))
        .collect();
    let runs = (0..parts)
        .map(|f| {
            // face `f` lies between the corner before it and its own one
            let from = sharp[(f + parts - 1) % parts];
            let count = match (sharp[f] + n - from) % n {
                0 => n,
                count => count,
            };
            Run { from, count }
        })
        .collect();
    (runs, face_of)
}

impl WallSkin {
    pub(super) fn new(rows: &[Vec<V3>], along: Vec<f64>, side: WallSide, closed: bool) -> Self {
        let thickness = side.wall();
        let n = rows[0].len();
        let all = LongRings::new(rows, &along, thickness, closed);
        let sharp = sharp_corners(rows);
        let (runs, face_of) = runs_between(&sharp, n);
        let mut patches: Table<RunId, Vec<Patch>> = Table::filled(runs.len(), Vec::new());
        for (rings, &along) in all.rings.windows(2).zip(&all.along[1..]) {
            for (i, ((a, b), (d, c))) in sides(&rings[0]).zip(sides(&rings[1])).enumerate() {
                let both = halves([a, b, c, d]);
                patches[face_of[i]].extend(both.map(|at| Patch { at, along }));
            }
        }
        for (f, run) in runs.iter().enumerate() {
            if sharp.is_empty() || !run.is_flat(rows) {
                continue;
            }
            let ends = [run.from, (run.from + run.count) % n];
            for [i, other] in [ends, [ends[1], ends[0]]] {
                patches[RunId::new(f)].extend(flat_beyond(&all, i, other, side));
            }
        }
        let wide = rows
            .iter()
            .flat_map(|r| (0..n).map(move |i| (r[i] - r[(i + n / 2) % n]).len()))
            .fold(0.0, f64::max);
        let faces = patches
            .iter()
            .map(|own| WallFacets {
                tree: BoxTree::new(own.iter().map(|t| Bounds::of(&t.at)).collect()),
                patches: own.clone(),
            })
            .collect::<Vec<_>>()
            .into();
        Self {
            faces,
            face_of,
            along,
            near: 1.5 * wide + 4.0 * thickness,
            closed,
        }
    }

    /// The distance from a place to the face of its side
    pub(super) fn gap(&self, at: Beside) -> f64 {
        (at.p - self.foot(at)).len()
    }

    /// The way in which the distance to the face grows in the plane with this normal
    pub(super) fn pull(&self, at: Beside, normal: V3, wall: f64) -> WallPull {
        let from = at.p - self.foot(at);
        let gap = from.len();
        let way = from * (1.0 / gap.max(1e-9));
        WallPull {
            way: way - normal * way.dot(normal),
            miss: wall - gap,
        }
    }

    /// The nearest point of the face
    fn foot(&self, Beside { p, side, k }: Beside) -> V3 {
        let WallFacets { patches, tree } = &self.faces[self.face_of[side]];
        let length = self.along[self.along.len() - 1];
        let is_near = |t: &Patch| {
            let along = (t.along - self.along[k]).abs();
            let way = if self.closed {
                along.min(length - along)
            } else {
                along
            };
            way <= self.near
        };
        let probe = Bounds::point(p);
        let mut best = f64::INFINITY;
        let mut nearest = patches[0].at;
        let mut stack = vec![0u32];
        while let Some(i) = stack.pop() {
            let node = tree.nodes[i as usize];
            if node.bounds.gap2(probe) >= best {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for &t in &tree.order[TreeKind::leaf(first, count)] {
                        let patch = &patches[t as usize];
                        if !is_near(patch) {
                            continue;
                        }
                        let gap2 = point_triangle_gap2(p, patch.at);
                        if gap2 < best {
                            best = gap2;
                            nearest = patch.at;
                        }
                    }
                }
                TreeKind::Branch { right } => {
                    let left = i + 1;
                    let gap = |k: u32| tree.nodes[k as usize].bounds.gap2(probe);
                    // the nearer one goes last, so that it comes off first
                    stack.extend(if gap(left) <= gap(right) {
                        [right, left]
                    } else {
                        [left, right]
                    });
                }
            }
        }
        closest_on_triangle(p, nearest)
    }
}

/// The part of a flat face that goes on past its corner `i`, seen from the corner at its other end
fn flat_beyond(all: &LongRings, i: usize, other: usize, side: WallSide) -> Vec<Patch> {
    let thickness = side.wall();
    // only around an inward corner the wall can lie behind the line of a wide face
    let beyond = if all.rings.iter().any(|r| opens(r, i, side)) {
        1.1 * thickness
    } else {
        0.0
    };
    let past: Vec<V3> = all
        .rings
        .iter()
        .map(|r| {
            let way = r[i] - r[other];
            let long = way.len();
            if long <= JOIN {
                r[i]
            } else {
                r[i] + way * ((WALL_PAST * thickness - long).max(beyond) / long)
            }
        })
        .collect();
    let mut out = Vec::new();
    for (k, &along) in all.along.iter().enumerate().skip(1) {
        let (a, d) = (all.rings[k - 1][i], all.rings[k][i]);
        let (b, c) = (past[k - 1], past[k]);
        if (b - a).len() <= JOIN && (c - d).len() <= JOIN {
            continue;
        }
        out.extend([[a, b, c], [a, c, d]].map(|at| Patch { at, along }));
    }
    out
}
