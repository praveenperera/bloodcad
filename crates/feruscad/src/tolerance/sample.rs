//! Combinations of tolerances to try, the same ones in every run

use std::collections::HashSet;
use std::f64::consts::TAU;

use feruscad_kernel::V3;
use feruscad_kernel::trig::sin_cos;

use super::range::Range;

/// The most combinations of only largest and smallest values that are tried
pub(super) const MOST_CORNERS: usize = 128;

/// Numbers that look random and follow from a seed alone
pub(super) struct Chance(u64);

impl Chance {
    pub(super) fn new(seed: u64) -> Self {
        Self(seed)
    }

    // splitmix64, which is short and has no weak seeds
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// A row of a list with so many, which is not empty
    fn below(&mut self, count: usize) -> usize {
        let high = (u128::from(self.next()) * count as u128) >> 64;
        usize::try_from(high).expect("it is below the count")
    }

    /// From 0 up to 1, without 1
    fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn shuffle(&mut self, rows: &mut [usize]) {
        for last in (1..rows.len()).rev() {
            rows.swap(last, self.below(last + 1));
        }
    }
}

/// The value of one tolerance in a combination
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Value {
    /// A surface moves out by this many mm
    Grow(f64),
    /// A part moves
    Shift(V3),
    /// A part turns by this many degrees
    Turn(f64),
}

/// All values that one tolerance can have
#[derive(Clone, Copy, Debug)]
pub(super) enum Choice {
    Grow(Range),
    Shift {
        along: V3,
        by: Range,
    },
    /// Anywhere in a circle, which two directions span
    Disc {
        sides: [V3; 2],
        radius: f64,
    },
    Turn {
        degrees: f64,
    },
}

impl Choice {
    /// The values at its ends, each once
    fn ends(&self) -> Vec<Value> {
        let both = |r: Range| {
            if r.low == r.high {
                vec![r.low]
            } else {
                vec![r.low, r.high]
            }
        };
        match *self {
            Self::Grow(by) => both(by).into_iter().map(Value::Grow).collect(),
            Self::Shift { along, by } => {
                let each = both(by).into_iter();
                each.map(|x| Value::Shift(along * x)).collect()
            }
            Self::Disc { sides, radius } => {
                if radius == 0.0 {
                    return vec![Value::Shift(sides[0] * 0.0)];
                }
                let ways = [sides[0], -sides[0], sides[1], -sides[1]];
                ways.map(|way| Value::Shift(way * radius)).to_vec()
            }
            Self::Turn { degrees } => {
                let each = both(Range::around_zero(degrees)).into_iter();
                each.map(Value::Turn).collect()
            }
        }
    }

    /// The value for two shares from 0 to 1. Every value comes up as often
    fn at(&self, [a, b]: [f64; 2]) -> Value {
        let between = |r: Range| r.low + (r.high - r.low) * a;
        match *self {
            Self::Grow(by) => Value::Grow(between(by)),
            Self::Shift { along, by } => Value::Shift(along * between(by)),
            Self::Disc { sides, radius } => {
                let (sine, cosine) = sin_cos(b * TAU);
                let far = radius * a.sqrt();
                Value::Shift(sides[0] * (far * cosine) + sides[1] * (far * sine))
            }
            Self::Turn { degrees } => Value::Turn(between(Range::around_zero(degrees))),
        }
    }
}

