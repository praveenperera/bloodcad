//! Where a part is stressed the most
//!
//! At the tip of a sharp inner corner the stress has no end on paper, so a single point says
//! nothing. What counts for a place is how the material behind it carries: the stress along a line
//! straight into it is taken apart into an even pull and an even bending, and those two together are
//! the stress of the place. Across a web that is all that it carries, by the balance of forces,
//! however sharp a corner is. In thicker material the line ends after a length that broken bars
//! tell (theory of critical distances)
//!
//! At an inner rounding or corner the surface takes more than that, by [`Rise`]. That only widens the
//! range upward, as the balance of forces does not ask for it

use std::collections::HashMap;
use std::sync::Arc;

use feruscad_kernel::{V3, v3};

use crate::bend::cut::{Bits, CUT};
use crate::bend::filling::Shell;
use crate::bend::lattice::{Frame, Lattice};
use crate::bend::rise::{Reach, Rise, Rises};
use crate::bend::skin::Skin;
use crate::bend::space::place;
use crate::bend::stage::size_of;
use crate::bend::stiff::{Elastic, Stress};
use crate::bend::touch::Patch;

/// The longest line that stress is taken along, in mm
///
/// In notched bars of printed PLA and ABS, the elastic stress 2.3 and 2.05 mm away from the tip
/// decides when they break (Ahmed and Susmel 2018, Ng and Susmel 2022). A pull and a bending taken
/// over 4 mm make about three times as much of a sharp tip
pub(crate) const LONGEST: f64 = 4.0;

/// Shorter lines cut off a corner, and carry nothing of their own
pub(crate) const SHORTEST: f64 = 0.4;

/// The line is as thick as this share of its length on each side
const THICK: f64 = 0.1;

/// Two sides of the surface that turn by less than this, as the cosine, make no corner
pub(crate) const FLAT: f64 = 0.9;
/// How hard a stress is on a plastic in any direction: the plain pull that is as hard on it
///
/// That is the one of von Mises, or the largest pull or push if that is more
pub(crate) fn together(s: Stress) -> f64 {
    let (a, b, c) = (s[0] - s[1], s[1] - s[2], s[2] - s[0]);
    let squares = (a * a + b * b + c * c) / 2.0 + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5]);
    let main = main_values(s);
    squares.sqrt().max(main[0].abs()).max(main[2].abs())
}

/// The three main values of a stress, the largest first
pub(crate) fn main_values(s: Stress) -> [f64; 3] {
    let mean = (s[0] + s[1] + s[2]) / 3.0;
    let (a, b, c) = (s[0] - mean, s[1] - mean, s[2] - mean);
    let shears = s[3] * s[3] + s[4] * s[4] + s[5] * s[5];
    let p = ((a * a + b * b + c * c + 2.0 * shears) / 6.0).sqrt();
    if p <= 0.0 {
        return [mean; 3];
    }
    let [x, y, z, d, e, f] = [a, b, c, s[3], s[4], s[5]].map(|v| v / p);
    let half = (x * (y * z - e * e) - d * (d * z - e * f) + f * (d * e - y * f)) / 2.0;
    let turn = feruscad_trig::acos(half.clamp(-1.0, 1.0)) / 3.0;
    let most = mean + 2.0 * p * feruscad_trig::cos(turn);
    let least = mean + 2.0 * p * feruscad_trig::cos(turn + 2.0 * std::f64::consts::PI / 3.0);
    [most, 3.0 * mean - most - least, least]
}

/// The largest pull between two layers that are stacked along `up`, from the stress square to them
/// and along them
pub(crate) fn between(s: Stress, up: V3) -> f64 {
    let t = v3(
        s[0] * up.x + s[3] * up.y + s[5] * up.z,
        s[3] * up.x + s[1] * up.y + s[4] * up.z,
        s[5] * up.x + s[4] * up.y + s[2] * up.z,
    );
    let pull = t.dot(up);
    let shear = (t.dot(t) - pull * pull).max(0.0);
    pull / 2.0 + (pull * pull / 4.0 + shear).sqrt()
}

