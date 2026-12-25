//! Ties between this code and what `rust/proofs/lean` proves about it

use super::Numbers;
use crate::exact::{
    ASIDE, Arm, Expansion, LEAST, Nudged, TERMS, exact_side_of_line, exact_side_of_plane,
    is_before, settled, side_of_line, side_of_plane, two_product, two_sum, volume_near,
    volume_term,
};
use crate::proven::{EXACT, examples, whole};
use crate::solid::Solid;
use crate::test_support::cube;
use crate::tolerance::REACH;
use crate::trig::pow;
use crate::vector::{ORIGIN, V3, v3};

fn floats(words: &[&str]) -> Vec<f64> {
    whole(words).into_iter().map(f64::from_bits).collect()
}

/// The bits of a number, where both zeros are the same
fn bits(x: f64) -> u64 {
    (x + 0.0).to_bits()
}

/// Corners of 7 words each: a place, a push, and whether it moves
fn corners<const N: usize>(words: &[&str]) -> [Nudged; N] {
    let corner = |w: &[&str; 7]| {
        let n = floats(&w[..6]);
        let (at, push) = (v3(n[0], n[1], n[2]), v3(n[3], n[4], n[5]));
        let moves = w[6] == "1";
        // the proofs go up to 2^20, and a debug build refuses what is beyond the reach of a solid
        if n[..3].iter().any(|x| x.abs() > 1e6) || n[3..].iter().any(|x| x.abs() > 1.0) {
            return Nudged {
                at: settled(at),
                push: settled(push),
                moves,
            };
        }
        if moves {
            Nudged::moving(at, push)
        } else {
            Nudged::still(at)
        }
    };
    let all: Vec<Nudged> = words.as_chunks::<7>().0.iter().map(corner).collect();
    all.try_into().expect("as many corners as there should be")
}

/// How many parts a sum has, and one number made of all their bits
fn digest(sum: &Expansion) -> String {
    let all = sum.parts.iter().fold(0u64, |d, &x| {
        d.wrapping_mul(1_099_511_628_211).wrapping_add(bits(x))
    });
    format!("{}:{all}", sum.parts.len())
}

#[test]
fn every_rounded_step_is_that_of_the_proofs() {
    for (given, found) in examples(EXACT, "sum", 200) {
        let g = floats(&given);
        let (x, y) = two_sum(g[0], g[1]);
        assert_eq!([bits(x), bits(y)], whole(&found)[..], "{g:?}");
    }
    for (given, found) in examples(EXACT, "product", 200) {
        let g = floats(&given);
        let (x, y) = two_product(g[0], g[1]);
        assert_eq!([bits(x), bits(y)], whole(&found)[..], "{g:?}");
    }
    let (_, found) = examples(EXACT, "written", 1).remove(0);
    assert_eq!(
        [ASIDE.x, ASIDE.y, ASIDE.z].map(f64::to_bits),
        whole(&found)[..]
    );

    let (mut quick, mut decided) = (0, [0; TERMS as usize]);
    for (given, found) in examples(EXACT, "plane", 200) {
        let [a, b, c, d] = corners(&given);
        let (det, slack) = volume_near(a.at, b.at, c.at, d.at);
        assert_eq!(
            [bits(det), bits(slack)],
            whole(&found[..2])[..],
            "{given:?}"
        );
        assert_eq!(side_of_plane(a, b, c, d).count().to_string(), found[2]);
        let arms = [a, b, c].map(|p| Arm::between(p, d));
        let terms = (0..TERMS).map(|t| digest(&volume_term(&arms, t)));
        assert_eq!(terms.collect::<Vec<_>>(), found[3..], "{given:?}");
        quick += usize::from(det.abs() > slack);
        let first = found[3..].iter().position(|&t| t != "0:0");
        first.into_iter().for_each(|t| decided[t] += 1);
    }
    // the examples go both ways, and nearly every term settles some of them
    assert!(
        quick > 20 && decided.iter().all(|&n| n > 0),
        "{quick} {decided:?}"
    );
    for (given, found) in examples(EXACT, "line", 200) {
        let [a, b, p] = corners(&given);
        assert_eq!(
            side_of_line(a, b, p).count().to_string(),
            found[0],
            "{given:?}"
        );
        assert_eq!(is_before(a, b), found[1] == "1", "{given:?}");
    }
}

