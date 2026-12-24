//! How far off a computed stress may be

use bloodcad_kernel::{V3, v3};

use crate::bend::cut::{Bit, PAIRS, Piece, volume_of};
use crate::bend::skin::Skin;
use crate::bend::space::place;
use crate::bend::stage::{Setup, Stage};
use crate::bend::stiff::{Elastic, Stress};
use crate::bend::stress::mix;
use crate::bend::touch::Patch;

/// How much energy a stress stores in a volume of 1, times 2, for a stiffness of 1
fn energy(e: Elastic, a: Stress, b: Stress) -> f64 {
    let shear = 0.5 / e.shear;
    let less = e.swell / (3.0 * e.swell + 2.0 * e.shear);
    let (p, q) = (a[0] + a[1] + a[2], b[0] + b[1] + b[2]);
    let straight = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let slanted = a[3] * b[3] + a[4] * b[4] + a[5] * b[5];
    shear * (straight + 2.0 * slanted - less * p * q)
}

/// Two walls whose directions out of the material have this product or less face each other
const FACING: f64 = -0.5;

/// How much energy a wall lacks that a cell glues to the one across, for its depth and the square of
/// the pull on it
///
/// A slit that gets deeper by `a` under an even pull gives `2 a` of it for each part of both its
/// walls (Tada, an edge crack). The depth here is the area over the longest way across, which is half
/// of `a` or more
const OPENS: f64 = 4.0;

/// A piece of one of two walls that face each other over air within one bit
///
/// Such a cell has the end of a slit in it and cannot open it. The stress runs on through the air
/// there, calm and without a jump, and only that it pulls on a free wall tells that it is wrong
pub(crate) struct Glued {
    bit: u32,
    shares: [f64; 4],
    /// Out of the material
    out: V3,
    /// What the loads pull there, on an area of 1
    load: V3,
    /// The energy of a pull of 1
    much: f64,
}

/// All walls that are glued in cells
pub(crate) fn glued(stage: &Stage, setup: &Setup) -> Vec<Glued> {
    if setup.mistakes.trusts_glued_walls {
        return Vec::new();
    }
    let (skin, bits) = (&setup.skin, &stage.bits);
    let mut loads: Vec<(&Patch, V3)> = Vec::new();
    for (force, patches) in &setup.loads {
        let dots = patches
            .iter()
            .flat_map(|p| p.dots(skin, &stage.lattice, bits));
        let area: f64 = dots.map(|d| d.area).sum();
        loads.extend(patches.iter().map(|p| (p, *force * (1.0 / area))));
    }
    let mut out = Vec::new();
    for piece in facing(stage, skin) {
        // what holds a wall may pull on it
        let mut stops = setup.held.iter().chain(&setup.against);
        if stops.any(|p| p.has_all_of(piece.triangle)) {
            continue;
        }
        let pulls = loads.iter().filter(|l| l.0.has_all_of(piece.triangle));
        let load = pulls.fold(V3::default(), |sum, l| sum + l.1);
        let bit = &bits.all[piece.bit as usize];
        let corners = stage
            .lattice
            .places(&stage.lattice.cells[bit.cell as usize]);
        let ends: Vec<V3> = piece.outline.iter().map(|&s| place(&corners, s)).collect();
        let far = |a: &V3| ends.iter().map(|b| a.distance_to(*b)).fold(0.0, f64::max);
        let long = ends.iter().map(far).fold(f64::MIN_POSITIVE, f64::max);
        let area = |i: usize| (ends[i] - ends[0]).cross(ends[i + 1] - ends[0]).len() / 2.0;
        let deep = (1..ends.len() - 1).map(area).sum::<f64>() / long;
        let full = (volume_of(&bit.moments) / bit.volume).min(1.0);
        for i in 1..ends.len() - 1 {
            let of = [0, i, i + 1].map(|n| piece.outline[n]);
            out.push(Glued {
                bit: piece.bit,
                shares: std::array::from_fn(|k| (of[0][k] + of[1][k] + of[2][k]) / 3.0),
                out: skin.normal(piece.triangle).unit(),
                load,
                much: OPENS * deep * area(i) * full,
            });
        }
    }
    out
}

