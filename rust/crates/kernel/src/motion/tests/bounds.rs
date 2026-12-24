//! Whether the bound that every proof of a movement stands on holds for the code
//!
//! `proofs/geometry/clearance/verus/bend.rs` proves it for real numbers. Here the code moves places
//! along many ways and measures how far they leave their straight line

use super::super::leg::{Leg, Link};
use super::*;
use crate::vector::V3;

struct Dice(u64);

impl Dice {
    fn next(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * ((self.0 >> 11) as f64 / (1u64 << 53) as f64)
    }

    fn place(&mut self, reach: f64) -> V3 {
        v3(
            self.next(-reach, reach),
            self.next(-reach, reach),
            self.next(-reach, reach),
        )
    }

    /// Along an axis of the space, or any other way
    fn way(&mut self) -> Direction {
        if self.next(0.0, 1.0) < 0.4 {
            return [Direction::X, Direction::Y, Direction::Z][self.next(0.0, 3.0) as usize];
        }
        loop {
            if let Ok(way) = Direction::new(self.place(1.0)) {
                return way;
            }
        }
    }

    fn link(&mut self) -> Link {
        let along = self.way();
        let m = if self.next(0.0, 1.0) < 0.7 {
            let far = bloodcad_trig::pow(10.0, self.next(0.0, 5.0));
            PartMove::Turn {
                around: Axis {
                    through: self.place(far),
                    direction: along,
                },
                ratio: self.next(-400.0, 400.0),
            }
        } else {
            PartMove::Slide {
                along,
                ratio: self.next(-100.0, 100.0),
            }
        };
        Link::of_move(m, 1.0, 0.0)
    }

    fn links(&mut self) -> Vec<Link> {
        (0..self.next(0.0, 4.0) as usize)
            .map(|_| self.link())
            .collect()
    }
}

/// How much of the bound the way of a place takes up, and how far the place is from what rounding
/// allows beyond it. The second one is above zero for a place that leaves its line too far
fn strays(leg: &Leg, share: f64, half: f64, p: V3, around: f64, beside: V3) -> (f64, f64) {
    let f = leg.frame(share, half);
    let bend = f.bend(p, around);
    let q = p + beside;
    let from = f.map.point(q);
    let speed = f.spin.cross(from) + f.drift;
    let (mut used, mut over) = (0.0f64, f64::NEG_INFINITY);
    for k in -8..=8 {
        let t = half * f64::from(k) / 8.0;
        let there = leg.frame(share + t, 0.0).map.point(q);
        let off = (there - from - speed * t).len();
        // a turn around a far axis rounds places to the size of that distance
        let grain = 1e-13 * (from.len() + there.len() + speed.len() * half + 1e6);
        used = used.max(if bend > grain { off / bend } else { 0.0 });
        over = over.max(off - bend - grain);
    }
    (used, over)
}

#[test]
fn no_place_leaves_its_line_by_more_than_the_bend() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let (mut most, mut count) = (0.0f64, 0);
    for _ in 0..20_000 {
        let (first, second) = (dice.links(), dice.links());
        let leg = Leg::new([0.0, 1.0], first, second, ORIGIN);
        if !leg.moves() {
            continue;
        }
        let half = 0.5 * bloodcad_trig::pow(10.0, dice.next(-4.0, 0.0));
        let share = dice.next(half, 1.0 - half);
        let around = dice.next(0.0, 20.0);
        let beside = dice.place(1.0);
        let beside = beside * (dice.next(0.0, around) / beside.len().max(1.0));
        let (used, over) = strays(&leg, share, half, dice.place(50.0), around, beside);
        assert!(
            over <= 0.0,
            "a place strays by {over} too much, half {half}"
        );
        most = most.max(used);
        count += 1;
    }
    // the bound is no empty promise: some ways nearly take all of it
    assert!(
        count > 15_000 && most > 0.9 && most <= 1.0 + 1e-6,
        "{count} ways, {most}"
    );
}

/// The two sums of `bend` as the model has them
fn sums(sizes: &[[f64; 3]], around: f64, half: f64) -> [f64; 2] {
    sizes
        .iter()
        .fold([0.0, 0.0], |[speed, turn], &[rate, fast, slide]| {
            if rate > 0.0 {
                let next = speed + slide + fast + rate * (around + speed * half);
                [next, turn + rate * (next + speed)]
            } else {
                [speed + slide, turn]
            }
        })
}

#[test]
fn the_model_for_verus_has_the_same_bend() {
    let mut dice = Dice(0x5851_f42d_4c95_7f2d);
    for _ in 0..5_000 {
        let moves: Vec<PartMove> = (0..4)
            .map(|_| {
                let direction = dice.way();
                if dice.next(0.0, 1.0) < 0.6 {
                    let around = Axis {
                        through: dice.place(100.0),
                        direction,
                    };
                    PartMove::Turn {
                        around,
                        ratio: dice.next(-90.0, 90.0),
                    }
                } else {
                    PartMove::Slide {
                        along: direction,
                        ratio: dice.next(-9.0, 9.0),
                    }
                }
            })
            .collect();
        let (share, half) = (dice.next(0.0, 1.0), dice.next(1e-6, 0.5));
        let (p, around) = (dice.place(30.0), dice.next(0.0, 9.0));
        // the sizes of each link, measured without the code of the leg
        let mut map = Affine::IDENTITY;
        let sizes: Vec<[f64; 3]> = moves
            .iter()
            .map(|&m| {
                let at = map.point(p);
                map = map.then(m.at(share));
                match m {
                    PartMove::Turn { around, ratio } => {
                        let rate = ratio.to_radians().abs();
                        let off = at - around.through;
                        let axis = around.direction.vector();
                        let out = off - axis * off.dot(axis);
                        [rate, rate * out.len(), 0.0]
                    }
                    PartMove::Slide { ratio, .. } => [0.0, 0.0, ratio.abs()],
                }
            })
            .collect();
        let links = moves.iter().map(|&m| Link::of_move(m, 1.0, 0.0)).collect();
        let leg = Leg::new([0.0, 1.0], links, Vec::new(), ORIGIN);
        let [_, turn] = sums(&sizes, around, half);
        let (model, code) = (
            turn * half * half / 2.0,
            leg.frame(share, half).bend(p, around),
        );
        assert!((model - code).abs() <= 1e-9 * model, "{model} and {code}");
    }
}
