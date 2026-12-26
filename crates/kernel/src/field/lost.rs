//! Finds the parts of a surface that are too thin for a grid, so that they never vanish without an
//! error
//!
//! Lines of samples pass through every wall and slot, but a bar can lie between all of them. So
//! points on the surface are looked at too

use std::collections::HashSet;
use std::ops::Range;

use super::contour::Samples;
use super::error::{FieldError, FieldErrorKind::TooThin, ThinSpot};
use super::hits::{Hits, on_line};
use crate::bounds::Bounds;
use crate::error::ShapeError;
use crate::ids::{PointId, Side, Table};
use crate::solid::parts;
use crate::threads::map_all;
use crate::tolerance::LEVEL;
use crate::tree::TreeKind;
use crate::vector::V3;
use crate::winding::Surrounding;

/// Around a point on the surface, this many cells in each direction hold both air and material,
/// unless the grid lost a part. Edges of 30 degrees and more need no more
pub(super) const SEEN_NEAR: usize = 3;
/// The same around the end of a sharper edge or gap, which is thinner than a cell for longer.
/// Eight degrees need this many
pub(super) const SEEN_SHARP: usize = 8;
/// Two faces whose normals have a product below this meet in a sharp edge or gap, about 26 degrees
/// or less
pub(super) const SHARP: f64 = -0.9;
/// Below this they count as parallel, about 8 degrees or less. They make a wall, which must not
/// vanish. Faces at a wider angle make an edge, and rounding its end off is all that a grid can do
const PARALLEL: f64 = -0.99;
/// Thinner bars, in cells, may come out as a row of beads even where samples hit them
///
/// A bar along the diagonal of the cells is the worst case. Around one sample in its middle, the
/// next ones lie at the square root of 2/3
pub(super) const BAR_BREAKS: f64 = 1.64;
/// A separate body or cavity needs this volume in cells, as much as a ball two cells across. It
/// may shrink to a few samples otherwise
const LEAST_BODY: f64 = 4.18;
/// Up to this volume in cells, a pointed body may break up or shrink to less than a crumb
const LEAST_POINTED: f64 = 12.0;
/// A body is pointed if its volume is less than this part of the cube of half its length. A ball
/// has 4.19, a cube 1.54 and a regular tetrahedron 0.51
const POINTED: f64 = 1.4;
/// Surface points are looked at in this many groups, which run at the same time
const POINT_GROUPS: usize = 256;

/// A part that the grid lost: a place in it, and how thick it is where one number tells
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lost {
    pub(crate) place: V3,
    pub(crate) thickness: Option<f64>,
}

impl Lost {
    pub(crate) fn error(self, cell: f64) -> FieldError {
        let thickness = self.thickness;
        TooThin(ThinSpot { cell, thickness }).at(self.place)
    }
}

/// How far to trust the triangles
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Skin {
    /// Shells that may still overlap each other, so some triangles can lie inside of the material
    Closed,
    /// Shells that may also leave holes or hang loose
    Open,
}

/// What the samples around a place show
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    Air,
    Material,
    Both,
    Unknown,
}

/// The search for the parts of a surface that have to survive on a grid
struct LostSearch<'a> {
    facets: &'a Surrounding,
    samples: Samples<'a>,
    /// Only parts in here matter
    near: Bounds,
    /// Whether the surface ends within the grid, so that everything beyond is air
    is_whole: bool,
    skin: Skin,
}

/// Which points belong to one surface, and the volume around each surface
pub(crate) struct Apart {
    /// The point that names the surface of each point. It is the lowest one of them
    pub(crate) root: Table<PointId, PointId>,
    /// The volume at the point that names the surface, below zero for a cavity
    pub(crate) volume: Table<PointId, f64>,
}

