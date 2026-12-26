//! Places for parts whose mates depend on each other

use std::f64::consts::PI;

use super::rule::{Misses, spun};
use super::system::{Slopes, size_of};
use super::{MateRule, NodeId};
use crate::affine::Affine;
use crate::budget::check_budget;
use crate::error::ShapeError;
use crate::ids::Table;
use crate::vector::{ORIGIN, V3, v3};

/// The largest accepted miss of one mate in millimeters and radians
pub(super) const MATE_TOLERANCE: f64 = 1e-6;

/// Three turns and three moves
const WAYS: usize = 6;

pub(super) type Places = Table<NodeId, Affine>;

/// A mate between two nodes that have a place of their own
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub(super) stays: NodeId,
    pub(super) moves: NodeId,
    pub(super) rule: MateRule,
}

impl Link {
    pub(super) fn touches(&self, part: NodeId) -> bool {
        self.stays == part || self.moves == part
    }

    /// The rule against the place where the other node is now
    fn rule_at(&self, places: &Places) -> MateRule {
        self.rule.carried(places[self.stays])
    }

    /// The rows of the link, where angles count `arm` millimeters for each radian
    fn misses(&self, places: &Places, arm: f64) -> Vec<f64> {
        let mut out = Misses::default();
        self.rule_at(places).miss(places[self.moves], arm, &mut out);
        out.0
    }

    /// The size of the miss in millimeters and radians, where coordinates too large to compare miss
    /// by an unknown amount
    pub(super) fn miss(&self, places: &Places) -> f64 {
        let size = size_of(self.misses(places, 1.0));
        if size.is_nan() { f64::INFINITY } else { size }
    }

    /// The mated point of one of the two parts in the common frame
    fn point(&self, part: NodeId, places: &Places) -> V3 {
        let [stays, moves] = self.rule.points();
        places[part].point(if self.moves == part { moves } else { stays })
    }
}

/// How freely parts can still move
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Freedoms {
    /// All of them together
    pub(super) all: usize,
    /// Each of them alone
    pub(super) each: Vec<usize>,
}

/// The mates that touch a group of parts
#[derive(Clone, Debug)]
pub(super) struct Links(pub(super) Vec<Link>);

impl Links {
    /// All misses in the order of the links
    fn misses(&self, places: &Places, arm: f64) -> Vec<f64> {
        self.0.iter().flat_map(|l| l.misses(places, arm)).collect()
    }

    fn worst(&self, places: &Places) -> f64 {
        self.0.iter().map(|l| l.miss(places)).fold(0.0, f64::max)
    }

    /// The middle of the mated points of a part, which keeps turning and moving apart
    fn pivot(&self, places: &Places, part: NodeId) -> V3 {
        let points = self.0.iter().filter(|l| l.touches(part));
        let (sum, count) = points.fold((ORIGIN, 0.0_f64), |(sum, count), l| {
            (sum + l.point(part, places), count + 1.0)
        });
        sum * (1.0 / count.max(1.0))
    }

    /// The best place for one part while all others stay, which misses only when its mates
    /// contradict each other
    fn place_part(&self, places: &Places, part: NodeId) -> Result<Affine, ShapeError> {
        let mut trial = places.clone();
        let rules: Vec<_> = self.0.iter().map(|l| l.rule_at(places)).collect();
        for (i, (link, rule)) in self.0.iter().zip(&rules).enumerate() {
            // the first mate also decides where the part sits along an axis, which no miss shows
            if i == 0 || link.miss(&trial) > 1e-12 {
                trial[part] = rule.settle(trial[part], i == 0);
            }
        }
        self.refine(&mut trial, &[part])?;
        let mut best = trial[part];
        let mut best_miss = self.worst(&trial);
        if best_miss <= MATE_TOLERANCE {
            return Ok(best);
        }
        // a start near a flipped solution can stop halfway, so the search tries every square
        // orientation
        let tips = [0.0, 90.0, 180.0, 270.0]
            .map(Affine::turn_x)
            .into_iter()
            .chain([90.0, -90.0].map(Affine::turn_y));
        for tip in tips {
            for quarter in [0.0, 90.0, 180.0, 270.0] {
                trial[part] = Affine::turn_z(quarter).then(tip);
                for rule in &rules {
                    trial[part] = rule.settle(trial[part], false);
                }
                self.refine(&mut trial, &[part])?;
                let miss = self.worst(&trial);
                if miss < best_miss {
                    best = trial[part];
                    best_miss = miss;
                }
                if best_miss <= MATE_TOLERANCE {
                    return Ok(best);
                }
            }
        }
        Ok(best)
    }

