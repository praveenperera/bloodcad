//! Where loads and holds touch a part

use feruscad_kernel::{Id, Solid, V3, closest_on_triangle};

use crate::bend::cut::Bits;
use crate::bend::lattice::Lattice;
use crate::bend::skin::Skin;
use crate::bend::space::place;
use crate::question::Place;

/// A touched piece of the surface, in the frame of the lattice
#[derive(Clone, Debug)]
pub(crate) struct Patch {
    /// Whether each triangle is part of it
    is_in: Vec<bool>,
    /// Only what lies in this ball counts, if there is one
    ball: Option<(V3, f64)>,
}

/// A small piece of a touched surface
#[derive(Clone, Copy, Debug)]
pub(crate) struct Dot {
    pub(crate) bit: u32,
    /// Its place in the cell of the bit, as shares of the corners
    pub(crate) shares: [f64; 4],
    pub(crate) area: f64,
    /// The triangle of the surface
    pub(crate) triangle: u32,
    /// Out of the material
    pub(crate) out: V3,
}

/// Places and weights that integrate polynomials of degree 4 over a triangle exactly (Dunavant)
const SIX: [([f64; 3], f64); 6] = {
    const A: f64 = 0.445_948_490_915_965;
    const B: f64 = 0.091_576_213_509_771;
    const P: f64 = 0.223_381_589_678_011;
    const Q: f64 = 0.109_951_743_655_322;
    [
        ([A, A, 1.0 - 2.0 * A], P),
        ([A, 1.0 - 2.0 * A, A], P),
        ([1.0 - 2.0 * A, A, A], P),
        ([B, B, 1.0 - 2.0 * B], Q),
        ([B, 1.0 - 2.0 * B, B], Q),
        ([1.0 - 2.0 * B, B, B], Q),
    ]
};

/// How many pieces a touched ball is wide
const ACROSS: f64 = 16.0;

fn distance_to_segment(p: V3, a: V3, b: V3) -> f64 {
    closest_on_triangle(p, [a, b, b]).distance_to(p)
}

impl Patch {
    /// The surface of a place that somebody named, and how far that place is from the surface
    pub(crate) fn new(solid: &Solid, s: &Skin, named: Place) -> (Self, f64) {
        let at = s.turn.there(named.at());
        let count = s.triangles.len();
        let far = |t: usize| closest_on_triangle(at, s.places(t as u32)).distance_to(at);
        let nearest = (0..count).map(|t| (t, far(t)));
        let (first, off) = nearest
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .expect("a solid has triangles");
        let mut is_in = vec![false; count];
        is_in[first] = true;
        let ball = match named {
            Place::Around { wide, .. } => {
                let reach = wide.get().in_mm() / 2.0;
                let mut next = vec![first];
                while let Some(t) = next.pop() {
                    let places = s.places(t as u32);
                    for (j, &other) in s.beside[t].iter().enumerate() {
                        let edge = distance_to_segment(at, places[j], places[(j + 1) % 3]);
                        if edge < reach && !is_in[other as usize] {
                            is_in[other as usize] = true;
                            next.push(other as usize);
                        }
                    }
                }
                Some((at, reach))
            }
            Place::Face { .. } => {
                if let Ok(topology) = solid.topology() {
                    let faces = topology.faces().as_slice().iter();
                    let mut faces = faces.map(|f| f.triangles());
                    let own = faces.find(|all| all.iter().any(|t| t.row() == first));
                    for t in own.unwrap_or_default() {
                        is_in[t.row()] = true;
                    }
                }
                None
            }
        };
        (Self { is_in, ball }, off)
    }

    /// Whether it is made of whole triangles
    pub(crate) fn is_whole(&self) -> bool {
        self.ball.is_none()
    }

    /// The triangles that it is part of
    pub(crate) fn triangles(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.is_in.len() as u32).filter(|&t| self.has(t))
    }

    /// Whether it takes in the whole triangle, which one in a ball may not
    pub(crate) fn has_all_of(&self, t: u32) -> bool {
        self.has(t) && self.is_whole()
    }

    pub(crate) fn has(&self, t: u32) -> bool {
        self.is_in[t as usize]
    }

    /// Whether a line within a triangle meets it
    pub(crate) fn meets(&self, t: u32, from: V3, to: V3) -> bool {
        let is_near = |(at, reach)| distance_to_segment(at, from, to) <= reach;
        self.has(t) && self.ball.is_none_or(is_near)
    }

    /// The touched surface in small pieces
    pub(crate) fn dots(&self, s: &Skin, l: &Lattice, bits: &Bits) -> Vec<Dot> {
        let mut out = Vec::new();
        for piece in bits.pieces.iter().filter(|p| self.has(p.triangle)) {
            let cell = &l.cells[bits.all[piece.bit as usize].cell as usize];
            let corners = l.places(cell);
            let normal = s.normal(piece.triangle).unit();
            let first = piece.outline[0];
            for pair in piece.outline[1..].windows(2) {
                let mut next = vec![[first, pair[0], pair[1]]];
                while let Some(of) = next.pop() {
                    let at = of.map(|x| place(&corners, x));
                    let long = (0..3).map(|j| at[j].distance_to(at[(j + 1) % 3]));
                    let long = long.fold(0.0, f64::max);
                    if let Some((middle, reach)) = self.ball {
                        let center = (at[0] + at[1] + at[2]) * (1.0 / 3.0);
                        if center.distance_to(middle) > reach + long {
                            continue;
                        }
                        if long > 2.0 * reach / ACROSS {
                            next.extend(quarters(of));
                            continue;
                        }
                        if center.distance_to(middle) > reach {
                            continue;
                        }
                    }
                    let area = (at[1] - at[0]).cross(at[2] - at[0]).len() / 2.0;
                    for (at, weight) in SIX {
                        let shares = std::array::from_fn(|k| {
                            at[0] * of[0][k] + at[1] * of[1][k] + at[2] * of[2][k]
                        });
                        out.push(Dot {
                            bit: piece.bit,
                            shares,
                            area: area * weight,
                            triangle: piece.triangle,
                            out: normal,
                        });
                    }
                }
            }
        }
        out
    }
}

fn quarters([a, b, c]: [[f64; 4]; 3]) -> [[[f64; 4]; 3]; 4] {
    let half = |p: [f64; 4], q: [f64; 4]| std::array::from_fn(|k| (p[k] + q[k]) / 2.0);
    let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
    [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
}