/// Splits triangles into the surfaces that hang together
pub(crate) fn surfaces_apart(points: &Table<PointId, V3>, corners: &Table<Side, PointId>) -> Apart {
    let mut root: Table<PointId, PointId> = points.ids().collect();
    for (h, &from) in corners.numbered() {
        let (a, b) = (
            lowest(&mut root, from),
            lowest(&mut root, corners[h.after()]),
        );
        root[a.max(b)] = a.min(b);
    }
    for p in points.ids() {
        root[p] = lowest(&mut root, p);
    }
    let mut volume = Table::filled(points.len(), 0.0);
    for t in corners.as_slice().as_chunks::<3>().0 {
        let k = root[t[0]];
        // measured from a place on the surface, so that rounding does not grow with the distance
        // from the origin
        let [a, b, c] = t.map(|p| points[p] - points[k]);
        volume[k] += a.dot(b.cross(c)) / 6.0;
    }
    Apart { root, volume }
}

/// The point at the end of the way down from `p`. Shortens the way for the next time
fn lowest(root: &mut Table<PointId, PointId>, p: PointId) -> PointId {
    let mut at = p;
    while root[at] != at {
        root[at] = root[root[at]];
        at = root[at];
    }
    at
}

/// Whether the sides of some triangles pair up
fn closes(corners: &Table<Side, PointId>, sides: &[Side]) -> bool {
    let way = |&h: &Side| (corners[h], corners[h.after()]);
    let ways: HashSet<_> = sides.iter().map(way).collect();
    ways.iter().all(|&(from, to)| ways.contains(&(to, from)))
}

impl Surrounding {
    /// A separate body or cavity near a box that is too small for the cells, or too pointed for its
    /// size
    ///
    /// Patches of a broken mesh do not count, and neither does a shell inside of the material of
    /// another one
    pub(crate) fn speck(
        &self,
        points: &Table<PointId, V3>,
        corners: &Table<Side, PointId>,
        cell: f64,
        within: Bounds,
    ) -> Option<Lost> {
        // what only touches the box from outside does not matter in it
        let near = within.grown(-LEVEL);
        let Apart { root, volume } = surfaces_apart(points, corners);
        let small = LEAST_BODY * cell * cell * cell;
        let pointed = LEAST_POINTED * cell * cell * cell;
        let mut looked = Table::filled(points.len(), false);
        let mut stack = Vec::new();
        for t in corners.as_slice().as_chunks::<3>().0 {
            let [a, b, c] = t.map(|p| points[p]);
            let k = root[t[0]];
            let size = volume[k].abs();
            if looked[k] || size >= pointed || size < 1e-9 * small || !meets(near, [a, b, c]) {
                continue;
            }
            let n = (b - a).cross(c - a);
            if n.len() == 0.0 {
                continue;
            }
            looked[k] = true;
            let (p, step) = ((a + b + c) * (1.0 / 3.0), n.unit() * (1e-3 * cell));
            if self.encloses(p + step, &mut stack) == self.encloses(p - step, &mut stack) {
                continue;
            }
            let body: Vec<Side> = corners.ids().filter(|&h| root[corners[h]] == k).collect();
            if !closes(corners, &body) {
                continue;
            }
            let own = || body.iter().map(|&h| points[corners[h]]);
            let middle = own().fold(Bounds::NONE, Bounds::with).center();
            let half = own().fold(0.0, |half: f64, p| half.max((p - middle).len()));
            if size < small || size < POINTED * half * half * half {
                return Some(Lost {
                    place: middle,
                    thickness: None,
                });
            }
        }
        None
    }

    /// A wall, bar or gap that the surface has inside of `within` and the sampled values miss
    pub(crate) fn lost(
        &self,
        samples: Samples<'_>,
        hits: &[Hits; 3],
        skin: Skin,
        within: Bounds,
    ) -> Result<Option<Lost>, ShapeError> {
        let all = samples.grid.bounds();
        let ends = self.nodes[0].bounds;
        let search = LostSearch {
            facets: self,
            samples,
            // what only touches the region from outside does not matter in it
            near: Bounds {
                low: within.low.high(all.low),
                high: within.high.low(all.high),
            }
            .grown(-LEVEL),
            is_whole: has(all, ends.low) && has(all, ends.high),
            skin,
        };
        let walls = map_all(&[0, 1, 2], |&d| search.lost_wall(&hits[d], d))?;
        if let Some(lost) = walls.into_iter().flatten().next() {
            return Ok(Some(lost));
        }
        let groups: Vec<usize> = (0..POINT_GROUPS).collect();
        let points = map_all(&groups, |&g| search.lost_point(g))?;
        Ok(points.into_iter().flatten().next())
    }

