//! Manifold in C++ through the crate `manifold3d`

use crate::mesh::{Library, Mesh, Refusal};
use kernel::Operation;
use manifold3d::{Manifold, MeshGL64, MeshGL64Options, OpType};

/// How large a gap or a wall is that counts as nothing
#[derive(Clone, Copy)]
pub enum Precision {
    /// What the library takes for 64-bit meshes, 1e-12 of the size of the part
    Finest,
    /// A share of the size of the part
    Share(f64),
    /// The same for parts of any size, in mm
    Length(f64),
}

pub struct Cpp {
    pub precision: Precision,
    /// Cleans every result, where no spot may move farther than this, in mm
    pub tidy: Option<f64>,
}

impl Cpp {
    fn made(&self, m: Manifold) -> Result<Manifold, Refusal> {
        let m = sound(m)?;
        match self.tidy {
            Some(mm) => sound(m.simplify(mm)),
            None => Ok(m),
        }
    }
}

fn sound(m: Manifold) -> Result<Manifold, Refusal> {
    // the status makes the library do the work that it put off
    m.status().map_err(|_| Refusal::Status)?;
    Ok(m)
}

impl Library for Cpp {
    type Body = Manifold;

    fn take(&self, m: &Mesh) -> Result<Manifold, Refusal> {
        let options = MeshGL64Options::new().face_id(&m.faces);
        let mesh = MeshGL64::new_with_options(&m.places, 3, &m.corners, options).map_err(|_| Refusal::Status)?;
        let body = Manifold::from_meshgl64(&mesh).map_err(|_| Refusal::Status)?;
        sound(match self.precision {
            Precision::Finest => body,
            Precision::Share(share) => body.with_precision(share),
            // the library multiplies the share with the size again
            Precision::Length(mm) => body.with_precision(mm * body.precision() / body.epsilon()),
        })
    }

    fn combine(&self, p: &Manifold, q: &Manifold, op: Operation) -> Result<Manifold, Refusal> {
        self.made(match op {
            Operation::Union => p.union(q),
            Operation::Cut => p.difference(q),
            Operation::Intersect => p.intersection(q),
        })
    }

    fn cut_all(&self, part: &Manifold, tools: &[Manifold]) -> Result<Manifold, Refusal> {
        let all: Vec<Manifold> = std::iter::once(part).chain(tools).cloned().collect();
        self.made(Manifold::batch_boolean(&all, OpType::Subtract))
    }

    fn cut_later(&self, part: &Manifold, tools: &[Manifold]) -> Result<Manifold, Refusal> {
        self.made(tools.iter().fold(part.clone(), |body, t| body.difference(t)))
    }

    fn give(&self, b: &Manifold) -> Mesh {
        let mesh = b.to_meshgl64();
        Mesh { places: mesh.vert_properties(), corners: mesh.tri_verts(), faces: mesh.face_id() }
    }
}
