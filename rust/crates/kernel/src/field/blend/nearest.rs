//! For every place near a seam the nearest one where the ball fits

use super::seam::{SeamGrid, SeamRun, SeamSide};
use crate::error::ShapeError;
use crate::threads::map_all;

/// The number of the nearest place where a ball fits, if there is one
///
/// Seams have up to 134 million places, so this takes four bytes instead of eight
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BallPlace(u32);

impl BallPlace {
    const NONE: Self = Self(u32::MAX);

    pub(crate) fn new(number: usize) -> Self {
        // there are at most `MOST_SAMPLES` of them
        Self(number as u32)
    }

    pub(crate) fn get(self) -> Option<usize> {
        (self != Self::NONE).then_some(self.0 as usize)
    }
}

/// The nearest ball found so far
#[derive(Clone, Copy, Debug)]
pub(crate) struct Nearest {
    /// The square of the distance in cells, or the largest number for none
    far2: u32,
    pub(crate) ball: BallPlace,
}

impl Nearest {
    pub(crate) const NONE: Self = Self {
        far2: u32::MAX,
        ball: BallPlace::NONE,
    };

    /// The ball of a place, seen from a place this many cells away
    pub(crate) fn seen(ball: BallPlace, cells: usize) -> Self {
        Self {
            far2: (cells * cells) as u32,
            ball,
        }
    }

    fn take(&mut self, other: Self) {
        if other.far2 < self.far2 {
            *self = other;
        }
    }

    /// Takes over the ball of a place this many cells away in another direction, if it is nearer
    #[inline]
    pub(crate) fn take_from(&mut self, there: Self, cells: usize) {
        if there.ball != BallPlace::NONE {
            self.take(Self {
                far2: there.far2 + (cells * cells) as u32,
                ball: there.ball,
            });
        }
    }
}

impl SeamGrid {
    /// The nearest place where a ball of `radius` fits, for every place. Only those within `most`
    /// cells along each direction count, and none on the rim of the grid
    pub(super) fn nearest_ball(
        &self,
        [to_p, to_q]: [&SeamSide; 2],
        radius: f64,
        most: usize,
    ) -> Result<Vec<BallPlace>, ShapeError> {
        let [across, deep, high] = self.grid.count;
        let fits = |run: SeamRun, x: usize| {
            let is_rim = run.y == 0
                || run.z == 0
                || run.y + 1 == deep
                || run.z + 1 == high
                || x == 0
                || x + 1 == across;
            let i = run.numbers().start + x - run.places().start;
            (!is_rim && f64::from(to_p.values[i].min(to_q.values[i])) >= radius)
                .then(|| BallPlace::new(i))
        };
        // squared distances add up from one part for each direction. Along a row, that is the last
        // ball before a place or the next one after it
        let rows: Vec<usize> = (0..deep * high).collect();
        let along = map_all(&rows, |&row| {
            let places = || {
                self.runs_in(row)
                    .iter()
                    .flat_map(|&run| run.places().map(move |x| (run, x)))
            };
            let mut out = Vec::new();
            let mut last = None;
            for (run, x) in places() {
                last = fits(run, x).map(|ball| (x, ball)).or(last);
                out.push(match last {
                    Some((from, ball)) if x - from <= most => Nearest::seen(ball, x - from),
                    _ => Nearest::NONE,
                });
            }
            let mut next = None;
            for (best, (run, x)) in out.iter_mut().rev().zip(places().rev()) {
                next = fits(run, x).map(|ball| (x, ball)).or(next);
                if let Some((from, ball)) = next
                    && from - x <= most
                {
                    best.take(Nearest::seen(ball, from - x));
                }
            }
            out
        })?;
        let mut found = along.concat();
        // then over the rows beside each one, and over the layers above and below
        for (step, size) in [(1, deep), (deep, high)] {
            found = self.each_run(|run| {
                let mut out = found[run.numbers()].to_vec();
                let row = self.row(run.y, run.z);
                let place = row / step % size;
                for k in 1..=most {
                    if place >= k {
                        self.take_nearer(run, row - k * step, k, &found, &mut out);
                    }
                    if place + k < size {
                        self.take_nearer(run, row + k * step, k, &found, &mut out);
                    }
                }
                out
            })?;
        }
        Ok(found.into_iter().map(|n| n.ball).collect())
    }

    /// Takes over the balls of another row, `away` cells from this one, where they are nearer
    fn take_nearer(
        &self,
        run: SeamRun,
        row: usize,
        away: usize,
        found: &[Nearest],
        best: &mut [Nearest],
    ) {
        let own = run.places();
        for other in self.runs_in(row) {
            let there = other.places();
            let shared = own.start.max(there.start)..own.end.min(there.end);
            if shared.is_empty() {
                continue;
            }
            let from = other.numbers().start + shared.start - there.start;
            let theirs = &found[from..from + shared.len()];
            for (best, &seen) in best[shared.start - own.start..].iter_mut().zip(theirs) {
                best.take_from(seen, away);
            }
        }
    }
}
