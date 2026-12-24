//! What goes over the border to a library: places, triangles and the number of the face that each triangle lies on

use kernel::{FaceNumber, Faces, Operation, ShapeError, Solid, Surface, v3};

/// A closed mesh as the libraries take and give it
pub struct Mesh {
    pub places: Vec<f64>,
    pub corners: Vec<u64>,
    pub faces: Vec<u64>,
}

impl Mesh {
    /// The solid with its face numbers counted from `first`, so that no two parts share one
    pub fn of(s: &Solid, first: usize) -> Mesh {
        Mesh {
            places: s.points().iter().flat_map(|p| [p.x, p.y, p.z]).collect(),
            corners: s.corners().iter().map(|&c| c as u64).collect(),
            faces: s.faces().of.iter().map(|f| (first + f.index) as u64).collect(),
        }
    }

    /// The solid of the kernel, which looks again whether every edge has two sides and every shell its outside out
    pub fn solid(self, surfaces: Vec<Surface>) -> Result<Solid, ShapeError> {
        if self.corners.is_empty() {
            return Err(ShapeError::Nothing);
        }
        let points = self.places.as_chunks().0.iter().map(|&[x, y, z]| v3(x, y, z)).collect();
        let corners = self.corners.iter().map(|&c| c as usize).collect();
        let of = self.faces.iter().map(|&f| FaceNumber { index: f as usize }).collect();
        Solid::from_triangles(points, corners, Some(Faces { of, surfaces, names: vec![], sides: None }))
    }
}

/// Why a library gave no mesh
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The library says what it got or made is no solid
    Status,
    /// The library stopped with a panic
    #[cfg_attr(not(feature = "port"), expect(dead_code))]
    Panic,
}

/// A library that makes Booleans of closed meshes
pub trait Library: Sync {
    /// A solid inside the library
    type Body: Clone;

    fn take(&self, m: &Mesh) -> Result<Self::Body, Refusal>;
    /// The Boolean, done when this returns
    fn combine(&self, p: &Self::Body, q: &Self::Body, op: Operation) -> Result<Self::Body, Refusal>;
    /// The part without all of the tools
    fn cut_all(&self, part: &Self::Body, tools: &[Self::Body]) -> Result<Self::Body, Refusal>;
    /// The part without one tool after the other, where the library may put all work off until the end
    fn cut_later(&self, part: &Self::Body, tools: &[Self::Body]) -> Result<Self::Body, Refusal>;
    fn give(&self, b: &Self::Body) -> Mesh;
}
