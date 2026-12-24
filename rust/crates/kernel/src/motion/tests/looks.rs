//! Whether the search for a contact and for the smallest gap is the one that has been proven
//!
//! `proofs/geometry/clearance/verus/decide.rs` and `nearest.rs` prove what an answer means, for a
//! copy of the loops. Here the copies ask the same parts as the search does, and have to give the
//! same answer after the same number of looks

use std::cell::Cell;

use super::super::leg::{Frame, Leg, Link};
use super::super::ring::Turning;
use super::super::search::{self, Goal, NO_TOUCH, Search, TOUCH};
use super::*;
use crate::primitive::cone;
use crate::slide::touch::Touch;
use crate::vector::V3;

#[expect(
    unused_variables,
    clippy::ptr_arg,
    clippy::too_many_arguments,
    clippy::manual_while_let_some,
    clippy::needless_else,
    reason = "the proofs need them like this"
)]
#[path = "../../../../../proofs/geometry/clearance/verus/decide.rs"]
mod decide;

#[expect(
    unused_variables,
    clippy::ptr_arg,
    clippy::too_many_arguments,
    clippy::manual_while_let_some,
    clippy::needless_else,
    reason = "the proofs need them like this"
)]
#[path = "../../../../../proofs/geometry/clearance/verus/nearest.rs"]
mod nearest;

/// The constant of `search.rs`
const INSTANT: f64 = 1e-7;

/// Two parts for the models, which count their looks here
struct Asked<'a> {
    search: &'a Search<'a>,
    turning: Option<Turning>,
    looks: Cell<u64>,
}

impl<'a> Asked<'a> {
    fn new(search: &'a Search<'a>) -> Self {
        let start = search.leg.frame(0.0, 0.0).map;
        let turning = search.leg.axle();
        let turning = turning.map(|a| Turning::new([search.first, search.second], start, a));
        Self {
            search,
            turning,
            looks: Cell::new(0),
        }
    }

    fn frame(&self, middle: f64, half: f64) -> Frame<'a> {
        self.search.leg.frame(middle, half)
    }

    /// Asked once for each look
    fn keeps(&self, pair: search::Pair, gap: f64) -> bool {
        self.looks.set(self.looks.get() + 1);
        self.turning.as_ref().is_some_and(|t| match pair {
            search::Pair::Nodes { a, b } => t.nodes_keep(a, b, gap),
            search::Pair::Facets { a, b } => t.facets_keep(a, b, gap),
        })
    }

    /// What takes the place of two nodes, and whether they are left for a shorter time
    fn opened(&self, f: &Frame<'_>, ab: [u32; 2], enough: f64) -> (Vec<search::Pair>, bool) {
        let whole = self.search.first.tree.nodes[0].bounds;
        let most_bend = f.bend(whole.center(), whole.size().len() / 2.0);
        let (mut pairs, mut left) = (Vec::new(), Vec::new());
        self.search
            .look_into(f, ab, most_bend, enough, &mut pairs, &mut left);
        (pairs, !left.is_empty())
    }

    fn gap(&self, f: &Frame<'_>, [a, b]: [u32; 2], enough: f64) -> Option<f64> {
        let here = self.search.facet(f, a);
        self.search.unclear(f, &here, b, enough).map(|t| t.gap)
    }

    fn stays(&self, f: &Frame<'_>, [a, b]: [u32; 2], enough: f64) -> bool {
        let here = self.search.facet(f, a);
        let q = self.search.second.triangles[b as usize];
        let t = Touch::of(here.corners, q);
        let apart = f.apart(here.corners, q, [t.on_a, t.on_b], t.gap, here.bend);
        let is_open = apart <= enough;
        !is_open
    }
}

fn halves(middle: f64, half: f64) -> [f64; 3] {
    let [late, early] = search::Stretch::halves(middle, half, Vec::new());
    assert_eq!(late.half, early.half);
    [late.middle, early.middle, late.half]
}

