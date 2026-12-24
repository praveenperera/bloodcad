//! Shapes for the tests

use crate::mesh::Mesh;
use crate::point::Point;

/// The twelve triangles of a box between two corners
pub(crate) fn brick(low: [f64; 3], high: [f64; 3]) -> Vec<[Point; 3]> {
    let corner = |i: usize| {
        let part = |k: usize| if i >> k & 1 == 0 { low[k] } else { high[k] };
        Point::new(part(0), part(1), part(2))
    };
    let sides = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    sides
        .iter()
        .flat_map(|s| [[s[0], s[1], s[2]], [s[0], s[2], s[3]]])
        .map(|t| t.map(corner))
        .collect()
}

pub(crate) fn mesh(triangles: &[[Point; 3]]) -> Mesh {
    Mesh::new(triangles).expect("a shape has triangles")
}

/// The same box outside in, as a cavity is
pub(crate) fn cavity(low: [f64; 3], high: [f64; 3]) -> Vec<[Point; 3]> {
    brick(low, high)
        .into_iter()
        .map(|[a, b, c]| [b, a, c])
        .collect()
}
