//! One answer in one lattice

use bloodcad_kernel::V3;

use crate::bend::cut::{Bits, PAIRS, TooClose, volume_of};
use crate::bend::equations::{Factor, Lower, Order};
use crate::bend::filling::Shell;
use crate::bend::lattice::{Frame, Lattice};
use crate::bend::section::Push;
use crate::bend::skin::Skin;
use crate::bend::space::{Space, counts, place};
use crate::bend::stiff::{Elastic, Stress, resistance, slopes, stress_at_corners};
use crate::bend::support::{Pressed, Support};
use crate::bend::touch::{Dot, Patch};

/// How hard a held place is held at every spot, as if a layer of the plastic itself lay between it
/// and something that never moves, thinner than a cell by this factor
const HOLD: f64 = 1000.0;

/// How hard a part that nothing holds is kept from floating away
const SOFT: f64 = 1e-7;

/// Mistakes of an earlier solver. Tests make them again, to see that they are caught
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Mistakes {
    /// Takes all material in a cell as one bit, so that the sides of a slot are glued
    pub(crate) is_glued: bool,
    /// Holds a place only on average over each cell, and not at every spot
    pub(crate) holds_on_average: bool,
    /// Takes the stress beside the end of a slit for right that a cell cannot open
    pub(crate) trusts_glued_walls: bool,
    /// Does not look whether a held place moves
    pub(crate) trusts_held_faces: bool,
    /// Does not compare the stress with the balance of forces over cuts
    pub(crate) trusts_sums: bool,
}

/// What touches a part, in the frame of the lattice
pub(crate) struct Setup {
    pub(crate) skin: Skin,
    /// Places that do not move
    pub(crate) held: Vec<Patch>,
    /// Places that something stiff stops, and on which they slide
    pub(crate) against: Vec<Patch>,
    /// A force and where it is spread out evenly
    pub(crate) loads: Vec<(V3, Vec<Patch>)>,
    pub(crate) elastic: Elastic,
    /// Where the part is full, if it has hollows
    pub(crate) shell: Option<Shell>,
    /// How stiff the filling is, as a share of full plastic
    pub(crate) filling: f64,
    pub(crate) mistakes: Mistakes,
}

/// Why there is no answer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// The surface runs through a corner of the lattice, so that rounding decides
    TooClose,
    /// Something in the part can move freely
    Loose,
    /// A load or a hold touches nothing
    NothingThere,
    /// It did not come out in time what lifts off a support
    Unsettled,
}

impl From<TooClose> for Trouble {
    fn from(_: TooClose) -> Self {
        Self::TooClose
    }
}

/// How a part bends, for a plastic of stiffness 1
pub(crate) struct Stage {
    pub(crate) lattice: Lattice,
    pub(crate) bits: Bits,
    pub(crate) space: Space,
    pub(crate) factor: Factor,
    pub(crate) load: Vec<f64>,
    pub(crate) moves: Vec<f64>,
    /// Where the part presses on its supports
    pub(crate) presses: Vec<Pressed>,
}

/// The nodes that a place in a bit hangs on, and how much each counts
pub(crate) fn weights(
    space: &Space,
    bit: u32,
    shares: [f64; 4],
) -> impl Iterator<Item = (usize, f64)> + '_ {
    let much = counts(shares);
    (0..10).flat_map(move |n| {
        let terms = space.terms(bit as usize, n).iter();
        terms.map(move |&(node, x)| (node as usize, x * much[n]))
    })
}

/// About the edge of a cube that is halved into such cells
pub(crate) fn size_of(volume: f64) -> f64 {
    bloodcad_trig::cbrt(6.0 * volume)
}

