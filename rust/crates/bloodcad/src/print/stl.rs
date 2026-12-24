//! Binary STL files, which list positions in millimeters

use bloodcad_kernel::{V3, v3};

use super::mesh::{MOST_TRIANGLES, Mesh, Traced, has_too_many};
use super::pose::Pose;
use crate::fault::{Fault, FaultCode, Result};

/// The bytes before the first triangle: a title that readers skip, and the count
pub(super) const HEAD: usize = 84;

/// The bytes of a triangle: a direction, three corners and two that nobody uses
pub(super) const TRIANGLE: usize = 50;

fn refused(reason: impl Into<String>) -> Fault {
    Fault::new(FaultCode::BadMesh, "mesh", reason)
}

impl Traced {
    /// Reads the triangles of a file
    pub(super) fn read_stl(bytes: &[u8]) -> Result<Self> {
        let Some((head, rest)) = bytes.split_first_chunk::<HEAD>() else {
            return Err(refused("it is too short for an STL file"));
        };
        let count = u32::from_le_bytes([head[80], head[81], head[82], head[83]]);
        let (triangles, left) = rest.as_chunks::<TRIANGLE>();
        if triangles.len() != count as usize || !left.is_empty() {
            let hint = if bytes.starts_with(b"solid") {
                ". Text STL files are not supported"
            } else {
                ""
            };
            return Err(refused(format!(
                "its length does not fit the {count} triangles that it states{hint}"
            )));
        }
        if triangles.len() > MOST_TRIANGLES {
            return Err(has_too_many());
        }
        let points: Vec<V3> = triangles.iter().flat_map(corners).collect();
        let corners: Vec<[u32; 3]> = (0..count).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
        Self::new(&points, &corners)
    }
}

/// The three corners, which follow the direction of the triangle
fn corners(triangle: &[u8; TRIANGLE]) -> [V3; 3] {
    let number = |at: usize| {
        let bytes = [0, 1, 2, 3].map(|i| triangle[at + i]);
        f64::from(f32::from_le_bytes(bytes))
    };
    [12, 24, 36].map(|at| v3(number(at), number(at + 4), number(at + 8)))
}

impl Mesh {
    /// The mesh after a turn and a move, checked again since its points are rounded once more
    pub(super) fn placed(&self, by: Pose) -> Result<Self> {
        let points: Vec<V3> = self.points.iter().map(|&p| by.apply(p)).collect();
        Self::new(&points, &self.triangles)
    }

    /// A binary STL file that reads back as the same mesh
    pub(crate) fn to_stl(&self) -> Vec<u8> {
        let count = u32::try_from(self.triangles.len()).expect("`new` counted the triangles");
        let mut out = Vec::with_capacity(HEAD + TRIANGLE * self.triangles.len());
        out.resize(80, 0);
        out.extend_from_slice(&count.to_le_bytes());
        for &t in &self.triangles {
            let n = self.normal(t);
            let n = n * (1.0 / n.dot(n).sqrt());
            for p in [n].into_iter().chain(self.corners(t)) {
                for x in [p.x, p.y, p.z] {
                    out.extend_from_slice(&(x as f32).to_le_bytes());
                }
            }
            out.extend_from_slice(&[0, 0]);
        }
        out
    }
}
