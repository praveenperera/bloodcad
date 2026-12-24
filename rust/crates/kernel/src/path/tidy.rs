//! Neighbors that are parts of one line or one circle become one curve

use std::f64::consts::TAU;

use crate::curve::{Curve, MEET, is_round};
use crate::vector::V2;

/// A curve with the joints that are gone from it
struct Whole {
    curve: Curve,
    joints: Vec<V2>,
}

/// Joins neighbors that are parts of one line or one circle
///
/// Joining points within `MEET` tilts lines by as much. Lines that agree up to that become one
/// again, or they would leave triangles too flat for a file
pub(crate) fn tidy_curves(curves: Vec<Curve>) -> Vec<Curve> {
    let mut out: Vec<Whole> = Vec::with_capacity(curves.len());
    for curve in curves {
        let next = Whole {
            curve,
            joints: Vec::new(),
        };
        match out.last().and_then(|last| last.followed_by(&next)) {
            Some(joined) => {
                out.pop();
                out.push(joined);
            }
            None => out.push(next),
        }
    }
    while out.len() > 2 {
        let Some(joined) = out[out.len() - 1].followed_by(&out[0]) else {
            break;
        };
        out[0] = joined;
        out.pop();
    }
    out.into_iter().map(|w| w.curve).collect()
}

impl Whole {
    fn followed_by(&self, next: &Self) -> Option<Self> {
        let joints: Vec<V2> = self
            .joints
            .iter()
            .chain([&self.curve.to_point()])
            .chain(&next.joints)
            .copied()
            .collect();
        if let (Curve::Line { from, to: joint }, Curve::Line { to, .. }) = (self.curve, next.curve)
        {
            let whole = to - from;
            let n = whole.len();
            if n <= MEET || whole.dot(joint - from) <= 0.0 || whole.dot(to - joint) <= 0.0 {
                return None;
            }
            // every joint that ever went away counts, so a round row of short lines keeps its shape
            let is_straight = joints
                .iter()
                .all(|&p| whole.cross(p - from).abs() <= MEET * n);
            return is_straight.then_some(Self {
                curve: Curve::Line { from, to },
                joints,
            });
        }
        Some(Self {
            curve: arc_followed_by(self.curve, next.curve)?,
            joints,
        })
    }
}

/// One arc for two, if the second carries on where the first ends
fn arc_followed_by(c: Curve, d: Curve) -> Option<Curve> {
    let (
        Curve::Arc {
            from,
            to: joint,
            center,
            u,
            v,
            start,
            sweep,
        },
        Curve::Arc {
            to,
            center: q,
            u: u2,
            v: v2,
            start: s2,
            sweep: w2,
            ..
        },
    ) = (c, d)
    else {
        return None;
    };
    let is_same_way = u.cross(v) * sweep * u2.cross(v2) * w2 > 0.0;
    let is_same = (center - q).len() <= 1e-9
        && if is_round(u, v) && is_round(u2, v2) {
            // a circle looks the same from every start, and both ends meet in one point
            (u.len() - u2.len()).abs() <= 1e-9 && c.heading(1.0).dot(d.heading(0.0)) > 0.0
        } else {
            (u - u2).len() + (v - v2).len() <= 1e-9 && (start + sweep - s2).abs() <= 1e-6
        };
    if !is_same || !is_same_way || sweep.abs() + w2.abs() >= TAU - 0.1 || (joint - to).len() == 0.0
    {
        return None;
    }
    let turn = if sweep > 0.0 { w2.abs() } else { -w2.abs() };
    Some(Curve::Arc {
        from,
        to,
        center,
        u,
        v,
        start,
        sweep: sweep + turn,
    })
}