    /// Whether a place lies in the material
    pub(crate) fn encloses(&self, p: V3, stack: &mut Vec<u32>) -> bool {
        self.winding(p, stack).abs() > 0.5
    }

    fn normal(&self, t: usize) -> V3 {
        let [a, b, c] = self.triangles[t];
        (b - a).cross(c - a).unit()
    }

    /// The product of the normals, -1 where two triangles face away from each other or toward each
    /// other
    fn facing(&self, a: usize, b: usize) -> f64 {
        self.normal(a).dot(self.normal(b))
    }

    /// The first triangle that a straight path from `p` passes through, and the share of the path
    /// up to it
    fn crossed(&self, p: V3, way: V3, stack: &mut Vec<u32>) -> Option<(f64, usize)> {
        let room = Bounds::of(&[p, p + way]);
        let least = LEVEL / way.len();
        let mut found = None;
        let mut nearest = 1.0;
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = self.nodes[i as usize];
            if !node.bounds.touches(room) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    for t in TreeKind::leaf(first, count) {
                        let Some(at) = facet_crossing(self.triangles[t], p, way) else {
                            continue;
                        };
                        // the path starts on a triangle, and a doubled one is no wall
                        if at > least && at < nearest {
                            nearest = at;
                            found = Some((at, t));
                        }
                    }
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
        found
    }

    /// The nearest face no farther than `limit` from a place on triangle `t`, in front of the
    /// triangle or, for a limit below zero, behind it
    fn opposite(&self, t: usize, p: V3, limit: f64, stack: &mut Vec<u32>) -> Option<Opposite> {
        let way = self.normal(t) * limit;
        let (share, other) = self.crossed(p, way, stack)?;
        Some(Opposite {
            gap: share * limit.abs(),
            middle: p + way * (share / 2.0),
            product: self.facing(t, other),
        })
    }
}

/// What lies across a wall or gap
#[derive(Clone, Copy)]
struct Opposite {
    /// How far away it is
    gap: f64,
    /// The place halfway
    middle: V3,
    /// The product of both normals
    product: f64,
}

/// Which sides of the surface to look at, and how: the material or the air around a place
struct Around<'a> {
    facets: &'a Surrounding,
    cell: f64,
    is_inside: bool,
}

impl Around<'_> {
    /// Whether a bar or hole around a place is too thin in both directions across it
    fn is_bar(&self, at: V3, n: V3, side: V3, stack: &mut Vec<u32>) -> bool {
        let limit = BAR_BREAKS * self.cell;
        self.across(at, n, stack) < limit && self.across(at, side.unit(), stack) < limit
    }

    /// How far the material or air around a place reaches along a line in both directions, or
    /// infinity beyond [`BAR_BREAKS`] cells to one side
    fn across(&self, at: V3, way: V3, stack: &mut Vec<u32>) -> f64 {
        let limit = BAR_BREAKS * self.cell;
        self.until(at, way * limit, stack) + self.until(at, way * -limit, stack)
    }

    /// How far a place is from the end of its material or air, or infinity if that lies beyond the
    /// path
    fn until(&self, at: V3, path: V3, stack: &mut Vec<u32>) -> f64 {
        let Some((share, _)) = self.facets.crossed(at, path, stack) else {
            return f64::INFINITY;
        };
        let far = share * path.len();
        // faces inside of other shells do not end the material, so only a place beyond counts
        let beyond = at + path.unit() * (far + 1e-3 * path.len());
        if self.facets.encloses(beyond, stack) == self.is_inside {
            f64::INFINITY
        } else {
            far
        }
    }

    /// A place from which the material or air around `at` goes on for a cell along a line, as far
    /// as `at` or beyond
    ///
    /// This is `at` itself, or for a pin with its tip near, the place a cell behind the tip. None
    /// is left for a piece that is shorter than a cell
    fn cell_on(&self, at: V3, step: V3, stack: &mut Vec<u32>) -> Option<V3> {
        let ahead = self.until(at, step, stack);
        let behind = self.until(at, step * -1.0, stack);
        let cell = step.len();
        let back = if ahead < behind {
            step * (ahead / cell - 1.0)
        } else if behind < cell {
            step * (1.0 - behind / cell)
        } else {
            return Some(at);
        };
        let place = at + back;
        (self.facets.encloses(place, stack) == self.is_inside).then_some(place)
    }
}