/// The most that [`between`] gives for layers that are stacked in any way
///
/// The pull `n` and the shear `t` on all planes lie in Mohr's circle around `m` with radius `r`.
/// The measure is `k` where `t^2 = k (k - n)`, and the largest such `k` touches the circle
pub(crate) fn between_any(s: Stress) -> f64 {
    let [most, _, least] = main_values(s);
    let (m, r) = ((most + least) / 2.0, (most - least) / 2.0);
    let touches = 2.0 / 3.0 * (m + (m * m + 3.0 * r * r).sqrt());
    // else it is the end of the circle, a plain pull on a plane without shear
    if touches <= 2.0 * r { touches } else { most }
}

/// The surface of a part in boxes, without surface-bend rises, for fast spatial queries and
/// thin-wall checks before computing [`Rises`]
pub(crate) struct Surface<'a> {
    pub(crate) skin: &'a Skin,
    boxes: HashMap<[i32; 3], Vec<u32>>,
}

impl<'a> Surface<'a> {
    pub(crate) fn new(skin: &'a Skin) -> Self {
        let mut boxes: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for t in 0..skin.triangles.len() as u32 {
            let [a, b, c] = skin.places(t);
            each_box(a.low(b).low(c), a.high(b).high(c), |at| {
                boxes.entry(at).or_default().push(t);
            });
        }
        Self { skin, boxes }
    }

    pub(crate) fn with_rises(self, rises: Arc<Rises>) -> Near<'a> {
        Near {
            skin: self.skin,
            rises,
            boxes: self.boxes,
        }
    }

    /// The first triangle through which a line leaves the material within `most`, and how far it is
    pub(crate) fn first_beyond(&self, from: V3, way: V3, most: f64) -> Option<(f64, u32)> {
        first_beyond_in(self.skin, &self.boxes, from, way, most)
    }
}

/// The surface of a part in boxes, to find what a short line meets
pub(crate) struct Near<'a> {
    pub(crate) skin: &'a Skin,
    /// What the surface is like along each side of each triangle
    pub(crate) rises: Arc<Rises>,
    boxes: HashMap<[i32; 3], Vec<u32>>,
}

const BOX: f64 = 3.0;

impl<'a> Near<'a> {
    #[cfg(test)]
    pub(crate) fn new(skin: &'a Skin) -> Self {
        Surface::new(skin).with_rises(Arc::new(Rises::new(skin)))
    }

    /// Whether any triangle may lie in a cube of twice this width around a place
    pub(crate) fn is_any_within(&self, at: V3, reach: f64) -> bool {
        let off = v3(reach, reach, reach);
        let mut is_any = false;
        each_box(at - off, at + off, |k| {
            is_any |= self.boxes.contains_key(&k)
        });
        is_any
    }

    /// Half of all ways, evenly spread
    pub(crate) fn ways(&self) -> [V3; 13] {
        const WAYS: [[i8; 3]; 13] = [
            [1, 0, 0],
            [0, 1, 0],
            [0, 0, 1],
            [1, 1, 0],
            [1, -1, 0],
            [0, 1, 1],
            [0, 1, -1],
            [1, 0, 1],
            [-1, 0, 1],
            [1, 1, 1],
            [-1, 1, 1],
            [1, -1, 1],
            [1, 1, -1],
        ];
        WAYS.map(|w| {
            let [x, y, z] = w.map(f64::from);
            v3(x, y, z).unit()
        })
    }

    /// How far the material goes from a place along a way of length 1, up to `most`
    pub(crate) fn depth(&self, from: V3, way: V3, most: f64) -> f64 {
        self.first_beyond(from, way, most).map_or(most, |f| f.0)
    }

    /// The first triangle through which a line leaves the material within `most`, and how far it is
    pub(crate) fn first_beyond(&self, from: V3, way: V3, most: f64) -> Option<(f64, u32)> {
        first_beyond_in(self.skin, &self.boxes, from, way, most)
    }
}

