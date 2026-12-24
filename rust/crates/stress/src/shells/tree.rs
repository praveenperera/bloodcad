//! Triangles in nested boxes, for distances and for what lies inside. Shares no code with the kernel

use bloodcad_kernel::{V3, v3};

pub(crate) type Triangle = [V3; 3];

/// A cell with so many triangles stays whole
const FEW: usize = 6;

/// A triangle that comes this close to a place touches it
const TOUCHES: f64 = 1e-6;

/// Triangles in nested boxes
#[derive(Clone, Debug)]
pub(crate) struct TriangleTree {
    pub(crate) triangles: Vec<Triangle>,
    order: Vec<usize>,
    cells: Vec<Cell>,
}

/// A box around `order[first..end]`. The first half comes right after its cell
#[derive(Clone, Copy, Debug)]
struct Cell {
    low: V3,
    high: V3,
    first: usize,
    end: usize,
    /// The second half, if there are halves
    right: Option<usize>,
}

/// The triangle that is closest to a place
#[derive(Clone, Copy, Debug)]
pub(crate) struct Closest {
    pub(crate) gap: f64,
    pub(crate) on: usize,
}

fn by_axis(p: V3, axis: usize) -> f64 {
    [p.x, p.y, p.z][axis]
}

fn across([a, b, c]: Triangle) -> V3 {
    (b - a).cross(c - a)
}

/// The direction that a triangle faces
pub(crate) fn normal(t: Triangle) -> V3 {
    across(t).unit()
}

/// Twice the area of a triangle
pub(crate) fn double_area(t: Triangle) -> f64 {
    across(t).len()
}

/// Whether two triangles face the same half of space
pub(crate) fn faces_alike(a: Triangle, b: Triangle) -> f64 {
    across(a).dot(across(b))
}