/// Combinations of only ends. All of them where that is few, and else those that `closing` and its
/// opposite pick, with others by chance
///
/// `closing` says how much a value takes from the length that is measured, as far as a guess can tell
pub(super) fn corners(
    choices: &[Choice],
    closing: impl Fn(usize, Value) -> f64,
    chance: &mut Chance,
) -> Vec<Vec<Value>> {
    let ends: Vec<Vec<Value>> = choices.iter().map(Choice::ends).collect();
    let picked = |rows: &[usize]| -> Vec<Value> {
        ends.iter().zip(rows).map(|(own, &row)| own[row]).collect()
    };
    let count = ends
        .iter()
        .try_fold(1_usize, |all, own| all.checked_mul(own.len()))
        .filter(|&count| count <= MOST_CORNERS);
    if let Some(count) = count {
        let all = (0..count).map(|mut left| {
            let rows: Vec<usize> = ends
                .iter()
                .map(|own| {
                    let row = left % own.len();
                    left /= own.len();
                    row
                })
                .collect();
            picked(&rows)
        });
        return all.collect();
    }
    let guessed = |sign: f64| -> Vec<usize> {
        let best = |(own, values): (usize, &Vec<Value>)| {
            let worth = |row: usize| sign * closing(own, values[row]);
            (0..values.len())
                .max_by(|&a, &b| worth(a).total_cmp(&worth(b)))
                .unwrap_or(0)
        };
        ends.iter().enumerate().map(best).collect()
    };
    let mut seen = HashSet::new();
    let mut found = Vec::with_capacity(MOST_CORNERS);
    let mut add = |rows: Vec<usize>| {
        if seen.insert(rows.clone()) {
            found.push(picked(&rows));
        }
    };
    add(guessed(1.0));
    add(guessed(-1.0));
    // some come up twice, and there are always more than enough
    for _ in 2..MOST_CORNERS {
        add(ends.iter().map(|own| chance.below(own.len())).collect());
    }
    found
}

/// Combinations in between, by a Latin hypercube: each tolerance has every part of its range once
pub(super) fn between(choices: &[Choice], count: usize, chance: &mut Chance) -> Vec<Vec<Value>> {
    let mut found = vec![Vec::with_capacity(choices.len()); count];
    for choice in choices {
        let mut shares = || -> Vec<f64> {
            let mut rows: Vec<usize> = (0..count).collect();
            chance.shuffle(&mut rows);
            rows.into_iter()
                .map(|row| (row as f64 + chance.share()) / count as f64)
                .collect()
        };
        let (a, b) = (shares(), shares());
        for (own, pair) in found.iter_mut().zip(a.into_iter().zip(b)) {
            own.push(choice.at(pair.into()));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grown(low: f64, high: f64) -> Choice {
        Choice::Grow(Range::new(low, high))
    }

    #[test]
    fn a_few_tolerances_give_every_corner_once() {
        let choices = [
            grown(-1.0, 1.0),
            grown(0.0, 2.0),
            Choice::Turn { degrees: 0.0 },
        ];
        let found = corners(&choices, |_, _| 0.0, &mut Chance::new(1));
        assert_eq!(found.len(), 4);
        for a in [-1.0, 1.0] {
            for b in [0.0, 2.0] {
                let wanted = [Value::Grow(a), Value::Grow(b), Value::Turn(0.0)];
                assert!(found.contains(&wanted.to_vec()), "{a} {b}");
            }
        }
    }

    #[test]
    fn many_tolerances_still_try_the_corner_that_closes_most() {
        let choices = [grown(-1.0, 1.0); 20];
        let closing = |_: usize, value: Value| match value {
            Value::Grow(by) => by,
            Value::Shift(_) | Value::Turn(_) => 0.0,
        };
        let found = corners(&choices, closing, &mut Chance::new(1));
        assert!((100..=MOST_CORNERS).contains(&found.len()));
        assert_eq!(found[0], vec![Value::Grow(1.0); 20]);
        assert_eq!(found[1], vec![Value::Grow(-1.0); 20]);
    }

    #[test]
    fn a_hypercube_has_each_part_of_a_range_once_and_follows_from_its_seed() {
        let choices = [grown(0.0, 10.0), grown(0.0, 10.0)];
        let found = between(&choices, 10, &mut Chance::new(7));
        for place in 0..2 {
            let mut parts: Vec<usize> = found
                .iter()
                .map(|own| match own[place] {
                    Value::Grow(by) => by as usize,
                    Value::Shift(_) | Value::Turn(_) => panic!("only sizes were asked for"),
                })
                .collect();
            parts.sort_unstable();
            assert_eq!(parts, (0..10).collect::<Vec<_>>());
        }
        assert_eq!(found, between(&choices, 10, &mut Chance::new(7)));
        assert_ne!(found, between(&choices, 10, &mut Chance::new(8)));
    }
}
