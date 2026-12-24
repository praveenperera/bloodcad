//! The smoothest height over a plane through some points

use crate::budget::{Limit, step};
use crate::tolerance::SPECK;
use crate::trig::ln;
use crate::vector::{V2, V3, v2};

/// How a height over a plane saves its bends
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spare {
    /// The least bend, by cubes of the distances. It stays calm with few points, and only a plane
    /// costs nothing
    Bend,
    /// The least change of the bend, by `r^4 ln r`. A parabola costs nothing, so a surface goes on
    /// as it began. It needs slopes all around
    Change,
}

/// The steps of finding how one point pulls at a place
const PULL: usize = 4;

/// The smoothest height over a plane through points, with slopes at some places
///
/// Everything is measured from `middle` in units of `scale`, which keeps the equations well behaved.
/// `base` holds the shares of 1, x, y, x x, x y and y y
#[derive(Clone, Debug)]
pub(super) struct Plate {
    spare: Spare,
    places: Vec<V2>,
    weights: Vec<f64>,
    leans: Vec<Lean>,
    pulls: Vec<f64>,
    base: [f64; 6],
    middle: V2,
    scale: f64,
}

/// The height rises by `slope` along the unit vector `way` at a place
#[derive(Clone, Copy, Debug)]
pub(super) struct Lean {
    pub(super) at: V2,
    pub(super) way: V2,
    pub(super) slope: f64,
}

/// Height, slope and bend of a plate at one place
#[derive(Clone, Copy, Debug)]
pub(super) struct Rise {
    pub(super) height: f64,
    pub(super) slope: V2,
    pub(super) xx: f64,
    pub(super) xy: f64,
    pub(super) yy: f64,
}

/// What one point adds at a distance: the height, and the factors of its first three derivatives
///
/// They are `a d` for the slope along `d`, `a + b d d` for the bend, and so on. All become 0 at the
/// point itself
#[derive(Clone, Copy)]
struct Pull {
    value: f64,
    a: f64,
    b: f64,
    c: f64,
}

impl Spare {
    #[inline]
    fn pull(self, r: f64) -> Pull {
        if r == 0.0 {
            return Pull {
                value: 0.0,
                a: 0.0,
                b: 0.0,
                c: 0.0,
            };
        }
        match self {
            Self::Bend => Pull {
                value: r * r * r,
                a: 3.0 * r,
                b: 3.0 / r,
                c: -3.0 / (r * r * r),
            },
            Self::Change => {
                let log = ln(r);
                Pull {
                    value: r * r * r * r * log,
                    a: r * r * (4.0 * log + 1.0),
                    b: 8.0 * log + 6.0,
                    c: 8.0 / (r * r),
                }
            }
        }
    }

    /// How many plain terms a height may have beside the pulls
    fn terms(self) -> usize {
        match self {
            Self::Bend => 3,
            Self::Change => 6,
        }
    }
}

