//! Manifold in Rust, the crate `manifold-rust`

use crate::mesh::{Library, Mesh, Refusal};
use kernel::Operation;
use manifold_rust::manifold::Manifold;
use manifold_rust::types::{BooleanEngine, Error, MeshGL64, OpType};
use std::panic::{AssertUnwindSafe, catch_unwind};

pub struct Port {
    pub engine: BooleanEngine,
    /// How large a gap or a wall is that counts as nothing, in mm. With 0 the library takes 1e-12 of the size of the part
    pub tolerance: f64,
}

fn sound(make: impl FnOnce() -> Manifold) -> Result<Manifold, Refusal> {
    let body = catch_unwind(AssertUnwindSafe(make)).map_err(|_| Refusal::Panic)?;
    if body.status() == Error::NoError { Ok(body) } else { Err(Refusal::Status) }
}

impl Library for Port {
    type Body = Manifold;

    fn take(&self, m: &Mesh) -> Result<Manifold, Refusal> {
        let mesh = MeshGL64 {
            num_prop: 3,
            vert_properties: m.places.clone(),
            tri_verts: m.corners.clone(),
            face_id: m.faces.clone(),
            tolerance: self.tolerance,
            ..MeshGL64::default()
        };
        sound(|| Manifold::from_mesh_gl64(&mesh))
    }

    fn combine(&self, p: &Manifold, q: &Manifold, op: Operation) -> Result<Manifold, Refusal> {
        let op = match op {
            Operation::Union => OpType::Add,
            Operation::Cut => OpType::Subtract,
            Operation::Intersect => OpType::Intersect,
        };
        sound(|| p.boolean_with_engine(q, op, self.engine))
    }

    fn cut_all(&self, part: &Manifold, tools: &[Manifold]) -> Result<Manifold, Refusal> {
        let all: Vec<Manifold> = std::iter::once(part).chain(tools).cloned().collect();
        sound(|| Manifold::batch_boolean_with_engine(&all, OpType::Subtract, self.engine))
    }

    /// This library puts nothing off
    fn cut_later(&self, part: &Manifold, tools: &[Manifold]) -> Result<Manifold, Refusal> {
        tools.iter().try_fold(part.clone(), |body, t| self.combine(&body, t, Operation::Cut))
    }

    fn give(&self, b: &Manifold) -> Mesh {
        let mesh = b.get_mesh_gl64(-1);
        Mesh { places: mesh.vert_properties, corners: mesh.tri_verts, faces: mesh.face_id }
    }
}
