//! Parts for the checker, from lists of triangles

use std::collections::HashMap;

use crate::checker::Mesh;

/// The numbers of a mesh as they are, with one corner for each place
///
/// Nothing is rounded. Zero and minus zero are one place
#[must_use]
pub fn mesh_of(facets: impl IntoIterator<Item = [[f64; 3]; 3]>) -> Mesh {
    let mut mesh = Mesh {
        corners: Vec::new(),
        facets: Vec::new(),
    };
    let mut known: HashMap<[u64; 3], u32> = HashMap::new();
    for facet in facets {
        mesh.facets.push(facet.map(|corner| {
            let bits = corner.map(|x| (x + 0.0).to_bits());
            *known.entry(bits).or_insert_with(|| {
                mesh.corners.push(bits);
                // more corners than that are refused by the checker long before
                u32::try_from(mesh.corners.len() - 1).unwrap_or(u32::MAX)
            })
        }));
    }
    mesh
}
