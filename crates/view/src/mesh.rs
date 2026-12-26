//! Triangles that can be drawn, whether they close or not

pub(crate) mod shells;

use feruscad_kernel::trig::cos;
use feruscad_kernel::{Affine, Bounds, Id, Solid, V3, closest_on_triangle};
use rustc_hash::FxHashMap;

use crate::camera::radians;
use crate::error::MeshError;

/// Most triangles of all parts of a picture. They take about 3 GB
pub const MOST_TRIANGLES: usize = 20_000_000;

/// Smallest angle between two triangles that is drawn as a line, in degrees
const CREASE: f64 = 30.0;

/// How the triangles at an edge meet
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bend {
    /// Two triangles that go on in nearly the same direction
    Smooth([u32; 2]),
    /// Two triangles at a clear angle
    Sharp([u32; 2]),
    /// Several pairs of triangles, where surfaces touch
    Crowded,
    /// A border of the surface
    Open,
}

/// A line between two points where triangles meet
#[derive(Clone, Copy, Debug)]
pub(crate) struct Edge {
    pub ends: [u32; 2],
    pub bend: Bend,
}

/// Triangles that can be drawn: at least one has an area, and every coordinate is in reach
///
/// Equal positions share one point. The surface may still have holes. [`Part`](crate::Part) decides
/// about those
#[derive(Clone, Debug)]
pub struct Mesh {
    pub(crate) points: Vec<V3>,
    pub(crate) corners: Vec<[u32; 3]>,
    /// The outward direction of each triangle. One without area has that of the face it lies in
    pub(crate) normals: Vec<V3>,
    pub(crate) edges: Vec<Edge>,
    open: usize,
    volume: f64,
}

impl Mesh {
    /// Joins triangles into a mesh. Each has the numbers of its three points, counterclockwise from
    /// outside
    ///
    /// Points at one place become one, and triangles with two corners there are left out, as they
    /// cover nothing and open nothing
    pub fn new(points: &[V3], corners: &[[u32; 3]]) -> Result<Self, MeshError> {
        if corners.is_empty() {
            return Err(MeshError::Empty);
        }
        if corners.len() > MOST_TRIANGLES || u32::try_from(points.len()).is_err() {
            return Err(MeshError::TooMany);
        }
        let mut seen = FxHashMap::with_capacity_and_hasher(points.len(), Default::default());
        let mut kept = Vec::with_capacity(points.len());
        let mut number = Vec::with_capacity(points.len());
        for (point, &p) in points.iter().enumerate() {
            if !p.is_in_reach() {
                return Err(MeshError::OutOfReach { point });
            }
            let next = kept.len() as u32;
            number.push(*seen.entry(key(p)).or_insert_with(|| {
                kept.push(p);
                next
            }));
        }
        drop(seen);
        let mut sides = Vec::with_capacity(corners.len());
        for (triangle, t) in corners.iter().enumerate() {
            if t.iter().any(|&c| c as usize >= number.len()) {
                return Err(MeshError::MissingPoint { triangle });
            }
            let [a, b, c] = t.map(|c| number[c as usize]);
            if a != b && b != c && c != a {
                sides.push([a, b, c]);
            }
        }
        keep_used(&mut kept, &mut sides);
        let has_area = |t: &[u32; 3]| twice_area(t.map(|c| kept[c as usize])).len() > 0.0;
        if !sides.iter().any(has_area) {
            return Err(MeshError::Flat);
        }
        let normals = normals_of(&kept, &sides);
        let mut mesh = Self {
            volume: volume_of(&kept, &sides),
            points: kept,
            corners: sides,
            normals,
            edges: Vec::new(),
            open: 0,
        };
        mesh.find_edges();
        Ok(mesh)
    }

    /// Joins triangles that come with their corners, counterclockwise from outside, such as those of an
    /// STL file
    pub fn of_facets(facets: &[[V3; 3]]) -> Result<Self, MeshError> {
        if facets.len() > MOST_TRIANGLES {
            return Err(MeshError::TooMany);
        }
        let corners: Vec<[u32; 3]> = (0..facets.len() as u32)
            .map(|t| [3 * t, 3 * t + 1, 3 * t + 2])
            .collect();
        Self::new(facets.as_flattened(), &corners)
    }

    /// The surface of a solid
    pub fn of_solid(solid: &Solid) -> Result<Self, MeshError> {
        Self::of_kernel(&solid.to_mesh())
    }

    /// The surface of a solid after a turn and a move, without a new solid
    pub fn of_solid_at(solid: &Solid, by: Affine) -> Result<Self, MeshError> {
        let points: Vec<V3> = solid.points().iter().map(|p| by.point(*p)).collect();
        let corners: Vec<u32> = solid.corners().iter().map(|p| p.row() as u32).collect();
        Self::new(&points, corners.as_chunks().0)
    }