impl Stage {
    /// Solves for the movement in cells whose bits are known. `before` says what pressed in the
    /// lattice before, if there was one
    pub(crate) fn new(
        setup: &Setup,
        lattice: Lattice,
        bits: Bits,
        before: &[Pressed],
    ) -> Result<Self, Trouble> {
        let s = &setup.skin;
        let space = Space::new(&lattice, &bits);
        let all_dots = |patches: &[Patch]| {
            let mut out: Vec<Dot> = Vec::new();
            for patch in patches {
                let dots = patch.dots(s, &lattice, &bits);
                if dots.is_empty() {
                    return Err(Trouble::NothingThere);
                }
                out.extend(dots);
            }
            Ok(out)
        };
        let mut held: Vec<Vec<Dot>> = vec![Vec::new(); bits.all.len()];
        for d in all_dots(&setup.held)? {
            held[d.bit as usize].push(d);
        }
        let mut load = vec![0.0; 3 * space.places.len()];
        for (force, patches) in &setup.loads {
            let dots = all_dots(patches)?;
            let area: f64 = dots.iter().map(|d| d.area).sum();
            for d in &dots {
                for (node, much) in weights(&space, d.bit, d.shares) {
                    let much = much * d.area / area;
                    for (to, x) in load[3 * node..].iter_mut().zip([force.x, force.y, force.z]) {
                        *to += much * x;
                    }
                }
            }
        }
        let stops = all_dots(&setup.against)?;
        let mut stops_of: Vec<Vec<usize>> = vec![Vec::new(); bits.all.len()];
        for (n, d) in stops.iter().enumerate() {
            stops_of[d.bit as usize].push(n);
        }
        let frame =
            |bit: usize| Frame::new(lattice.places(&lattice.cells[bits.all[bit].cell as usize]));
        let hold = |f: &Frame| HOLD / size_of(f.volume);
        // a part that is opened with nothing to hold it would float away on the smallest rounding
        let soft = if setup.held.is_empty() { SOFT } else { 0.0 };
        let mut known = None;
        let solved = |presses: &[bool]| {
            let table = |b: usize| {
                let f = frame(b);
                let mut out = resistance(&bits.all[b], &f, setup.elastic);
                for (n, row) in out.iter_mut().enumerate() {
                    row[n] += soft * size_of(f.volume);
                }
                add_held(
                    &mut out,
                    &held[b],
                    hold(&f),
                    setup.mistakes.holds_on_average,
                );
                for &n in stops_of[b].iter().filter(|&&n| presses[n]) {
                    let d = &stops[n];
                    let (c, way) = (counts(d.shares), [d.out.x, d.out.y, d.out.z]);
                    for i in 0..30 {
                        for j in 0..30 {
                            out[i][j] +=
                                hold(&f) * d.area * c[i / 3] * way[i % 3] * c[j / 3] * way[j % 3];
                        }
                    }
                }
                out
            };
            let lower = Lower::new(&space, bits.all.len(), table);
            // which numbers are not zero stays the same, whatever presses
            if known.is_none() {
                known = Order::new(&lower);
            }
            let order = known.clone().ok_or(Trouble::Loose)?;
            Factor::new(&lower, order).ok_or(Trouble::Loose)
        };
        let places: Vec<V3> = stops
            .iter()
            .map(|d| {
                let corners =
                    lattice.places(&lattice.cells[bits.all[d.bit as usize].cell as usize]);
                place(&corners, d.shares)
            })
            .collect();
        // everything presses at first, or what did in the lattice before
        let guess = |p: &V3| {
            let near = before
                .iter()
                .min_by(|a, b| a.0.distance_to(*p).total_cmp(&b.0.distance_to(*p)));
            near.is_none_or(|n| n.1)
        };
        let support = Support {
            space: &space,
            dots: &stops,
            hard: stops
                .iter()
                .map(|d| hold(&frame(d.bit as usize)) * d.area)
                .collect(),
            load: &load,
            force: setup.loads.iter().map(|(force, _)| force.len()).sum(),
        };
        let presses = places.iter().map(guess).collect();
        let (moves, factor, presses) = support.settle(presses, solved)?;
        Ok(Self {
            presses: places.into_iter().zip(presses).collect(),
            lattice,
            bits,
            space,
            factor,
            load,
            moves,
        })
    }

