//! The triangles of a part where it goes, sorted into groups that lie close together

use feruscad_kernel::{Affine, V3, v3};
use std::ops::Range;

/// How much the way that a triangle faces counts beside its place, as a share of the size of the part
///
/// Faces that meet in an inner corner have no plane to a part in that corner while they are in one
/// group. Each by itself has
const FACING: f64 = 0.7;

/// All triangles of a part, in the order of its files
pub(super) struct Shape {
    triangles: Vec<[V3; 3]>,
    /// Every corner once
    pub(super) points: Vec<V3>,
    /// The numbers of the triangles, so that each group is a run of them
    pub(super) order: Vec<usize>,
    /// The first one has all triangles
    groups: Vec<Group>,
}

/// Some triangles that lie close together or face one way
struct Group {
    run: Range<usize>,
    /// How far apart they are
    spread: f64,
    /// Both halves, unless it is one triangle
    halves: Option<[usize; 2]>,
    points: Vec<V3>,
}

/// The place of a group in its shape
pub(super) type GroupId = usize;

fn distinct(points: impl Iterator<Item = V3>) -> Vec<V3> {
    let mut all: Vec<V3> = points.collect();
    all.sort_by(|a, b| {
        let by = |axis: fn(&V3) -> f64| axis(a).total_cmp(&axis(b));
        by(|p| p.x).then(by(|p| p.y)).then(by(|p| p.z))
    });
    all.dedup();
    all
}

impl Shape {
    /// `None` without any triangle
    pub(super) fn new(triangles: Vec<[V3; 3]>) -> Option<Self> {
        let points = distinct(triangles.iter().copied().flatten());
        let (low, high) = points
            .iter()
            .fold((*points.first()?, *points.first()?), |(low, high), &p| {
                (low.low(p), high.high(p))
            });
        let size = (high - low).len();
        let marks: Vec<[f64; 6]> = triangles
            .iter()
            .map(|&[a, b, c]| {
                let middle = (a + b + c) * (1.0 / 3.0);
                let across = (b - a).cross(c - a);
                let facing = across * (FACING * size / 2.0 / across.len().max(f64::MIN_POSITIVE));
                [middle.x, middle.y, middle.z, facing.x, facing.y, facing.z]
            })
            .collect();
        let mut out = Self {
            order: (0..triangles.len()).collect(),
            triangles,
            points,
            groups: Vec::new(),
        };
        out.split(&marks);
        Some(out)
    }

    /// Halves every group where its marks are the farthest apart, down to single triangles
    fn split(&mut self, marks: &[[f64; 6]]) {
        let whole = self.group(0..self.order.len(), marks);
        self.groups.push(whole);
        let mut at = 0;
        while at < self.groups.len() {
            let run = self.groups[at].run.clone();
            if run.len() > 1 {
                let (axis, middle) = widest(&self.order[run.clone()], marks);
                let own = &mut self.order[run.clone()];
                // by the number too, so that the order never depends on how it is sorted
                own.sort_by(|&a, &b| marks[a][axis].total_cmp(&marks[b][axis]).then(a.cmp(&b)));
                let front = own.partition_point(|&t| marks[t][axis] < middle);
                // rounding can put the middle on the end of what is nearly one place
                let front = if front == 0 || front == own.len() {
                    own.len() / 2
                } else {
                    front
                };
                let cut = run.start + front;
                let next = self.groups.len();
                let halves = [run.start..cut, cut..run.end].map(|half| self.group(half, marks));
                self.groups.extend(halves);
                self.groups[at].halves = Some([next, next + 1]);
            }
            at += 1;
        }
    }

    fn group(&self, run: Range<usize>, marks: &[[f64; 6]]) -> Group {
        let own = &self.order[run.clone()];
        let points = distinct(own.iter().flat_map(|&t| self.triangles[t]));
        let spread = (0..6).map(|axis| range(own, marks, axis));
        let spread = spread.map(|(low, high)| high - low).fold(0.0, f64::max);
        Group {
            run,
            spread,
            halves: None,
            points,
        }
    }

    pub(super) fn points_of(&self, group: GroupId) -> &[V3] {
        &self.groups[group].points
    }

    pub(super) fn spread_of(&self, group: GroupId) -> f64 {
        self.groups[group].spread
    }

    /// Both halves of a group, and where in the order the second one begins
    pub(super) fn halves_of(&self, group: GroupId) -> Option<([GroupId; 2], usize)> {
        let halves = self.groups[group].halves?;
        Some((halves, self.groups[halves[1]].run.start))
    }

    /// The same shape somewhere else
    pub(super) fn moved(&self, by: V3) -> Self {
        let shift = Affine::shift(by);
        let all = |points: &[V3]| points.iter().map(|&p| shift.point(p)).collect();
        Self {
            triangles: self
                .triangles
                .iter()
                .map(|t| t.map(|p| shift.point(p)))
                .collect(),
            points: all(&self.points),
            order: self.order.clone(),
            groups: self
                .groups
                .iter()
                .map(|g| Group {
                    run: g.run.clone(),
                    spread: g.spread,
                    halves: g.halves,
                    points: all(&g.points),
                })
                .collect(),
        }
    }

    /// The triangles in the order of the files
    pub(super) fn triangles(&self) -> &[[V3; 3]] {
        &self.triangles
    }

    /// The directions that most of its surface faces, the widest first and none of them twice
    pub(super) fn facings(&self, most: usize) -> Vec<V3> {
        let mut found: Vec<(V3, f64)> = Vec::new();
        let mut by_area: Vec<V3> = self
            .triangles
            .iter()
            .map(|&[a, b, c]| (b - a).cross(c - a))
            .filter(|n| n.len() > 0.0)
            .collect();
        by_area.sort_by(|a, b| b.dot(*b).total_cmp(&a.dot(*a)));
        // a curved face has many directions, and the first ones tell enough
        for n in by_area {
            let (area, way) = (n.len(), n.unit());
            match found.iter().position(|(own, _)| own.dot(way) > 1.0 - 1e-9) {
                Some(at) => found[at].1 += area,
                None if found.len() < 200 => found.push((way, area)),
                None => {}
            }
        }
        found.sort_by(|a, b| b.1.total_cmp(&a.1));
        found.into_iter().take(most).map(|(way, _)| way).collect()
    }

    pub(super) fn middle(&self) -> V3 {
        let sum = self.points.iter().fold(v3(0.0, 0.0, 0.0), |s, &p| s + p);
        sum * (1.0 / self.points.len() as f64)
    }
}

fn range(own: &[usize], marks: &[[f64; 6]], axis: usize) -> (f64, f64) {
    let start = (f64::INFINITY, f64::NEG_INFINITY);
    own.iter().fold(start, |(low, high), &t| {
        (low.min(marks[t][axis]), high.max(marks[t][axis]))
    })
}

/// The axis along which the marks are the farthest apart, and the middle between the two ends
fn widest(own: &[usize], marks: &[[f64; 6]]) -> (usize, f64) {
    let mut best = (0, 0.0, f64::NEG_INFINITY);
    for axis in 0..6 {
        let (low, high) = range(own, marks, axis);
        if high - low > best.2 {
            best = (axis, (low + high) / 2.0, high - low);
        }
    }
    (best.0, best.1)
}
