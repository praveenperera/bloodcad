//! Finer cells where they matter, until the answer is clear

use bloodcad_kernel::{V3, v3};

use crate::answer::Weakness;
use crate::bend::aside::stiffness_to_stay;
use crate::bend::balance::{Force, least_stress};
use crate::bend::cut::Bits;
use crate::bend::inner::ask_at_inner_corners;
use crate::bend::lattice::Lattice;
use crate::bend::space::place;
use crate::bend::stage::{Setup, Stage, Trouble};
use crate::bend::stress::Near;
use crate::bend::touch::{Dot, Patch};
use crate::bend::worst::{Asks, Worst, judge};
use crate::decide::Range;

/// The first cells are cubes this wide at most, as a share of the longest side
const FIRST: f64 = 0.12;

/// The line behind a place has some thickness, over which the stress at the end of a slit is a little
/// less than at the end itself. Under a slit of 0.05 mm that came to 3% in fine cells
const SMOOTH: f64 = 1.05;

/// Lattices without a clear answer
const LEVELS: usize = 14;

/// A held place that moves by more than this share of the farthest movement is not held. In parts that
/// were computed right it was less than a tenth of that
const HELD: f64 = 0.003;

/// The worst line has to tell this share of what the balance of forces asks. It would tell all of it if the
/// stress in a cut were as even as in a long bar
const TOLD: f64 = 0.9;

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
    /// What the worst line is asked as computed, in MPa
    much: f64,
    /// In MPa, for the loads as they are
    pub(crate) range: Range,
    /// In the coordinates of the solid
    pub(crate) at: V3,
    /// Where the balance of forces asks the most
    pub(crate) carries: V3,
    pub(crate) what: Weakness,
    /// Whether it is on a sharp inner edge
    pub(crate) is_edge: bool,
}

/// How a part bends under its loads. Movements are those for a stiffness of 1 MPa
#[derive(Clone, Debug)]
pub(crate) struct Bent {
    /// For each measure, in the same order
    pub(crate) peaks: Vec<Peak>,
    /// The cells tell as much stress as the balance of forces asks. They do not if they glue a slit
    is_told: bool,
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
            let lower = if a.range.low() <= b.range.low() { a } else { b };
            Peak {
                range: a.range.hull(b.range),
                carries: lower.carries,
                ..*higher
            }
        };
        Self {
            peaks: self.peaks.iter().zip(&other.peaks).map(peak).collect(),
            is_told: self.is_told && other.is_told,
            moves: self.moves.hull(other.moves),
            work: self.work.hull(other.work),
            turns: self.turns.hull(other.turns),
            stays_at: self.stays_at.max(other.stays_at),
        }
    }
}

impl Bent {
    /// Widened by how much the worst places changed since the lattice before
    fn after(&self, before: &Self) -> Option<Self> {
        let both = self.peaks.iter().zip(&before.peaks);
        let peaks = both.map(|(p, before)| {
            let change = (p.much - before.much).abs();
            // the balance of forces hangs on the cells only by what pushes at the holds
            let low = p.range.low().min(before.range.low());
            let high = p.range.high().max(p.much + change);
            Some(Peak {
                range: Range::new(low, high)?,
                ..*p
            })
        });
        let peaks = peaks.collect::<Option<_>>()?;
        Some(Self {
            peaks,
            ..self.clone()
        })
    }
}

/// What a lattice says, if that is a range
fn bent(stage: &Stage, near: &Near, setup: &Setup, measures: &[Asks]) -> Option<(Bent, Vec<f64>)> {
    let judged = judge(stage, near, setup, measures);
    // what the part lacks in energy hides in what pushes at the holds, twice as below for the movements
    let least = |w: &Worst| w.least.much * (1.0 - 2.0 * judged.lacks).max(0.0);
    let peaks = judged.worst.iter().map(|w| {
        // what the whole part lacks shifts all of its places, and the jumps near one do not tell
        let high = w.most * (1.0 + judged.lacks) * SMOOTH;
        let low = least(w).min(high);
        Some(Peak {
            much: w.line.much,
            range: Range::new(low.max(0.0), high)?,
            at: setup.skin.turn.back(w.peak.at),
            what: w.peak.what,
            is_edge: w.is_edge,
            carries: setup.skin.turn.back(w.least.at),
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
    // the rise at a corner is in a piece that is too small to jump aside
    let line = judged.worst[0].line;
    let most = (line.much + line.off) * (1.0 + judged.lacks) * SMOOTH;
    let bent = Bent {
        peaks,
        is_told: most >= TOLD * least(&judged.worst[0]),
        moves: Range::new(far, far * slack)?,
        work: Range::new(work, work * slack)?,
        turns: Range::new(turns, turns * slack)?,
        stays_at: stiffness_to_stay(stage, setup.elastic, most),
    };
    Some((bent, judged.helps))
}

/// The least that the balance of forces asks of the part
fn least_of(setup: &Setup, stage: &Stage) -> f64 {
    let s = &setup.skin;
    let at = |d: &Dot| {
        let cell = stage.bits.all[d.bit as usize].cell as usize;
        place(&stage.lattice.places(&stage.lattice.cells[cell]), d.shares)
    };
    let dots = |patches: &[Patch]| -> Vec<Dot> {
        let each = patches.iter();
        each.flat_map(|p| p.dots(s, &stage.lattice, &stage.bits))
            .collect()
    };
    let stops = [&setup.held, &setup.against].map(|patches| dots(patches));
    let stops: Vec<V3> = stops.iter().flatten().map(at).collect();
    let of = |(force, patches): &(V3, Vec<Patch>)| {
        let dots = dots(patches);
        let area: f64 = dots.iter().map(|d| d.area).sum();
        let middle = dots.iter();
        let middle = middle.fold(V3::default(), |sum, d| sum + at(d) * (d.area / area));
        Force {
            force: *force,
            at: middle,
            places: dots.iter().map(at).collect(),
        }
    };
    let loads: Vec<Force> = setup.loads.iter().map(of).collect();
    let axes = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
    least_stress(s, &loads, &stops, &axes.map(|way| s.turn.there(way)))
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
    let mut least = None;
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
        // two nets that do not hang on how well the cells tell the stress
        let least = *least.get_or_insert_with(|| least_of(setup, &stage));
        let is_held = setup.mistakes.trusts_held_faces || stage.held_share(setup) <= HELD;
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
        // a lattice that fails a net asks for a finer one, as one without a clear answer does
        let is_enough = |f: &Bent| {
            is_held && (setup.mistakes.trusts_sums || f.is_told && f.peaks[0].range.high() >= least)
        };
        let is_sure = |f: &Bent| is_enough(f) && is_clear(f);
        let is_now = is_sure(&found);
        // the change since the lattice before can make a clear answer unclear, so it counts too
        let told = last.as_ref().and_then(|before| found.after(before));
        let is_done = is_now && was_clear && told.as_ref().is_some_and(is_sure);
        // the first lattice alone says nothing, however fine an inner corner made it
        let is_spent = nodes > effort.nodes && last.is_some() || level + 1 == LEVELS;
        was_clear = is_now;
        if is_done || is_spent {
            return Ok(told.filter(is_enough));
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
pub(crate) fn held_moves(setup: &Setup) -> f64 {
    let lattice = Lattice::new(&setup.skin, 4.0);
    let bits = Bits::new(&setup.skin, &lattice, false).unwrap();
    let stage = Stage::new(setup, lattice, bits, &[]).unwrap();
    stage.held_share(setup)
}
