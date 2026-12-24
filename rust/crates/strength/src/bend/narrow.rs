//! Finer cells where they matter, until the answer is clear

use bloodcad_kernel::V3;

use crate::answer::Weakness;
use crate::bend::aside::stiffness_to_stay;
use crate::bend::cut::Bits;
use crate::bend::inner::ask_at_inner_corners;
use crate::bend::lattice::Lattice;
use crate::bend::stage::{Setup, Stage, Trouble};
use crate::bend::stress::Near;
use crate::bend::worst::{Asks, judge};
use crate::decide::Range;

/// The first cells are cubes this wide at most, as a share of the longest side
const FIRST: f64 = 0.12;

/// The line behind a place has some thickness, over which the stress at the end of a slit is a little
/// less than at the end itself. Under a slit of 0.05 mm that came to 3% in fine cells
const SMOOTH: f64 = 1.05;

/// Lattices without a clear answer
const LEVELS: usize = 14;

/// Cells with this share of all that finer ones would help are halved in each round
const HELPED: f64 = 0.6;

/// How much work an answer may take
#[derive(Clone, Copy, Debug)]
pub(crate) struct Effort {
    /// The last lattice has more nodes than this
    pub(crate) nodes: usize,
}

/// How much something is asked at its worst place
#[derive(Clone, Copy, Debug)]
pub(crate) struct Peak {
    /// What the worst place is asked as computed, in MPa
    much: f64,
    /// In MPa, for the loads as they are
    pub(crate) range: Range,
    /// In the coordinates of the solid
    pub(crate) at: V3,
    pub(crate) what: Weakness,
}

/// How a part bends under its loads. Movements are those for a stiffness of 1 MPa
#[derive(Clone, Debug)]
pub(crate) struct Bent {
    /// For each measure, the plastic itself first
    pub(crate) peaks: Vec<Peak>,
    /// How far any place of the surface moves, in mm
    pub(crate) moves: Range,
    /// How far the loads move their own places, on average and along themselves, in N mm
    pub(crate) work: Range,
    /// The most that any small piece turns
    pub(crate) turns: Range,
    /// At what stiffness the part is about to jump aside
    pub(crate) stays_at: f64,
}

impl Bent {
    /// The widest of both. The places are those of the higher ends
    pub(crate) fn hull(&self, other: &Self) -> Self {
        let peak = |(a, b): (&Peak, &Peak)| {
            let higher = if a.range.high() >= b.range.high() {
                a
            } else {
                b
            };
            Peak {
                range: a.range.hull(b.range),
                ..*higher
            }
        };
        Self {
            peaks: self.peaks.iter().zip(&other.peaks).map(peak).collect(),
            moves: self.moves.hull(other.moves),
            work: self.work.hull(other.work),
            turns: self.turns.hull(other.turns),
            stays_at: self.stays_at.max(other.stays_at),
        }
    }
}

impl Bent {
    /// Widened by how much the worst places changed since the lattice before
    fn after(self, before: &Self) -> Option<Self> {
        let both = self.peaks.iter().zip(&before.peaks);
        let peaks = both.map(|(p, before)| {
            let change = (p.much - before.much).abs();
            let low = p.range.low().min(p.much - change).max(0.0);
            let high = p.range.high().max(p.much + change);
            Some(Peak {
                range: Range::new(low, high)?,
                ..*p
            })
        });
        let peaks = peaks.collect::<Option<_>>()?;
        Some(Self { peaks, ..self })
    }
}

/// What a lattice says, if that is a range
fn bent(stage: &Stage, near: &Near, setup: &Setup, measures: &[Asks]) -> Option<(Bent, Vec<f64>)> {
    let judged = judge(stage, near, setup, measures);
    let peaks = judged.worst.iter().map(|&(top, most)| {
        // what the whole part lacks shifts all of its places, and the jumps near one do not tell
        let low = (top.much - top.off) * (1.0 - judged.lacks);
        let high = most * (1.0 + judged.lacks) * SMOOTH;
        Some(Peak {
            much: top.much,
            range: Range::new(low.max(0.0), high)?,
            at: setup.skin.turn.back(top.at),
            what: top.what,
        })
    });
    let peaks = peaks.collect::<Option<Vec<Peak>>>()?;
    // a part in cells is never softer than it is, and what it lacks in energy it lacks in movement.
    // Twice that, as the jumps of the stress may not show all
    let slack = 1.0 / (1.0 - 2.0 * judged.lacks);
    if slack <= 0.0 {
        return None;
    }
    let (far, work) = (stage.farthest(), stage.work(&stage.moves));
    let turns = stage.most_turn();
    let most = peaks[0].range.high();
    let bent = Bent {
        peaks,
        moves: Range::new(far, far * slack)?,
        work: Range::new(work, work * slack)?,
        turns: Range::new(turns, turns * slack)?,
        stays_at: stiffness_to_stay(stage, setup.elastic, most),
    };
    Some((bent, judged.helps))
}