    /// Triangles that the kernel holds, which may be open
    pub fn of_kernel(mesh: &feruscad_kernel::Mesh) -> Result<Self, MeshError> {
        let corners: Vec<[u32; 3]> = mesh
            .triangles()
            .iter()
            .map(|t| t.map(|p| p.row() as u32))
            .collect();
        Self::new(mesh.points().as_slice(), &corners)
    }

    /// Finds each edge once, in a fixed order, and where slivers point to
    fn find_edges(&mut self) {
        // the key names the edge, and the value the side of a triangle and its direction
        let mut sides: Vec<(u64, u64)> = Vec::with_capacity(3 * self.corners.len());
        for (t, c) in self.corners.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (u64::from(c[k]), u64::from(c[(k + 1) % 3]));
                let side = 2 * (3 * t + k) as u64;
                sides.push(if a < b {
                    (a << 32 | b, side)
                } else {
                    (b << 32 | a, side + 1)
                });
            }
        }
        sides.sort_unstable();
        self.lay_slivers(&sides);

        let least = cos(radians(CREASE)) - 1e-6;
        let mut edges = Vec::with_capacity(sides.len() / 2);
        for around in sides.chunk_by(|a, b| a.0 == b.0) {
            let backward = around.iter().filter(|s| s.1 % 2 == 1).count();
            let bend = match around {
                _ if 2 * backward != around.len() => Bend::Open,
                [one, two] => {
                    let beside = [one, two].map(|s| (s.1 / 6) as u32);
                    let [m, n] = beside.map(|t| self.normals[t as usize]);
                    // a triangle without area has no direction, so it cannot make an edge sharp
                    if m.len() == 0.0 || n.len() == 0.0 || m.dot(n) >= least {
                        Bend::Smooth(beside)
                    } else {
                        Bend::Sharp(beside)
                    }
                }
                _ => Bend::Crowded,
            };
            self.open += usize::from(bend == Bend::Open);
            let key = around[0].0;
            edges.push(Edge {
                ends: [(key >> 32) as u32, key as u32],
                bend,
            });
        }
        self.edges = edges;
    }

    /// Gives each sliver the direction of the face at its longest side, which may be a sliver again
    fn lay_slivers(&mut self, sides: &[(u64, u64)]) {
        /// What is known about where a triangle points to
        #[derive(Clone, Copy)]
        enum Aim {
            Known,
            /// A sliver, with the triangle beyond its longest side
            Like(Option<usize>),
            /// A sliver that no face tells about
            Lost,
        }
        let slivers: Vec<(usize, usize)> = self
            .triangles()
            .enumerate()
            .filter_map(|(t, places)| Some((t, 3 * t + sliver_side(places)?)))
            .collect();
        if slivers.is_empty() {
            return;
        }
        let mut beside = vec![None; 3 * self.corners.len()];
        for around in sides.chunk_by(|a, b| a.0 == b.0) {
            if let &[(_, one), (_, two)] = around {
                beside[one as usize / 2] = Some(two as usize / 6);
                beside[two as usize / 2] = Some(one as usize / 6);
            }
        }
        let mut aims = vec![Aim::Known; self.corners.len()];
        for &(t, side) in &slivers {
            aims[t] = Aim::Like(beside[side]);
        }
        for &(start, _) in &slivers {
            let mut chain = Vec::new();
            let mut next = Some(start);
            let found = loop {
                let Some(t) = next else { break None };
                match aims[t] {
                    Aim::Known => break Some(self.normals[t]),
                    Aim::Lost => break None,
                    Aim::Like(other) => {
                        // a chain that runs in a circle comes back to this
                        aims[t] = Aim::Lost;
                        chain.push(t);
                        next = other;
                    }
                }
            };
            if let Some(normal) = found {
                for t in chain {
                    self.normals[t] = normal;
                    aims[t] = Aim::Known;
                }
            }
        }
    }

    pub(crate) fn triangle(&self, t: usize) -> [V3; 3] {
        self.corners[t].map(|c| self.points[c as usize])
    }

    pub(crate) fn triangles(&self) -> impl ExactSizeIterator<Item = [V3; 3]> + '_ {
        self.corners
            .iter()
            .map(|t| t.map(|c| self.points[c as usize]))
    }
}

impl Mesh {
    /// Number of triangles, without those that have two corners in one place
    pub fn triangle_count(&self) -> usize {
        self.corners.len()
    }

    /// The smallest box around the mesh
    pub fn bounds(&self) -> Bounds {
        bounds_of(self.points.iter().copied())
    }

    /// Number of edges without one triangle on each side. Zero for a closed surface
    pub fn open_edges(&self) -> usize {
        self.open
    }

    /// The enclosed volume in mm³. It has a meaning only for a closed surface
    pub fn volume(&self) -> f64 {
        self.volume
    }

    /// The middle of the first open edge
    pub(crate) fn open_place(&self) -> Option<V3> {
        let open = self.edges.iter().find(|e| e.bend == Bend::Open)?;
        let [a, b] = open.ends.map(|p| self.points[p as usize]);
        Some((a + b) * 0.5)
    }