fn first_beyond_in(
    skin: &Skin,
    boxes: &HashMap<[i32; 3], Vec<u32>>,
    from: V3,
    way: V3,
    most: f64,
) -> Option<(f64, u32)> {
    let mut first = None;
    let to = from + way * most;
    let mut best = most;
    each_box(from.low(to), from.high(to), |at| {
        for &t in boxes.get(&at).into_iter().flatten() {
            // from inside to outside, along the normal; skip faces parallel to the ray so
            // floating-point rotation error never produces a 0/0 grazing hit on an adjacent wall
            let normal = skin.normal(t);
            let along = normal.dot(way);
            if along <= 1e-9 * normal.len() * way.len() {
                continue;
            }
            let [a, b, c] = skin.places(t);
            let off = (a - from).dot(normal) / along;
            if off <= 1e-6 || off >= best {
                continue;
            }
            let p = from + way * off;
            let sides = [(a, b), (b, c), (c, a)];
            if sides
                .iter()
                .all(|&(p0, p1)| normal.dot((p1 - p0).cross(p - p0)) >= -1e-9)
            {
                best = off;
                first = Some((off, t));
            }
        }
    });
    first
}

fn each_box(low: V3, high: V3, mut found: impl FnMut([i32; 3])) {
    let index = |x: f64| (x / BOX).floor() as i32;
    for k in index(low.z)..=index(high.z) {
        for j in index(low.y)..=index(high.y) {
            for i in index(low.x)..=index(high.x) {
                found([i, j, k]);
            }
        }
    }
}

/// The stress in a part
pub(crate) struct Field<'a> {
    pub(crate) lattice: &'a Lattice,
    pub(crate) bits: &'a Bits,
    pub(crate) near: &'a Near<'a>,
    /// What does not move
    pub(crate) held: &'a [Patch],
    /// Where the part is full, if it has hollows
    pub(crate) shell: Option<Shell>,
    /// At the corners of the cell of each bit
    pub(crate) corners: Vec<[Stress; 4]>,
}

pub(crate) fn mix(corners: &[Stress; 4], s: [f64; 4]) -> Stress {
    std::array::from_fn(|k| (0..4).map(|c| corners[c][k] * s[c]).sum())
}

/// A place in the material, and the way that its line goes
#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub(crate) bit: u32,
    pub(crate) shares: [f64; 4],
    pub(crate) at: V3,
    /// Straight into the material, for a place on the surface
    pub(crate) way: Option<V3>,
    /// The other end of the line counts, where it leaves the material. Across from the end of a slit no
    /// place of the surface has a line through exactly what the slit leaves
    pub(crate) is_far: bool,
    /// How much more than its line tells the surface may take there
    pub(crate) rise: Rise,
}

/// The pull and the bending behind a place
pub(crate) struct Evened {
    /// Where that is
    pub(crate) at: V3,
    pub(crate) stress: Stress,
    /// How long the line was
    pub(crate) long: f64,
    /// It ended where it left the material
    pub(crate) is_through: bool,
    /// The weights squared, summed up over the volume
    squares: f64,
    /// Bits, places as shares of the corners of their cells, and how much the stress there counts
    pub(crate) weights: Vec<(u32, [f64; 4], f64)>,
}

impl Evened {
    pub(crate) fn reach(&self) -> Reach {
        Reach {
            long: self.long,
            is_through: self.is_through,
        }
    }
}

/// Steps along a line. They lie closer together near its start, so that they sum up the stress at
/// the tip of a crack exactly
const STEPS: u8 = 12;

