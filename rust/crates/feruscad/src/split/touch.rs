//! Where two pieces touch on the plane of a seam, and how much room is there

use feruscad_kernel::{Solid, V2};

use super::outline::{outlines, straight, surrounds, twice_area};
use super::{CellId, Half, ON_PLANE, by_size};

/// One connected face of a cell on the plane of a seam
#[derive(Clone)]
pub(super) struct Rim {
    pub(super) cell: CellId,
    /// The outline first, and then the holes in it
    loops: Vec<Vec<V2>>,
}

/// The faces of a cell on the plane, in the frame of the seam
pub(super) fn rims(cell: CellId, local: &Solid, half: Half) -> Vec<Rim> {
    let (outer, holes): (Vec<Vec<V2>>, Vec<Vec<V2>>) = outlines(local, ON_PLANE, half)
        .iter()
        .map(|l| straight(l))
        .partition(|l| twice_area(l) > 0.0);
    let mut out: Vec<Rim> = outer
        .into_iter()
        .map(|l| Rim {
            cell,
            loops: vec![l],
        })
        .collect();
    for hole in holes {
        // the smallest outline around a hole is the one that it is in
        let mut best: Option<(f64, usize)> = None;
        for (i, rim) in out.iter().enumerate() {
            let area = twice_area(&rim.loops[0]);
            if surrounds(&rim.loops[0], hole[0]) && best.is_none_or(|(least, _)| area < least) {
                best = Some((area, i));
            }
        }
        if let Some((_, i)) = best {
            out[i].loops.push(hole);
        }
    }
    out
}

/// The sides of a loop, each from a corner to the next one
fn sides(l: &[V2]) -> impl Iterator<Item = [V2; 2]> {
    let next = l.iter().cycle().skip(1);
    l.iter().zip(next).map(|(&a, &b)| [a, b])
}

impl Rim {
    fn holds(&self, p: V2) -> bool {
        let around = self.loops.iter().filter(|l| surrounds(l, p)).count();
        !around.is_multiple_of(2)
    }

    fn sides(&self) -> impl Iterator<Item = [V2; 2]> {
        self.loops.iter().flat_map(|l| sides(l))
    }

    /// Where the edges of a face cross or touch the line from `a` to `b`, from 0 to 1, with both
    /// ends
    fn meetings(&self, a: V2, b: V2) -> Vec<f64> {
        let side = b - a;
        let square = side.dot(side);
        let mut out = vec![0.0, 1.0];
        for [p, q] in self.sides() {
            let along = (p - a).dot(side) / square;
            if along > 0.0 && along < 1.0 && (p - (a + side * along)).len() < SAME {
                out.push(along);
            }
            let other = q - p;
            let turn = side.cross(other);
            if turn.abs() <= 1e-12 * square.sqrt() * other.len() {
                continue;
            }
            let (mine, its) = ((p - a).cross(other) / turn, (p - a).cross(side) / turn);
            if mine > 0.0 && mine < 1.0 && (0.0..=1.0).contains(&its) {
                out.push(mine);
            }
        }
        out.sort_by(|&a, &b| by_size(a, b));
        out
    }
}

/// How far beside an edge its material is looked for. An area less than twice as wide counts as
/// none
const BESIDE: f64 = 0.001;

/// Edges of both sides this close to each other are the same. The two pieces round their points on
/// their own
const SAME: f64 = 1e-4;

/// Two cells that touch on the plane of a seam
pub(super) struct Touch {
    pub(super) front: Rim,
    pub(super) back: Rim,
    /// The edges of the area that both have, with the material on the left. An edge of both is here
    /// once
    edges: Vec<[V2; 2]>,
}

/// The widest circle in the area that touches its edge at a place
#[derive(Clone, Copy)]
pub(super) struct Circle {
    pub(super) edge: V2,
    pub(super) inward: V2,
    pub(super) radius: f64,
}