impl Plate {
    /// The plate through `points`, which give the place by x and y and the height by z
    ///
    /// `None` where they do not decide it. Fails only when the budget is used up
    pub(super) fn new(points: &[V3], leans: &[Lean]) -> Result<Option<Self>, Limit> {
        let (n, m) = (points.len(), leans.len());
        let spare = if m == 0 { Spare::Bend } else { Spare::Change };
        let share = 1.0 / n as f64;
        let middle = points
            .iter()
            .fold(v2(0.0, 0.0), |sum, p| sum + v2(p.x, p.y) * share);
        let scale = points
            .iter()
            .fold(0.0, |most: f64, p| most.max((v2(p.x, p.y) - middle).len()));
        if scale <= SPECK {
            return Ok(None);
        }
        let places: Vec<V2> = points
            .iter()
            .map(|p| (v2(p.x, p.y) - middle) * (1.0 / scale))
            .collect();
        let bent: Vec<Lean> = leans
            .iter()
            .map(|l| Lean {
                at: (l.at - middle) * (1.0 / scale),
                ..*l
            })
            .collect();
        // each point has its height and each lean its slope. The weights must not add up to a plain
        // term
        let terms = spare.terms();
        let mut e = Equations::new(n + m + terms);
        for (i, &q) in places.iter().enumerate() {
            step(PULL * (i + m))?;
            e.right[i] = points[i].z / scale;
            for (j, &other) in places[..i].iter().enumerate() {
                e.set(i, j, spare.pull((q - other).len()).value);
            }
            for (j, l) in bent.iter().enumerate() {
                let d = q - l.at;
                e.set(i, n + j, -spare.pull(d.len()).a * d.dot(l.way));
            }
            let plain = [1.0, q.x, q.y, q.x * q.x, q.x * q.y, q.y * q.y];
            for (k, &p) in plain[..terms].iter().enumerate() {
                e.set(i, n + m + k, p);
            }
        }
        for (
            i,
            &Lean {
                at: q,
                way: w,
                slope,
            },
        ) in bent.iter().enumerate()
        {
            step(PULL * i)?;
            e.right[n + i] = slope;
            for (j, other) in bent[..i].iter().enumerate() {
                let d = q - other.at;
                let p = spare.pull(d.len());
                let value = -p.a * w.dot(other.way) - p.b * d.dot(w) * d.dot(other.way);
                e.set(n + i, n + j, value);
            }
            let plain = [
                0.0,
                w.x,
                w.y,
                2.0 * q.x * w.x,
                q.x * w.y + q.y * w.x,
                2.0 * q.y * w.y,
            ];
            for (k, &p) in plain[..terms].iter().enumerate() {
                e.set(n + i, n + m + k, p);
            }
        }
        let Some(found) = e.solve()? else {
            return Ok(None);
        };
        let mut base = [0.0; 6];
        base[..terms].copy_from_slice(&found[n + m..]);
        Ok(Some(Self {
            spare,
            places,
            weights: found[..n].to_vec(),
            leans: bent,
            pulls: found[n..n + m].to_vec(),
            base,
            middle,
            scale,
        }))
    }

    /// The steps of finding a [`rise`](Self::rise)
    pub(super) fn steps(&self) -> usize {
        PULL * (self.places.len() + self.leans.len())
    }

    pub(super) fn rise(&self, at: V2) -> Rise {
        let q = (at - self.middle) * (1.0 / self.scale);
        let b = self.base;
        let mut height =
            b[0] + b[1] * q.x + b[2] * q.y + b[3] * q.x * q.x + b[4] * q.x * q.y + b[5] * q.y * q.y;
        let mut slope = v2(
            b[1] + 2.0 * b[3] * q.x + b[4] * q.y,
            b[2] + b[4] * q.x + 2.0 * b[5] * q.y,
        );
        let (mut xx, mut xy, mut yy) = (2.0 * b[3], b[4], 2.0 * b[5]);
        for (&p, &w) in self.places.iter().zip(&self.weights) {
            let d = q - p;
            let f = self.spare.pull(d.len());
            height += w * f.value;
            slope = slope + d * (w * f.a);
            xx += w * (f.a + f.b * d.x * d.x);
            xy += w * f.b * d.x * d.y;
            yy += w * (f.a + f.b * d.y * d.y);
        }
        for (l, &pull) in self.leans.iter().zip(&self.pulls) {
            let (d, k, w) = (q - l.at, l.way, -pull);
            let f = self.spare.pull(d.len());
            let s = d.dot(k);
            height += w * f.a * s;
            slope = slope + k * (w * f.a) + d * (w * f.b * s);
            xx += w * (f.b * (s + 2.0 * k.x * d.x) + f.c * s * d.x * d.x);
            xy += w * (f.b * (k.x * d.y + k.y * d.x) + f.c * s * d.x * d.y);
            yy += w * (f.b * (s + 2.0 * k.y * d.y) + f.c * s * d.y * d.y);
        }
        Rise {
            height: height * self.scale,
            slope,
            xx: xx / self.scale,
            xy: xy / self.scale,
            yy: yy / self.scale,
        }
    }
}

/// As many linear equations as unknown numbers, the same on both sides of the diagonal
struct Equations {
    size: usize,
    /// Row by row
    left: Vec<f64>,
    right: Vec<f64>,
}

