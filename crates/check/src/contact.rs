//! What there is between the triangles of a surface that come near each other

use std::sync::atomic::{AtomicU64, Ordering};

use rayon::prelude::*;

use crate::mesh::{DEEP, Mesh, STEPS, Triangle};
use crate::patch::{Patch, Spot, WIDE, kept_side, widest_place};
use crate::point::{Bounds, Point};
use crate::tree::Tree;

/// Two triangles are back to back when the angle between their normals has no larger cosine than this. Sides of a wedge
/// above 8 degrees are close along a line only, and a large part has many edges
const OPPOSITE: f64 = -0.99;

/// Two triangles whose planes are closer to parallel than this have no line in common that says anything, as the sine of
/// the angle between them
const LEAN: f64 = 1e-3;

/// A line that two triangles share has to be this many times as long as rounding to count
const LINE_IN_STEPS: f64 = 100.0;

/// How two triangles of one surface lie on each other, back to back
#[derive(Clone, Debug)]
pub(crate) enum Contact {
    Apart,
    /// They fold together at an edge that they share, or have the same three corners
    Fold,
    /// One of two such triangles is so low that rounding may have turned it, or that it is within the limit of the other
    /// though the edge is open. So the fold needs a second sign
    Turned(Spot),
    /// They share no edge, and the smaller lies on the larger as a whole
    Flat(Spot),
    /// Only a part of one is that close to the other, as along the edge of a wedge
    Close(Spot),
}

/// What was found between one or more triangles and those behind them in the list
#[derive(Clone, Debug, Default)]
pub(crate) struct Contacts {
    /// Pairs of which an edge goes through the inside of the other
    pub crossing: u64,
    /// Pairs that share a line in which the surface crosses itself
    pub in_line: u64,
    pub crossing_at: Option<Point>,
    pub folds: u64,
    pub turned: u64,
    pub flats: u64,
    pub flat: Vec<Spot>,
    pub close: Vec<Spot>,
    pub skins: u64,
    pub skin: Vec<Spot>,
}

impl Contacts {
    fn is_empty(&self) -> bool {
        self.crossing + self.in_line + self.folds + self.turned + self.flats + self.skins == 0
            && self.close.is_empty()
    }

    pub(crate) fn add(&mut self, mut other: Self) {
        self.crossing += other.crossing;
        self.in_line += other.in_line;
        self.crossing_at = self.crossing_at.or(other.crossing_at);
        self.folds += other.folds;
        self.turned += other.turned;
        self.flats += other.flats;
        self.skins += other.skins;
        self.flat.append(&mut other.flat);
        self.close.append(&mut other.close);
        self.skin.append(&mut other.skin);
    }

    fn meet(&mut self, contact: Contact) {
        let has_area = |s: &Spot| s.size.area > 0.0;
        match contact {
            Contact::Apart => {}
            Contact::Fold => self.folds += 1,
            Contact::Turned(s) => {
                self.turned += 1;
                self.close.extend(Some(s).filter(has_area));
            }
            Contact::Flat(s) => {
                self.flats += 1;
                if has_area(&s) {
                    self.flat.push(s.clone());
                    self.close.push(s);
                }
            }
            Contact::Close(s) => self.close.extend(Some(s).filter(has_area)),
        }
    }

    /// The pairs that are folds, once everything is known about one surface
    pub(crate) fn folded(&self) -> u64 {
        let mut out = self.folds;
        if widest_place(&self.flat).width() > WIDE {
            out += self.flats;
        }
        if self.turned > 0 && widest_place(&self.close).width() > WIDE {
            out += self.turned;
        }
        out
    }
}

/// What the search for contacts asks of a triangle again and again: a vector across it, the length of that, and how far
/// its corners reach from the origin along an axis
#[derive(Clone, Copy, Debug)]
pub(crate) struct Leaning {
    normal: Point,
    size: f64,
    far: f64,
    /// How far rounding can have moved its corners
    rounding: f64,
}

impl Leaning {
    pub(crate) fn of(t: &Triangle) -> Self {
        let normal = t.cross();
        Self {
            normal,
            size: normal.len(),
            far: t.bounds.low.reach().max(t.bounds.high.reach()),
            rounding: t.bounds.rounding(),
        }
    }
}

/// How much work a judgement may take. Files whose triangles all lie on each other would take years
#[derive(Debug)]
pub(crate) struct Budget {
    left: AtomicU64,
}

