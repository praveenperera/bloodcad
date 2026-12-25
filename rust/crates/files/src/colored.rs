//! Triangles of a file with their colors

use feruscad_kernel::{Color, Mesh, Painted, V3};

use crate::error::{ImportError, ImportErrorKind};

/// A mesh with a color for each triangle that has one
#[derive(Clone, Debug, PartialEq)]
pub struct ColoredMesh {
    mesh: Mesh,
    /// One for each triangle of the mesh
    colors: Vec<Option<Color>>,
}

impl ColoredMesh {
    /// The triangles without their colors. They may hold several bodies, see [`Mesh::to_solids`]
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// The color of each triangle
    pub fn colors(&self) -> &[Option<Color>] {
        &self.colors
    }

    /// The bodies with the colors of their faces, split as in [`Mesh::to_solids`]
    pub fn to_painted(&self) -> Result<Vec<Painted>, ImportError> {
        Ok(self.mesh.clone().to_painted(&self.colors)?)
    }
}

impl From<Mesh> for ColoredMesh {
    /// Triangles without any color
    fn from(mesh: Mesh) -> Self {
        Self {
            colors: vec![None; mesh.triangles().len()],
            mesh,
        }
    }
}

/// Triangles that are put together one by one
#[derive(Debug, Default)]
pub(crate) struct ColoredTriangles {
    places: Vec<[V3; 3]>,
    colors: Vec<Option<Color>>,
}

impl ColoredTriangles {
    /// Adds a triangle and tells whether it stayed. One with two corners in one place covers
    /// nothing, and its neighbors meet without it
    pub(crate) fn push(&mut self, places: [V3; 3], color: Option<Color>) -> bool {
        let [a, b, c] = places;
        let stays = a != b && b != c && c != a;
        if stays {
            self.places.push(places);
            self.colors.push(color);
        }
        stays
    }

    /// Fails with `Empty` when no triangle stayed
    pub(crate) fn finish(self) -> Result<ColoredMesh, ImportError> {
        if self.places.is_empty() {
            return Err(ImportErrorKind::Empty.into());
        }
        Ok(ColoredMesh {
            mesh: Mesh::from_places(&self.places)?,
            colors: self.colors,
        })
    }
}