    /// Places parts that depend on each other, with every link that touches them
    pub(super) fn place_together(
        &self,
        places: &mut Places,
        parts: &[NodeId],
    ) -> Result<(), ShapeError> {
        self.place_in_turn(places, parts)?;
        if self.worst(places) <= MATE_TOLERANCE {
            return Ok(());
        }

        // some mates need an earlier part to move again, so all parts now move at once
        let first = places.clone();
        self.refine(places, parts)?;
        let mut best = places.clone();
        let mut best_miss = self.worst(&best);
        let reach = self
            .0
            .iter()
            .flat_map(|l| [l.stays, l.moves].map(|part| l.point(part, &first).len()))
            .fold(1.0, f64::max);
        // parts in line can block each other, so the search starts again from places ever farther
        // away
        const TRIES: usize = 16;
        for k in 0..TRIES {
            if best_miss <= MATE_TOLERANCE {
                break;
            }
            let size = (k + 1) as f64 / TRIES as f64;
            for (i, &part) in parts.iter().enumerate() {
                let shift = std::array::from_fn(|c| {
                    let spread = 2.0 * share((k * parts.len() + i) * WAYS + c + 1) - 1.0;
                    spread * size * if c < 3 { PI } else { reach }
                });
                places[part] = nudged(first[part], self.pivot(&first, part), shift);
            }
            self.refine(places, parts)?;
            let miss = self.worst(places);
            if miss < best_miss {
                best.clone_from(places);
                best_miss = miss;
            }
        }
        *places = best;
        Ok(())
    }

    /// Gives each part the best place against the ones that have theirs already
    fn place_in_turn(&self, places: &mut Places, parts: &[NodeId]) -> Result<(), ShapeError> {
        let mut waiting = parts.to_vec();
        while !waiting.is_empty() {
            // a part whose partners all have a place comes first, then one with some, then any
            let ready = |part: NodeId| {
                let own = self.0.iter().filter(|l| l.moves == part);
                let (known, open): (Vec<Link>, Vec<Link>) =
                    own.partition(|l| !waiting.contains(&l.stays));
                let rank = match (known.is_empty(), open.is_empty()) {
                    (true, _) => 0,
                    (false, true) => 2,
                    (false, false) => 1,
                };
                (rank, Self(known))
            };
            let (mut next, mut most, mut links) = (0, 0, Self(Vec::new()));
            for (i, &part) in waiting.iter().enumerate() {
                let (rank, known) = ready(part);
                if rank > most {
                    (next, most, links) = (i, rank, known);
                }
            }
            let part = waiting.remove(next);
            if most > 0 {
                places[part] = links.place_part(places, part)?;
            }
        }
        Ok(())
    }

    /// Damped least squares over the six freedoms of each part
    ///
    /// Turns and tilts count as the distance at the farthest mated point. Without that, a long part
    /// creeps along, because a tilt that swings its end far seems small
    fn refine(&self, places: &mut Places, parts: &[NodeId]) -> Result<(), ShapeError> {
        let mut arm: f64 = 1.0;
        for &part in parts {
            let around = self.pivot(places, part);
            for l in self.0.iter().filter(|l| l.touches(part)) {
                arm = arm.max((l.point(part, places) - around).len());
            }
        }
        let mut misses = self.misses(places, arm);
        let mut damping: f64 = 1e-3;
        for _ in 0..100 {
            check_budget()?;
            // rounding in the coordinates themselves is the floor
            let far = parts
                .iter()
                .map(|&part| places[part].origin.len())
                .fold(1.0, f64::max);
            let now = size_of(misses.iter().copied());
            if now <= 1e-14 * far || damping > 1e6 {
                break;
            }
            let wanted: Vec<f64> = misses.iter().map(|n| -n).collect();
            let slopes = self.slopes(places, parts, arm);
            let Some(step) = slopes.damped_step(&wanted, damping) else {
                damping *= 10.0;
                continue;
            };
            let mut next = places.clone();
            for (&part, own) in parts.iter().zip(step.as_chunks::<WAYS>().0) {
                let own = std::array::from_fn(|c| if c < 3 { own[c] / arm } else { own[c] });
                next[part] = nudged(places[part], self.pivot(places, part), own);
            }
            let there = self.misses(&next, arm);
            if size_of(there.iter().copied()) < now {
                *places = next;
                misses = there;
                damping = (damping * 0.1).max(1e-9);
            } else {
                damping *= 10.0;
            }
        }
        Ok(())
    }