impl Field<'_> {
    /// How wide the cell of a place is
    pub(crate) fn size_at(&self, spot: &Spot) -> f64 {
        let cell = self.bits.all[spot.bit as usize].cell as usize;
        size_of(Frame::new(self.lattice.places(&self.lattice.cells[cell])).volume)
    }

    /// Whether the spot has a valid line of at least [`SHORTEST`] into the material
    pub(crate) fn has_line(&self, spot: &Spot, most: f64) -> bool {
        self.line_of(spot, most).is_some()
    }

    fn line_of(&self, spot: &Spot, most: f64) -> Option<(V3, V3, f64, f64)> {
        let (from, way, long) = match spot.way {
            Some(way) => {
                // a hair off the surface, so that it is not met at the start
                let from = spot.at + way * 1e-6;
                (from, way, self.near.depth(from, way, most))
            }
            None => {
                let ways = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
                // an interior sample measures mean stress around this point. Extending past
                // half on the opposite side would move its support away from the point
                let half = most / 2.0;
                let lines = ways.map(|way| {
                    let back = self.near.depth(spot.at, -way, half);
                    let on = self.near.depth(spot.at, way, half);
                    (spot.at - way * back, way, back + on)
                });
                let shorter = |a: (V3, V3, f64), b: (V3, V3, f64)| if b.2 < a.2 { b } else { a };
                lines[1..].iter().fold(lines[0], |a, &b| shorter(a, b))
            }
        };
        let bare = long;
        let long = match self.shell {
            Some(shell) if spot.way.is_some() => shell.full_along(self.near, from, way, long),
            Some(shell) if !shell.is_full(self.near, spot.at) => return None,
            _ => long,
        };
        // a line that ends within the material has no other end
        if spot.is_far && (long >= most || self.near.depth(from, way, most) > long) {
            return None;
        }
        if long < SHORTEST {
            return None;
        }
        Some((from, way, long, bare))
    }

    /// The pull and the bending along the line of a place up to this length, or nothing where it is too
    /// short
    pub(crate) fn evened(&self, spot: &Spot, most: f64) -> Option<Evened> {
        let (from, way, long, bare) = self.line_of(spot, most)?;
        let side = if way.x.abs() < 0.6 {
            v3(1.0, 0.0, 0.0)
        } else {
            v3(0.0, 1.0, 0.0)
        };
        let a = way.cross(side).unit();
        let b = way.cross(a);
        let thick = THICK * long;
        // beside an edge of the part the line moves in, so that all of it lies in the material
        let ring: [V3; 6] = std::array::from_fn(|k| {
            let (sin, cos) = feruscad_trig::sin_cos(k as f64 * std::f64::consts::FRAC_PI_3);
            a * cos + b * sin
        });
        let mut from = from + way * (0.01 * long);
        for _ in 0..4 {
            let before = from;
            for side in ring {
                // from a little way back, as a start on the surface itself meets nothing
                let back = from - side * thick;
                let Some((_, t)) = self.near.first_beyond(back, side, 2.0 * thick) else {
                    continue;
                };
                // straight away from that wall, or how the lattice lies would tell where the line ends up
                let out = self.near.skin.normal(t).unit();
                let flat = out - way * out.dot(way);
                let room = (self.near.skin.places(t)[0] - from).dot(out) / flat.len();
                if flat.len() > 0.3 && room < thick {
                    from = from - flat.unit() * (thick - room);
                }
            }
            if from.distance_to(before) < 1e-6 * thick {
                break;
            }
        }
        let from = from - way * (0.01 * long);
        let area = std::f64::consts::PI * thick * thick;
        // place on the line from 0 to 1, bit, shares, and how much of the line it stands for
        let mut found: Vec<(f64, u32, [f64; 4], f64)> = Vec::new();
        for n in 0..STEPS {
            let t = (f64::from(n) + 0.5) / f64::from(STEPS);
            let (x, share) = (t * t, 2.0 * t / f64::from(STEPS));
            let on_line = from + way * (x * long);
            let before = found.len();
            for k in 0..7 {
                let (out, much) = if k == 0 {
                    (V3::default(), 0.25)
                } else {
                    (ring[k - 1], 0.125)
                };
                let off = 0.8 * thick;
                // what lies beyond a slit beside the line is no part of it
                if k > 0 && self.near.depth(on_line, out, off) < off {
                    continue;
                }
                let at = on_line + out * off;
                let Some((cell, shares)) = self.lattice.find(at) else {
                    continue;
                };
                if let Some(bit) = self
                    .bits
                    .around(self.near.skin, self.lattice, cell as usize, at)
                {
                    found.push((x, bit, shares, much));
                }
            }
            let sum: f64 = found[before..].iter().map(|f| f.3).sum();
            for f in &mut found[before..] {
                f.3 *= share / sum;
            }
        }
        // a line laid through the stress by least squares carries the same pull and bending
        // within the material, only the pull counts
        let toward = |x: f64| if spot.is_far { 1.0 - x } else { x };
        let slant = if spot.way.is_some() { 1.0 } else { 0.0 };
        let [mut m0, mut m1, mut m2] = [0.0; 3];
        for &(x, _, _, share) in &found {
            let x = toward(x);
            m0 += share;
            m1 += slant * share * x;
            m2 += share * x * x;
        }
        let whole = m0 * m2 - m1 * m1;
        if whole < 0.01 {
            // most of the line is in no cell, which rounding at an edge can do
            return None;
        }
        let mut out = Evened {
            at: match spot.way {
                Some(way) if spot.is_far => spot.at + way * long,
                _ => spot.at,
            },
            stress: Stress::default(),
            long,
            is_through: spot.way.is_some() && long < most && long == bare,
            squares: 0.0,
            weights: Vec::with_capacity(found.len()),
        };
        for (x, bit, shares, share) in found {
            let x = toward(x);
            let much = share * (m2 - slant * m1 * x) / whole;
            let own = mix(&self.corners[bit as usize], shares);
            for (to, s) in out.stress.iter_mut().zip(own) {
                *to += much * s;
            }
            out.squares += much * much / (share * area * long);
            out.weights.push((bit, shares, much));
        }
        Some(out)
    }

    /// How far off an evened stress may be by what the stress in the material around it lacks alone
    pub(crate) fn local(&self, evened: &Evened, miss: &[f64], e: Elastic) -> f64 {
        let mut bits: Vec<u32> = evened.weights.iter().map(|w| w.0).collect();
        bits.sort_unstable();
        bits.dedup();
        let lacks: f64 = bits.iter().map(|&b| miss[b as usize]).map(|m| m * m).sum();
        // a plain pull of 1 in the material stores this much
        let pull = 2.0 * e.shear + e.swell;
        (lacks * evened.squares * pull).sqrt()
    }

    /// The places that may be the worst: all over the surface, along its inner corners, and some in
    /// the middle of the material
    pub(crate) fn spots(&self) -> Vec<Spot> {
        let mut out = Vec::new();
        let skin = self.near.skin;
        for piece in &self.bits.pieces {
            let cell = self.bits.all[piece.bit as usize].cell as usize;
            let corners = self.lattice.places(&self.lattice.cells[cell]);
            let normal = skin.normal(piece.triangle).unit();
            let rise_of = |side: u8| match side {
                CUT => Rise::NONE,
                side => self.near.rises.at(piece.triangle, side),
            };
            let is_held = |side: u8, at: V3| {
                let beside = match side {
                    CUT => None,
                    side => Some(skin.beside[piece.triangle as usize][usize::from(side)]),
                };
                let mut both = std::iter::once(piece.triangle).chain(beside);
                both.any(|t| self.held.iter().any(|h| h.meets(t, at, at)))
            };
            let mut add = |shares: [f64; 4], way: V3, is_far: bool, rise: Rise| {
                out.push(Spot {
                    bit: piece.bit,
                    shares,
                    at: place(&corners, shares),
                    way: Some(way),
                    is_far,
                    rise,
                });
            };
            for (n, (&shares, &side)) in piece.outline.iter().zip(&piece.sides).enumerate() {
                let count = piece.sides.len();
                let before = piece.sides[(n + count - 1) % count];
                let mut rise = self.near.rises.or(rise_of(side), rise_of(before));
                let at = place(&corners, shares);
                if is_held(side, at) || is_held(before, at) {
                    rise = rise.with_held();
                }
                add(shares, -normal, false, rise);
                if side == CUT {
                    continue;
                }
                if let Some(way) = into_corner(skin, piece.triangle, side) {
                    let next = piece.outline[(n + 1) % piece.outline.len()];
                    let middle = std::array::from_fn(|k| (shares[k] + next[k]) / 2.0);
                    let rise = rise_of(side);
                    add(shares, way, false, rise);
                    add(middle, way, false, rise);
                    add(middle, -normal, false, rise);
                    // across from it the surface is what it is there
                    add(middle, -normal, true, Rise::NONE);
                    add(shares, -normal, true, Rise::NONE);
                }
            }
        }
        for (cell, at_corner) in self.bits.at_corner.iter().enumerate() {
            let corners = self.lattice.places(&self.lattice.cells[cell]);
            for (k, bit) in at_corner.iter().enumerate() {
                if let Some(bit) = *bit {
                    let shares = std::array::from_fn(|n| f64::from(u8::from(n == k)));
                    out.push(Spot {
                        bit,
                        shares,
                        at: corners[k],
                        way: None,
                        is_far: false,
                        rise: Rise::NONE,
                    });
                }
            }
        }
        out
    }
}