/// The file has more contact between its triangles than the budget allows
#[derive(Debug)]
pub(crate) struct Spent;

/// To look at a pair that lies on each other takes about as long as to rule out so many
const CLOSE_WORK: u64 = 50;

impl Budget {
    pub(crate) fn new(pairs: u64) -> Self {
        Self {
            left: AtomicU64::new(pairs),
        }
    }

    pub(crate) fn take(&self, work: u64) -> Result<(), Spent> {
        let taken = self
            .left
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(work)
            });
        taken.map(|_| ()).map_err(|_| Spent)
    }
}

/// A surface with all that the search for contacts needs
pub(crate) struct Search<'a> {
    pub tree: &'a Tree,
    /// For each triangle one that stands for all that it is connected with over edges
    pub surface: &'a [u32],
    leanings: Vec<Leaning>,
}

impl<'a> Search<'a> {
    pub(crate) fn new(tree: &'a Tree, surface: &'a [u32]) -> Self {
        Self {
            tree,
            surface,
            leanings: tree.triangles.par_iter().map(Leaning::of).collect(),
        }
    }

    /// What there is between each triangle and those after it, for the triangles that have something, in file order
    pub(crate) fn all(&self, budget: &Budget) -> Result<Vec<(u32, Contacts)>, Spent> {
        let leaves = self.tree.leaves();
        let found: Vec<Vec<(u32, Contacts)>> = leaves
            .par_iter()
            .map(|&at| self.of_leaf(at, budget))
            .collect::<Result<_, _>>()?;
        let mut out: Vec<(u32, Contacts)> = found.into_iter().flatten().collect();
        out.sort_unstable_by_key(|(i, _)| *i);
        Ok(out)
    }

    /// The triangles of a cell lie side by side, so one search finds the neighbors of all of them
    fn of_leaf(&self, at: usize, budget: &Budget) -> Result<Vec<(u32, Contacts)>, Spent> {
        let c = &self.tree.cells[at];
        let near = self.tree.meeting(c.bounds);
        budget.take(near.len() as u64 * u64::from(c.count()))?;
        let mut out = Vec::new();
        for &i in &self.tree.order[c.range()] {
            let found = self.of_triangle(i, &near, budget)?;
            if !found.is_empty() {
                out.push((i, found));
            }
        }
        Ok(out)
    }

    /// What there is between triangle `i` and those of `others` that come after it and whose boxes meet its own
    pub(crate) fn of_triangle(
        &self,
        i: u32,
        others: &[u32],
        budget: &Budget,
    ) -> Result<Contacts, Spent> {
        let (a, own) = (&self.tree.triangles[i as usize], self.leanings[i as usize]);
        let around = self.tree.with_room(a.bounds);
        let surface = self.surface[i as usize];
        let mut out = Contacts::default();
        for &j in others {
            let b = &self.tree.triangles[j as usize];
            if j <= i || !around.meets(b.bounds) {
                continue;
            }
            let (other, shared) = (self.leanings[j as usize], a.shared_corners(b));
            let is_same = self.surface[j as usize] == surface;
            let turn = own.normal.dot(other.normal);
            // two that share an edge cannot cross, and they fold only where the surface turns back
            if shared == 2 && turn >= 0.0 && is_same {
                continue;
            }
            let deep = DEEP.max(own.far.max(other.far) / STEPS);
            if shared >= 2 || a.is_beside(b, own.normal, deep * own.size) {
                // no line of one goes through the other
            } else if let Some(p) = a.crossing_with(b, deep, 2.0 * own.rounding.max(other.rounding))
            {
                out.crossing += 1;
                out.crossing_at.get_or_insert(p);
            } else if let Some(p) = crossing_in_line(self.tree, a, b, deep) {
                out.in_line += 1;
                out.crossing_at.get_or_insert(p);
            }
            if is_same {
                // the first questions of `contact`, which rule out most pairs
                if shared >= 2 || turn <= OPPOSITE * own.size * other.size {
                    budget.take(CLOSE_WORK)?;
                    out.meet(contact(a, b, deep));
                }
            } else {
                let mut wall = skin(self.tree, a, b, budget)?;
                out.skins += u64::from(!wall.is_empty());
                out.skin.append(&mut wall);
            }
        }
        Ok(out)
    }
}