/// Walls thinner than this many cells may come out in pieces, even where samples hit them
///
/// Hits next to each other along a diagonal do not join. A wall along the grid has none of those.
/// It is whole or falls between the samples, and the lines of samples tell
pub(super) fn wall_breaks(n: V3) -> f64 {
    let (x, y, z) = (n.x.abs(), n.y.abs(), n.z.abs());
    if x.max(y).max(z) > 1.0 - 1e-6 {
        0.0
    } else {
        x + y + z - x.min(y).min(z)
    }
}

impl LostSearch<'_> {
    /// A wall or a gap that some line passes between two samples
    ///
    /// The lines also clip sharp edges this way, so only two faces that are nearly parallel count
    fn lost_wall(&self, lines: &Hits, d: usize) -> Option<Lost> {
        let grid = self.samples.grid;
        let start = parts(grid.first)[d];
        let cell_of = |at: f64| ((at - start) / grid.cell).floor();
        for r in 0..lines.lines() {
            let line = lines.line(r);
            let total: i64 = line.iter().map(|h| h.turn()).sum();
            let mut depth = 0;
            for &[a, b] in line.array_windows() {
                let before = depth;
                depth += a.turn();
                // where two shells overlap, the material goes on beyond the faces
                if total == 0 && (before > 0) == (depth > 0) {
                    continue;
                }
                if a.enters == b.enters || b.at - a.at <= LEVEL || cell_of(a.at) != cell_of(b.at) {
                    continue;
                }
                let middle = on_line(grid, d, r, (a.at + b.at) / 2.0);
                let (one, other) = (a.triangle as usize, b.triangle as usize);
                if has(self.near, middle) && self.facets.facing(one, other) < PARALLEL {
                    // the line can pass at a slant, and then the wall is thinner than its way
                    let slant = parts(self.facets.normal(one))[d].abs();
                    return Some(Lost {
                        place: middle,
                        thickness: Some((b.at - a.at) * slant),
                    });
                }
            }
        }
        None
    }

    /// A point in one group of triangles on a part that the values do not show
    fn lost_point(&self, group: usize) -> Option<Lost> {
        let count = self.facets.triangles.len();
        let mut stack = Vec::new();
        (count * group / POINT_GROUPS..count * (group + 1) / POINT_GROUPS)
            .find_map(|t| self.lost_point_on(t, &mut stack))
    }

    fn lost_point_on(&self, t: usize, stack: &mut Vec<u32>) -> Option<Lost> {
        let cell = self.samples.grid.cell;
        let c = self.facets.triangles[t];
        if !self.near.touches(Bounds::of(&c)) {
            return None;
        }
        // points at most a cell apart, in rows along the longest side
        let side = |k: usize| (c[(k + 1) % 3] - c[k]).len();
        let long = (1..3).fold(0, |long, k| if side(k) > side(long) { k } else { long });
        let (from, to, top) = (c[long], c[(long + 1) % 3], c[(long + 2) % 3]);
        let length = (to - from).len();
        if length == 0.0 {
            return None;
        }
        let foot = from + (to - from) * ((top - from).dot(to - from) / (length * length));
        let height = (top - foot).len();
        if height == 0.0 {
            return None;
        }
        let rows = (height / cell).ceil().max(1.0);
        let up = (top - foot) * (1.0 / height);
        for j in rows_across(self.near, from, up, height, rows) {
            let up = (j as f64 + 0.5) / rows;
            let first = from + (top - from) * up;
            let side = (to - from) * (1.0 - up);
            let steps = (side.len() / cell).ceil().max(1.0);
            let (enter, leave) = share_in(self.near, first, side);
            let begin = (enter * steps - 0.5).ceil().max(0.0);
            let end = (leave * steps - 0.5).floor();
            // a side that passes by has no end, or one before its begin
            let is_near = end >= begin;
            if !is_near {
                continue;
            }
            for i in begin as usize..=end as usize {
                let p = first + side * ((i as f64 + 0.5) / steps);
                if let Some(lost) = self.lost_at(t, p, stack) {
                    return Some(lost);
                }
            }
        }
        None
    }

    /// The part at a place on triangle `t`, if the values do not show it
    fn lost_at(&self, t: usize, p: V3, stack: &mut Vec<u32>) -> Option<Lost> {
        let cell = self.samples.grid.cell;
        let seen = self.seen(p, 1);
        if seen == Seen::Unknown {
            return None;
        }
        let mut reach = SEEN_NEAR;
        for side in [-1.0, 1.0] {
            // a slanted edge can hide between the samples up to a thickness of 1.7 cells
            let Some(o) = self.facets.opposite(t, p, side * 2.0 * cell, stack) else {
                continue;
            };
            if o.product < SHARP {
                reach = SEEN_SHARP;
            }
            if o.product < PARALLEL
                && o.gap < BAR_BREAKS * cell
                && has(self.near, o.middle)
                && self.breaks_up(t, o, stack)
            {
                return Some(Lost {
                    place: o.middle,
                    thickness: Some(o.gap),
                });
            }
        }
        // every triangle of closed shells ends the material, unless it lies inside of another shell
        if seen != Seen::Both
            && self.skin == Skin::Closed
            && self.seen(p, SEEN_NEAR) == seen
            && self.seen(p, reach) == seen
        {
            let step = self.facets.normal(t) * (cell * 1e-3);
            if self.facets.encloses(p + step, stack) != self.facets.encloses(p - step, stack) {
                return Some(Lost {
                    place: p,
                    thickness: None,
                });
            }
        }
        None
    }

    /// Whether the two faces belong to a wall or bar, or to a gap or hole, that cells of this size
    /// may break up
    ///
    /// It has to be a cell long to all sides, or for a bar in its own direction. Ends get rounded
    /// by up to a cell anyway. A rib or groove on something larger is no bar, since nothing closes
    /// it on one side
    fn breaks_up(&self, t: usize, o: Opposite, stack: &mut Vec<u32>) -> bool {
        let cell = self.samples.grid.cell;
        let around = Around {
            facets: self.facets,
            cell,
            is_inside: self.facets.encloses(o.middle, stack),
        };
        let n = self.facets.normal(t);
        let c = self.facets.triangles[t];
        for k in 0..3 {
            let edge = c[(k + 1) % 3] - c[k];
            if edge.len() == 0.0 {
                continue;
            }
            let along = edge.unit() * cell;
            let Some(on) = around.cell_on(o.middle, along, stack) else {
                continue;
            };
            let side = n.cross(edge.unit()) * cell;
            if let Some(over) = around.cell_on(o.middle, side, stack) {
                let limit = wall_breaks(n) * cell;
                if o.gap < limit
                    && around.across(on, n, stack) < limit
                    && around.across(over, n, stack) < limit
                {
                    return true;
                }
            }
            if around.is_bar(o.middle, n, side, stack) && around.is_bar(on, n, side, stack) {
                return true;
            }
        }
        false
    }

    /// What the samples show in the cell of a place and `reach` cells around it
    fn seen(&self, p: V3, reach: usize) -> Seen {
        let grid = self.samples.grid;
        let from = parts(p - grid.first);
        let reach = reach as i64;
        let (mut air, mut material) = (false, false);
        let mut rows = [const { 0..=0 }; 3];
        for d in 0..3 {
            let k = (from[d] / grid.cell).floor() as i64;
            let last = grid.count[d] as i64 - 1;
            if k < reach || k + 1 + reach > last {
                // nothing is known about places beyond the grid, unless the surface ends before them
                if !self.is_whole {
                    return Seen::Unknown;
                }
                air = true;
            }
            let (low, high) = ((k - reach).max(0), (k + 1 + reach).min(last));
            rows[d] = low as usize..=high.max(0) as usize;
        }
        for z in rows[2].clone() {
            for y in rows[1].clone() {
                for x in rows[0].clone() {
                    if self.samples.at([x, y, z]) < 0.0 {
                        material = true;
                    } else {
                        air = true;
                    }
                    if air && material {
                        return Seen::Both;
                    }
                }
            }
        }
        if air { Seen::Air } else { Seen::Material }
    }
}