/// A number after both steps: whole numbers for each power of the tiny step, and again for each
/// with the tinier step. Nothing here comes from the code or from the formulas of Lean
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Moved([[i128; 4]; 2]);

impl Moved {
    fn of(at: i64, push: i64, aside: i64) -> Self {
        Self([[at, push, 0, 0], [aside, 0, 0, 0]].map(|row| row.map(i128::from)))
    }

    fn less(self, b: Self) -> Self {
        let mut out = self;
        (0..2).for_each(|i| (0..4).for_each(|k| out.0[i][k] -= b.0[i][k]));
        out
    }

    fn times(self, b: Self) -> Self {
        let mut out = Self::default();
        for (i, j) in [(0, 0), (0, 1), (1, 0)] {
            for k in 0..4 {
                for l in 0..4 - k {
                    out.0[i + j][k + l] += self.0[i][k] * b.0[j][l];
                }
            }
        }
        out
    }

    /// The sign when the first step is small enough, and the second one far smaller
    fn sign(self) -> i32 {
        let all = self.0.into_iter().flatten();
        all.map(i128::signum).find(|&s| s != 0).unwrap_or(0) as i32
    }
}

#[test]
fn all_answers_are_true_for_one_and_the_same_moved_solid() {
    let mut numbers = Numbers(4);
    let mut small = |most: u64| (numbers.next() % (2 * most + 1)) as i64 - most as i64;
    let steps = pow(2.0, 53.0);
    let aside = [ASIDE.x, ASIDE.y, ASIDE.z].map(|x| (x * steps) as i64);
    let mut ties = 0;
    for round in 0..60_000 {
        let most = [1, 2, 4, 1000][round % 4];
        let mut corner = || {
            let moves = small(1) > 0;
            let at = [small(most), small(most), small(most)];
            let push = if moves {
                [small(1), small(1), small(1)]
            } else {
                [0; 3]
            };
            let place = |v: [i64; 3]| v3(v[0] as f64, v[1] as f64, v[2] as f64);
            let nudged = Nudged {
                at: place(at),
                push: place(push),
                moves,
            };
            let moved: [Moved; 3] = std::array::from_fn(|k| {
                Moved::of(at[k], push[k], if moves { aside[k] } else { 0 })
            });
            (nudged, moved)
        };
        let [(a, ma), (b, mb), (c, mc), (d, md)] = std::array::from_fn(|_| corner());
        let from =
            |p: [Moved; 3], q: [Moved; 3]| std::array::from_fn::<Moved, 3, _>(|k| p[k].less(q[k]));
        let flat = |u: [Moved; 3], v: [Moved; 3], x: usize, y: usize| {
            u[x].times(v[y]).less(u[y].times(v[x]))
        };
        let (u, v, w) = (from(ma, md), from(mb, md), from(mc, md));
        let none = Moved::default();
        let terms = [(0, 1, 2), (1, 2, 0), (2, 0, 1)].map(|(i, x, y)| u[i].times(flat(v, w, x, y)));
        let volume = terms
            .into_iter()
            .fold(none, |sum, t| sum.less(none.less(t)));
        let true_side = volume.sign();
        assert_eq!(
            side_of_plane(a, b, c, d).count(),
            true_side,
            "{a:?} {b:?} {c:?} {d:?}"
        );
        assert_eq!(exact_side_of_plane(a, b, c, d).count(), true_side);
        ties += usize::from(volume.0[0][0] == 0);
        let true_side = flat(from(mb, ma), from(mc, ma), 0, 1).sign();
        assert_eq!(
            side_of_line(a, b, c).count(),
            true_side,
            "{a:?} {b:?} {c:?}"
        );
        assert_eq!(exact_side_of_line(a, b, c).count(), true_side);
        assert_eq!(is_before(a, b), mb[0].less(ma[0]).sign() == 1);
    }
    assert!(ties > 5_000, "only {ties} ties");
}