pub(crate) fn contact(a: &Triangle, b: &Triangle, deep: f64) -> Contact {
    let shared = a.shared_corners(b);
    if shared == 3 {
        return Contact::Fold;
    }
    let (n, m) = (a.cross(), b.cross());
    let is_opposite = n.dot(m) <= OPPOSITE * n.len() * m.len();
    if n.dot(m) >= 0.0 || shared < 2 && !is_opposite {
        return Contact::Apart;
    }
    // the smaller triangle is measured against the plane of the larger, which rounding tilts less
    let (up, on, other) = if n.len() >= m.len() {
        (n, a, b)
    } else {
        (m, b, a)
    };
    let farthest = other.at.iter().fold(0.0_f64, |far, &p| {
        far.max((p - on.at[0]).dot(up).abs() / up.len())
    });
    let has_way = a.height() > 1.5 * deep && b.height() > 1.5 * deep;
    let spot = Spot::new(
        if is_opposite {
            shade(on, other, up, deep)
        } else {
            Vec::new()
        },
        deep,
    );
    // neighbors that lie on each other may face each other at any angle, since one of them may be tiny
    if shared == 2 && farthest <= deep {
        return if a.height() > WIDE && b.height() > WIDE {
            Contact::Fold
        } else {
            Contact::Turned(spot)
        };
    }
    if !is_opposite {
        Contact::Apart
    } else if farthest <= deep && has_way {
        Contact::Flat(spot)
    } else {
        Contact::Close(spot)
    }
}

