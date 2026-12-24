//! An arm that turns over a floor with thin posts

use std::f64::consts::{PI, TAU};

use bloodcad_kernel::trig::{acos, atan2, hypot};
use bloodcad_kernel::{Affine, Axis, MotionError, PartMove, Play, V2, play_of, v2, v3};

use super::{Bar, Holds, SURE, Stop, judge_play, play_text, way, whole};
use crate::dice::Dice;
use crate::mechanisms::MechanismVerdict;

/// How far something may be off at the place where both meet, in mm. A stop is as deep as this
const OFF: f64 = 0.02;

pub(in super::super) struct ArmCase {
    arm: Vec<Bar>,
    floor: Vec<Bar>,
    place: Affine,
    ratio: f64,
}

impl ArmCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let from = d.between(0.0, 5.0);
        let to = from + d.tiny(0.5, 2.2);
        let is_thin = d.one_in(2);
        let (thin, thick) = (d.tiny(-1.6, 0.0) / 2.0, d.between(0.2, 3.0));
        let half = if is_thin { thin } else { thick };
        let is_lifted = d.one_in(4);
        let lift = d.between(0.05, 2.0);
        let z = if is_lifted { lift } else { 0.0 };
        let h = d.between(1.0, 6.0);
        let mut arm = vec![Bar::new(v3(from, -half, z), v3(to, half, z + h))];
        for _ in 0..d.pick(3) {
            let at = d.between(from, to - 1.0);
            let long = d.between(0.1, 1.0);
            let half = d.tiny(-1.6, 0.5) / 2.0;
            let top = z + h + d.between(0.5, 3.0);
            arm.push(Bar::new(
                v3(at, -half, z + h - 0.5),
                v3(at + long, half, top),
            ));
        }
        let wide = to + 15.0;
        let mut floor = vec![Bar::new(v3(-wide, -wide, -3.0), v3(wide, wide, 0.0))];
        for _ in 0..=d.pick(4) {
            let at = d.between(from, to + 1.0);
            let long = d.tiny(-1.6, 1.0);
            let half = d.tiny(-1.6, 0.3) / 2.0;
            let degrees = d.between(5.0, 355.0);
            let (low, high) = d.upright(h);
            floor.push(Bar {
                low: v3(at, -half, low),
                high: v3(at + long, half, high),
                degrees,
            });
        }
        let place = d.place(50.0);
        let ratio = d.sign() * d.tiny(-2.0, 2.0);
        Self {
            arm,
            floor,
            place,
            ratio,
        }
    }

    fn run(&self) -> Result<Play, MotionError> {
        let arm = whole(&self.arm, self.place)?;
        let floor = whole(&self.floor, self.place)?;
        let around = Axis {
            through: self.place.point(v3(0.0, 0.0, 0.0)),
            direction: way(self.place, v3(0.0, 0.0, 1.0)),
        };
        let ratio = self.ratio;
        play_of(&arm, &[("floor", &floor)], PartMove::Turn { around, ratio })
    }

    /// None when something is met at the start already
    fn stops(&self) -> Option<Vec<Stop>> {
        let mut out = Vec::new();
        for a in &self.arm {
            for post in &self.floor[1..] {
                let high = Holds::by(a.shared_height(*post));
                if high == Holds::No {
                    continue;
                }
                let turned = |by: f64| {
                    let thin = (a.high.y + by).max(0.1 * a.high.y);
                    Outline::of([a.low.x - by, a.high.x + by], thin, 0.0)
                };
                let half = post.high.y;
                let still = Outline::of([post.low.x, post.high.x], half, post.degrees);
                let first = turned(OFF).first_contact(&still, self.ratio);
                if first == Contact::At(0.0) {
                    return None;
                }
                let Contact::At(from) = first else { continue };
                // a smaller arm meets it a little later, or passes it by
                let (to, holds) = match turned(-SURE).first_contact(&still, self.ratio) {
                    Contact::At(to) => (to, high),
                    Contact::Never => (360.0, Holds::Either),
                };
                let slack = OFF / post.low.x.max(0.1) * 180.0 / PI;
                out.push(Stop {
                    from: from - slack,
                    to: to + slack,
                    holds,
                });
            }
        }
        Some(out)
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        match self.stops() {
            Some(stops) => judge_play(self.run(), &stops, 360.0),
            None => MechanismVerdict {
                refused: Some("they share a place at the start".into()),
                ..MechanismVerdict::default()
            },
        }
    }

    pub(in super::super) fn digest(&self) -> String {
        play_text(&self.run())
    }
}