/// Pieces that face another one of the same bit over air
fn facing<'a>(stage: &'a Stage, skin: &Skin) -> Vec<&'a Piece> {
    let bits = &stage.bits;
    let mut out = Vec::new();
    for (cell, c) in stage.lattice.cells.iter().enumerate() {
        let own = &bits.pieces[bits.pieces_of[cell] as usize..bits.pieces_of[cell + 1] as usize];
        if own.len() < 2 {
            continue;
        }
        let corners = stage.lattice.places(c);
        let of = |p: &Piece| {
            let ends = p.outline.iter().map(|&s| place(&corners, s));
            let middle =
                ends.fold(V3::default(), |sum, at| sum + at) * (1.0 / p.outline.len() as f64);
            (p.bit, middle, skin.normal(p.triangle).unit())
        };
        let sides: Vec<_> = own.iter().map(of).collect();
        let is_facing = |a: &(u32, V3, V3)| {
            sides.iter().any(|b| {
                let way = b.1 - a.1;
                let is_across = a.2.dot(way) > 0.0 && b.2.dot(way) < 0.0;
                a.0 == b.0 && a.2.dot(b.2) < FACING && is_across
            })
        };
        let both = sides.iter().zip(own);
        out.extend(both.filter(|(a, _)| is_facing(a)).map(|(_, p)| p));
    }
    out
}

/// What a stress pulls on a cut square to `way`, for an area of 1
fn pull(s: Stress, way: V3) -> V3 {
    v3(
        s[0] * way.x + s[3] * way.y + s[5] * way.z,
        s[3] * way.x + s[1] * way.y + s[4] * way.z,
        s[5] * way.x + s[4] * way.y + s[2] * way.z,
    )
}

/// How much energy the stress in each bit lacks or has too much, from its jumps to the bits beside
/// it (Zienkiewicz and Zhu 1987). The true stress has none
pub(crate) fn misses(
    stage: &Stage,
    glued: &[Glued],
    e: Elastic,
    corners: &[[Stress; 4]],
    is_loaded: bool,
) -> Miss {
    let bits = &stage.bits.all;
    let same = &stage.space.same_corner;
    let mut sums: Vec<(f64, Stress)> = vec![(0.0, Stress::default()); 10 * bits.len()];
    for ((bit, own), at) in bits.iter().zip(corners).zip(same) {
        for (stress, &n) in own.iter().zip(at) {
            let (volume, sum) = &mut sums[n as usize];
            *volume += bit.volume;
            for (to, x) in sum.iter_mut().zip(stress) {
                *to += bit.volume * x;
            }
        }
    }
    let jumps = corners.iter().zip(same).map(|(own, at)| {
        std::array::from_fn(|k| {
            let (volume, sum) = &sums[at[k] as usize];
            std::array::from_fn(|n| sum[n] / volume - own[k][n])
        })
    });
    let jumps: Vec<[Stress; 4]> = jumps.collect();
    let pulls: Vec<V3> = glued
        .iter()
        .map(|f| {
            let on = pull(mix(&corners[f.bit as usize], f.shares), f.out);
            if is_loaded { on - f.load } else { on }
        })
        .collect();
    let mut squares: Vec<f64> = bits
        .iter()
        .zip(&jumps)
        .map(|(bit, jump)| shared(e, bit, jump, jump).max(0.0))
        .collect();
    for (f, pull) in glued.iter().zip(&pulls) {
        squares[f.bit as usize] += f.much * pull.dot(*pull);
    }
    let sizes = squares.into_iter().map(f64::sqrt).collect();
    Miss {
        jumps,
        pulls,
        sizes,
    }
}

/// How far the stress of each bit is from the evened one of all bits around its corners
pub(crate) struct Miss {
    jumps: Vec<[Stress; 4]>,
    /// The pull on each wall that is glued
    pulls: Vec<V3>,
    /// The energy of that
    pub(crate) sizes: Vec<f64>,
}

impl Miss {
    /// The energy that two of them share in each bit
    pub(crate) fn with(&self, other: &Self, stage: &Stage, glued: &[Glued], e: Elastic) -> f64 {
        let both = self.jumps.iter().zip(&other.jumps);
        let each = stage.bits.all.iter().zip(both);
        let jumps: f64 = each.map(|(bit, (a, b))| shared(e, bit, a, b)).sum();
        let pulls = glued.iter().zip(self.pulls.iter().zip(&other.pulls));
        jumps + pulls.map(|(f, (a, b))| f.much * a.dot(*b)).sum::<f64>()
    }
}

fn shared(e: Elastic, bit: &Bit, a: &[Stress; 4], b: &[Stress; 4]) -> f64 {
    let mut all = 0.0;
    for (i, row) in PAIRS.iter().enumerate() {
        for (j, &pair) in row.iter().enumerate() {
            all += bit.moments[pair] * energy(e, a[i], b[j]);
        }
    }
    all
}
