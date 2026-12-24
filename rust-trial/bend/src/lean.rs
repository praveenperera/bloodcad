//! Surfaces that lie against something, which stops them and does not pull them back

use crate::bend::{Contact, solved};
use crate::cubes::Cubes;
use crate::lines::{length, minus, plus};
use crate::stiff::counts;

/// So many places in all are asked whether the part leans on something there, and at least so many for each surface
pub const LEANS: usize = 36;
pub const LEAST_LEANS: usize = 4;

/// A piece of a surface that may lean on something: how far it moves outward on average, as shares of some numbers of `moves`
#[derive(Debug)]
pub struct Lean {
    pub row: Vec<(usize, f64)>,
    pub area: f64,
}

impl Cubes {
    /// Divides a surface into pieces of about one size. Their middles lie as far apart as they can, so the first ones are in the corners,
    /// where a plate on a wall leans the most
    pub fn leans(&self, t: &Contact, count: usize) -> Vec<Lean> {
        let n = t.parts.len();
        let mut owner = vec![0; n];
        let mut far = vec![f64::INFINITY; n];
        let mid = t.middle();
        let from_mid = |i: usize| length(minus(t.parts[i].patch.at, mid));
        let mut next = 0;
        for i in 0..n {
            if from_mid(i) > from_mid(next) + 1e-9 {
                next = i;
            }
        }
        let many = count.min(n);
        for k in 0..many {
            let own = t.parts[next].patch.at;
            for i in 0..n {
                let d = length(minus(t.parts[i].patch.at, own));
                if d < far[i] {
                    far[i] = d;
                    owner[i] = k;
                }
            }
            next = 0;
            for i in 0..n {
                if far[i] > far[next] + 1e-9 {
                    next = i;
                }
            }
        }
        let mut out = Vec::new();
        for k in 0..many {
            let mut area = 0.0;
            for i in 0..n {
                if owner[i] == k {
                    area += t.parts[i].patch.area;
                }
            }
            if !(area > 0.0) {
                continue;
            }
            let mut row = Vec::new();
            for (i, part) in t.parts.iter().enumerate() {
                if owner[i] != k {
                    continue;
                }
                let (w, p) = (counts(part.at), &part.patch);
                for q in 0..27 {
                    for a in 0..3 {
                        if p.out[a] != 0.0 {
                            let place = 3 * self.points[27 * part.bit + q] + a;
                            row.push((place, w[q] * p.out[a] * p.area / area));
                        }
                    }
                }
            }
            out.push(Lean { row, area });
        }
        out
    }
}

impl Contact {
    /// The middle of its surface
    pub fn middle(&self) -> [f64; 3] {
        self.parts.iter().fold([0.0; 3], |m, p| plus(m, p.patch.at, p.patch.area / self.area))
    }
}

impl Lean {
    pub fn outward(&self, moves: &[f64]) -> f64 {
        let mut sum = 0.0;
        for &(i, x) in &self.row {
            sum += x * moves[i];
        }
        sum
    }
}

/// How hard each piece presses, when `far[i]` is how far it would go into the wall if nothing stopped it, and `table[i][j]` how far
/// 1 N on piece j pushes piece i back. A piece presses, or it lifts off, but it never pulls
///
/// This takes in the piece that is deepest in the wall, one after the other, and lets those go that would pull (Lawson and Hanson 1974)
pub fn pressing(table: &[Vec<f64>], far: &[f64]) -> Option<Vec<f64>> {
    let n = far.len();
    let mut now = vec![0.0; n];
    let most = far.iter().fold(0.0f64, |a, x| a.max(x.abs()));
    let mut on = vec![false; n];
    for _ in 0..10 * n + 10 {
        let mut deepest = None;
        let mut deep = 1e-7 * most;
        for i in 0..n {
            if on[i] {
                continue;
            }
            let mut left = far[i];
            for j in 0..n {
                left -= table[i][j] * now[j];
            }
            if left > deep {
                deep = left;
                deepest = Some(i);
            }
        }
        let Some(new) = deepest else {
            return Some(now);
        };
        on[new] = true;
        loop {
            let who: Vec<usize> = (0..n).filter(|&i| on[i]).collect();
            if who.is_empty() {
                break;
            }
            let lines = who.iter().map(|&i| who.iter().map(|&j| table[i][j]).chain([far[i]]).collect()).collect();
            let wish = solved(lines)?;
            // as far toward these forces as none of them turns into a pull
            let mut step = 1.0f64;
            for (k, &i) in who.iter().enumerate() {
                if wish[k] <= 0.0 {
                    step = step.min(now[i] / (now[i] - wish[k]).max(1e-300));
                }
            }
            for (k, &i) in who.iter().enumerate() {
                now[i] += step * (wish[k] - now[i]);
                if wish[k] <= 0.0 && now[i] <= 1e-12 * wish[k].abs() {
                    now[i] = 0.0;
                    on[i] = false;
                }
            }
            if step >= 1.0 {
                break;
            }
        }
    }
    None
}
