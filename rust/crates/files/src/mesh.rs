//! Triangles of a file as meshes

use bloodcad_kernel::{Mesh, V3};

use crate::error::{ImportError, ImportErrorKind};

/// Most triangles of all parts of a file together
pub const MOST_TRIANGLES: usize = 4_000_000;

/// A named object of a file, in millimeters
#[derive(Clone, Debug, PartialEq)]
pub struct MeshPart {
    /// The name in the file, or empty
    pub name: String,
    /// Its triangles. They may hold several bodies, see [`Mesh::to_solids`]
    pub mesh: Mesh,
}

/// Builds a mesh and leaves out triangles with two corners in one place, which cover nothing
///
/// The two other sides of such a triangle lie on each other, so its neighbors still meet. Fails
/// with `Empty` when nothing is left
pub fn mesh_of(mut places: Vec<[V3; 3]>) -> Result<Mesh, ImportError> {
    places.retain(|[a, b, c]| a != b && b != c && c != a);
    if places.is_empty() {
        return Err(ImportErrorKind::Empty.into());
    }
    Ok(Mesh::from_places(&places)?)
}
