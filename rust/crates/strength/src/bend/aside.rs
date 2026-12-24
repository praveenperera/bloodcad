//! Whether a push makes the part jump aside, as a thin rod does that is pushed along its length

use bloodcad_kernel::V3;

use crate::bend::cut::PAIRS;
use crate::bend::stage::Stage;
use crate::bend::stiff::{Elastic, slopes};
use crate::bend::stress::together;

/// Steps of the search. The first movement aside shows after a few
const STEPS: usize = 14;

/// At what stiffness the part is just about to jump aside under its load, or 0 if no push is in it
///
/// The stress makes some movements easier and others harder (geometric stiffness). The largest
/// share of its stiffness that it takes away for any movement is found by the method of Lanczos.
/// `most` is the stress that the worst place is asked
pub(crate) fn stiffness_to_stay(stage: &Stage, e: Elastic, most: f64) -> f64 {
    let corners = stage.stress(&stage.moves, e);
    // for each bit how much a slope along x, y and z of a movement gives back
    let tables: Vec<[[f64; 10]; 10]> = (0..stage.bits.all.len())
        .map(|b| {
            let of = slopes(&stage.frame(b));
            let s: [f64; 6] =
                std::array::from_fn(|k| corners[b].iter().map(|c| c[k]).sum::<f64>() / 4.0);
            // at a sharp corner the stress has no end, but it is no more than that in any piece of a
            // size that could jump aside
            let much = together(s);
            let s = if much > most {
                s.map(|x| x * most / much)
            } else {
                s
            };
            let on = |v: V3| {
                bloodcad_kernel::v3(
                    s[0] * v.x + s[3] * v.y + s[5] * v.z,
                    s[3] * v.x + s[1] * v.y + s[4] * v.z,
                    s[5] * v.x + s[4] * v.y + s[2] * v.z,
                )
            };
            let moments = &stage.bits.all[b].moments;
            std::array::from_fn(|i| {
                let weighed: [V3; 4] = std::array::from_fn(|l| {
                    on((0..4).fold(V3::default(), |sum, k| {
                        sum + of[i][k] * moments[PAIRS[k][l]]
                    }))
                });
                std::array::from_fn(|j| -(0..4).map(|l| weighed[l].dot(of[j][l])).sum::<f64>())
            })
        })
        .collect();
    let given_back = |moves: &[f64]| {
        let mut out = vec![0.0; moves.len()];
        for (b, table) in tables.iter().enumerate() {
            let own = stage.space.moves_of(b, moves);
            for (i, row) in table.iter().enumerate() {
                let sum = row
                    .iter()
                    .zip(own)
                    .fold(V3::default(), |s, (x, m)| s + m * *x);
                for &(node, x) in stage.space.terms(b, i) {
                    let to = &mut out[3 * node as usize..3 * node as usize + 3];
                    to[0] += x * sum.x;
                    to[1] += x * sum.y;
                    to[2] += x * sum.z;
                }
            }
        }
        out
    };
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
    // a load with a bit of everything in it
    let mut seed = 1u64;
    let mut force: Vec<f64> = stage
        .load
        .iter()
        .map(|_| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 32) as f64 / f64::from(u32::MAX) - 0.5
        })
        .collect();
    let mut moves = force.clone();
    stage.factor.solve(&mut moves, 1);
    // movements that share no work, with the forces that make them
    let mut known: Vec<(Vec<f64>, Vec<f64>)> = Vec::new();
    let (mut middle, mut beside) = (Vec::new(), Vec::new());
    for _ in 0..STEPS {
        let much = dot(&moves, &force);
        if much <= 0.0 || !much.is_finite() {
            break;
        }
        let one = 1.0 / much.sqrt();
        moves.iter_mut().chain(&mut force).for_each(|x| *x *= one);
        let mut next_force = given_back(&moves);
        let mut next = next_force.clone();
        stage.factor.solve(&mut next, 1);
        middle.push(dot(&next, &force));
        known.push((moves, force));
        for _ in 0..2 {
            for (m, f) in &known {
                let much = dot(&next, f);
                next.iter_mut().zip(m).for_each(|(x, y)| *x -= much * y);
                next_force
                    .iter_mut()
                    .zip(f)
                    .for_each(|(x, y)| *x -= much * y);
            }
        }
        let left = dot(&next, &next_force);
        beside.push(left.max(0.0).sqrt());
        if left <= 1e-20 * middle.iter().fold(0.0, |a: f64, x| a.max(x * x)) {
            break;
        }
        (moves, force) = (next, next_force);
    }
    largest(&middle, &beside).max(0.0)
}

/// The largest main value of a symmetric table with these numbers on and beside its diagonal
fn largest(middle: &[f64], beside: &[f64]) -> f64 {
    let size = |n: usize| {
        let before = if n > 0 { beside[n - 1] } else { 0.0 };
        let after = if n + 1 < middle.len() { beside[n] } else { 0.0 };
        middle[n].abs() + before + after
    };
    let end = (0..middle.len()).map(size).fold(0.0, f64::max);
    let (mut low, mut high) = (-end, end);
    for _ in 0..60 {
        let at = f64::midpoint(low, high);
        // whether any main value lies above
        let mut pivot = 1.0;
        let is_above = (0..middle.len()).any(|n| {
            let before = if n > 0 {
                beside[n - 1] * beside[n - 1] / pivot
            } else {
                0.0
            };
            pivot = at - middle[n] - before;
            pivot <= 0.0
        });
        if is_above {
            low = at;
        } else {
            high = at;
        }
    }
    high
}