/// What both models ask in the same words, with their own types
macro_rules! common_answers {
    ($model:ident) => {
        fn is_most(&self, a: $model::Num, b: $model::Num) -> bool {
            a.v <= b.v
        }

        fn halves(
            &self,
            middle: $model::Num,
            half: $model::Num,
        ) -> ($model::Num, $model::Num, $model::Num) {
            let [late, early, half] = halves(middle.v, half.v).map(|v| $model::Num { v });
            (late, early, half)
        }

        fn is_kept(&self, p: $model::Pair, of_use: $model::Num) -> bool {
            let pair = match p {
                $model::Pair::Nodes { a, b } => search::Pair::Nodes { a, b },
                $model::Pair::Facets { a, b } => search::Pair::Facets { a, b },
            };
            self.keeps(pair, of_use.v)
        }

        fn look_into(
            &self,
            middle: $model::Num,
            half: $model::Num,
            p: $model::Pair,
            enough: $model::Num,
        ) -> $model::Look {
            let $model::Pair::Nodes { a, b } = p else {
                panic!("triangles where nodes belong")
            };
            let (pairs, is_later) = self.opened(&self.frame(middle.v, half.v), [a, b], enough.v);
            if is_later {
                assert!(pairs.is_empty());
                return $model::Look::Later;
            }
            if pairs.is_empty() {
                return $model::Look::Away;
            }
            let of_model = |p| match p {
                search::Pair::Nodes { a, b } => $model::Pair::Nodes { a, b },
                search::Pair::Facets { a, b } => $model::Pair::Facets { a, b },
            };
            $model::Look::Into(pairs.into_iter().map(of_model).collect())
        }

        fn unclear(
            &self,
            middle: $model::Num,
            half: $model::Num,
            p: $model::Pair,
            enough: $model::Num,
        ) -> $model::Close {
            let $model::Pair::Facets { a, b } = p else {
                panic!("nodes where triangles belong")
            };
            match self.gap(&self.frame(middle.v, half.v), [a, b], enough.v) {
                Some(v) => $model::Close::At($model::Num { v }),
                None => $model::Close::Away,
            }
        }

        fn stays_apart(
            &self,
            middle: $model::Num,
            half: $model::Num,
            p: $model::Pair,
            enough: $model::Num,
        ) -> bool {
            let $model::Pair::Facets { a, b } = p else {
                panic!("nodes where triangles belong")
            };
            self.stays(&self.frame(middle.v, half.v), [a, b], enough.v)
        }
    };
}

impl decide::Parts for Asked<'_> {
    fn is_at_least(&self, middle: decide::Num, half: decide::Num, until: decide::Num) -> bool {
        middle.v - half.v >= until.v
    }

    common_answers!(decide);
}

impl nearest::Parts for Asked<'_> {
    fn enough(
        &self,
        best: nearest::Num,
        below: nearest::Num,
        accuracy: nearest::Num,
        clear: nearest::Num,
    ) -> nearest::Num {
        let v = (best.v - accuracy.v).min(below.v).max(clear.v);
        nearest::Num { v }
    }

    fn of_use(&self, best: nearest::Num, below: nearest::Num) -> nearest::Num {
        let v = best.v.min(below.v);
        nearest::Num { v }
    }

    common_answers!(nearest);
}

/// What the model finds, as the moment of a contact or as a gap, or that its looks are used up
fn by_model(asked: &Asked<'_>, from: f64, goal: Goal, most: u64) -> Result<Option<f64>, ()> {
    asked.looks.set(0);
    let way = [f64::midpoint(from, 1.0), (1.0 - from) / 2.0];
    match goal {
        Goal::FirstContact { until, clear, meet } => {
            let num = |v| decide::Num { v };
            let first = decide::Stretch {
                middle: num(way[0]),
                half: num(way[1]),
                pairs: vec![decide::Pair::Nodes { a: 0, b: 0 }],
            };
            let [until, clear, meet, instant] = [until, clear, meet, INSTANT].map(num);
            let (from, zero) = (num(from), num(0.0));
            decide::decide(
                asked,
                vec![first],
                from,
                until,
                clear,
                meet,
                instant,
                zero,
                most,
            )
            .map(|at| at.map(|n| n.v))
            .map_err(|decide::Stop::TooMuch| ())
        }
        Goal::SmallestGap {
            best,
            below,
            accuracy,
        } => {
            let num = |v| nearest::Num { v };
            let stretch = |[middle, half]: [f64; 2]| nearest::Stretch {
                middle: num(middle),
                half: num(half),
                pairs: vec![nearest::Pair::Nodes { a: 0, b: 0 }],
            };
            let mut first = vec![stretch(way)];
            if best.min(below) == f64::INFINITY {
                first.extend((0..=8).map(|k| stretch([f64::from(k) / 8.0, 0.0])));
            }
            let [from, best, below, accuracy] = [from, best, below, accuracy].map(num);
            let [clear, touch, zero] = [NO_TOUCH, TOUCH, 0.0].map(num);
            nearest::nearest(
                asked, first, from, best, below, accuracy, clear, touch, zero, most,
            )
            .map(|gap| gap.map(|n| n.v))
            .map_err(|nearest::Stop::TooMuch| ())
        }
    }
}

