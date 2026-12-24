//! Rounds and flats on the edges of random shapes

use std::fmt;

use bloodcad_kernel::{
    ChamferSize, EdgeError, EdgeRound, FilletStop, ShapeError, Side, Solid, Tolerance, Triangle, V3,
};

pub mod corners;
pub mod family;
pub mod feet;
pub mod leaning;
pub mod lids;
pub mod plain;
pub mod posts;
pub mod refusals;
pub mod slabs;

/// What the edges of a case get
#[derive(Clone, Debug)]
pub enum EdgeWork {
    /// The same radius for all
    Round(f64),
    /// A radius for each place
    Each(Vec<f64>),
    /// A radius that changes along the edges
    Varying(Vec<FilletStop>),
    /// The same flat on both faces
    Flat(f64),
    /// A flat with one width on the face at this place and another one across
    Uneven {
        /// Along the face at `face`
        on: f64,
        /// Along the other face
        across: f64,
        /// A place on the reference face
        face: V3,
    },
}

/// A solid with work to do on some of its edges
#[derive(Clone, Debug)]
pub struct EdgeCase {
    /// What it is, for a report
    pub name: String,
    /// The solid before the work
    pub solid: Solid,
    /// A place on each edge
    pub places: Vec<V3>,
    /// What the edges get
    pub work: EdgeWork,
}

impl EdgeCase {
    /// The solid with the work done
    pub fn made(&self) -> Result<Solid, EdgeError> {
        let s = &self.solid;
        // a refusal names the first of several edges, so their order must not hang on the places
        let all = || -> Vec<Side> {
            let mut all: Vec<Side> = self
                .places
                .iter()
                .flat_map(|&p| pieces_of(s, edge_at(s, p)))
                .collect();
            all.sort_unstable();
            all.dedup();
            all
        };
        let tolerance = Tolerance::STANDARD;
        match &self.work {
            EdgeWork::Round(radius) => s.fillet(&all(), *radius, tolerance),
            EdgeWork::Each(radii) => {
                let rounds: Vec<EdgeRound> = self
                    .places
                    .iter()
                    .zip(radii)
                    .map(|(&p, &radius)| EdgeRound {
                        edges: vec![edge_at(s, p)],
                        radius,
                    })
                    .collect();
                s.fillet_each(&rounds, tolerance)
            }
            EdgeWork::Varying(stops) => s.fillet_varying(&all(), stops, tolerance),
            EdgeWork::Flat(size) => s.chamfer(&all(), ChamferSize::Even(*size), None),
            EdgeWork::Uneven { on, across, face } => {
                let size = ChamferSize::Uneven {
                    on: *on,
                    across: *across,
                };
                s.chamfer(&all(), size, Some(&face_at(s, *face)))
            }
        }
    }
}

/// Why a case of these families could not be judged
#[derive(Clone, Debug)]
pub enum CaseError {
    /// A shape of the case itself
    Shape(ShapeError),
    /// A round or flat that the case is made of
    Edge(EdgeError),
}

impl From<ShapeError> for CaseError {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<EdgeError> for CaseError {
    fn from(e: EdgeError) -> Self {
        Self::Edge(e)
    }
}

impl fmt::Display for CaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape(e) => e.fmt(f),
            Self::Edge(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for CaseError {}

/// A block around a place
fn block_at(size: V3, center: V3) -> Result<Solid, ShapeError> {
    bloodcad_kernel::block(size, bloodcad_kernel::BoxPosition::Center(center))
}

/// The nearest place on a line between two points
fn nearest_on(p: V3, [a, b]: [V3; 2]) -> V3 {
    let way = b - a;
    a + way * ((p - a).dot(way) / way.dot(way)).clamp(0.0, 1.0)
}

/// Two faces meet at an edge if they turn by more than a degree there, as a cosine
const FLAT: f64 = 0.99985;

/// The side of a triangle on the edge that is closest to a place
pub fn edge_at(s: &Solid, p: V3) -> Side {
    let normal = |t: Triangle| s.normal(t).unit();
    let faces = s.face_numbers();
    let mut best = (f64::INFINITY, None);
    for (h, &other) in s.pair().numbered() {
        let (t, u) = (h.triangle(), other.triangle());
        if other < h || faces[t] == faces[u] || normal(t).dot(normal(u)) > FLAT {
            continue;
        }
        let ends = [h, h.after()].map(|h| s.points()[s.corners()[h]]);
        let far = (nearest_on(p, ends) - p).len();
        if far < best.0 {
            best = (far, Some(h));
        }
    }
    best.1.expect("every solid has an edge")
}

/// All sides of the edge that this one is on: those that go on from it between the same two faces
fn pieces_of(s: &Solid, h: Side) -> Vec<Side> {
    let faces = s.face_numbers();
    let beside = |h: Side| [h, s.pair()[h]].map(|h| faces[h.triangle()]);
    let ends = |h: Side| [h, s.pair()[h]].map(|h| s.corners()[h]);
    let [one, two] = beside(h);
    // the side that starts at the first of its two corners stands for an edge
    let mut rest: Vec<Side> = s
        .pair()
        .numbered()
        .filter(|&(k, &other)| s.corners()[k] < s.corners()[other])
        .map(|(k, _)| k)
        .filter(|&k| beside(k) == [one, two] || beside(k) == [two, one])
        .collect();
    let mut reached = ends(h).to_vec();
    let mut out = Vec::new();
    while let Some(i) = rest
        .iter()
        .position(|&k| ends(k).iter().any(|e| reached.contains(e)))
    {
        let k = rest.swap_remove(i);
        reached.extend(ends(k));
        out.push(k);
    }
    out
}

/// The triangles of the flat face at a place
fn face_at(s: &Solid, p: V3) -> Vec<Triangle> {
    let nearest = s
        .triangles()
        .map(|t| (t, s.triangle(t)))
        .min_by(|a, b| {
            let far = |t: [V3; 3]| {
                let middle = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
                // a place on a face lies in its plane, and inside of one of its triangles
                let n = (t[1] - t[0]).cross(t[2] - t[0]).unit();
                let height = (p - t[0]).dot(n).abs();
                let is_inside = (0..3).all(|i| {
                    let (a, b) = (t[i], t[(i + 1) % 3]);
                    (b - a).cross(p - a).dot(n) >= -1e-9
                });
                if is_inside {
                    height
                } else {
                    height + (p - middle).len()
                }
            };
            far(a.1).total_cmp(&far(b.1))
        })
        .expect("every solid has a triangle");
    let number = s.face_numbers()[nearest.0];
    s.face_numbers()
        .numbered()
        .filter(|&(_, &f)| f == number)
        .map(|(t, _)| t)
        .collect()
}