/// The way into the material between two triangles, if they make an inner corner with each other
pub(crate) fn into_corner(s: &Skin, t: u32, side: u8) -> Option<V3> {
    let other = s.beside[t as usize][usize::from(side)];
    let (a, b) = (s.normal(t).unit(), s.normal(other).unit());
    if a.dot(b) > FLAT {
        return None;
    }
    let own = s.places(t);
    let along = own[(usize::from(side) + 1) % 3] - own[usize::from(side)];
    // the other triangle rises above this one
    (a.cross(b).dot(along) < 0.0).then(|| {
        let sum = a + b;
        let into = -sum;
        // a slit without a width has no sum, and its corner looks away from both of its sides
        if into.len() > 1e-3 {
            into.unit()
        } else {
            a.cross(along).unit()
        }
    })
}

/// How much a measure of stress grows with each part of the stress
pub(crate) fn slope(asks: impl Fn(Stress) -> f64, s: Stress) -> Stress {
    let step = 1e-6 * s.iter().fold(f64::MIN_POSITIVE, |a, x| a.max(x.abs()));
    std::array::from_fn(|k| {
        let (mut more, mut less) = (s, s);
        more[k] += step;
        less[k] -= step;
        (asks(more) - asks(less)) / (2.0 * step)
    })
}

