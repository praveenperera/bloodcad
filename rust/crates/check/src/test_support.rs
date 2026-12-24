//! Shapes for the tests

pub(crate) mod dents;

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

/// Numbers that look random and are the same each time, by the method known as `SplitMix64`
pub(crate) struct Dice(pub u64);

impl Dice {
    /// A number between two others
    pub(crate) fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        low + (high - low) * (x >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The place that a file of 32-bit numbers has for it
pub(crate) fn in_file(p: Point) -> Point {
    Point::new(
        f64::from(p.x as f32),
        f64::from(p.y as f32),
        f64::from(p.z as f32),
    )
}

/// A body of rings of flat faces, as a finished ball is
pub(crate) fn globe(rings: usize, around: usize, size: Point) -> Vec<[Point; 3]> {
    let at = |i: usize, k: usize| {
        let (up, turn) = (
            std::f64::consts::PI * i as f64 / rings as f64,
            2.0 * std::f64::consts::PI * (k % around) as f64 / around as f64,
        );
        let wide = if i == 0 || i == rings { 0.0 } else { up.sin() };
        Point::new(
            size.x * wide * turn.cos(),
            size.y * wide * turn.sin(),
            -size.z * up.cos(),
        )
    };
    let mut out = Vec::new();
    for i in 0..rings {
        for k in 0..around {
            let [a, b, c, d] = [at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k)];
            if i > 0 {
                out.push([a, b, c]);
            }
            if i + 1 < rings {
                out.push([a, c, d]);
            }
        }
    }
    out
}
