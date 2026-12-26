//! Which ends to build together, and which of them it takes for what goes wrong

use std::collections::{HashMap, HashSet, VecDeque};

use feruscad::Answer as Found;

use super::warnings::{Warnings, is_same_warning, without_numbers};
use super::{EndBuild, Moved, Outcome, Together};

/// A rule takes no time beside a build, so many more rows can be looked at than built. A rule about many sizes at once has more
/// ways to break than anybody waits for
const RULED_FOR_EACH_BUILD: usize = 25;

/// A size with those of its ends that do not fail alone
pub struct Lever {
    pub name: String,
    pub ends: Vec<LeverEnd>,
}

/// An end of a size
pub struct LeverEnd {
    pub value: String,
    pub side: Option<Side>,
    /// What the model or its rules say when they refuse this end alone. The end can still be good beside another one, such as the shortest rod
    /// with the shortest crank
    pub refusal: Option<String>,
}

/// Which end of a range it is
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Low,
    High,
}

/// A size at one of its ends, both by their place in the list of levers
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Stand {
    lever: usize,
    end: usize,
}

/// Sizes that stand at an end together, in the order of the levers
type Row = Vec<Stand>;

/// A build by its place in the list of all
type Built = usize;

pub struct Search<'a> {
    levers: Vec<Lever>,
    most: usize,
    build: &'a mut dyn FnMut(Moved) -> EndBuild,
    /// All pairs of ends of two sizes, those with an end that is refused alone last
    pairs: Vec<[Stand; 2]>,
    /// Those that no build has settled
    left: HashSet<[Stand; 2]>,
    /// Every row that was built, with what came of it
    built: Vec<(Row, EndBuild)>,
    /// Where each row is in that list, so that none is built twice
    places: HashMap<Row, Built>,
    /// Those whose ends do not go together, and would without any one of them
    bad: Vec<Built>,
    /// Rows that get a line in any case
    extremes: Vec<Row>,
    /// Warnings that a line has already
    known: Vec<Found>,
    warned_again: usize,
    /// How many rows were not built, as a rule does not allow them
    ruled_out: usize,
    pairs_ruled_out: usize,
    warnings: &'a mut Warnings,
    /// Those with a line
    told: Vec<Built>,
}

impl<'a> Search<'a> {
    pub fn new(
        levers: Vec<Lever>,
        most: usize,
        warnings: &'a mut Warnings,
        build: &'a mut dyn FnMut(Moved) -> EndBuild,
    ) -> Self {
        let mut pairs = Vec::new();
        let mut late = Vec::new();
        for (a, first) in levers.iter().enumerate() {
            for (b, second) in levers.iter().enumerate().skip(a + 1) {
                for (i, one) in first.ends.iter().enumerate() {
                    for (j, other) in second.ends.iter().enumerate() {
                        let pair = [Stand { lever: a, end: i }, Stand { lever: b, end: j }];
                        // each of these needs a build of its own
                        if one.refusal.is_some() || other.refusal.is_some() {
                            late.push(pair);
                        } else {
                            pairs.push(pair);
                        }
                    }
                }
            }
        }
        pairs.append(&mut late);
        Self {
            levers,
            most,
            build,
            left: pairs.iter().copied().collect(),
            pairs,
            built: Vec::new(),
            places: HashMap::new(),
            bad: Vec::new(),
            extremes: Vec::new(),
            known: warnings.all().cloned().collect(),
            warned_again: 0,
            ruled_out: 0,
            pairs_ruled_out: 0,
            warnings,
            told: Vec::new(),
        }
    }

    /// Builds until every pair was there or no build is left
    pub fn run(mut self) -> Together {
        for side in [Side::Low, Side::High] {
            let row = self.all_at(side);
            if row.len() > 1 {
                self.extremes.push(row);
            }
        }
        let mut rows = VecDeque::from(self.extremes.clone());
        // every round builds a row that was not there before, so this ends
        while let Some(row) = rows.pop_front().or_else(|| self.next_row()) {
            let Some(built) = self.result(&row) else {
                break;
            };
            rows.extend(self.judge(built));
        }
        self.finish()
    }

