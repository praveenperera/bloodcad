//! Straight-edged outlines with holes, and their triangles

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::clip::{Clipper, SCANNED, Seam, Weave};
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, OutOfReach, SelfCrossing, StrayHole},
};
use crate::ids::{Id, PointId, Side};
use crate::tolerance::{JOIN, SPECK};
use crate::tree::BoxTree;
use crate::vector::{V2, v2};

/// Straight-edged loops that neither cross nor touch. The first runs counterclockwise, holes
/// clockwise
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Region {
    loops: Vec<Vec<V2>>,
}

pub(crate) fn polygon_area(points: &[V2]) -> f64 {
    let Some(&end) = points.last() else {
        return 0.0;
    };
    let (twice, _) = points
        .iter()
        .fold((0.0, end), |(sum, last), &p| (sum + last.cross(p), p));
    twice / 2.0
}

/// Distance from `p` to the segment from `a` to `b`
#[inline]
pub(crate) fn segment_gap(p: V2, a: V2, b: V2) -> f64 {
    segment_way(p, a, b).len()
}

/// The way to a point from the nearest place on a segment
#[inline]
pub(crate) fn segment_way(p: V2, a: V2, b: V2) -> V2 {
    let d = b - a;
    let n = d.dot(d);
    let t = if n > 0.0 {
        ((p - a).dot(d) / n).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p - (a + d * t)
}

/// Whether two segments cross or come within `JOIN`
pub(crate) fn segments_meet(a: V2, b: V2, c: V2, d: V2) -> bool {
    if a.x.max(b.x) + JOIN < c.x.min(d.x) || c.x.max(d.x) + JOIN < a.x.min(b.x) {
        return false;
    }
    if a.y.max(b.y) + JOIN < c.y.min(d.y) || c.y.max(d.y) + JOIN < a.y.min(b.y) {
        return false;
    }
    let ab = b - a;
    let cd = d - c;
    let c_side = ab.cross(c - a);
    let d_side = ab.cross(d - a);
    let a_side = cd.cross(a - c);
    let b_side = cd.cross(b - c);
    if (c_side > 0.0) != (d_side > 0.0) && (a_side > 0.0) != (b_side > 0.0) {
        return true;
    }
    segment_gap(a, c, d) <= JOIN
        || segment_gap(b, c, d) <= JOIN
        || segment_gap(c, a, b) <= JOIN
        || segment_gap(d, a, b) <= JOIN
}

/// Whether the line from `a` to `b` passes to the right of a point
#[inline]
pub(crate) fn passes_right(a: V2, b: V2, p: V2) -> bool {
    (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
}

/// Whether a point lies inside a closed line, however it runs, by the even-odd test
///
/// Points on the boundary may land on either side
pub(crate) fn encloses(points: &[V2], p: V2) -> bool {
    sides_of(points)
        .filter(|&(a, b)| passes_right(a, b, p))
        .count()
        % 2
        == 1
}

/// The sides of a closed line, beginning with the one that ends at the first point
fn sides_of(points: &[V2]) -> impl Iterator<Item = (V2, V2)> {
    points
        .last()
        .copied()
        .into_iter()
        .chain(points.iter().copied())
        .zip(points.iter().copied())
}

/// One straight side of a loop, `at` places from the first point of all loops
struct Segment {
    from: V2,
    to: V2,
    at: usize,
    next: usize,
}

/// Fails unless all loops are simple and stay apart from each other
pub(crate) fn check_apart(loops: &[Vec<V2>]) -> Result<(), ShapeError> {
    let mut segments = Vec::with_capacity(loops.iter().map(Vec::len).sum());
    for l in loops {
        let n = l.len();
        if n < 3 {
            return Err(Degenerate.into());
        }
        if !l.iter().all(|p| p.is_in_reach()) {
            return Err(OutOfReach.into());
        }
        let start = segments.len();
        for j in 0..n {
            let p = l[j];
            let q = l[(j + 1) % n];
            let r = l[(j + 2) % n];
            if (p - q).len() <= JOIN {
                return Err(Degenerate.in_sketch(p));
            }
            // neighbors share a point, so they only meet elsewhere if one folds back over the other
            if segment_gap(r, p, q) <= JOIN || segment_gap(p, q, r) <= JOIN {
                return Err(SelfCrossing.in_sketch(q));
            }
            segments.push(Segment {
                from: p,
                to: q,
                at: start + j,
                next: start + (j + 1) % n,
            });
        }
    }
    // from left to right, a side only has to be compared with those that begin before it ends
    let left = |s: &Segment| s.from.x.min(s.to.x);
    segments.sort_by(|a, b| left(a).total_cmp(&left(b)).then(a.at.cmp(&b.at)));
    for (i, a) in segments.iter().enumerate() {
        let end = a.from.x.max(a.to.x) + JOIN;
        for b in segments[i + 1..].iter().take_while(|b| left(b) <= end) {
            step(1)?;
            if a.next != b.at && b.next != a.at && segments_meet(a.from, a.to, b.from, b.to) {
                return Err(SelfCrossing.in_sketch(near_both(a, b)));
            }
        }
    }
    Ok(())
}

/// A point to show for two sides that meet: where they cross, or the end of one that is closest to the
/// other
fn near_both(a: &Segment, b: &Segment) -> V2 {
    let (ab, cd, ac) = (a.to - a.from, b.to - b.from, b.from - a.from);
    let turn = ab.cross(cd);
    let (along_a, along_b) = (ac.cross(cd) / turn, ac.cross(ab) / turn);
    if [along_a, along_b].iter().all(|t| (0.0..=1.0).contains(t)) {
        return a.from + ab * along_a;
    }
    // lines that hardly turn against each other cross far away from where the sides touch
    let gap = |&(end, side): &(V2, &Segment)| segment_gap(end, side.from, side.to);
    let ends = [(a.from, b), (a.to, b), (b.from, a), (b.to, a)];
    let closest = ends.into_iter().min_by(|x, y| gap(x).total_cmp(&gap(y)));
    closest.expect("two sides have ends").0
}

impl Region {
    pub(crate) fn new(loops: Vec<Vec<V2>>) -> Result<Self, ShapeError> {
        check_apart(&loops)?;
        let tree = BoxTree::new(loops.iter().map(|l| loop_box(l)).collect());
        let mut stack = Vec::new();
        let mut near = Vec::new();
        for (i, l) in loops.iter().enumerate().skip(1) {
            let p = l[0];
            step(loops[0].len())?;
            if !encloses(&loops[0], p) {
                return Err(StrayHole.in_sketch(p));
            }
            near.clear();
            tree.collect(Bounds::point(p.at_height(0.0)), &mut stack, &mut near);
            // nearly always these are the loop itself and the outline
            step(near.iter().map(|&m| loops[m as usize].len()).sum())?;
            if near
                .iter()
                .map(|&m| m as usize)
                .any(|m| m != i && m != 0 && encloses(&loops[m], p))
            {
                return Err(StrayHole.in_sketch(p));
            }
        }
        Ok(Self { loops })
    }

    /// Outlines that nobody has compared with each other yet
    ///
    /// Its triangles only say something once their areas add up to that of the outlines
    pub(crate) fn unchecked(loops: Vec<Vec<V2>>) -> Self {
        Self { loops }
    }

    pub(crate) fn loops(&self) -> &[Vec<V2>] {
        &self.loops
    }

    pub(crate) fn point_count(&self) -> usize {
        self.loops.iter().map(Vec::len).sum()
    }

    /// The points that sweep a circle when the region turns around the y axis
    pub(crate) fn point_count_off_axis(&self) -> usize {
        self.loops.iter().flatten().filter(|p| p.x > JOIN).count()
    }

    /// Whether triangles cover the region exactly once
    ///
    /// Triangles that meet edge to edge and end at the loops do if none is turned over and their
    /// areas add up. `Solid::from_triangles` looks at the edges
    pub(crate) fn is_covered(&self, triangles: &[[PointId; 3]]) -> bool {
        // far from zero, areas are only exact when they are measured from a point close by
        let near = self.loops[0][0];
        let area: f64 = self
            .loops
            .iter()
            .map(|l| polygon_area(&l.iter().map(|&p| p - near).collect::<Vec<_>>()))
            .sum();
        let points: Vec<V2> = self.loops.concat();
        let mut sum = 0.0;
        for t in triangles {
            let [a, b, c] = t.map(|p| points[p.row()]);
            let twice = (b - a).cross(c - a);
            if twice.is_nan() || twice <= 0.0 {
                return false;
            }
            sum += twice / 2.0;
        }
        (sum - area).abs() <= 1e-9 * area
    }

    /// Triangles over the points of all loops in order
    pub(crate) fn triangles(&self) -> Result<Vec<[PointId; 3]>, Limit> {
        let mut clipper = Clipper::new();
        let mut start = 0;
        for l in &self.loops {
            let n = l.len();
            // caps only need corners, so the edge names just have to be distinct
            for (i, &p) in l.iter().enumerate() {
                clipper.add(
                    p,
                    PointId::new(start + i),
                    Seam::edge(start + i, false),
                    start + (i + 1) % n,
                );
            }
            clipper.close_loop(start);
            start += n;
        }
        clipper.next_edge = start;
        let mut weave = Weave::default();
        clipper.clip(&mut weave, SCANNED)?;
        let mut corners = weave.corners;
        self.turn_needles(&mut corners)?;
        Ok(corners)
    }

    /// Swaps the long side of triangles lower than a speck with the other way across, where that
    /// makes them higher
    ///
    /// Corners of different loops can lie on one line. A file would lose a triangle between them
    fn turn_needles(&self, corners: &mut [[PointId; 3]]) -> Result<(), Limit> {
        let points = self.loops.concat();
        let mut low: Vec<usize> = (0..corners.len())
            .filter(|&t| flat_height(&points, corners[t]) < SPECK)
            .collect();
        if low.is_empty() {
            return Ok(());
        }
        let mut sides: HashMap<(PointId, PointId), Side> = HashMap::new();
        for (t, c) in corners.iter().enumerate() {
            for k in 0..3 {
                sides.insert((c[k], c[(k + 1) % 3]), Side::new(3 * t + k));
            }
        }
        // every swap leaves the lowest of both triangles higher, so this ends soon. Outlines that
        // cross give one side to several triangles, though, and then two swaps can undo each other
        let most = 12 * corners.len();
        let mut turns = 0;
        while let Some(t) = low.pop() {
            if turns == most {
                return Ok(());
            }
            turns += 1;
            step(1)?;
            let c = corners[t];
            let length = |k: usize| (points[c[(k + 1) % 3].row()] - points[c[k].row()]).len();
            let long = (1..3).fold(0, |long, k| if length(k) > length(long) { k } else { long });
            let (a, b, c) = (c[long], c[(long + 1) % 3], c[(long + 2) % 3]);
            let Some(&across) = sides.get(&(b, a)) else {
                continue;
            };
            let u = across.triangle().row();
            let d = corners[u][across.before().place()];
            let now = flat_height(&points, [a, b, c]);
            let (one, two) = ([a, d, c], [d, b, c]);
            let turned = flat_height(&points, one).min(flat_height(&points, two));
            if now >= SPECK || turned <= now.min(flat_height(&points, [b, a, d])) {
                continue;
            }
            for (row, made) in [(t, one), (u, two)] {
                corners[row] = made;
                for k in 0..3 {
                    sides.insert((made[k], made[(k + 1) % 3]), Side::new(3 * row + k));
                }
            }
            low.extend([t, u]);
        }
        Ok(())
    }
}

/// The box around a loop
fn loop_box(points: &[V2]) -> Bounds {
    points
        .iter()
        .fold(Bounds::NONE, |b, p| b.with(p.at_height(0.0)))
}

/// The least height of a triangle between numbered points, below zero if it is turned over
pub(crate) fn flat_height(points: &[V2], ids: [PointId; 3]) -> f64 {
    let [a, b, c] = ids.map(|p| points[p.row()]);
    (b - a).cross(c - a) / (b - a).len().max((c - b).len()).max((a - c).len())
}

/// The box around the line between two points
#[inline]
pub(crate) fn line_box(a: V2, b: V2) -> Bounds {
    Bounds {
        low: v2(a.x.min(b.x), a.y.min(b.y)).at_height(0.0),
        high: v2(a.x.max(b.x), a.y.max(b.y)).at_height(0.0),
    }
}
