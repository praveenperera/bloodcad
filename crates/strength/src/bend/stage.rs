//! One answer in one lattice

use std::collections::BTreeSet;

use feruscad_kernel::{V3, v3};

use crate::bend::cut::{Bits, Groups, PAIRS, TooClose, volume_of};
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

/// A search for the piece that turns the most ends when no other one can turn more than this many times as much
const NEARLY: f64 = 1.01;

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
    /// The volume of the smallest piece whose turn counts, in mm^3
    pub(crate) piece: f64,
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
    reactions: Vec<Push>,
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
    feruscad_trig::cbrt(6.0 * volume)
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
        if !s.is_one_piece() {
            return Err(Trouble::Loose);
        }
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
        let force_sum: f64 = setup.loads.iter().map(|(force, _)| force.len()).sum();
        // without supports, the mesh itself must be one connected piece and the loads must balance
        // with no net force or torque; six statically determinate pins remove only rigid-body motion
        let pins = if setup.held.is_empty() {
            if !is_connected(&space, bits.all.len()) {
                return Err(Trouble::Loose);
            }
            if setup.against.is_empty() {
                Some(free_pins(&space, &load, force_sum)?)
            } else {
                None
            }
        } else {
            None
        };
        let frame =
            |bit: usize| Frame::new(lattice.places(&lattice.cells[bits.all[bit].cell as usize]));
        let hold = |f: &Frame| HOLD / size_of(f.volume);
        let mut known = None;
        let solved = |presses: &[bool]| {
            let table = |b: usize| {
                let f = frame(b);
                let mut out = resistance(&bits.all[b], &f, setup.elastic);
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
            let mut lower = Lower::new(&space, bits.all.len(), table);
            if let Some(pins) = pins {
                let hard = HOLD * lower.max_diagonal().max(1.0);
                for (node, axis) in pins {
                    lower.pin(node, axis, hard);
                }
            }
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
            force: force_sum,
        };
        let presses = places.iter().map(guess).collect();
        let (mut moves, factor, presses) = support.settle(presses, solved)?;
        if pins.is_some() {
            remove_rigid_motion(&space, &lattice, &bits, &mut moves);
        }
        // the derivative of the penalty energy uses the same displacement as the stiffness
        // matrix, even when one spring represents a whole patch
        let mut reactions = Vec::new();
        for (b, dots) in held.iter().enumerate().filter(|(_, dots)| !dots.is_empty()) {
            let own = space.moves_of(b, &moves);
            let cell = &lattice.cells[bits.all[b].cell as usize];
            let corners = lattice.places(cell);
            let hard = hold(&frame(b));
            each_hold(dots, setup.mistakes.holds_on_average, |c, group| {
                let movement = c
                    .into_iter()
                    .zip(own)
                    .fold(V3::default(), |s, (x, m)| s + m * x);
                reactions.extend(group.iter().map(|d| Push {
                    at: place(&corners, d.shares),
                    force: movement * (-hard * d.area),
                    triangle: d.triangle,
                    is_spread: false,
                }));
            });
        }
        Ok(Self {
            reactions,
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
        out.extend_from_slice(&self.reactions);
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

    /// The most that any piece of the material turns on average, if it is as large as this
    ///
    /// Beside the edge of a load or a support, the smaller a piece is, the more it turns, without an end.
    /// The part does not bend any farther by that. So the size of the cells must not count: a piece grows
    /// from each cell to what is around it and hangs together with it
    pub(crate) fn most_turn(&self, piece: f64) -> f64 {
        let each: Vec<Turned> = (0..self.bits.all.len()).map(|b| self.turned(b)).collect();
        let mut around: Vec<Vec<u32>> = Vec::new();
        for (b, corners) in self.space.same_corner.iter().enumerate() {
            for &corner in corners {
                let corner = corner as usize;
                if around.len() <= corner {
                    around.resize_with(corner + 1, Vec::new);
                }
                around[corner].push(b as u32);
            }
        }
        let mut order: Vec<usize> = (0..each.len()).collect();
        let much = |b: usize| each[b].turn.len();
        order.sort_by(|&a, &b| much(b).total_cmp(&much(a)).then(a.cmp(&b)));
        let mut most: f64 = 0.0;
        for from in order {
            // no piece around the rest turns more than its cells do
            if much(from) <= NEARLY * most {
                return most.max(much(from));
            }
            most = most.max(self.turn_around(from, piece, &each, &around));
        }
        most
    }

    /// How much the material in one bit turns
    pub(crate) fn turned(&self, b: usize) -> Turned {
        let bit = &self.bits.all[b];
        let whole = volume_of(&bit.moments);
        // how much of the material lies toward each corner of the cell
        let shares = PAIRS.map(|row| row.iter().map(|&at| bit.moments[at]).sum::<f64>() / whole);
        let moves = self.space.moves_of(b, &self.moves);
        let mut turn = V3::default();
        for (slopes, m) in slopes(&self.frame(b)).iter().zip(moves) {
            let mean = (0..4).fold(V3::default(), |sum, k| sum + slopes[k] * shares[k]);
            turn = turn + mean.cross(m) * 0.5;
        }
        let cell = &self.lattice.cells[bit.cell as usize];
        Turned {
            turn,
            middle: place(&self.lattice.places(cell), shares),
            volume: bit.volume,
        }
    }

    /// The mean turn of the material nearest to a bit that hangs together with it
    fn turn_around(&self, from: usize, piece: f64, each: &[Turned], around: &[Vec<u32>]) -> f64 {
        let far = |b: usize| (each[b].middle - each[from].middle).len();
        let mut known = BTreeSet::from([from]);
        // the nearest first. Distances are zero or more, so their bits have the same order
        let mut next = BTreeSet::from([(0, from)]);
        let (mut left, mut sum) = (piece, V3::default());
        while let Some((_, b)) = next.pop_first() {
            let own = each[b].volume.min(left);
            sum = sum + each[b].turn * own;
            left -= own;
            if left <= 0.0 {
                break;
            }
            for &corner in &self.space.same_corner[b] {
                for &other in &around[corner as usize] {
                    let other = other as usize;
                    if known.insert(other) {
                        next.insert((far(other).to_bits(), other));
                    }
                }
            }
        }
        sum.len() / (piece - left)
    }
}

/// The turn of the material in one bit
pub(crate) struct Turned {
    pub(crate) turn: V3,
    middle: V3,
    volume: f64,
}

fn add_held(out: &mut crate::bend::stiff::Table, dots: &[Dot], hold: f64, on_average: bool) {
    each_hold(dots, on_average, |c, group| {
        let much = hold * group.iter().map(|d| d.area).sum::<f64>();
        for i in 0..10 {
            for j in 0..10 {
                for axis in 0..3 {
                    out[3 * i + axis][3 * j + axis] += much * c[i] * c[j];
                }
            }
        }
    });
}

/// Each spring acts on a weighted displacement and distributes its force over the same area
fn each_hold(dots: &[Dot], on_average: bool, mut add: impl FnMut([f64; 10], &[Dot])) {
    if on_average {
        let area: f64 = dots.iter().map(|d| d.area).sum();
        let mut mean = [0.0; 10];
        for d in dots {
            for (to, c) in mean.iter_mut().zip(counts(d.shares)) {
                *to += c * d.area / area;
            }
        }
        if area > 0.0 {
            add(mean, dots);
        }
        return;
    }
    for d in dots {
        add(counts(d.shares), std::slice::from_ref(d));
    }
}

/// Whether all free nodes of the space belong to one connected component
fn is_connected(space: &Space, bits: usize) -> bool {
    let count = space.places.len();
    if count < 3 {
        return false;
    }
    let mut groups = Groups::new(count);
    for b in 0..bits {
        let mut first = None;
        for n in 0..10 {
            for &(node, _) in space.terms(b, n) {
                let node = node as usize;
                match first {
                    None => first = Some(node),
                    Some(root) => groups.join(root, node),
                }
            }
        }
    }
    let root = groups.first_of(0);
    (1..count).all(|n| groups.first_of(n) == root)
}

/// Six statically determinate 3-2-1 pin constraints on three well-separated non-collinear free nodes,
/// after verifying that the loads on a free body have no net force or net torque
fn free_pins(space: &Space, load: &[f64], force_sum: f64) -> Result<[(usize, V3); 6], Trouble> {
    let places = &space.places;
    let center =
        places.iter().copied().fold(V3::default(), |a, b| a + b) * (1.0 / places.len() as f64);
    let farthest = |from: V3| {
        (0..places.len())
            .max_by(|&a, &b| {
                places[a]
                    .distance_to(from)
                    .total_cmp(&places[b].distance_to(from))
                    .then(b.cmp(&a))
            })
            .ok_or(Trouble::Loose)
    };
    let n0 = farthest(center)?;
    let p0 = places[n0];
    let n1 = farthest(p0)?;
    let p1 = places[n1];
    let span_vec = p1 - p0;
    let span = span_vec.len();
    if span <= 1e-9 {
        return Err(Trouble::Loose);
    }
    let area_of = |i: usize| (places[i] - p0).cross(span_vec).len();
    let n2 = (0..places.len())
        .max_by(|&a, &b| area_of(a).total_cmp(&area_of(b)).then(b.cmp(&a)))
        .ok_or(Trouble::Loose)?;
    let p2 = places[n2];
    let normal = span_vec.cross(p2 - p0);
    if normal.len() <= 1e-9 * span * (p2 - p0).len() {
        return Err(Trouble::Loose);
    }
    let e1 = span_vec.unit();
    let e3 = normal.unit();
    let e2 = e3.cross(e1);
    let (mut net_force, mut net_torque) = (V3::default(), V3::default());
    for (i, &p) in places.iter().enumerate() {
        let f = v3(load[3 * i], load[3 * i + 1], load[3 * i + 2]);
        net_force = net_force + f;
        net_torque = net_torque + (p - center).cross(f);
    }
    if net_force.len() > 1e-4 * force_sum || net_torque.len() > 1e-3 * force_sum * span {
        return Err(Trouble::Loose);
    }
    Ok([(n0, e1), (n0, e2), (n0, e3), (n1, e2), (n1, e3), (n2, e3)])
}

/// Projects out the volume-weighted mean translation and rotation of a free body so movement and turn
/// readings do not depend on which three nodes carried the isostatic pins
fn remove_rigid_motion(space: &Space, lattice: &Lattice, bits: &Bits, moves: &mut [f64]) {
    let mut samples: Vec<(V3, V3, f64)> = Vec::with_capacity(bits.all.len());
    let (mut total_vol, mut p_sum, mut u_sum) = (0.0, V3::default(), V3::default());
    for (b, bit) in bits.all.iter().enumerate() {
        let whole = volume_of(&bit.moments);
        if whole <= 0.0 || bit.volume <= 0.0 {
            continue;
        }
        let shares = PAIRS.map(|row| row.iter().map(|&at| bit.moments[at]).sum::<f64>() / whole);
        let cell = &lattice.cells[bit.cell as usize];
        let mid = place(&lattice.places(cell), shares);
        let own = space.moves_of(b, moves);
        let disp = counts(shares)
            .into_iter()
            .zip(own)
            .fold(V3::default(), |sum, (c, m)| sum + m * c);
        total_vol += bit.volume;
        p_sum = p_sum + mid * bit.volume;
        u_sum = u_sum + disp * bit.volume;
        samples.push((mid, disp, bit.volume));
    }
    if total_vol <= 0.0 {
        return;
    }
    let p_bar = p_sum * (1.0 / total_vol);
    let u_bar = u_sum * (1.0 / total_vol);
    let mut ang = V3::default();
    let mut inertia = [[0.0; 3]; 3];
    for (mid, disp, vol) in samples {
        let r = mid - p_bar;
        let u = disp - u_bar;
        ang = ang + r.cross(u) * vol;
        let r2 = r.dot(r);
        let rv = [r.x, r.y, r.z];
        for i in 0..3 {
            for j in 0..3 {
                inertia[i][j] += vol * (if i == j { r2 } else { 0.0 } - rv[i] * rv[j]);
            }
        }
    }
    let omega = solve_3x3(inertia, [ang.x, ang.y, ang.z])
        .map(|[x, y, z]| v3(x, y, z))
        .unwrap_or_default();
    for (i, &p) in space.places.iter().enumerate() {
        let rigid = u_bar + omega.cross(p - p_bar);
        moves[3 * i] -= rigid.x;
        moves[3 * i + 1] -= rigid.y;
        moves[3 * i + 2] -= rigid.z;
    }
}

fn solve_3x3(m: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
            + a[2] * (b[0] * c[1] - b[1] * c[0])
    };
    let d = det(m[0], m[1], m[2]);
    let scale = (m[0][0] + m[1][1] + m[2][2]).abs();
    if !d.is_finite() || d.abs() <= 1e-18 * scale * scale * scale {
        return None;
    }
    let c0 = [m[0][0], m[1][0], m[2][0]];
    let c1 = [m[0][1], m[1][1], m[2][1]];
    let c2 = [m[0][2], m[1][2], m[2][2]];
    Some([det(b, c1, c2) / d, det(c0, b, c2) / d, det(c0, c1, b) / d])
}