    fn finish(self) -> Together {
        let count = |own: &Lever| own.ends.len() as u64;
        let all = self.levers.iter().map(count);
        // each size stands or is at one of its ends. Those with less than two at an end are no combination
        let ways = all
            .clone()
            .fold(1_u64, |ways, ends| ways.saturating_mul(ends + 1));
        let ways = ways.saturating_sub(1 + all.sum::<u64>());
        let builds = self.builds();
        let mut all: Vec<Option<EndBuild>> =
            self.built.into_iter().map(|own| Some(own.1)).collect();
        let sets = self.told.iter().filter_map(|own| all[*own].take());
        Together {
            sets: sets.collect(),
            builds,
            most: self.most,
            ruled_out: self.ruled_out,
            ways,
            pairs: self.pairs.len(),
            pairs_tried: self.pairs.len() - self.left.len() - self.pairs_ruled_out,
            pairs_ruled_out: self.pairs_ruled_out,
            warned_again: self.warned_again,
        }
    }

    /// Tells what a row has to say. Gives rows to build next
    fn judge(&mut self, built: Built) -> Option<Row> {
        let mut next = None;
        // what is found on the way goes to the end of the list
        let mut work = VecDeque::from([built]);
        while let Some(built) = work.pop_front() {
            if self.told.contains(&built) {
                continue;
            }
            let (row, result) = &self.built[built];
            match &result.outcome {
                Outcome::Holds => {
                    let news = self.news(result);
                    if news.is_empty() && result.only_warns() {
                        self.warned_again += 1;
                    }
                    if !news.is_empty() || self.extremes.contains(row) {
                        self.known.extend(news);
                        self.told.push(built);
                    }
                    continue;
                }
                Outcome::ModelRefuses(_) | Outcome::RuledOut(_) => {
                    let why = result.outcome.refusal().unwrap_or_default();
                    let fine: Row = row
                        .iter()
                        .copied()
                        .filter(|own| self.end(*own).refusal.is_none())
                        .collect();
                    // two ends may be refused for a reason that neither has alone. Of more ends, the pairs are built later
                    let is_known = row.len() > 2 || self.has_said(row, &why, result.is_ruled_out());
                    if fine.len() < row.len() && is_known {
                        let is_extreme = self.extremes.contains(row);
                        self.settle(built);
                        if is_extreme && fine.len() > 1 {
                            self.extremes.push(fine.clone());
                            next = Some(fine);
                        }
                        continue;
                    }
                }
                Outcome::Fails { .. } => {}
            }
            let is_known = |own: &Built| {
                let (bad, trouble) = &self.built[*own];
                trouble.is_same_trouble(result) && is_part(bad, row)
            };
            if self.bad.iter().any(is_known) {
                continue;
            }
            let least = self.least(built, &mut work);
            self.settle(least);
            self.told.push(least);
            self.bad.push(least);
        }
        next
    }

    /// The ends of a row that are all needed for what goes wrong. It may be more of them when no build is left
    ///
    /// Another result on the way, such as a failure below a refusal, goes to `work`, since nobody builds it again
    fn least(&mut self, mut built: Built, work: &mut VecDeque<Built>) -> Built {
        if let Some(fewer) = self.ruled(built)
            && let Some(found) = self.result(&fewer)
        {
            built = found;
        }
        let mut at = 0;
        // each end alone is known, and does not fail
        while self.built[built].0.len() > 2 && at < self.built[built].0.len() {
            let mut fewer = self.built[built].0.clone();
            fewer.remove(at);
            let Some(found) = self.result(&fewer) else {
                break;
            };
            let result = &self.built[found].1;
            if result.is_same_trouble(&self.built[built].1) {
                built = found;
                continue;
            }
            if result.only_warns() || result.fails() {
                work.push_back(found);
            }
            at += 1;
        }
        built
    }

    /// The ends that a broken rule reads, if there are others in the row. No build is needed to know that these are enough
    fn ruled(&self, built: Built) -> Option<Row> {
        let (row, result) = &self.built[built];
        let Outcome::RuledOut(broken) = &result.outcome else {
            return None;
        };
        let reads = &broken.first()?.rule.inputs;
        let is_read = |own: &&Stand| reads.contains(&self.levers[own.lever].name);
        let fewer: Row = row.iter().filter(is_read).copied().collect();
        (fewer.len() > 1 && fewer.len() < row.len()).then_some(fewer)
    }

    fn builds(&self) -> usize {
        self.built.len() - self.ruled_out
    }