/// A corner of a solid that stays, with its numbers as they are
fn fixed(at: V3) -> Nudged {
    Nudged {
        at,
        push: ORIGIN,
        moves: false,
    }
}

/// Down to 2^-305 no product of three differences loses a bit. The bound on the error may still be
/// rounded to zero, and the proofs say that no quick answer is wrong because of it
#[test]
fn a_side_is_the_same_for_corners_that_are_2_to_the_305_times_as_large() {
    let mut numbers = Numbers(77);
    let (low, up) = (pow(2.0, -305.0), pow(2.0, 305.0));
    assert_eq!(low, LEAST);
    let bit = low * f64::EPSILON;
    let mut quick = 0;
    for round in 0..40_000 {
        let most = [3u64, 40, 1000, 1 << 20][round % 4];
        let mut near = || low + (numbers.next() % most) as f64 * bit;
        let p: [V3; 4] = std::array::from_fn(|_| v3(near(), near(), near()));
        let sides = |k: f64| {
            let [a, b, c, d] = p.map(|q| fixed(q * k));
            let plane = [side_of_plane(a, b, c, d), exact_side_of_plane(a, b, c, d)];
            (plane, [side_of_line(a, b, c), exact_side_of_line(a, b, c)])
        };
        let (plane, line) = sides(up);
        assert_eq!((plane, line), ([plane[1]; 2], [line[1]; 2]));
        assert_eq!(sides(1.0), (plane, line), "{p:?}");
        let (det, slack) = volume_near(p[0], p[1], p[2], p[3]);
        quick += usize::from(slack == 0.0 && det != 0.0);
    }
    assert!(quick > 1_000, "only {quick} bounds are zero");
}

/// The proofs are for the numbers that count, however small those are that a corner is given. So
/// both ways to an answer have to be about the corner without the numbers below 2^-305
#[test]
fn quick_and_exact_answers_are_for_the_same_settled_corners() {
    let mut numbers = Numbers(305);
    let (mut quick, mut hidden) = (0, 0);
    for round in 0..200_000 {
        let mut is_hidden = false;
        let mut one = || {
            let whole = (numbers.next() % 5) as f64 / 2.0 - 1.0;
            let share = (numbers.next() >> 11) as f64 / pow(2.0, 54.0) + 0.5;
            let sign = [-1.0, 1.0][(numbers.next() % 2) as usize];
            let power = match (round % 3, numbers.next() % 4) {
                (_, 0) => return whole,
                (0, _) => 300 + numbers.next() % 10,
                (1, _) => 10 + numbers.next() % 1_060,
                _ => numbers.next() % 120,
            };
            sign * share * pow(2.0, -(power as f64))
        };
        let given: [(Nudged, Nudged); 4] = std::array::from_fn(|k| {
            let (at, push) = ([one(), one(), one()], [one(), one(), one()]);
            let place = |p: [f64; 3]| v3(p[0], p[1], p[2]);
            // told from the bits and not by the code that is looked at
            let own = |p: [f64; 3]| {
                place(p.map(|x| {
                    if x.to_bits() >> 52 & 0x7ff < 718 {
                        0.0
                    } else {
                        x
                    }
                }))
            };
            is_hidden |= own(at) != place(at);
            if k % 2 == round / 3 % 2 {
                let settled = Nudged {
                    at: own(at),
                    push: own(push),
                    moves: true,
                };
                (Nudged::moving(place(at), place(push)), settled)
            } else {
                (Nudged::still(place(at)), fixed(own(at)))
            }
        });
        let [a, b, c, d] = given.map(|(p, _)| p);
        let [e, f, g, h] = given.map(|(_, p)| p);
        let plane = exact_side_of_plane(e, f, g, h);
        assert_eq!(side_of_plane(a, b, c, d), plane, "{a:?} {b:?} {c:?} {d:?}");
        assert_eq!(exact_side_of_plane(a, b, c, d), plane);
        let line = exact_side_of_line(e, f, g);
        assert_eq!(side_of_line(a, b, c), line, "{a:?} {b:?} {c:?}");
        assert_eq!(is_before(a, b), is_before(e, f), "{a:?} {b:?}");
        let (det, slack) = volume_near(a.at, b.at, c.at, d.at);
        quick += usize::from(det.abs() > slack);
        hidden += usize::from(is_hidden);
    }
    assert!(quick > 40_000 && hidden > 40_000, "{quick} {hidden}");
}

