//! Shapes as lists of triangles, and the files that hold them

use feruscad_check::{Limits, Mesh, read_bytes};

pub type P = [f64; 3];
pub type Shape = Vec<[P; 3]>;

/// A binary STL file with these triangles
pub fn file(shape: &[[P; 3]]) -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend((shape.len() as u32).to_le_bytes());
    for t in shape {
        out.extend([0; 12]);
        for x in t.iter().flatten() {
            out.extend((*x as f32).to_le_bytes());
        }
        out.extend([0; 2]);
    }
    out
}

/// The mesh that a file with these triangles holds
pub fn mesh(shape: &[[P; 3]]) -> Mesh {
    let mut all = read_bytes(&file(shape), "shape.stl", &Limits::USUAL).expect("the file is sound");
    assert_eq!(all.len(), 1);
    all.remove(0).mesh
}

/// The triangles between numbered points
pub fn faces(points: &[P], corners: &[[usize; 3]]) -> Shape {
    corners.iter().map(|c| c.map(|i| points[i])).collect()
}

/// A tetrahedron with one corner at `x, 0, 0` and legs of length `size`
pub fn wedge(x: f64, size: f64) -> Shape {
    let points = [
        [x, 0.0, 0.0],
        [x, size, 0.0],
        [x + size, 0.0, 0.0],
        [x, 0.0, size],
    ];
    faces(&points, &[[0, 1, 2], [0, 2, 3], [0, 3, 1], [2, 1, 3]])
}

/// The twelve triangles of a box with this size and lowest corner
pub fn block(size: P, at: P) -> Shape {
    let points: Vec<P> = (0..8)
        .map(|i| {
            [0, 1, 2].map(|k| {
                if i >> k & 1 == 1 {
                    at[k] + size[k]
                } else {
                    at[k]
                }
            })
        })
        .collect();
    let corners = [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ];
    faces(&points, &corners)
}

/// The same box outside in, as a cavity is
pub fn cavity(size: P, at: P) -> Shape {
    inside_out(&block(size, at))
}

pub fn inside_out(shape: &[[P; 3]]) -> Shape {
    shape.iter().map(|&[a, b, c]| [b, a, c]).collect()
}

/// The triangles of several shapes in one list
pub fn all(shapes: &[Shape]) -> Shape {
    shapes.concat()
}

/// The shape with each corner somewhere else
pub fn moved(shape: &[[P; 3]], to: impl Fn(P) -> P) -> Shape {
    shape.iter().map(|t| t.map(&to)).collect()
}

/// A square post, whose lower end leans by 45 degrees or lies flat
pub fn post(wide: f64, low: f64, leans: bool, high: f64) -> Shape {
    let post = block([wide, wide, high - low], [0.0, 0.0, low]);
    moved(&post, |[x, y, z]| {
        let up = if leans && z == low { x } else { 0.0 };
        [x, y, z + up]
    })
}