/// The outline of the part of `b` that is over or under `a` and within `deep` of it
///
/// `up` is a vector of any length across `a`. The outline of that part is cut in the plane of `b`, where each corner has
/// its shares of the three corners of `b`
fn shade(a: &Triangle, b: &Triangle, up: Point, deep: f64) -> Vec<Point> {
    let mut shares = vec![[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for wall in 0..5 {
        // how far each corner of `b` is on the right side of three sides, the top and the bottom
        let far = b.at.map(|p| {
            let high = (p - a.at[0]).dot(up) / up.len();
            match wall {
                3 => deep - high,
                4 => deep + high,
                side => up
                    .cross(a.at[(side + 1) % 3] - a.at[side])
                    .dot(p - a.at[side]),
            }
        });
        let of = |s: [f64; 3]| s[0] * far[0] + s[1] * far[1] + s[2] * far[2];
        let mut left = Vec::with_capacity(shares.len() + 1);
        for (i, &p) in shares.iter().enumerate() {
            let q = shares[(i + 1) % shares.len()];
            let (x, y) = (of(p), of(q));
            if x >= 0.0 {
                left.push(p);
            }
            if x * y < 0.0 {
                let s = x / (x - y);
                left.push(std::array::from_fn(|k| p[k] + s * (q[k] - p[k])));
            }
        }
        shares = left;
    }
    shares
        .iter()
        .map(|s| {
            Point::ORIGIN
                .along(b.at[0], s[0])
                .along(b.at[1], s[1])
                .along(b.at[2], s[2])
        })
        .collect()
}

/// Smaller places say nothing about a wall, in mm2. Triangles that meet at a corner only share about that much
const SPECK_OF_WALL: f64 = 1e-12;

/// Where two triangles of different surfaces are the two sides of a wall without thickness
///
/// Two bodies that touch look the same there. So this looks a little beyond both triangles: a wall has nothing on either
/// side, and bodies in contact have material on both. Two bodies that are both thinner than that look are taken for a
/// wall. Returns the pieces of the wall
pub(crate) fn skin(
    tree: &Tree,
    a: &Triangle,
    b: &Triangle,
    budget: &Budget,
) -> Result<Vec<Spot>, Spent> {
    let n = b.cross();
    if n.len() == 0.0 {
        return Ok(Vec::new());
    }
    let up = n * (1.0 / n.len());
    // what counts is the rounding across the wall, which is small for a flat wall at z = 10 even when x is large
    let deep = DEEP.max(rounding_along(a, up)).max(rounding_along(b, up));
    if matches!(contact(a, b, deep), Contact::Apart | Contact::Fold) {
        return Ok(Vec::new());
    }
    budget.take(CLOSE_WORK)?;
    let m = a.cross();
    let whole = if n.len() >= m.len() {
        shade(b, a, n, deep)
    } else {
        shade(a, b, m, deep)
    };
    if Patch::of(&whole).area <= SPECK_OF_WALL {
        return Ok(Vec::new());
    }
    // just far enough that rounding cannot put a face there
    let step = 4.0 * deep;
    let mut found = Vec::new();
    for piece in pieces_under(tree, whole, [a, b], up, deep, budget)? {
        budget.take(CLOSE_WORK)?;
        let spot = Spot::new(piece, deep);
        if spot.size.area == 0.0 {
            continue;
        }
        let middle = spot.size.middle;
        let (x, y) = (height_over(a, middle, up), height_over(b, middle, up));
        let is_air = |far: f64| tree.turns(middle.along(up, far)) == 0;
        if is_air(x.max(y) + step) && is_air(x.min(y) - step) {
            found.push(spot);
        }
    }
    Ok(found)
}

/// How far rounding to 32 bits can move the corners along a unit vector
fn rounding_along(t: &Triangle, way: Point) -> f64 {
    let far = t.at.iter().fold(Point::ORIGIN, |far, p| {
        far.highest(Point::new(
            (p.x * way.x).abs(),
            (p.y * way.y).abs(),
            (p.z * way.z).abs(),
        ))
    });
    far.len() / STEPS
}

/// How far the plane of a triangle is above a place, along a unit vector that is about its normal
fn height_over(t: &Triangle, p: Point, up: Point) -> f64 {
    let n = t.cross();
    (t.at[0] - p).dot(n) / up.dot(n)
}

/// Cuts a flat outline along every other triangle that lies on it. What is above and below is the same all over each
/// piece then, while a body on a part of a wall would hide the rest of it
///
/// A piece takes along only the triangles that still lie on it. So a body of many small ones costs about as much time as
/// it has triangles there, and no limit has to leave a part of the wall out
fn pieces_under(
    tree: &Tree,
    whole: Vec<Point>,
    pair: [&Triangle; 2],
    up: Point,
    deep: f64,
    budget: &Budget,
) -> Result<Vec<Vec<Point>>, Spent> {
    let around = Bounds::around(&whole).grown(deep);
    let mut on = Vec::new();
    tree.search(
        |c| around.meets(*c),
        |i, o| {
            if pair.iter().any(|p| p.ids == o.ids) {
                return;
            }
            let n = o.cross();
            if n.dot(up).abs() >= 0.99 * n.len() && gap_to(o, whole[0], up) <= deep {
                on.push(i as u32);
            }
        },
    );
    let mut done = Vec::new();
    let mut open = vec![(whole, on)];
    while let Some((piece, others)) = open.pop() {
        budget.take(1 + others.len() as u64)?;
        let there: Vec<u32> = others
            .into_iter()
            .filter(|&i| covers_some(&tree.triangles[i as usize], &piece))
            .collect();
        if there.is_empty() {
            done.push(piece);
            continue;
        }
        // one from the middle of the list, as neighbors in it lie next to each other, leaves about half on each side
        let middle = there[there.len() / 2];
        let o = &tree.triangles[middle as usize];
        let left: Vec<u32> = there.into_iter().filter(|&i| i != middle).collect();
        let n = o.cross();
        let mut rest = piece;
        for side in 0..3 {
            let way = n.cross(o.at[(side + 1) % 3] - o.at[side]);
            let outside = kept_side(&rest, o.at[side], way, -1.0);
            if Patch::of(&outside).area > SPECK_OF_WALL {
                open.push((outside, left.clone()));
            }
            rest = kept_side(&rest, o.at[side], way, 1.0);
        }
        open.push((rest, left));
    }
    Ok(done)
}

/// Whether a triangle lies on more than a speck of a flat outline in about the same plane
fn covers_some(t: &Triangle, outline: &[Point]) -> bool {
    // a plane that is not along an axis may have the other box beside it by rounding
    let near = 1e-3;
    let (o, own) = (Bounds::around(outline), t.bounds);
    let is_off = |from: f64, to: f64, low: f64, high: f64| from > high + near || to < low - near;
    if is_off(own.low.x, own.high.x, o.low.x, o.high.x)
        || is_off(own.low.y, own.high.y, o.low.y, o.high.y)
        || is_off(own.low.z, own.high.z, o.low.z, o.high.z)
    {
        return false;
    }
    let n = t.cross();
    let mut rest = outline.to_vec();
    for side in 0..3 {
        rest = kept_side(
            &rest,
            t.at[side],
            n.cross(t.at[(side + 1) % 3] - t.at[side]),
            1.0,
        );
        if rest.len() < 3 {
            return false;
        }
    }
    Patch::of(&rest).area > SPECK_OF_WALL
}

/// How far the closest corner is from a plane with a unit normal
fn gap_to(t: &Triangle, on: Point, up: Point) -> f64 {
    t.at.iter()
        .fold(f64::INFINITY, |least, &p| least.min((p - on).dot(up).abs()))
}

/// Where two surfaces cross in a line that runs along their edges, which `pierced_at` cannot see
///
/// Two boxes that overlap in line, with their sides in the same planes, cross like that. Two that touch have the same line
/// in common. So this looks at the four corners between the triangles. The surface goes around the overlap more than once,
/// and around no place when bodies touch. A body that is inside out is another fault, which `is_nested` finds
pub(crate) fn crossing_in_line(
    tree: &Tree,
    a: &Triangle,
    b: &Triangle,
    deep: f64,
) -> Option<Point> {
    if a.shared_corners(b) >= 2 {
        return None;
    }
    let (n, m) = (a.unit_normal()?, b.unit_normal()?);
    if a.is_beside(b, n, deep) || b.is_beside(a, m, deep) {
        return None;
    }
    let line = n.cross(m);
    if line.len() < LEAN {
        return None;
    }
    let way = line * (1.0 / line.len());
    // from a corner of `a` within its plane to the plane of `b`
    let down = m.along(n, -m.dot(n));
    let from = a.at[0].along(down, (b.at[0] - a.at[0]).dot(m) / down.dot(m));
    let (mut low, mut high) = (f64::NEG_INFINITY, f64::INFINITY);
    // how far rounding can move the two ends. It is a lot where a side leaves the line at a small angle
    let (mut doubt_low, mut doubt_high) = (0.0, 0.0);
    for (f, up) in [(a, n), (b, m)] {
        for k in 0..3 {
            let side = f.at[(k + 1) % 3] - f.at[k];
            let inward = up.cross(side) * (1.0 / side.len());
            // how far the line is inside of this side, and by how much more with each mm
            let (room, gain) = ((from - f.at[k]).dot(inward) + deep, way.dot(inward));
            if gain.abs() < 1e-12 {
                if room < 0.0 {
                    return None;
                }
            } else if gain > 0.0 {
                if -room / gain > low {
                    (low, doubt_low) = (-room / gain, deep / gain);
                }
            } else if -room / gain < high {
                (high, doubt_high) = (-room / gain, -deep / gain);
            }
        }
    }
    let sure = high - low - 2.0 * (doubt_low + doubt_high);
    if sure <= LINE_IN_STEPS * deep || sure.is_nan() {
        return None;
    }
    let middle = from.along(way, 0.5 * (low + high));
    let (u, v) = (n.cross(way), m.cross(way));
    let reach = (8.0 * deep).max(0.05 * (high - low));
    let is_twice = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
        .into_iter()
        .any(|(x, y)| {
            let between = u * x + v * y;
            let place = middle.along(between, reach / between.len());
            // too close to one of the planes, rounding decides which side it is on
            let is_clear = (place - middle).dot(n).abs() >= 4.0 * deep
                && (place - middle).dot(m).abs() >= 4.0 * deep;
            // nothing is known about a place on a third surface
            is_clear && tree.turns_beside(place).is_some_and(|turns| turns > 1)
        });
    is_twice.then_some(middle)
}

/// For each triangle one that stands for all that it is connected with over edges
///
/// Two surfaces that meet at a corner only stay apart. `edges` come sorted by their ends
pub(crate) fn surfaces(mesh: &Mesh, edges: &[Edge]) -> Vec<u32> {
    let mut parent = Groups::new(mesh.count());
    for pair in edges.windows(2) {
        if pair[0].ends == pair[1].ends {
            parent.join(pair[0].triangle, pair[1].triangle);
        }
    }
    parent.finish()
}

/// A side of a triangle by the numbers of its ends, the smaller one first
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Edge {
    pub ends: u64,
    pub triangle: u32,
}

impl Edge {
    /// All sides of a surface, those with the same ends beside each other
    pub(crate) fn sorted(mesh: &Mesh) -> Vec<Self> {
        let mut out: Vec<Self> = mesh
            .triangles()
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, t)| {
                (0..3).map(move |k| {
                    let (a, b) = (t.ids[k], t.ids[(k + 1) % 3]);
                    Self {
                        ends: u64::from(a.min(b)) << 32 | u64::from(a.max(b)),
                        triangle: i as u32,
                    }
                })
            })
            .collect();
        out.par_sort_unstable();
        out
    }
}

