//! Triangles sorted into nested boxes

use std::ops::ControlFlow;
use std::sync::{Arc, OnceLock};

use rustc_hash::FxHashMap;

use crate::mesh::{Mesh, Triangle};
use crate::point::{Bounds, Point};
use crate::trig::atan2;

/// The most triangles of a cell that is not divided
const LEAF: usize = 8;

/// The triangles of a surface in nested boxes. The first cell is around all of them
#[derive(Clone)]
pub(crate) struct Tree {
    pub triangles: Arc<[Triangle]>,
    /// The numbers of the triangles, so that each cell has a range of them
    pub order: Vec<u32>,
    pub cells: Vec<Cell>,
    /// Which triangles lie at the three edges of each. Few ask for it
    beside: OnceLock<Vec<[Option<u32>; 3]>>,
}

/// A box around some triangles. The first half of a divided one is the next cell, and the second half is where that ends
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cell {
    pub bounds: Bounds,
    pub first: u32,
    pub end: u32,
    /// The number of the cell after this one and all inside of it
    pub after: u32,
}

impl Cell {
    pub(crate) fn count(&self) -> u32 {
        self.end - self.first
    }

    pub(crate) fn range(&self) -> std::ops::Range<usize> {
        self.first as usize..self.end as usize
    }
}

/// The two ways to go on from a cell
#[derive(Clone, Copy, Debug)]
pub(crate) enum Inside {
    Leaf,
    Halves(usize, usize),
}

impl Tree {
    pub(crate) fn new(mesh: &Mesh) -> Self {
        Self::of(mesh.shared())
    }

    /// The caller has at least one triangle
    pub(crate) fn of(triangles: Arc<[Triangle]>) -> Self {
        let count = triangles.len();
        let mut order: Vec<u32> = (0..count as u32).collect();
        let empty = Cell {
            bounds: Bounds::NOTHING,
            first: 0,
            end: 0,
            after: 0,
        };
        let mut cells = vec![empty; cells_for(count)];
        divide(&triangles, &mut order, &mut cells, 0, 0, None);
        Self {
            triangles,
            order,
            cells,
            beside: OnceLock::new(),
        }
    }

    /// The triangles at the edges of one, the first at the edge from its first to its second corner. An edge that has more
    /// than two sides has nothing beside it
    pub(crate) fn beside(&self, i: usize) -> [Option<u32>; 3] {
        self.beside.get_or_init(|| {
            let edge = |t: &Triangle, k: usize| (t.ids[k], t.ids[(k + 1) % 3]);
            let mut sides: FxHashMap<(u32, u32), Option<u32>> = FxHashMap::default();
            for (i, t) in self.triangles.iter().enumerate() {
                for k in 0..3 {
                    let one = sides.entry(edge(t, k)).or_insert(Some(i as u32));
                    if *one != Some(i as u32) {
                        *one = None;
                    }
                }
            }
            let across = |t: &Triangle, k| {
                let (from, to) = edge(t, k);
                sides.get(&(from, to)).copied().flatten()?;
                sides.get(&(to, from)).copied().flatten()
            };
            self.triangles
                .iter()
                .map(|t| [0, 1, 2].map(|k| across(t, k)))
                .collect()
        })[i]
    }

    pub(crate) fn bounds(&self) -> Bounds {
        self.cells[0].bounds
    }

    pub(crate) fn inside(&self, at: usize) -> Inside {
        let after = self.cells[at].after as usize;
        if after == at + 1 {
            Inside::Leaf
        } else {
            Inside::Halves(at + 1, self.cells[at + 1].after as usize)
        }
    }

    pub(crate) fn is_leaf(&self, at: usize) -> bool {
        matches!(self.inside(at), Inside::Leaf)
    }

    /// Looks at the triangles, with their numbers, of all cells whose boxes and those around them pass a test
    pub(crate) fn search(
        &self,
        mut passes: impl FnMut(&Bounds) -> bool,
        mut each: impl FnMut(usize, &Triangle),
    ) {
        let _ = self.search_until(&mut passes, |i, t| {
            each(i, t);
            ControlFlow::<()>::Continue(())
        });
    }

