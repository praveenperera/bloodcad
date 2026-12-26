//! Bodies with triangles in several filaments

use std::num::NonZeroUsize;

use feruscad_kernel::{self as kernel, Id, Side};

use super::mesh::Traced;
use super::project::{Body, Faces, PartId};
use crate::fault::{Fault, FaultCode, Result};
use crate::filament::Filament;

impl Body {
    /// A body whose triangles are sorted by their filament, as files list them
    ///
    /// `sorted` has the numbers of the triangles of each filament. The first filament is the one of
    /// the body, also when it has no triangle. `pieces` means the same as in [`Body::new`]
    pub(crate) fn painted(
        id: PartId,
        solid: &kernel::Solid,
        sorted: &[(&Filament, Vec<usize>)],
        pieces: Option<NonZeroUsize>,
    ) -> Result<Self> {
        let number =
            |h: Side| u32::try_from(solid.corners()[h].row()).expect("a point has 32 bits");
        let all: Vec<[u32; 3]> = solid.triangles().map(|t| t.sides().map(number)).collect();
        let Some(((main, own), others)) = sorted.split_first() else {
            let subject = format!("body \"{}\"", id.as_str());
            return Err(Fault::new(
                FaultCode::BadOptions,
                subject,
                "it has no filaments",
            ));
        };
        let mut triangles: Vec<[u32; 3]> = own.iter().map(|&t| all[t]).collect();
        let mut faces = Vec::new();
        for (filament, own) in others.iter().filter(|(_, own)| !own.is_empty()) {
            faces.push(Faces {
                material: (*filament).into(),
                first: triangles.len(),
                count: own.len(),
            });
            triangles.extend(own.iter().map(|&t| all[t]));
        }
        let read = Traced::new(solid.points().as_slice(), &triangles)?;
        Self::faced(id, read, Some((*main).into()), faces, pieces)
    }

    /// The slots of its faces that have another filament than the rest, each once
    pub(crate) fn face_slots(&self) -> Vec<u32> {
        let mut slots: Vec<u32> = self.faces.iter().map(|f| f.material.slot()).collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    }
}