    /// The change of every miss with three turns and three moves of each part, with angles in units
    /// of `arm`
    fn slopes(&self, places: &Places, parts: &[NodeId], arm: f64) -> Slopes {
        const STEP: f64 = 1e-5;
        let rows = self.misses(places, arm).len();
        let mut slopes = Slopes::zero(rows, WAYS * parts.len());
        let mut trial = places.clone();
        for (i, &part) in parts.iter().enumerate() {
            let around = self.pivot(places, part);
            for c in 0..WAYS {
                let size = if c < 3 { STEP / arm } else { STEP };
                let [forward, backward] = [size, -size].map(|size| {
                    let mut step = [0.0; WAYS];
                    step[c] = size;
                    nudged(places[part], around, step)
                });
                let mut row = 0;
                for l in &self.0 {
                    trial[part] = forward;
                    let ahead = l.misses(&trial, arm);
                    if l.touches(part) {
                        trial[part] = backward;
                        let behind = l.misses(&trial, arm);
                        for (r, (a, b)) in ahead.iter().zip(&behind).enumerate() {
                            slopes.set(row + r, WAYS * i + c, (a - b) / (2.0 * STEP));
                        }
                    }
                    row += ahead.len();
                }
            }
            trial[part] = places[part];
        }
        slopes
    }

    /// The independent movements that keep every link, for one part with the others following along
    pub(super) fn freedoms(&self, places: &Places, parts: &[NodeId]) -> Freedoms {
        let slopes = self.slopes(places, parts, 1.0);
        let rank = slopes.rank_without(|_| false);
        // the movements that are left when a part stands still do not count for it. Mates that hardly
        // hold a part can give a rank that rounding makes too high by one
        let alone = |i: usize| {
            let held = slopes.rank_without(|c| c / WAYS == i);
            (WAYS + held).saturating_sub(rank)
        };
        Freedoms {
            all: WAYS * parts.len() - rank,
            each: (0..parts.len()).map(alone).collect(),
        }
    }
}

/// Numbers from 0 to 1 that spread evenly, by steps of the golden ratio
fn share(k: usize) -> f64 {
    (k as f64 * 0.618_033_988_749_894_9).fract()
}

/// The place after a turn vector around the pivot and a move
fn nudged(at: Affine, around: V3, step: [f64; WAYS]) -> Affine {
    let [a, b, c, x, y, z] = step;
    spun(at, around, v3(a, b, c)).then(Affine::shift(v3(x, y, z)))
}

/// The nodes that can move, in groups that links join without a node that stands still in between
pub(super) fn groups_of(links: &[Link], is_still: &Table<NodeId, bool>) -> Vec<Vec<NodeId>> {
    let mut group: Table<NodeId, NodeId> = is_still.ids().collect();
    for l in links {
        if is_still[l.stays] || is_still[l.moves] {
            continue;
        }
        let (from, to) = (group[l.moves], group[l.stays]);
        for g in group.iter_mut().filter(|g| **g == from) {
            *g = to;
        }
    }
    let of = |g: NodeId| {
        let own = group
            .numbered()
            .filter(move |&(i, &k)| k == g && !is_still[i]);
        own.map(|(i, _)| i).collect::<Vec<_>>()
    };
    let groups = is_still.ids().map(of);
    groups.filter(|parts| !parts.is_empty()).collect()
}