/// How far along `way` a line from `p` passes through a triangle (Möller and Trumbore 1997)
fn facet_crossing([a, b, c]: [V3; 3], p: V3, way: V3) -> Option<f64> {
    let (ab, ac) = (b - a, c - a);
    let h = way.cross(ac);
    let det = ab.dot(h);
    if det == 0.0 {
        return None;
    }
    let s = p - a;
    let u = s.dot(h) / det;
    let q = s.cross(ab);
    let v = way.dot(q) / det;
    (!(u < 0.0 || v < 0.0 || u + v > 1.0)).then(|| ac.dot(q) / det)
}

/// Whether a place lies in a box
fn has(b: Bounds, p: V3) -> bool {
    b.touches(Bounds::point(p))
}

/// Whether some of a triangle lies in the box
pub(crate) fn meets(b: Bounds, triangle: [V3; 3]) -> bool {
    if !b.touches(Bounds::of(&triangle)) {
        return false;
    }
    // each side of the box cuts away what lies beyond it
    let mut left = triangle.to_vec();
    let (low, high) = (parts(b.low), parts(b.high));
    for d in 0..3 {
        for (at, out) in [(low[d], -1.0), (high[d], 1.0)] {
            let over = |p: V3| (parts(p)[d] - at) * out;
            let mut kept = Vec::with_capacity(left.len() + 1);
            for (k, &p) in left.iter().enumerate() {
                let q = left[(k + 1) % left.len()];
                let (over_p, over_q) = (over(p), over(q));
                if over_p <= 0.0 {
                    kept.push(p);
                }
                if over_p < 0.0 && over_q > 0.0 || over_p > 0.0 && over_q < 0.0 {
                    kept.push(p + (q - p) * (over_p / (over_p - over_q)));
                }
            }
            left = kept;
        }
    }
    !left.is_empty()
}