/// When two outlines meet, after so many degrees
#[derive(Clone, Copy, Debug, PartialEq)]
enum Contact {
    At(f64),
    Never,
}

/// The four corners of a bar from above, around to the left
#[derive(Clone, Copy)]
struct Outline([V2; 4]);

impl Outline {
    fn of([low, high]: [f64; 2], half: f64, degrees: f64) -> Self {
        let turn = bloodcad_kernel::Affine2::turn(degrees);
        let corners = [
            v2(low, -half),
            v2(high, -half),
            v2(high, half),
            v2(low, half),
        ];
        Self(corners.map(|p| turn.point(p)))
    }

    fn sides(&self) -> impl Iterator<Item = [V2; 2]> {
        let c = self.0;
        (0..4).map(move |i| [c[i], c[(i + 1) % 4]])
    }

    /// How deep the two are in each other along the best of their sides, below zero when apart
    fn depth(&self, other: &Self) -> f64 {
        let normals = self.sides().chain(other.sides()).map(|[a, b]| {
            let along = b - a;
            v2(along.y, -along.x) * (1.0 / along.len())
        });
        let ends = |o: &Self, n: V2| {
            let all = o.0.map(|p| p.dot(n));
            let low = all.iter().copied().fold(f64::INFINITY, f64::min);
            (low, all.iter().copied().fold(f64::NEG_INFINITY, f64::max))
        };
        normals
            .map(|n| {
                let ((a, b), (c, d)) = (ends(self, n), ends(other, n));
                b.min(d) - a.max(c)
            })
            .fold(f64::INFINITY, f64::min)
    }

    /// When it meets the other one while it turns around the origin, to the left for a ratio above
    /// zero. Two outlines meet first where a corner of one reaches a side of the other
    fn first_contact(&self, other: &Self, ratio: f64) -> Contact {
        if self.depth(other) > 0.0 {
            return Contact::At(0.0);
        }
        let own = corners_on(self, other).map(|turn| turn * ratio.signum());
        // seen from the arm, the other one turns the other way
        let others = corners_on(other, self).map(|turn| -turn * ratio.signum());
        let first = own
            .chain(others)
            .map(|turn| turn.rem_euclid(TAU))
            .fold(f64::INFINITY, f64::min);
        if first.is_finite() {
            Contact::At(first * 180.0 / PI)
        } else {
            Contact::Never
        }
    }
}

/// The turns to the left that bring a corner of the first outline onto a side of the second
fn corners_on(first: &Outline, second: &Outline) -> impl Iterator<Item = f64> {
    let corners = first.0;
    let sides: Vec<[V2; 2]> = second.sides().collect();
    corners.into_iter().flat_map(move |p| {
        let (far, angle) = (hypot(p.x, p.y), atan2(p.y, p.x));
        let on = |&[a, b]: &[V2; 2]| {
            let along = b - a;
            let n = v2(along.y, -along.x) * (1.0 / along.len());
            let away = a.dot(n);
            let toward = atan2(n.y, n.x);
            let open = if away.abs() <= far {
                Some(acos(away / far))
            } else {
                None
            };
            let ends = [a.dot(along), b.dot(along)];
            open.into_iter()
                .flat_map(move |o| [toward + o, toward - o])
                .filter_map(move |at| {
                    let (s, c) = bloodcad_kernel::trig::sin_cos(at);
                    let there = v2(c * far, s * far).dot(along);
                    (there >= ends[0] && there <= ends[1]).then_some(at - angle)
                })
        };
        sides.iter().flat_map(on).collect::<Vec<_>>()
    })
}