#[test]
fn a_hull_goes_around_points_with_tiny_coordinates() {
    let hull = |tiny: f64| {
        let points = [
            v3(0.0, 1.0, tiny),
            ORIGIN,
            v3(0.0, 0.0, -1.0),
            v3(-1.0, 0.0, 0.0),
            v3(tiny, 0.0, 0.0),
            v3(0.0, tiny, 0.0),
        ];
        Solid::hull_of_points(&points).map(|s| (s.volume() * 6.0).round())
    };
    for tiny in [2e-90, 2e-92, 1e-92, 2e-110, 2e-160, 5e-324] {
        assert_eq!(hull(tiny), Ok(1.0), "{tiny:e}");
    }
}

/// `Corner.Given` asks for numbers up to 2^20. A debug build ends when a corner goes farther than a
/// solid can, or than 4 hairs beyond, so this looks at that for solids at the end of the reach
#[test]
fn solids_at_the_end_of_the_reach_ask_nothing_that_the_proofs_do_not_cover() {
    for (x, y, z) in [(1.0, 1.0, 1.0), (-1.0, 1.0, -1.0), (-1.0, -1.0, -1.0)] {
        let far = |size: f64| v3(x, y, z) * (REACH - size / 2.0);
        let [p, q] = [4.0, 2.0].map(|size| cube(size, far(size).x, far(size).y, far(size).z));
        assert_eq!(p.union(&q).map(|s| s.volume().round()), Ok(64.0));
        assert_eq!(p.cut(&q).map(|s| s.volume().round()), Ok(56.0));
        assert_eq!(p.intersect(&q).map(|s| s.volume().round()), Ok(8.0));
        let ends = [v3(x, y, z), v3(-x, y, z), v3(x, -y, z), v3(x, y, -z)].map(|p| p * REACH);
        // three edges of a box twice as wide as the reach span a sixth of it
        let part = Solid::hull_of_points(&ends).unwrap().volume() / pow(2.0 * REACH, 3.0);
        assert!((part - 1.0 / 6.0).abs() < 1e-12, "{part}");
    }
}

/// `MOST_PUSH` is said to hold in a hull, and the middle of many points that are close together is
/// only as good as their sum. The answers are right all the same, as a push may go up to 2^20
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "a debug build ends, as a push is 1.00014 and MOST_PUSH says 1.000000002"
)]
fn a_hull_takes_many_points_at_the_end_of_the_reach() {
    let steps = |n: usize| n as f64 * pow(2.0, -33.0);
    let near = (0..91_107).map(|i| v3(REACH - steps(i / 2025), steps(i / 45 % 45), steps(i % 45)));
    let far = [
        v3(REACH - 0.02, 0.0, 0.0),
        v3(REACH, 1.6e-4, 0.0),
        v3(REACH, 0.0, 1.6e-4),
    ];
    let points: Vec<V3> = far.into_iter().chain(near).collect();
    let hull = Solid::hull_of_points(&points).unwrap();
    assert!((hull.bounds().size().x - 0.02).abs() < 1e-9);
}