/// A tetrahedron in eight of the same volume
pub(crate) fn eighths([a, b, c, d]: [[f64; 4]; 4]) -> [[[f64; 4]; 4]; 8] {
    let half = |p: [f64; 4], q: [f64; 4]| std::array::from_fn(|k| f64::midpoint(p[k], q[k]));
    let (ab, ac, ad) = (half(a, b), half(a, c), half(a, d));
    let (bc, bd, cd) = (half(b, c), half(b, d), half(c, d));
    [
        [a, ab, ac, ad],
        [ab, b, bc, bd],
        [ac, bc, c, cd],
        [ad, bd, cd, d],
        [ab, ac, ad, bd],
        [ab, ac, bc, bd],
        [ac, ad, bd, cd],
        [ac, bc, bd, cd],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_way_to_stack_is_as_bad_as_the_worst_one() {
        for s in [
            [10.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 7.0, 0.0, 0.0],
            [10.0, 9.0, 8.0, 0.5, 0.2, 0.1],
            [-10.0, 2.0, 1.0, 3.0, -4.0, 5.0],
            [-10.0, -9.0, -12.0, 1.0, 2.0, -1.0],
        ] {
            let mut worst: f64 = 0.0;
            for i in 0..400 {
                for j in 0..400 {
                    let (z, turn) = (
                        f64::from(i) / 200.0 - 1.0,
                        f64::from(j) * std::f64::consts::PI / 200.0,
                    );
                    let flat = (1.0 - z * z).sqrt();
                    worst = worst.max(between(
                        s,
                        v3(
                            flat * feruscad_trig::cos(turn),
                            flat * feruscad_trig::sin(turn),
                            z,
                        ),
                    ));
                }
            }
            let any = between_any(s);
            assert!(worst <= any + 1e-9 && worst > 0.998 * any, "{worst} {any}");
        }
        // a plain shear is hardest on layers that lie a bit askew to it
        let shear = between_any([0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        assert!((shear - 2.0 / 3f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn rays_along_a_rotated_box_edge_do_not_hit_perpendicular_side_walls() {
        use crate::bend::skin::Turn;
        use feruscad_kernel::{BoxPosition, block};

        let solid = block(v3(6.0, 6.0, 30.0), BoxPosition::Center(v3(3.0, 3.0, 15.0))).unwrap();
        for n in 0..Turn::COUNT {
            let skin = Skin::new(&solid, Turn::number(n));
            let near = Near::new(&skin);
            for t in 0..skin.triangles.len() as u32 {
                let way = -skin.normal(t).unit();
                for corner in skin.places(t) {
                    let depth = near.depth(corner + way * 1e-6, way, LONGEST);
                    assert!(
                        (depth - LONGEST).abs() < 1e-9,
                        "turn {n} tri {t}: grazing hit at depth {depth}"
                    );
                }
            }
        }
    }
}