    /// The same until something is found
    pub(crate) fn search_until<T>(
        &self,
        mut passes: impl FnMut(&Bounds) -> bool,
        mut each: impl FnMut(usize, &Triangle) -> ControlFlow<T>,
    ) -> Option<T> {
        let mut at = 0;
        while let Some(c) = self.cells.get(at) {
            if !passes(&c.bounds) {
                at = c.after as usize;
                continue;
            }
            at += 1;
            if c.after as usize != at {
                continue;
            }
            for &i in &self.order[c.range()] {
                if let ControlFlow::Break(found) = each(i as usize, &self.triangles[i as usize]) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// Looks at the cells with the nearest boxes first, as long as a box may hold something nearer than `best` gives
    pub(crate) fn nearest_first(
        &self,
        p: Point,
        best: &mut f64,
        mut each: impl FnMut(u32, &Triangle, &mut f64),
    ) {
        let mut stack = Stack::new();
        stack.push(0);
        while let Some(at) = stack.pop() {
            let c = &self.cells[at];
            if c.bounds.distance2(p) >= *best {
                continue;
            }
            match self.inside(at) {
                Inside::Leaf => {
                    for &i in &self.order[c.range()] {
                        each(i, &self.triangles[i as usize], best);
                    }
                }
                Inside::Halves(l, r) => {
                    let (near, far) =
                        if self.cells[l].bounds.distance2(p) <= self.cells[r].bounds.distance2(p) {
                            (l, r)
                        } else {
                            (r, l)
                        };
                    stack.push(far);
                    stack.push(near);
                }
            }
        }
    }

    /// The squared distance to the closest triangle, or `limit` when none is closer
    pub(crate) fn distance2(&self, p: Point, limit: f64) -> f64 {
        let mut best = limit;
        self.nearest_first(p, &mut best, |_, t, best| {
            *best = best.min(t.distance2(p));
        });
        best
    }

    /// The distance to the closest triangle, and its number. The search begins with the distance to the triangle `first`
    pub(crate) fn nearest(&self, p: Point, first: u32) -> (f64, u32) {
        let mut near = first;
        let mut best = self.triangles[first as usize].distance2(p);
        if best.is_nan() {
            best = f64::INFINITY;
        }
        self.nearest_first(p, &mut best, |i, t, best| {
            let far = t.distance2(p);
            if far < *best {
                (*best, near) = (far, i);
            }
        });
        (best.sqrt(), near)
    }

    /// Whether a triangle of another piece than `own` is closer than `reach` to a place
    pub(crate) fn has_other_near(&self, p: Point, reach: f64, pieces: &[u32], own: u32) -> bool {
        let is_near = |i: usize, t: &Triangle| {
            if pieces[i] != own && t.distance2(p) < reach * reach {
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        };
        self.search_until(|b| b.distance2(p) < reach * reach, is_near)
            .is_some()
    }

    /// A box with room for rounding around it
    ///
    /// The two sides of a flat wall do not reach into each other's boxes. How far apart they may be depends on the larger
    /// triangle, and that one can come first or second
    pub(crate) fn with_room(&self, b: Bounds) -> Bounds {
        b.grown(self.bounds().grain())
    }

    /// All triangles whose boxes meet a box, or nearly
    pub(crate) fn meeting(&self, b: Bounds) -> Vec<u32> {
        let b = self.with_room(b);
        let mut out = Vec::new();
        self.search(
            |c| b.meets(*c),
            |i, t| {
                if b.meets(t.bounds) {
                    out.push(i as u32);
                }
            },
        );
        out
    }

    /// The numbers of the cells that are not divided. Each triangle is in one of them
    pub(crate) fn leaves(&self) -> Vec<usize> {
        (0..self.cells.len())
            .filter(|&at| self.is_leaf(at))
            .collect()
    }

    /// How often the surface closes around a place: 1 inside, 0 outside, and -1 inside a piece that is inside out
    ///
    /// Counts what a line from the place meets. A line that passes close to an edge can miss or count twice, so another
    /// one is tried, and at last the solid angles of all triangles
    pub(crate) fn turns(&self, p: Point) -> i64 {
        self.turns_beside(p).unwrap_or_else(|| {
            let sum: f64 = self
                .triangles
                .iter()
                .map(|f| {
                    let [a, b, c] = f.at.map(|q| q - p);
                    let bottom = a.len() * b.len() * c.len()
                        + a.dot(b) * c.len()
                        + b.dot(c) * a.len()
                        + c.dot(a) * b.len();
                    2.0 * atan2(a.dot(b.cross(c)), bottom)
                })
                .sum();
            (sum / (4.0 * std::f64::consts::PI)).round() as i64
        })
    }

    /// The same without the solid angles, which say nothing about a place on the surface itself. That one gets no answer
    pub(crate) fn turns_beside(&self, p: Point) -> Option<i64> {
        self.turns_counted(p, &mut 0)
    }

    /// The same, and adds how many triangles it looked at, for callers whose files may be made to take long
    pub(crate) fn turns_counted(&self, p: Point, looks: &mut u64) -> Option<i64> {
        WAYS.iter().find_map(|&way| self.turns_along(p, way, looks))
    }

    /// The same along one line, or nothing when it passes too close to an edge
    fn turns_along(&self, p: Point, way: Point, looks: &mut u64) -> Option<i64> {
        let mut count = 0;
        let is_unclear = self.search_until(
            |b| line_meets(p, way, *b),
            |_, f| {
                *looks += 1;
                match Passage::of(f, p, way) {
                    Passage::Missed => ControlFlow::Continue(()),
                    Passage::Unclear => ControlFlow::Break(()),
                    Passage::Through { far, .. } if far.abs() < 1e-9 => ControlFlow::Break(()),
                    Passage::Through { far, turn, .. } => {
                        if far > 0.0 {
                            count -= turn;
                        }
                        ControlFlow::Continue(())
                    }
                }
            },
        );
        is_unclear.is_none().then_some(count)
    }

    /// The first face through which the straight way between two places goes out of the solid, by more than `on`. The first
    /// place may be in front of the face's plane by that much
    pub(crate) fn leaving(&self, p: Point, to: Point, on: f64) -> Option<&Triangle> {
        let way = to - p;
        let along = Bounds::around(&[p, to]).grown(on);
        let mut first: Option<(f64, usize)> = None;
        self.search(
            |b| b.meets(along) && line_meets(p, way, b.grown(on)),
            |i, t| {
                let Some(n) = t.unit_normal() else { return };
                let (level, steep) = (n.dot(t.at[0] - p), n.dot(way));
                let is_through = level >= -on && steep > level + on;
                if !is_through {
                    return;
                }
                let part = (level / steep).max(0.0);
                if first.is_none_or(|(sooner, _)| part < sooner)
                    && t.distance2(p.along(way, part)) <= on * on
                {
                    first = Some((part, i));
                }
            },
        );
        first.map(|(_, i)| &self.triangles[i])
    }

    pub(crate) fn has_inside(&self, p: Point) -> bool {
        let around = self.bounds();
        if !around.holds(p) {
            return false;
        }
        // the way that leaves the box soonest meets the fewest triangles
        let far = |way: Point| {
            let ends = [around.low, around.high].map(|end| end - p);
            let one = |k| {
                let w = way.part(k);
                ends[usize::from(w > 0.0)].part(k) / w
            };
            one(0).min(one(1)).min(one(2))
        };
        let nearest = WAYS
            .iter()
            .flat_map(|&way| [way, way * -1.0])
            .min_by(|&a, &b| far(a).total_cmp(&far(b)));
        nearest
            .and_then(|way| self.turns_along(p, way, &mut 0))
            .unwrap_or_else(|| self.turns(p))
            > 0
    }
}

/// Directions for `Tree::turns`, which no usual model has edges or faces along
const WAYS: [Point; 4] = [
    Point::new(0.525_731_1, 0.309_017_0, 0.792_546_1),
    Point::new(-0.276_393_2, 0.850_650_8, 0.447_213_6),
    Point::new(0.688_191_0, -0.5, -0.525_731_1),
    Point::new(-0.809_017_0, -0.425_325_4, 0.405_619_8),
];

/// How a line goes past a triangle
pub(crate) enum Passage {
    /// Clearly beside it
    Missed,
    /// Too close to an edge to tell
    Unclear,
    /// `far` along the line. `turn` is 1 into the material and -1 out of it. `sum` is six times the volume between the line
    /// and the edges
    Through { far: f64, turn: i64, sum: f64 },
}

impl Passage {
    pub(crate) fn of(f: &Triangle, p: Point, way: Point) -> Self {
        let [a, b, d] = f.at.map(|q| q - p);
        // six times the volumes between the line and each edge, all of one sign when it goes through
        let v = [
            way.dot(a.cross(b)),
            way.dot(b.cross(d)),
            way.dot(d.cross(a)),
        ];
        let long = a.len() + b.len() + d.len();
        let near = 1e-12 * long * long;
        let is_ahead = v.iter().all(|&x| x > near);
        let is_behind = v.iter().all(|&x| x < -near);
        if !is_ahead && !is_behind {
            // clearly on both sides of the line is a clear miss
            let (most, least) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
            return if most > near && least < -near {
                Self::Missed
            } else {
                Self::Unclear
            };
        }
        let sum = v[0] + v[1] + v[2];
        Self::Through {
            far: a.dot(b.cross(d)) / sum,
            turn: if is_ahead { -1 } else { 1 },
            sum,
        }
    }
}

/// Whether a line from a place meets a box, with room for rounding
fn line_meets(p: Point, way: Point, b: Bounds) -> bool {
    let (mut from, mut to) = (0.0_f64, f64::INFINITY);
    for (at, d, l, h) in [
        (p.x, way.x, b.low.x, b.high.x),
        (p.y, way.y, b.low.y, b.high.y),
        (p.z, way.z, b.low.z, b.high.z),
    ] {
        let (l, h) = ((l - 1e-6 - at) / d, (h + 1e-6 - at) / d);
        from = from.max(l.min(h));
        to = to.min(l.max(h));
    }
    from <= to
}

/// How many cells so many triangles take, which follows from the halves alone
fn cells_for(count: usize) -> usize {
    // the two halves differ by one at most, so each depth has two sizes, and the last is reached soon
    let (mut size, mut small, mut large, mut all) = (count, 1, 0, 0);
    loop {
        // `small` cells with `size` triangles and `large` ones with one more
        let is_done = |n: usize| n <= LEAF;
        all += small + large;
        let (mut next_small, mut next_large) = (0, 0);
        let half = size / 2;
        if !is_done(size) {
            if size % 2 == 0 {
                next_small += 2 * small
            } else {
                next_small += small;
                next_large += small
            }
        }
        if !is_done(size + 1) {
            if size % 2 == 0 {
                next_small += large;
                next_large += large
            } else {
                next_large += 2 * large
            }
        }
        if next_small + next_large == 0 {
            return all;
        }
        (size, small, large) = (half, next_small, next_large);
    }
}

/// Below this many triangles, another thread costs more than it brings
const WORTH_A_THREAD: usize = 4096;

/// Fills the cells of some triangles. `at` is the number of the first of them, and `from` of the first triangle. The
/// numbers of a cell come sorted along the axis `by` of the cell around it
fn divide(
    triangles: &[Triangle],
    order: &mut [u32],
    cells: &mut [Cell],
    at: u32,
    from: u32,
    by: Option<usize>,
) {
    let bounds = order.iter().fold(Bounds::NOTHING, |all, &i| {
        all.join(triangles[i as usize].bounds)
    });
    cells[0] = Cell {
        bounds,
        first: from,
        end: from + order.len() as u32,
        after: at + cells.len() as u32,
    };
    if order.len() <= LEAF {
        if let Some(axis) = by {
            order.sort_unstable_by_key(|&i| rank(triangles, axis, i));
        }
        return;
    }
    let size = bounds.high - bounds.low;
    let axis = if size.x >= size.y && size.x >= size.z {
        0
    } else if size.y >= size.z {
        1
    } else {
        2
    };
    let half = order.len() / 2;
    order.select_nth_unstable_by_key(half, |&i| rank(triangles, axis, i));
    let (left, right) = order.split_at_mut(half);
    let (own, others) = cells[1..].split_at_mut(cells_for(half));
    let right_at = at + 1 + own.len() as u32;
    let mut first = || divide(triangles, left, own, at + 1, from, Some(axis));
    let mut second = || {
        divide(
            triangles,
            right,
            others,
            right_at,
            from + half as u32,
            Some(axis),
        )
    };
    if half >= WORTH_A_THREAD {
        rayon::join(first, second);
    } else {
        first();
        second();
    }
}

/// What triangles are sorted by: the middle of the box along an axis as a whole number that grows with it, and then the
/// number of the triangle, so that no two are alike
fn rank(triangles: &[Triangle], axis: usize, i: u32) -> (u64, u32) {
    let x = triangles[i as usize].bounds.middle().part(axis);
    let bits = (x + 0.0).to_bits();
    (
        if bits >> 63 == 1 {
            !bits
        } else {
            bits | 1 << 63
        },
        i,
    )
}

/// Cells that wait. The halves of a cell hold half as many triangles, so one is never deeper than the bits of a number
struct Stack {
    all: [u32; 66],
    len: usize,
}

impl Stack {
    fn new() -> Self {
        Self {
            all: [0; 66],
            len: 0,
        }
    }

    fn push(&mut self, at: usize) {
        self.all[self.len] = at as u32;
        self.len += 1;
    }

    fn pop(&mut self) -> Option<usize> {
        self.len = self.len.checked_sub(1)?;
        Some(self.all[self.len] as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{brick, cavity, mesh};

    #[test]
    fn a_tree_has_as_many_cells_as_its_halves_take() {
        fn counted(count: usize) -> usize {
            if count <= LEAF {
                1
            } else {
                1 + counted(count / 2) + counted(count - count / 2)
            }
        }
        for count in (1..3000).chain([65_535, 65_536, 65_537, 1_000_003]) {
            assert_eq!(cells_for(count), counted(count), "{count} triangles");
        }
    }

    #[test]
    fn every_triangle_is_in_one_leaf_and_every_box_is_around_its_triangles() {
        // enough for more than one thread
        let all: Vec<_> = (0..1500)
            .flat_map(|i| {
                let (x, y) = (f64::from(i % 37) * 3.0, f64::from(i / 37) * 5.0);
                brick([x, y, 0.0], [x + 1.0, y + 2.0, 1.0 + f64::from(i % 5)])
            })
            .collect();
        let tree = Tree::new(&mesh(&all));
        let mut seen = vec![0; all.len()];
        for at in tree.leaves() {
            let cell = tree.cells[at];
            assert!(cell.count() <= LEAF as u32);
            for &i in &tree.order[cell.range()] {
                seen[i as usize] += 1;
                assert_eq!(
                    cell.bounds.join(tree.triangles[i as usize].bounds),
                    cell.bounds
                );
            }
        }
        assert!(seen.iter().all(|&n| n == 1));
        // the nearest triangle by the boxes is the nearest of all
        for i in 0..200 {
            let p = Point::new(
                f64::from(i) * 0.71 - 9.0,
                f64::from(i % 23) * 9.1,
                f64::from(i % 7) - 1.0,
            );
            let nearest = tree
                .triangles
                .iter()
                .map(|t| t.distance2(p))
                .fold(f64::INFINITY, f64::min);
            assert_eq!(tree.distance2(p, f64::INFINITY), nearest);
        }
    }

    #[test]
    fn a_line_from_a_point_tells_how_often_a_surface_closes_around_it() {
        let shape = [
            brick([0.0; 3], [10.0; 3]),
            cavity([3.0; 3], [7.0; 3]),
            cavity([20.0, 0.0, 0.0], [22.0, 2.0, 2.0]),
        ];
        let tree = Tree::new(&mesh(&shape.concat()));
        for (x, want) in [(1.0, 1), (5.0, 0), (-1.0, 0), (0.0001, 1)] {
            assert_eq!(tree.turns(Point::new(x, x, x)), want, "at {x}");
        }
        // a tilted grid of points, compared with the sizes of the blocks
        let is_within =
            |p: Point, low: f64, high: f64| [p.x, p.y, p.z].iter().all(|&x| x > low && x < high);
        for i in 0..4000 {
            let (x, y, z) = (
                f64::from(i % 20),
                f64::from(i / 20 % 20),
                f64::from(i / 400),
            );
            let p = Point::new(x * 1.17 - 1.03, y * 0.61 - 1.01, z * 1.21 - 1.07);
            let want = if is_within(p, 0.0, 10.0) {
                i64::from(!is_within(p, 3.0, 7.0))
            } else {
                -i64::from(is_within(Point::new(p.x - 20.0, p.y, p.z), 0.0, 2.0))
            };
            assert_eq!(tree.turns(p), want, "at {p:?}");
        }
    }
}