/// Which rows of points can lie in a box. The rows cover a height above `from` in direction `up`
/// evenly. A triangle may be far larger than the box
pub(super) fn rows_across(b: Bounds, from: V3, up: V3, height: f64, rows: f64) -> Range<usize> {
    let middle = (b.center() - from).dot(up);
    let half = b.size() * 0.5;
    let reach = half.x * up.x.abs() + half.y * up.y.abs() + half.z * up.z.abs();
    let first = ((middle - reach) / height * rows - 0.5).floor().max(0.0);
    let end = ((middle + reach) / height * rows + 0.5).ceil().min(rows);
    if end > first {
        first as usize..end as usize
    } else {
        0..0
    }
}

/// The first and last share of a straight path that lies in a box, the wrong way around if none does
fn share_in(b: Bounds, from: V3, way: V3) -> (f64, f64) {
    let (low, high) = (parts(b.low - from), parts(b.high - from));
    let (mut enter, mut leave): (f64, f64) = (0.0, 1.0);
    for (d, way) in parts(way).into_iter().enumerate() {
        if way == 0.0 {
            if low[d] > 0.0 || high[d] < 0.0 {
                return (1.0, 0.0);
            }
        } else {
            let (x, y) = (low[d] / way, high[d] / way);
            enter = enter.max(x.min(y));
            leave = leave.min(x.max(y));
        }
    }
    (enter, leave)
}