/// The place in a triangle that is closest to a point, over the inside or over one of the sides
pub(crate) fn foot_on(p: V3, t: Triangle) -> V3 {
    let n = across(t);
    let mut is_inside = n.dot(n) > 0.0;
    let (mut best, mut gap) = (t[0], f64::INFINITY);
    for i in 0..3 {
        let (a, b) = (t[i], t[(i + 1) % 3]);
        let way = b - a;
        is_inside &= way.cross(p - a).dot(n) >= 0.0;
        let along = if way.dot(way) > 0.0 {
            ((p - a).dot(way) / way.dot(way)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = a + way * along;
        if (q - p).len() < gap {
            gap = (q - p).len();
            best = q;
        }
    }
    if is_inside {
        p - n * ((p - t[0]).dot(n) / n.dot(n))
    } else {
        best
    }
}

impl Cell {
    fn gap2(&self, p: V3) -> f64 {
        let out = |low: f64, high: f64, x: f64| (low - x).max(x - high).max(0.0);
        let x = out(self.low.x, self.high.x, p.x);
        let y = out(self.low.y, self.high.y, p.y);
        let z = out(self.low.z, self.high.z, p.z);
        x * x + y * y + z * z
    }

    /// Whether a ray comes through the box
    fn meets(&self, from: V3, way: V3) -> bool {
        let mut near = 0.0_f64;
        let mut far = f64::INFINITY;
        for axis in 0..3 {
            let inverse = 1.0 / by_axis(way, axis);
            let a = (by_axis(self.low, axis) - by_axis(from, axis)) * inverse;
            let b = (by_axis(self.high, axis) - by_axis(from, axis)) * inverse;
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        near <= far + 1e-9
    }
}

/// How a ray goes through a triangle: 1 out of the front, -1 into it and 0 beside it
fn turn_at(from: V3, way: V3, [a, b, c]: Triangle) -> i64 {
    let (e, f, g) = (b - a, c - a, from - a);
    let n = e.cross(f);
    let slope = way.dot(n);
    if slope == 0.0 {
        return 0;
    }
    let far = -g.dot(n) / slope;
    let q = g.cross(way);
    let (u, v) = (-f.dot(q) / slope, e.dot(q) / slope);
    if far <= 0.0 || u < 0.0 || v < 0.0 || u + v > 1.0 {
        return 0;
    }
    if slope > 0.0 { 1 } else { -1 }
}

impl TriangleTree {
    pub(crate) fn new(triangles: Vec<Triangle>) -> Self {
        let count = triangles.len();
        let mut tree = Self {
            triangles,
            order: (0..count).collect(),
            cells: Vec::new(),
        };
        if count > 0 {
            tree.divide(0, count);
        }
        tree
    }

    fn divide(&mut self, first: usize, end: usize) {
        let own = &self.order[first..end];
        let corners = || own.iter().flat_map(|&t| self.triangles[t]);
        let low = corners().fold(self.triangles[own[0]][0], |a, p| {
            v3(a.x.min(p.x), a.y.min(p.y), a.z.min(p.z))
        });
        let high = corners().fold(low, |a, p| v3(a.x.max(p.x), a.y.max(p.y), a.z.max(p.z)));
        let at = self.cells.len();
        self.cells.push(Cell {
            low,
            high,
            first,
            end,
            right: None,
        });
        if end - first <= FEW {
            return;
        }
        let size = high - low;
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        let triangles = &self.triangles;
        let key = |t: usize| {
            let [a, b, c] = triangles[t];
            by_axis(a + b + c, axis)
        };
        self.order[first..end].sort_by(|&a, &b| key(a).total_cmp(&key(b)).then(a.cmp(&b)));
        let half = usize::midpoint(first, end);
        self.divide(first, half);
        self.cells[at].right = Some(self.cells.len());
        self.divide(half, end);
    }

    /// The closest triangle, or none for a tree without any
    pub(crate) fn nearest(&self, p: V3) -> Option<Closest> {
        let mut best: Option<Closest> = None;
        let limit = |best: &Option<Closest>| best.map_or(f64::INFINITY, |b| b.gap);
        let mut stack = Vec::new();
        if !self.cells.is_empty() {
            stack.push(0);
        }
        while let Some(i) = stack.pop() {
            let cell = self.cells[i];
            if cell.gap2(p) >= limit(&best) * limit(&best) {
                continue;
            }
            match cell.right {
                None => {
                    for &on in &self.order[cell.first..cell.end] {
                        let gap = (foot_on(p, self.triangles[on]) - p).len();
                        if gap < limit(&best) {
                            best = Some(Closest { gap, on });
                        }
                    }
                }
                Some(right) => {
                    let left = i + 1;
                    // the closer half goes first
                    if self.cells[left].gap2(p) <= self.cells[right].gap2(p) {
                        stack.extend([right, left]);
                    } else {
                        stack.extend([left, right]);
                    }
                }
            }
        }
        best
    }

    /// All triangles that come within a hair of a place
    pub(crate) fn touching(&self, p: V3) -> impl Iterator<Item = Triangle> {
        let mut found = Vec::new();
        let mut stack = Vec::new();
        if !self.cells.is_empty() {
            stack.push(0);
        }
        while let Some(i) = stack.pop() {
            let cell = self.cells[i];
            if cell.gap2(p) > TOUCHES * TOUCHES {
                continue;
            }
            match cell.right {
                Some(right) => stack.extend([i + 1, right]),
                None => {
                    let own = self.order[cell.first..cell.end].iter();
                    found.extend(own.map(|&t| self.triangles[t]));
                }
            }
        }
        found
            .into_iter()
            .filter(move |&t| (foot_on(p, t) - p).len() <= TOUCHES)
    }

    /// How often the surface goes around a place, counted along a ray that starts there
    fn winding(&self, p: V3, way: V3) -> i64 {
        let mut sum = 0;
        let mut stack = Vec::new();
        if !self.cells.is_empty() {
            stack.push(0);
        }
        while let Some(i) = stack.pop() {
            let cell = self.cells[i];
            if !cell.meets(p, way) {
                continue;
            }
            match cell.right {
                Some(right) => stack.extend([i + 1, right]),
                None => {
                    let own = self.order[cell.first..cell.end].iter();
                    sum += own
                        .map(|&t| turn_at(p, way, self.triangles[t]))
                        .sum::<i64>();
                }
            }
        }
        sum
    }

    /// Whether a place is in the material. Rays that meet an edge can miscount, so three of them
    /// vote
    pub(crate) fn holds(&self, p: V3) -> bool {
        let ways = [
            v3(0.5377, 0.3217, 0.7793),
            v3(-0.2191, 0.8127, -0.5399),
            v3(0.6911, -0.7019, 0.1723),
        ];
        ways.iter().filter(|&&way| self.winding(p, way) > 0).count() >= 2
    }
}
