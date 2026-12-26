//! The surface of a part, turned so that no face lies along the lattice behind it

use feruscad_kernel::{Bounds, Id, Solid, V3, v3};

/// Triangles that face outward, in the frame of the lattice
#[derive(Clone, Debug)]
pub(crate) struct Skin {
    pub(crate) points: Vec<V3>,
    pub(crate) triangles: Vec<[u32; 3]>,
    /// The triangle across the side from corner `j` to the next one
    pub(crate) beside: Vec<[u32; 3]>,
    pub(crate) turn: Turn,
}

/// A turn, as the ways of the x, y and z of the lattice in the frame of the part
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turn([V3; 3]);

/// Turns that put no usual direction along another one. A later one is for a part that happens to
/// lie along the lattice after the first
const TURNS: [[f64; 3]; 3] = [
    [0.237_31, 0.411_97, 0.153_13],
    [-0.318_77, 0.201_43, 0.467_19],
    [0.129_71, -0.443_59, -0.271_83],
];

impl Turn {
    /// How many there are to try
    pub(crate) const COUNT: usize = TURNS.len();

    pub(crate) fn number(n: usize) -> Self {
        // from a quaternion with 1 as its first number
        let [x, y, z] = TURNS[n % TURNS.len()];
        let s = 2.0 / (1.0 + x * x + y * y + z * z);
        Self([
            v3(1.0 - s * (y * y + z * z), s * (x * y - z), s * (x * z + y)),
            v3(s * (x * y + z), 1.0 - s * (x * x + z * z), s * (y * z - x)),
            v3(s * (x * z - y), s * (y * z + x), 1.0 - s * (x * x + y * y)),
        ])
    }

    /// From the part to the lattice
    pub(crate) fn there(&self, p: V3) -> V3 {
        v3(self.0[0].dot(p), self.0[1].dot(p), self.0[2].dot(p))
    }

    /// From the lattice to the part
    pub(crate) fn back(&self, p: V3) -> V3 {
        self.0[0] * p.x + self.0[1] * p.y + self.0[2] * p.z
    }
}

impl Skin {
    pub(crate) fn new(solid: &Solid, turn: Turn) -> Self {
        let points = solid.points().as_slice().iter().map(|&p| turn.there(p));
        let corners = solid.corners().as_slice().as_chunks::<3>().0;
        let pairs = solid.pair().as_slice().as_chunks::<3>().0;
        Self {
            points: points.collect(),
            triangles: corners.iter().map(|t| t.map(|p| p.row() as u32)).collect(),
            beside: pairs
                .iter()
                .map(|t| t.map(|h| h.triangle().row() as u32))
                .collect(),
            turn,
        }
    }

    pub(crate) fn places(&self, t: u32) -> [V3; 3] {
        self.triangles[t as usize].map(|p| self.points[p as usize])
    }

    /// Twice the area, along the way out
    pub(crate) fn normal(&self, t: u32) -> V3 {
        let [a, b, c] = self.places(t);
        (b - a).cross(c - a)
    }

    pub(crate) fn bounds(&self) -> Bounds {
        let all = self.points.iter();
        let low = all.clone().fold(self.points[0], |a, &b| a.low(b));
        let high = all.fold(self.points[0], |a, &b| a.high(b));
        Bounds { low, high }
    }

    pub(crate) fn volume(&self) -> f64 {
        let near = self.points[0];
        let cone = |t: u32| {
            let [a, b, c] = self.places(t).map(|p| p - near);
            a.dot(b.cross(c)) / 6.0
        };
        (0..self.triangles.len() as u32).map(cone).sum()
    }

    /// Whether the surface encloses one connected outer shell (internal cavities have negative volume)
    pub(crate) fn is_one_piece(&self) -> bool {
        let count = self.triangles.len();
        if count == 0 {
            return false;
        }
        let mut seen = vec![false; count];
        let mut stack = Vec::new();
        let mut outer = 0usize;
        for first in 0..count {
            if seen[first] {
                continue;
            }
            seen[first] = true;
            stack.push(first as u32);
            let near = self.points[self.triangles[first][0] as usize];
            let mut volume = 0.0;
            while let Some(t) = stack.pop() {
                let [a, b, c] = self.places(t).map(|p| p - near);
                volume += a.dot(b.cross(c)) / 6.0;
                for beside in self.beside[t as usize] {
                    let idx = beside as usize;
                    if !seen[idx] {
                        seen[idx] = true;
                        stack.push(beside);
                    }
                }
            }
            if volume > 0.0 {
                outer += 1;
                if outer > 1 {
                    return false;
                }
            }
        }
        outer == 1
    }
}