impl Equations {
    fn new(size: usize) -> Self {
        Self {
            size,
            left: vec![0.0; size * size],
            right: vec![0.0; size],
        }
    }

    /// Sets a number on both sides of the diagonal
    #[inline]
    fn set(&mut self, i: usize, j: usize, value: f64) {
        self.left[i * self.size + j] = value;
        self.left[j * self.size + i] = value;
    }

    /// The numbers that fulfill all equations, if they decide them. Fails only when the budget is
    /// used up
    fn solve(self) -> Result<Option<Vec<f64>>, Limit> {
        /// A smaller number to divide by comes from rounding
        const LEAST_PIVOT: f64 = 1e-13;
        /// So many numbers of a row change in one step
        const AT_ONCE: usize = 8;
        let Self {
            size: n,
            mut left,
            mut right,
        } = self;
        for k in 0..n {
            step((n - k) * (n - k) / AT_ONCE)?;
            let mut best = k;
            for i in k + 1..n {
                if left[i * n + k].abs() > left[best * n + k].abs() {
                    best = i;
                }
            }
            let is_decided = left[best * n + k].abs() > LEAST_PIVOT;
            if !is_decided {
                return Ok(None);
            }
            let (done, below) = left.split_at_mut((k + 1) * n);
            let own = &mut done[k * n..];
            if best != k {
                let other = (best - k - 1) * n;
                own[k..].swap_with_slice(&mut below[other + k..other + n]);
                right.swap(k, best);
            }
            for (i, row) in below.chunks_exact_mut(n).enumerate() {
                let f = row[k] / own[k];
                if f == 0.0 {
                    continue;
                }
                for (a, &b) in row[k + 1..].iter_mut().zip(&own[k + 1..]) {
                    *a -= f * b;
                }
                right[k + 1 + i] -= f * right[k];
            }
        }
        for i in (0..n).rev() {
            let row = &left[i * n..(i + 1) * n];
            let sum = (i + 1..n).fold(right[i], |sum, j| sum - row[j] * right[j]);
            right[i] = sum / row[i];
        }
        Ok(Some(right))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::v3;

    #[test]
    fn a_plate_goes_through_its_points_and_slopes() {
        let points = [
            v3(0.0, 0.0, 1.0),
            v3(10.0, 0.0, 3.0),
            v3(0.0, 10.0, -2.0),
            v3(10.0, 10.0, 5.0),
        ];
        let plate = Plate::new(&points, &[]).unwrap().unwrap();
        for p in points {
            assert!((plate.rise(v2(p.x, p.y)).height - p.z).abs() < 1e-12);
        }
        // the parabola x x / 20 costs nothing when its slopes are given all around
        let bowl: Vec<V3> = (0..5)
            .flat_map(|x| (0..5).map(move |y| (f64::from(x), f64::from(y))))
            .map(|(x, y)| v3(x, y, x * x / 20.0))
            .collect();
        let leans: Vec<Lean> = [0.0, 4.0]
            .iter()
            .flat_map(|&x| [0.0, 4.0].map(|y| v2(x, y)))
            .map(|at| Lean {
                at,
                way: v2(1.0, 0.0),
                slope: at.x / 10.0,
            })
            .collect();
        let r = Plate::new(&bowl, &leans)
            .unwrap()
            .unwrap()
            .rise(v2(1.3, 2.2));
        assert!((r.height - 1.3 * 1.3 / 20.0).abs() < 1e-9);
        assert!((r.slope - v2(0.13, 0.0)).len() < 1e-9 && (r.xx - 0.1).abs() < 1e-8);
    }

    #[test]
    fn points_that_do_not_decide_a_plate_give_none() {
        let line = [ORIGIN_UP, v3(1.0, 1.0, 0.0), v3(2.0, 2.0, 5.0)];
        assert!(Plate::new(&line, &[]).unwrap().is_none());
        assert!(Plate::new(&[ORIGIN_UP], &[]).unwrap().is_none());
    }

    const ORIGIN_UP: V3 = v3(0.0, 0.0, 1.0);
}
