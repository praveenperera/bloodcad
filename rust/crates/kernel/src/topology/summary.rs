//! What a solid consists of, in numbers

use crate::bounds::Bounds;
use crate::inspect_error::InspectError;
use crate::solid::Solid;

/// What a solid consists of
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidSummary {
    /// Separate bodies
    pub bodies: usize,
    /// Separate surfaces, with those around cavities
    pub surfaces: usize,
    /// Faces
    pub faces: usize,
    /// Edges between faces
    pub edges: usize,
    /// Corners where edges end
    pub corners: usize,
    /// Walks around faces, one per face without holes
    pub loops: usize,
    /// Triangles
    pub triangles: usize,
    /// The box around it
    pub bounds: Bounds,
    /// Whether the surface passes through itself somewhere
    pub crosses_itself: bool,
}

impl Solid {
    /// Counts the parts of a solid and looks for crossings
    pub fn describe(&self) -> Result<SolidSummary, InspectError> {
        let t = self.topology()?;
        Ok(SolidSummary {
            bodies: self.bodies()?.len(),
            surfaces: self.shell_count(),
            faces: t.faces().len(),
            edges: t.edges().len(),
            corners: t.vertices().len(),
            loops: t.loops().len(),
            triangles: self.triangle_count(),
            bounds: self.bounds(),
            crosses_itself: self.self_crossing()?.is_some(),
        })
    }
}