    pub(crate) fn area(&self, t: usize) -> f64 {
        twice_area(self.triangle(t)).len() / 2.0
    }

    /// Area of the material on the plane at this y
    ///
    /// Each triangle that crosses the plane has one side of the outline there, always the same way
    /// around. A corner on the plane counts as behind it, so that no side is missing
    pub(crate) fn section(&self, y: f64) -> f64 {
        let o = self.points[0];
        let mut doubled = 0.0;
        for t in self.triangles() {
            let crossing = |a: V3, b: V3| a + (b - a) * ((y - a.y) / (b.y - a.y)) - o;
            let (mut from, mut to) = (None, None);
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                match (a.y < y, b.y < y) {
                    (true, false) => from = Some(crossing(a, b)),
                    (false, true) => to = Some(crossing(a, b)),
                    _ => {}
                }
            }
            if let (Some(from), Some(to)) = (from, to) {
                doubled += from.x * to.z - to.x * from.z;
            }
        }
        0.5 * f64::abs(doubled)
    }

    /// The triangle nearest to a place, and its distance
    pub(crate) fn nearest(&self, p: V3) -> (usize, f64) {
        let mut best = (0, f64::INFINITY);
        for (t, corners) in self.triangles().enumerate() {
            let d = closest_on_triangle(p, corners).distance_to(p);
            if d < best.1 {
                best = (t, d);
            }
        }
        best
    }

    /// The triangles of the face nearest to a place: all that are reached without crossing a sharp
    /// edge
    pub(crate) fn face_near(&self, p: V3) -> Vec<bool> {
        let mut beside = vec![[None; 3]; self.corners.len()];
        for e in &self.edges {
            if let Bend::Smooth([one, two]) = e.bend {
                for (t, other) in [(one, two), (two, one)] {
                    // a triangle has three sides, so there is always room
                    if let Some(free) = beside[t as usize].iter_mut().find(|n| n.is_none()) {
                        *free = Some(other as usize);
                    }
                }
            }
        }
        let (nearest, _) = self.nearest(p);
        let mut chosen = vec![false; self.corners.len()];
        chosen[nearest] = true;
        let mut open = vec![nearest];
        while let Some(t) = open.pop() {
            for other in beside[t].into_iter().flatten() {
                if !chosen[other] {
                    chosen[other] = true;
                    open.push(other);
                }
            }
        }
        chosen
    }
}

/// Drops the points that no triangle has, since they would count as a place of the part
fn keep_used(points: &mut Vec<V3>, corners: &mut [[u32; 3]]) {
    let mut is_used = vec![false; points.len()];
    for &c in corners.iter().flatten() {
        is_used[c as usize] = true;
    }
    if is_used.iter().all(|used| *used) {
        return;
    }
    let mut count = 0;
    let numbers = is_used.iter().map(|used| {
        let number = count;
        count += u32::from(*used);
        number
    });
    let numbers: Vec<u32> = numbers.collect();
    for c in corners.iter_mut().flatten() {
        *c = numbers[*c as usize];
    }
    let mut used = is_used.into_iter();
    points.retain(|_| used.next().is_some_and(|used| used));
}

/// The bits of a place, where -0 is the same as 0
fn key(p: V3) -> [u64; 3] {
    [p.x, p.y, p.z].map(|x| (x + 0.0).to_bits())
}

fn twice_area([a, b, c]: [V3; 3]) -> V3 {
    (b - a).cross(c - a)
}

pub(crate) fn bounds_of(places: impl IntoIterator<Item = V3>) -> Bounds {
    let mut b = Bounds::NONE;
    for p in places {
        b.low = b.low.low(p);
        b.high = b.high.high(p);
    }
    b
}

fn normals_of(points: &[V3], corners: &[[u32; 3]]) -> Vec<V3> {
    corners
        .iter()
        .map(|t| twice_area(t.map(|c| points[c as usize])).unit())
        .collect()
}

fn volume_of(points: &[V3], corners: &[[u32; 3]]) -> f64 {
    // measuring from a point of the mesh keeps the sum accurate far from the origin
    let o = points[corners[0][0] as usize];
    let six: f64 = corners
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|c| points[c as usize] - o);
            a.dot(b.cross(c))
        })
        .sum();
    six / 6.0
}

/// The longest side of a triangle, if rounding alone decides where the triangle points to
///
/// Other programs write such triangles to split a side without leaving a gap
fn sliver_side([a, b, c]: [V3; 3]) -> Option<usize> {
    let sides = [(b - a).len(), (c - b).len(), (a - c).len()];
    let k = if sides[0] >= sides[1] && sides[0] >= sides[2] {
        0
    } else if sides[1] >= sides[2] {
        1
    } else {
        2
    };
    let height = twice_area([a, b, c]).len() / sides[k];
    (height <= 2.4e-7 * a.len().max(b.len()).max(c.len())).then_some(k)
}