fn by_code(search: &Search<'_>, from: f64, goal: Goal) -> Result<Option<f64>, ()> {
    let found = search.hunt(from, goal).map_err(|_| ())?;
    Ok(found.map(|n| match goal {
        Goal::FirstContact { .. } => n.share,
        Goal::SmallestGap { .. } => n.gap,
    }))
}

struct Dice(u64);

impl Dice {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }

    fn place(&mut self, reach: f64) -> V3 {
        let mut one = || self.next(-reach, reach);
        v3(one(), one(), one())
    }

    fn solid(&mut self) -> Solid {
        let [x, y, z] = [2.0, 2.0, 2.0].map(|low| self.next(low, 9.0));
        match self.next(0.0, 3.0) as u32 {
            0 => centered(x, y, z),
            1 => round(x / 2.0, z),
            _ => cone(x / 2.0, 0.0, z, RoundOptions::default()).unwrap(),
        }
    }

    fn link(&mut self) -> Link {
        let direction = Direction::new(self.place(1.0)).unwrap();
        let m = if self.next(0.0, 1.0) < 0.6 {
            let through = self.place(12.0);
            PartMove::Turn {
                around: Axis { through, direction },
                ratio: self.next(-200.0, 200.0),
            }
        } else {
            PartMove::Slide {
                along: direction,
                ratio: self.next(-20.0, 20.0),
            }
        };
        Link::of_move(m, 1.0, 0.0)
    }
}

#[test]
fn the_search_and_its_proven_copies_give_the_same_answers_after_the_same_looks() {
    let mut dice = Dice(0x5bd1_e995_9e37_79b9);
    // answers with and without something found, for each goal
    let mut told = [[0; 2]; 2];
    let mut turned = 0;
    for round in 0..160 {
        let there = dice.place(9.0);
        let first = dice.solid().moved(Affine::shift(there)).unwrap();
        let (first, second) = (Facets::of(&first), Facets::of(&dice.solid()));
        let links = (0..1 + round % 3).map(|_| dice.link()).collect();
        let leg = Leg::new([0.0, 1.0], links, Vec::new(), ORIGIN);
        let from = if round % 4 == 0 {
            dice.next(0.0, 0.9)
        } else {
            0.0
        };
        let clear = dice.next(0.01, 2.0);
        for goal in [
            Goal::touch(dice.next(0.2, 1.3)),
            Goal::FirstContact {
                until: 1.0,
                clear,
                meet: clear * 1.5,
            },
            Goal::SmallestGap {
                best: f64::INFINITY,
                below: f64::INFINITY,
                accuracy: 0.01,
            },
            Goal::SmallestGap {
                best: clear * 2.0,
                below: f64::INFINITY,
                accuracy: 0.05,
            },
            // the accuracy does not count for this limit
            Goal::SmallestGap {
                best: f64::INFINITY,
                below: clear,
                accuracy: 1.0,
            },
        ] {
            let search = |effort| Search {
                first: &first,
                second: &second,
                leg: &leg,
                effort,
            };
            let most = 200_000;
            let whole = search(most);
            let asked = Asked::new(&whole);
            let copy = by_model(&asked, from, goal, most);
            let looks = asked.looks.get();
            assert_eq!(by_code(&whole, from, goal), copy, "round {round}");
            let Ok(found) = copy else { continue };
            // a way that ends before it begins needs no look
            if looks == 0 {
                assert_eq!(found, None);
                continue;
            }
            turned += usize::from(asked.turning.is_some());
            let of_gap = usize::from(matches!(goal, Goal::SmallestGap { .. }));
            told[of_gap][usize::from(found.is_some())] += 1;
            // so many looks are just enough, and with one less there is no answer
            assert_eq!(by_code(&search(looks), from, goal), Ok(found));
            for few in [looks - 1, looks / 2] {
                assert_eq!(by_code(&search(few), from, goal), Err(()), "round {round}");
                assert_eq!(by_model(&asked, from, goal, few), Err(()), "round {round}");
            }
        }
    }
    let is_all_there = told.iter().flatten().all(|&n| n >= 30);
    assert!(is_all_there && turned >= 30, "{told:?} and {turned}");
}