    /// The work of the loads on some movements
    pub(crate) fn work(&self, moves: &[f64]) -> f64 {
        moves.iter().zip(&self.load).map(|(a, b)| a * b).sum()
    }

    pub(crate) fn frame(&self, bit: usize) -> Frame {
        let cell = &self.lattice.cells[self.bits.all[bit].cell as usize];
        Frame::new(self.lattice.places(cell))
    }

    /// The load whose work on any movement is a sum of stresses there: each kind of stress counts
    /// `much` of it, and each place its weight
    pub(crate) fn pull_of(
        &self,
        e: Elastic,
        weights: &[(u32, [f64; 4], f64)],
        much: Stress,
    ) -> Vec<f64> {
        let mut out = vec![0.0; self.load.len()];
        let swell = e.swell * (much[0] + much[1] + much[2]);
        let g = e.shear;
        for &(bit, shares, weight) in weights {
            let of = slopes(&self.frame(bit as usize));
            for (n, slopes) in of.iter().enumerate() {
                let s = (0..4).fold(V3::default(), |sum, k| sum + slopes[k] * shares[k]) * weight;
                let force = [
                    s.x * (swell + 2.0 * g * much[0]) + g * (s.y * much[3] + s.z * much[5]),
                    s.y * (swell + 2.0 * g * much[1]) + g * (s.x * much[3] + s.z * much[4]),
                    s.z * (swell + 2.0 * g * much[2]) + g * (s.y * much[4] + s.x * much[5]),
                ];
                for &(node, x) in self.space.terms(bit as usize, n) {
                    for (to, f) in out[3 * node as usize..].iter_mut().zip(force) {
                        *to += x * f;
                    }
                }
            }
        }
        out
    }

    /// The stress at the corners of the cell of each bit
    pub(crate) fn stress(&self, moves: &[f64], e: Elastic) -> Vec<[Stress; 4]> {
        let of = |b| stress_at_corners(&self.frame(b), &self.space.moves_of(b, moves), e);
        (0..self.bits.all.len()).map(of).collect()
    }

    /// All that pushes and pulls the part: the loads, what holds it, and what it presses on
    pub(crate) fn pushes(&self, setup: &Setup) -> Vec<Push> {
        let dots = |patches: &[Patch]| -> Vec<Dot> {
            let each = patches.iter();
            each.flat_map(|p| p.dots(&setup.skin, &self.lattice, &self.bits))
                .collect()
        };
        let push = |d: &Dot, force: V3| {
            let cell = self.bits.all[d.bit as usize].cell as usize;
            Push {
                at: place(&self.lattice.places(&self.lattice.cells[cell]), d.shares),
                force,
                triangle: d.triangle,
                is_spread: false,
            }
        };
        let hold = |d: &Dot| {
            let hard = HOLD / size_of(self.frame(d.bit as usize).volume);
            self.move_at(d.bit, d.shares) * (-hard * d.area)
        };
        let mut out = Vec::new();
        for (force, patches) in &setup.loads {
            let (whole, balls): (Vec<Patch>, Vec<Patch>) =
                patches.iter().cloned().partition(Patch::is_whole);
            let dots = dots(&balls);
            let skin = &setup.skin;
            let of = |t: u32| skin.normal(t).len() / 2.0;
            let all = whole.iter().flat_map(|p| p.triangles().map(|t| (t, of(t))));
            let all: Vec<(u32, f64)> = all.collect();
            let area: f64 = all
                .iter()
                .map(|t| t.1)
                .chain(dots.iter().map(|d| d.area))
                .sum();
            out.extend(dots.iter().map(|d| push(d, *force * (d.area / area))));
            out.extend(all.into_iter().map(|(triangle, own)| {
                let [p, q, r] = skin.places(triangle);
                Push {
                    at: (p + q + r) * (1.0 / 3.0),
                    force: *force * (own / area),
                    triangle,
                    is_spread: true,
                }
            }));
        }
        out.extend(dots(&setup.held).iter().map(|d| push(d, hold(d))));
        for (d, (_, is_pressed)) in dots(&setup.against).iter().zip(&self.presses) {
            if *is_pressed {
                out.push(push(d, d.out * hold(d).dot(d.out)));
            }
        }
        out
    }