/// The square of the distance to the nearest edge, or any smaller one than `enough`
fn gap2_to(edges: &[[V2; 2]], p: V2, enough: f64) -> f64 {
    let mut best = f64::INFINITY;
    for &[a, b] in edges {
        let d = b - a;
        let k = if d.dot(d) > 0.0 {
            ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let e = p - (a + d * k);
        best = best.min(e.dot(e));
        if best < enough {
            break;
        }
    }
    best
}

impl Touch {
    /// A plane that also runs along a face of the part cuts only one side of it. So the area is
    /// what both sides have
    pub(super) fn of(front: &Rim, back: &Rim) -> Self {
        let mut out = Self {
            front: front.clone(),
            back: back.clone(),
            edges: Vec::new(),
        };
        for (own, other) in [(front, back), (back, front)] {
            let known = out.edges.len();
            for [a, b] in own.sides() {
                let side = b - a;
                let inward = side.left() * (1.0 / side.len());
                let mut run: Option<(f64, f64)> = None;
                let mut found: Vec<(f64, f64)> = Vec::new();
                for pair in other.meetings(a, b).windows(2) {
                    let (from, to) = (pair[0], pair[1]);
                    if (to - from) * side.len() < 1e-6 {
                        continue;
                    }
                    let middle = a + side * ((from + to) / 2.0);
                    let is_new =
                        || known == 0 || gap2_to(&out.edges[..known], middle, 0.0) > SAME * SAME;
                    if out.holds(middle + inward * BESIDE) && is_new() {
                        run = Some((run.map_or(from, |r| r.0), to));
                    } else {
                        found.extend(run.take());
                    }
                }
                found.extend(run);
                out.edges.extend(found.iter().map(|&(from, to)| {
                    // the ends of the side stay exactly where they are
                    let start = if from == 0.0 { a } else { a + side * from };
                    let end = if to == 1.0 { b } else { a + side * to };
                    [start, end]
                }));
            }
        }
        out
    }

    pub(super) fn edges(&self) -> &[[V2; 2]] {
        &self.edges
    }

    pub(super) fn holds(&self, p: V2) -> bool {
        self.front.holds(p) && self.back.holds(p)
    }

    /// How far the nearest edge is
    pub(super) fn edge_gap(&self, p: V2) -> f64 {
        gap2_to(&self.edges, p, 0.0).sqrt()
    }

    /// The widest circles all along the edge
    pub(super) fn circles(&self) -> Vec<Circle> {
        let mut out = Vec::new();
        let mut length = 0.0;
        for [a, b] in &self.edges {
            length += a.distance_to(*b);
        }
        let step = (length / 400.0).max(0.25);
        for &[a, b] in &self.edges {
            let side = b - a;
            let inward = side.left() * (1.0 / side.len());
            let parts = (side.len() / step).ceil().max(1.0) as usize;
            for j in 0..parts {
                let p = a + side * ((j as f64 + 0.5) / parts as f64);
                // circles that touch the edge in one place lie inside each other, so halving finds
                // the widest. Every corner gives a limit
                let (mut low, mut high) = (0.0, length);
                for &[q, _] in &self.edges {
                    let to = q - p;
                    let ahead = to.dot(inward);
                    if ahead > 0.0 {
                        high = high.min(to.dot(to) / (2.0 * ahead));
                    }
                }
                for _ in 0..20 {
                    let half = (low + high) / 2.0;
                    let near = half * (1.0 - 1e-9) - 1e-9;
                    if gap2_to(&self.edges, p + inward * half, near * near) >= near * near {
                        low = half;
                    } else {
                        high = half;
                    }
                }
                if low > 0.0 && self.holds(p + inward * low) {
                    out.push(Circle {
                        edge: p,
                        inward,
                        radius: low,
                    });
                }
            }
        }
        out
    }

    /// Where a line along y goes through both faces
    pub(super) fn along(&self, x: f64) -> Vec<(f64, f64)> {
        let mut cuts: Vec<f64> = self
            .edges
            .iter()
            .filter(|[a, b]| (a.x > x) != (b.x > x))
            .map(|[a, b]| a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x))
            .collect();
        cuts.sort_by(|&a, &b| by_size(a, b));
        let mut out: Vec<(f64, f64)> = Vec::new();
        for pair in cuts.windows(2) {
            let (low, high) = (pair[0], pair[1]);
            if high - low < SAME || !self.holds(feruscad_kernel::v2(x, (low + high) / 2.0)) {
                continue;
            }
            match out.last_mut() {
                Some(last) if low - last.1 < SAME => last.1 = high,
                _ => out.push((low, high)),
            }
        }
        out
    }
}
