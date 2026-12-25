//! Ways that begin and end along two straight lines, with a thickness that has one least place

use crate::point::{Bounds, Point};

use super::Way;
use super::further::NOTHING;

/// How far beside its border a place may lie by rounding, in mm
pub(super) const BESIDE: f64 = 1e-6;

/// How often a stretch is halved to find where a shadow ends on it
const HALVES: usize = 48;

/// Why a stretch of ways ends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    /// An edge or a face does
    Side,
    /// One of the faces beside a dent goes on from here. Ways that begin at that face are looked at with it
    Dent,
    /// The box that a fact is about
    Box,
}

/// Some of the ways of a line, by their shares of it
#[derive(Clone, Copy, Debug)]
pub(super) struct Stretch {
    pub low: f64,
    pub high: f64,
    pub ends: [End; 2],
}

impl Stretch {
    pub(super) const WHOLE: Self = Self {
        low: 0.0,
        high: 1.0,
        ends: [End::Side; 2],
    };

    /// The part where a value is not below zero that is `first` at one end of the line and `last` at the other one
    pub(super) fn above_zero(mut self, first: f64, last: f64, end: End) -> Self {
        if first < 0.0 && last < 0.0 {
            self.high = f64::NEG_INFINITY;
        } else if first < 0.0 || last < 0.0 {
            let at = first / (first - last);
            if first < 0.0 && at > self.low {
                (self.low, self.ends[0]) = (at, end);
            } else if last < 0.0 && at < self.high {
                (self.high, self.ends[1]) = (at, end);
            }
        }
        self
    }
}

/// Ways from places on one line to places on another one
#[derive(Clone, Copy, Debug)]
pub(super) struct Line {
    from: [Point; 2],
    to: [Point; 2],
    /// How far it is from the first way to the last one, in mm
    long: f64,
}

/// The shortest way of a stretch
#[derive(Clone, Copy, Debug)]
pub(super) struct Shortest {
    /// Exactly how thick the wall is
    pub thick: f64,
    /// The way at the exact shortest share
    pub exact: Way,
    /// The exact shortest share on the stretch
    pub exact_share: f64,
    /// The way there, or right beside it
    pub way: Way,
    pub share: f64,
    /// How much thinner it gets here for each mm along
    pub fall: f64,
    /// The end that it is at, or nothing when it is thicker on both sides
    pub end: Option<(usize, End)>,
}

impl Line {
    pub(super) fn new(from: [Point; 2], to: [Point; 2], long: f64) -> Self {
        Self { from, to, long }
    }

    /// Whether a stretch is there by rounding alone, as where a line ends at the corner of a face that it does not run over
    pub(super) fn is_short(&self, s: &Stretch) -> bool {
        let long = (s.high - s.low) * self.long;
        long.is_nan() || long <= 4.0 * BESIDE
    }

    /// The first way and the last one
    pub(super) fn ways(&self) -> [Point; 2] {
        [self.to[0] - self.from[0], self.to[1] - self.from[1]]
    }

    pub(super) fn at(&self, share: f64) -> Way {
        let on = |[a, b]: [Point; 2]| a.along(b - a, share);
        let (from, to) = (on(self.from), on(self.to));
        Way {
            from,
            to,
            thick: (to - from).len(),
        }
    }

    /// Those that begin in a box, and those that end in one
    pub(super) fn within(&self, all: Stretch, b: &Bounds) -> [Stretch; 2] {
        [self.from, self.to].map(|[first, last]| {
            (0..3).fold(all, |all, k| {
                let (x, y) = (first.part(k), last.part(k));
                let (low, high) = (b.low.part(k), b.high.part(k));
                all.above_zero(x - low, y - low, End::Box)
                    .above_zero(high - x, high - y, End::Box)
            })
        })
    }

    pub(super) fn shortest(&self, s: &Stretch, aside: f64) -> Shortest {
        let first = self.to[0] - self.from[0];
        let change = (self.to[1] - self.from[1]) - first;
        let middle = (s.low + s.high) / 2.0;
        let size = change.len();
        // both lines run beside each other, so any way will do
        if size <= NOTHING / 100.0 {
            let way = self.at(middle);
            return Shortest {
                thick: way.thick,
                exact: way,
                exact_share: middle,
                way,
                share: middle,
                fall: 0.0,
                end: None,
            };
        }
        let best = -first.dot(change) / (size * size);
        let (share, end) = if best <= s.low {
            (s.low, Some((0, s.ends[0])))
        } else if best >= s.high {
            (s.high, Some((1, s.ends[1])))
        } else {
            (best, None)
        };
        let exact = self.at(share);
        let fall = if exact.thick <= NOTHING {
            // the way has no length where the lines meet, and then its length changes as fast as they part
            size / self.long
        } else if end.is_some() {
            (exact.to - exact.from).dot(change).abs() / (exact.thick * self.long)
        } else {
            0.0
        };
        let near = if end.is_some() {
            share + (middle - share) * aside
        } else {
            share
        };
        Shortest {
            thick: exact.thick,
            exact,
            exact_share: share,
            way: self.at(near),
            share: near,
            fall,
            end,
        }
    }

    /// What is left on both sides of ways that something stands in. It does so at `share`
    pub(super) fn without(
        &self,
        s: &Stretch,
        share: f64,
        stands_in: impl Fn(&Way) -> bool,
    ) -> [Stretch; 2] {
        let edge = |mut clear: f64| {
            let mut taken = share;
            if stands_in(&self.at(clear)) {
                return None;
            }
            for _ in 0..HALVES {
                let middle = (clear + taken) / 2.0;
                if stands_in(&self.at(middle)) {
                    taken = middle;
                } else {
                    clear = middle;
                }
            }
            Some(clear)
        };
        let none = f64::NEG_INFINITY;
        [
            Stretch {
                high: edge(s.low).unwrap_or(none),
                ends: [s.ends[0], End::Side],
                ..*s
            },
            Stretch {
                low: edge(s.high).unwrap_or(-none),
                ends: [End::Side, s.ends[1]],
                ..*s
            },
        ]
    }
}
