//! `cad/stl.blood`, only the binary file that goes out

use crate::fault::{Fault, FileError};
use crate::fold::{file_facet, folded_at};
use crate::math::{V3, v3};
use crate::solid::{Solid, after};
use crate::tangle::{Facet, facet_flaws};
use std::collections::{HashMap, HashSet};

/// Triangles the way a slicer reads them: points rounded to 32 bits, with one number for each place
struct FileMesh {
    points: Vec<[f32; 3]>,
    corners: Vec<usize>,
    normals: Vec<V3>,
}

/// Rounds one coordinate to 32 bits. Adding zero turns -0 into 0, so equal places get equal bits
fn round32(x: f64) -> f32 {
    x as f32 + 0.0
}

fn wide(p: [f32; 3]) -> V3 {
    v3(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

impl FileMesh {
    fn new(solids: &[&Solid]) -> Result<FileMesh, FileError> {
        let mut seen: HashMap<(u64, u32), usize> = HashMap::new();
        let mut ids: Vec<usize> = vec![];
        let mut points = vec![];
        let mut corners = vec![];
        for s in solids {
            let first = ids.len();
            for p in &s.points {
                let r = [round32(p.x), round32(p.y), round32(p.z)];
                let key = (u64::from(r[0].to_bits()) << 32 | u64::from(r[1].to_bits()), r[2].to_bits());
                let id = seen.get(&key).copied().unwrap_or(points.len());
                if id == points.len() {
                    seen.insert(key, id);
                    points.push(r);
                }
                ids.push(id);
            }
            corners.extend(s.corners.iter().map(|c| ids[first + c]));
        }
        if corners.is_empty() {
            return Err(FileError::Empty);
        }
        if corners.len() / 3 > u32::MAX as usize {
            return Err(FileError::TooLarge);
        }
        let mut edges = HashSet::new();
        for h in 0..corners.len() {
            let (from, to) = (corners[h], corners[after(h)]);
            if from == to {
                return Err(FileError::FlatTriangle);
            }
            if !edges.insert((from, to)) {
                return Err(FileError::TouchingSurfaces);
            }
        }
        let places: Vec<[V3; 3]> = corners.as_chunks::<3>().0.iter().map(|t| t.map(|c| wide(points[c]))).collect();
        let facets: Vec<Facet> = places.iter().map(|&at| file_facet(at)).collect();
        // different solids may overlap, as parts do in the view of an assembly
        let mut start = 0;
        for s in solids {
            let own = &facets[start..start + s.triangle_count()];
            if folded_at(own, &s.pair).is_some() {
                return Err(FileError::FoldedTriangles);
            }
            if own.iter().any(|f| f.normal.len() == 0.0) {
                return Err(FileError::FlatTriangle);
            }
            if facet_flaws(own, &s.pair).tangled {
                return Err(FileError::FoldedTriangles);
            }
            start += own.len();
        }
        let normals = facets.iter().map(|f| f.normal).collect();
        Ok(FileMesh { points, corners, normals })
    }
}

impl Solid {
    /// Binary STL in millimeters. Fails when rounding or touching surfaces would leave an open edge, or a doubled,
    /// flat or folded triangle in the file
    pub fn to_stl(&self) -> Result<Vec<u8>, Fault> {
        let m = FileMesh::new(&[self])?;
        let count = m.normals.len();
        let mut out = Vec::with_capacity(84 + 50 * count);
        out.extend_from_slice(b"BloodCAD, millimeters");
        out.resize(80, 0);
        out.extend_from_slice(&(count as u32).to_le_bytes());
        for t in 0..count {
            let n = m.normals[t];
            for x in [n.x, n.y, n.z] {
                out.extend_from_slice(&round32(x).to_le_bytes());
            }
            for k in 0..3 {
                for x in m.points[m.corners[3 * t + k]] {
                    out.extend_from_slice(&x.to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
        Ok(out)
    }
}
