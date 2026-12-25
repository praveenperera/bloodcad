//! The equations for the bends of a smooth curve

use crate::path::Ends;
use crate::vector::{V3, v2, v3};

/// A symmetric band of five that a closed row continues around its ends
#[derive(Default)]
pub(super) struct Band {
    pub(super) own: Vec<f64>,
    pub(super) next: Vec<f64>,
    pub(super) after: Vec<f64>,
    pub(super) right: Vec<V3>,
}

/// The band after elimination: a diagonal and the two beside it
#[derive(Default)]
struct Eliminated {
    pivot: Vec<f64>,
    one: Vec<f64>,
    two: Vec<f64>,
}

impl Eliminated {
    fn back(&self, right: &[V3]) -> Vec<V3> {
        let mut out = right.to_vec();
        for k in (0..right.len()).rev() {
            let mut x = right[k] * (1.0 / self.pivot[k]);
            if let Some(&next) = out.get(k + 1) {
                x = x - next * self.one[k];
            }
            if let Some(&after) = out.get(k + 2) {
                x = x - after * self.two[k];
            }
            out[k] = x;
        }
        out
    }
}

impl Band {
    /// Solves by elimination. In a closed row, which has at least 6 unknowns, the last two wait until
    /// all others are known
    pub(super) fn solved(&self, ends: Ends) -> Vec<V3> {
        let m = self.own.len();
        let core = if ends == Ends::Closed { m - 2 } else { m };
        // what the last two unknowns add to each equation, as x and y
        let mut edge = vec![v2(0.0, 0.0); core];
        if ends == Ends::Closed {
            edge[core - 1] = edge[core - 1] + v2(self.next[m - 3], self.after[m - 3]);
            edge[core - 2] = edge[core - 2] + v2(self.after[m - 4], 0.0);
            edge[0] = edge[0] + v2(self.after[m - 2], self.next[m - 1]);
            edge[1] = edge[1] + v2(0.0, self.after[m - 1]);
        }
        let mut e = Eliminated::default();
        let mut right: Vec<V3> = Vec::with_capacity(core);
        let mut side: Vec<V3> = Vec::with_capacity(core);
        for k in 0..core {
            let mut own = self.own[k];
            let mut next = if k + 1 < core { self.next[k] } else { 0.0 };
            let after = if k + 2 < core { self.after[k] } else { 0.0 };
            let (mut y, mut z) = (self.right[k], v3(edge[k].x, edge[k].y, 0.0));
            if k >= 1 {
                let one = e.one[k - 1];
                own -= one * one * e.pivot[k - 1];
                next -= one * e.two[k - 1] * e.pivot[k - 1];
                y = y - right[k - 1] * one;
                z = z - side[k - 1] * one;
            }
            if k >= 2 {
                let two = e.two[k - 2];
                own -= two * two * e.pivot[k - 2];
                y = y - right[k - 2] * two;
                z = z - side[k - 2] * two;
            }
            e.pivot.push(own);
            e.one.push(next / own);
            e.two.push(after / own);
            right.push(y);
            side.push(z);
        }
        let back = e.back(&right);
        if ends == Ends::Open {
            return back;
        }
        let sides = e.back(&side);
        // two equations are left for the last two unknowns
        let (mut a, mut b, mut c) = (self.own[m - 2], self.next[m - 2], self.own[m - 1]);
        let (mut y, mut z): (V3, V3) = (self.right[m - 2], self.right[m - 1]);
        for ((edge, side), &known) in edge.iter().zip(&sides).zip(&back) {
            a -= edge.x * side.x;
            b -= edge.x * side.y;
            c -= edge.y * side.y;
            y = y - known * edge.x;
            z = z - known * edge.y;
        }
        let whole = a * c - b * b;
        let p = (y * c - z * b) * (1.0 / whole);
        let q = (z * a - y * b) * (1.0 / whole);
        let mut out: Vec<V3> = back
            .iter()
            .zip(&sides)
            .map(|(&known, side)| known - p * side.x - q * side.y)
            .collect();
        out.extend([p, q]);
        out
    }
}