/// Bends a part in finer and finer cells
///
/// It ends when `is_clear` says the same of two lattices in a row, or when the effort is spent.
/// The answer is that of the last one, widened by how much it changed. Nothing if there are no two
/// with a range
pub(crate) fn bend(
    setup: &Setup,
    near: &Near,
    measures: &[Asks],
    effort: Effort,
    is_clear: impl Fn(&Bent) -> bool,
) -> Result<Option<Bent>, Trouble> {
    let skin = &setup.skin;
    let bounds = skin.bounds();
    let long = bounds.high - bounds.low;
    let size = FIRST * long.x.max(long.y).max(long.z);
    let mut lattice = Lattice::new(skin, size);
    let mut last: Option<Bent> = None;
    let mut was_clear = false;
    let mut presses = Vec::new();
    for level in 0..LEVELS {
        let mut bits = Bits::new(skin, &lattice, setup.mistakes.is_glued)?;
        while !setup.mistakes.is_glued && ask_at_inner_corners(near, &mut lattice, &bits) {
            lattice.refine(skin);
            if bits.all.len() > 8 * effort.nodes {
                return Ok(None);
            }
            bits = Bits::new(skin, &lattice, false)?;
        }
        if let Some(shell) = setup.shell {
            shell.thin_out(near, &lattice, &mut bits, setup.filling);
        }
        let stage = Stage::new(setup, lattice, bits, &presses)?;
        presses.clone_from(&stage.presses);
        let nodes = stage.space.places.len();
        let Some((found, helps)) = bent(&stage, near, setup, measures) else {
            // too coarse to tell where it matters
            if nodes > effort.nodes || level + 1 == LEVELS {
                return Ok(None);
            }
            lattice = stage.lattice;
            lattice.refine_all(skin, 1);
            continue;
        };
        let is_clear = is_clear(&found);
        let is_done = is_clear && was_clear;
        // the first lattice alone says nothing, however fine an inner corner made it
        let is_spent = nodes > effort.nodes && last.is_some() || level + 1 == LEVELS;
        was_clear = is_clear;
        if is_done || is_spent {
            return Ok(last.and_then(|before| found.after(&before)));
        }
        last = Some(found);
        let mut of_cell = vec![0.0; stage.lattice.cells.len()];
        for (bit, helps) in stage.bits.all.iter().zip(&helps) {
            of_cell[bit.cell as usize] += helps;
        }
        lattice = stage.lattice;
        let mut order: Vec<usize> = (0..of_cell.len()).collect();
        order.sort_by(|&a, &b| of_cell[b].total_cmp(&of_cell[a]).then(a.cmp(&b)));
        let all: f64 = of_cell.iter().sum();
        let mut sum = 0.0;
        for n in order {
            if sum >= HELPED * all {
                break;
            }
            sum += of_cell[n];
            lattice.cells[n].wanted = 2;
        }
        lattice.refine(skin);
    }
    Ok(last)
}

/// How far the spots of a held place move in one coarse lattice, as a share of the farthest
/// movement of the part
#[cfg(test)]
pub(crate) fn held_moves(setup: &Setup, held: &crate::bend::Patch) -> f64 {
    let lattice = Lattice::new(&setup.skin, 4.0);
    let bits = Bits::new(&setup.skin, &lattice, false).unwrap();
    let stage = Stage::new(setup, lattice, bits, &[]).unwrap();
    let dots = held.dots(&setup.skin, &stage.lattice, &stage.bits);
    let most = dots.iter().map(|d| stage.move_at(d.bit, d.shares).len());
    most.fold(0.0, f64::max) / stage.farthest()
}