    /// Builds a row, unless it was built before or a rule does not allow it. Gives nothing when no build is left
    fn result(&mut self, row: &Row) -> Option<Built> {
        if let Some(known) = self.places.get(row) {
            return Some(*known);
        }
        let most_ruled = self.most.saturating_mul(RULED_FOR_EACH_BUILD);
        if self.builds() >= self.most || self.ruled_out >= most_ruled {
            return None;
        }
        let moved = row
            .iter()
            .map(|own| {
                let lever = &self.levers[own.lever];
                (lever.name.clone(), lever.ends[own.end].value.clone())
            })
            .collect();
        let result = (self.build)(moved);
        self.warnings.add(&result);
        if matches!(result.outcome, Outcome::Holds) {
            for pair in pairs_in(row) {
                self.left.remove(&pair);
            }
        }
        self.ruled_out += usize::from(result.is_ruled_out());
        let built = self.built.len();
        self.places.insert(row.clone(), built);
        self.built.push((row.clone(), result));
        Some(built)
    }

    /// A pair that goes wrong is settled. Of a longer row nobody knows which pair it was
    fn settle(&mut self, built: Built) {
        let (row, result) = &self.built[built];
        if let [a, b] = row[..]
            && self.left.remove(&[a, b])
        {
            self.pairs_ruled_out += usize::from(result.is_ruled_out());
        }
    }

    /// The next row that says something about a pair, with as many other open pairs as it can take
    fn next_row(&self) -> Option<Row> {
        let open = self.pairs.iter().filter(|pair| self.left.contains(*pair));
        let rows = open.map(|pair| {
            let is_refused = pair.iter().any(|own| self.end(*own).refusal.is_some());
            // an end that is refused alone would mostly spoil the row for all others
            if is_refused {
                pair.to_vec()
            } else {
                self.filled(pair.to_vec())
            }
        });
        let mut rows = rows.filter(|row| !self.places.contains_key(row));
        rows.next()
    }

    /// A row with the ends of more sizes, where each brings pairs that are open and completes nothing that is known to go wrong
    fn filled(&self, mut row: Row) -> Row {
        for lever in 0..self.levers.len() {
            if row.iter().any(|own| own.lever == lever) {
                continue;
            }
            let mut best: Option<(usize, Row)> = None;
            for (end, own) in self.levers[lever].ends.iter().enumerate() {
                if own.refusal.is_some() {
                    continue;
                }
                let mut next = row.clone();
                let at = next.partition_point(|own| own.lever < lever);
                next.insert(at, Stand { lever, end });
                if self
                    .bad
                    .iter()
                    .any(|own| is_part(&self.built[*own].0, &next))
                {
                    continue;
                }
                let news = pairs_in(&next)
                    .filter(|pair| pair.iter().any(|own| own.lever == lever))
                    .filter(|pair| self.left.contains(pair))
                    .count();
                if news > best.as_ref().map_or(0, |(most, _)| *most) {
                    best = Some((news, next));
                }
            }
            if let Some((_, next)) = best {
                row = next;
            }
        }
        row
    }

    /// All sizes with an order at their smallest value, or all at their largest
    fn all_at(&self, side: Side) -> Row {
        let levers = self.levers.iter().enumerate();
        let stands = levers.filter_map(|(lever, own)| {
            let end = own.ends.iter().position(|own| own.side == Some(side))?;
            Some(Stand { lever, end })
        });
        stands.collect()
    }

    fn end(&self, own: Stand) -> &LeverEnd {
        &self.levers[own.lever].ends[own.end]
    }

    /// Whether one of the ends is refused alone with the same words. The numbers in them may change with every size
    ///
    /// Those in a rule never do, so two rules with other numbers are two
    fn has_said(&self, row: &Row, why: &str, is_rule: bool) -> bool {
        row.iter().any(|own| {
            let alone = self.end(*own).refusal.as_deref();
            alone.is_some_and(|alone| {
                alone == why || !is_rule && without_numbers(alone) == without_numbers(why)
            })
        })
    }

    /// The warnings that no line has yet
    fn news(&self, result: &EndBuild) -> Vec<Found> {
        let is_known = |own: &&Found| self.known.iter().any(|known| is_same_warning(known, own));
        let all = result.warned().iter();
        all.filter(|own| !is_known(own)).cloned().collect()
    }
}

/// Whether all ends of one row are in the other
fn is_part(row: &Row, whole: &Row) -> bool {
    row.iter().all(|own| whole.contains(own))
}

fn pairs_in(row: &Row) -> impl Iterator<Item = [Stand; 2]> {
    let pairs = |(at, own): (usize, &Stand)| {
        let own = *own;
        row[at + 1..].iter().map(move |other| [own, *other])
    };
    row.iter().enumerate().flat_map(pairs)
}
