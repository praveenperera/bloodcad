//! Outlines that a wall can part, and what a grid says about them

use std::f64::consts::TAU;

use bloodcad_kernel::trig::sin_cos;
use bloodcad_kernel::{V2, v2};

use crate::dice::Dice;

/// Two rooms with a neck between them, a ring with a mouth, or a star
pub(super) fn neck_outline(dice: &mut Dice) -> Vec<V2> {
    let (w, h) = (dice.between(6.0, 20.0), dice.between(5.0, 12.0));
    let (neck, long) = (dice.between(0.6, 5.0), dice.between(0.5, 8.0));
    match dice.pick(4) {
        // slanted walls to the neck
        0 => {
            let low = v2(dice.between(-3.0, 3.0), -neck);
            let far = v2(dice.between(8.0, 20.0), -dice.between(5.0, 12.0));
            let up = v2(dice.between(8.0, 20.0), dice.between(5.0, 12.0));
            let high = v2(dice.between(-3.0, 3.0), neck);
            vec![v2(-w, -h), low, far, up, high, v2(-w, h)]
        }
        // upright ones
        1 => {
            let (v, k) = (long + dice.between(6.0, 20.0), dice.between(5.0, 12.0));
            vec![
                v2(-long - w, -h),
                v2(-long, -h),
                v2(-long, -neck),
                v2(long, -neck),
                v2(long, -k),
                v2(v, -k),
                v2(v, k),
                v2(long, k),
                v2(long, neck),
                v2(-long, neck),
                v2(-long, h),
                v2(-long - w, h),
            ]
        }
        2 => {
            let (x, y, t) = (neck + w, h + 4.0, dice.between(1.0, 5.0));
            vec![
                v2(-x - t, -y - t),
                v2(x + t, -y - t),
                v2(x + t, y + t),
                v2(neck, y + t),
                v2(neck, y),
                v2(x, y),
                v2(x, -y),
                v2(-x, -y),
                v2(-x, y),
                v2(-neck, y),
                v2(-neck, y + t),
                v2(-x - t, y + t),
            ]
        }
        _ => {
            let n = 5 + dice.pick(6);
            (0..n)
                .map(|i| {
                    let (s, c) = sin_cos(TAU * i as f64 / n as f64);
                    v2(c, s) * dice.between(2.0, 20.0)
                })
                .collect()
        }
    }
}