    /// How far a place of a bit moves
    pub(crate) fn move_at(&self, bit: u32, shares: [f64; 4]) -> V3 {
        let moves = self.space.moves_of(bit as usize, &self.moves);
        let at = counts(shares).into_iter().zip(moves);
        at.fold(V3::default(), |sum, (c, m)| sum + m * c)
    }

    /// The farthest that any spot of a held place moves, as a share of the farthest movement of the part
    pub(crate) fn held_share(&self, setup: &Setup) -> f64 {
        let dots = setup.held.iter();
        let dots = dots.flat_map(|p| p.dots(&setup.skin, &self.lattice, &self.bits));
        let most = dots.map(|d| self.move_at(d.bit, d.shares).len());
        most.fold(0.0, f64::max) / self.farthest().max(f64::MIN_POSITIVE)
    }

    /// The farthest that any place of the surface moves
    pub(crate) fn farthest(&self) -> f64 {
        let each = self.bits.pieces.iter();
        let each = each.flat_map(|p| p.outline.iter().map(|&s| self.move_at(p.bit, s).len()));
        each.fold(0.0, f64::max)
    }

    /// The most that the material around any corner of the cells turns, on average
    ///
    /// A sliver in the corner of a cell says nothing alone: it moves with what is around it
    pub(crate) fn most_turn(&self) -> f64 {
        let count = self.bits.all.len();
        let mut sums: Vec<(f64, V3)> = vec![(0.0, V3::default()); 10 * count];
        for (b, bit) in self.bits.all.iter().enumerate() {
            // how much of the material lies toward each corner of the cell
            let whole = volume_of(&bit.moments);
            let shares =
                PAIRS.map(|row| row.iter().map(|&at| bit.moments[at]).sum::<f64>() / whole);
            let moves = self.space.moves_of(b, &self.moves);
            let mut turn = V3::default();
            for (slopes, m) in slopes(&self.frame(b)).iter().zip(moves) {
                let mean = (0..4).fold(V3::default(), |sum, k| sum + slopes[k] * shares[k]);
                turn = turn + mean.cross(m) * 0.5;
            }
            for &corner in &self.space.same_corner[b] {
                let (volume, sum) = &mut sums[corner as usize];
                *volume += bit.volume;
                *sum = *sum + turn * bit.volume;
            }
        }
        let each = sums.iter().filter(|s| s.0 > 0.0);
        each.map(|(volume, sum)| sum.len() / volume)
            .fold(0.0, f64::max)
    }
}

fn add_held(out: &mut crate::bend::stiff::Table, dots: &[Dot], hold: f64, on_average: bool) {
    let mut add = |c: [f64; 10], much: f64| {
        for i in 0..10 {
            for j in 0..10 {
                for axis in 0..3 {
                    out[3 * i + axis][3 * j + axis] += much * c[i] * c[j];
                }
            }
        }
    };
    if on_average {
        let area: f64 = dots.iter().map(|d| d.area).sum();
        let mut mean = [0.0; 10];
        for d in dots {
            for (to, c) in mean.iter_mut().zip(counts(d.shares)) {
                *to += c * d.area / area;
            }
        }
        if area > 0.0 {
            add(mean, hold * area);
        }
        return;
    }
    for d in dots {
        add(counts(d.shares), hold * d.area);
    }
}