/// Things that belong together, each group known by one of them
pub(crate) struct Groups {
    parent: Vec<u32>,
}

impl Groups {
    pub(crate) fn new(count: usize) -> Self {
        Self {
            parent: (0..count as u32).collect(),
        }
    }

    pub(crate) fn root(&mut self, i: u32) -> u32 {
        let mut k = i as usize;
        while self.parent[k] as usize != k {
            self.parent[k] = self.parent[self.parent[k] as usize];
            k = self.parent[k] as usize;
        }
        k as u32
    }

    /// The group of the first one goes by the name of the second one's from then on
    pub(crate) fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a as usize] = b;
    }

    /// The name of the group of each
    pub(crate) fn finish(mut self) -> Vec<u32> {
        for i in 0..self.parent.len() as u32 {
            self.parent[i as usize] = self.root(i);
        }
        self.parent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::mesh;

    #[test]
    fn only_sides_that_nearly_face_each_other_are_close_along_their_edge() {
        let (a, b) = (Point::new(0.0, 0.0, 0.0), Point::new(0.0, 10.0, 0.0));
        // two triangles with an edge in common, 10 mm long, whose other corners are 5 mm away and `high` apart
        for (high, width) in [(5.0, 0.0), (1.0, 0.0), (0.05, 0.002)] {
            let m = mesh(&[
                [a, b, Point::new(5.0, 5.0, 0.0)],
                [b, a, Point::new(5.0, 5.0, high)],
            ]);
            match contact(&m.triangles()[0], &m.triangles()[1], DEEP) {
                Contact::Close(p) => assert!((p.size.width() - width).abs() < 1e-5, "{high} high"),
                Contact::Apart => assert_eq!(width, 0.0, "{high} high"),
                other => panic!("{high} high: {other:?}"),
            }
        }
    }

    #[test]
    fn the_triangles_of_a_cell_find_together_what_each_of_them_finds_alone() {
        // each reaches into the next ones, and every other one lies on the same planes
        let all: Vec<[Point; 3]> = (0..60)
            .flat_map(|i| {
                let (x, size) = (
                    f64::from(i) * 2.5 + if i % 3 == 0 { 0.5 } else { 0.0 },
                    2.0 + f64::from(i % 4),
                );
                let (y, z) = if i % 2 == 1 { (0.7, 0.3) } else { (0.0, 0.0) };
                let p = [
                    [x, y, z],
                    [x, y + size, z],
                    [x + size, y, z],
                    [x, y, z + size],
                ];
                [[0, 1, 2], [0, 2, 3], [0, 3, 1], [2, 1, 3]]
                    .map(|t| t.map(|k: usize| Point::new(p[k][0], p[k][1], p[k][2])))
            })
            .collect();
        let m = mesh(&all);
        let (tree, surface) = (Tree::new(&m), surfaces(&m, &Edge::sorted(&m)));
        let search = Search::new(&tree, &surface);
        let budget = Budget::new(u64::MAX);
        let mut together = search.all(&budget).unwrap().into_iter().peekable();
        let others: Vec<u32> = (0..m.count() as u32).collect();
        let (mut crossing, mut in_line) = (0, 0);
        for i in 0..m.count() as u32 {
            let alone = search.of_triangle(i, &others, &budget).unwrap();
            let found = together
                .next_if(|(j, _)| *j == i)
                .map(|f| f.1)
                .unwrap_or_default();
            let counts = |c: &Contacts| (c.crossing, c.in_line, c.skins, c.folded(), c.skin.len());
            assert_eq!(counts(&found), counts(&alone), "triangle {i}");
            crossing += alone.crossing;
            in_line += alone.in_line;
        }
        assert!(together.next().is_none() && tree.leaves().len() > 20);
        assert!(crossing > 100 && in_line > 30, "{crossing} and {in_line}");
    }
}
