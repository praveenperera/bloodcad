//! How one closed outline goes with another: which corner or place of the second belongs to the
//! start of the first

mod matched;
mod paired;

use std::cmp::Ordering;

use crate::budget::{Limit, step};
use crate::trig::atan2;
use crate::vector::{ORIGIN, V3};

pub(crate) use matched::{edges_match, shares_match};
pub(crate) use paired::pair_turned;

/// How many starts are tried around an outline before the best ones are refined
const START_TRIES: usize = 360;
/// A start this close to the drawn one, as a share of the way around, differs from it only by rounding
const EXACT_SHARE: f64 = 1e-9;
/// Turns whose fits differ by less than this share are as good as each other
const AS_GOOD: f64 = 1e-6;

/// One way to turn the second outline
#[derive(Clone, Copy)]
struct Turn<T> {
    /// The corner or the share where it starts
    start: T,
    /// The sum of products of what meets, which is the highest for the shortest walls
    fit: f64,
    /// How far it turns around the way up
    angle: f64,
}

impl<T> Turn<T> {
    /// The better of two turns. If both are as good, the one that turns farther counterclockwise
    fn better(best: Option<Self>, next: Self) -> Self {
        let Some(b) = best else { return next };
        let same = AS_GOOD * (b.fit.abs() + next.fit.abs());
        let is_better = next.fit > b.fit + same;
        let is_as_good = next.fit >= b.fit - same;
        if is_better || is_as_good && next.angle > b.angle {
            next
        } else {
            b
        }
    }
}

/// Which corner of the second outline goes with the first corner of the first one, when they follow
/// each other all the way around, for the shortest walls. `fits` tells which are allowed
///
/// Both have the same number of corners. If several are as good, the second turns counterclockwise
/// around `up`
pub(crate) fn best_corner(
    first: &[V3],
    second: &[V3],
    up: V3,
    fits: impl Fn(usize) -> bool,
) -> Result<Option<usize>, Limit> {
    let (from, to) = (around_middle(first), around_middle(second));
    let n = from.len();
    let mut best = None;
    for start in (0..n).filter(|&turn| fits(turn)) {
        step(n)?;
        let fit = (0..n).fold(0.0, |sum, i| sum + from[i].dot(to[(i + start) % n]));
        let angle = turn_from(from[0], to[start], up);
        best = Some(Turn::better(best, Turn { start, fit, angle }));
    }
    Ok(best.map(|b| b.start))
}

/// A closed polygon around its middle, with its first and second integral over the share of the way
struct WayAround {
    points: Vec<V3>,
    shares: Vec<f64>,
    sums: Vec<V3>,
    sums_twice: Vec<V3>,
}

impl WayAround {
    fn new(corners: &[V3]) -> Self {
        let n = corners.len();
        let steps: Vec<f64> = (0..n)
            .map(|i| (corners[(i + 1) % n] - corners[i]).len())
            .collect();
        let total = steps.iter().fold(0.0, |sum, s| sum + s);
        let (mut middle, mut gone) = (ORIGIN, 0.0);
        let mut shares = Vec::with_capacity(n + 1);
        for (i, step) in steps.iter().enumerate() {
            shares.push(gone / total);
            gone += step;
            middle = middle + (corners[i] + corners[(i + 1) % n]) * (0.5 * step / total);
        }
        shares.push(1.0);
        let mut points: Vec<V3> = corners.iter().map(|&p| p - middle).collect();
        points.push(points[0]);
        let mut sums = vec![ORIGIN];
        let mut sums_twice = vec![ORIGIN];
        for i in 0..n {
            let h = shares[i + 1] - shares[i];
            sums_twice.push(
                sums_twice[i]
                    + sums[i] * h
                    + points[i] * (h * h / 3.0)
                    + points[i + 1] * (h * h / 6.0),
            );
            sums.push(sums[i] + (points[i] + points[i + 1]) * (0.5 * h));
        }
        Self {
            points,
            shares,
            sums,
            sums_twice,
        }
    }

    /// The first and second integral from the start up to `share`, which may lie one round further
    fn sums_at(&self, share: f64) -> (V3, V3) {
        let round = share.floor();
        let s = share - round;
        let after = self
            .shares
            .partition_point(|x| x.partial_cmp(&s) != Some(Ordering::Greater));
        let i = after.saturating_sub(1).min(self.points.len() - 2);
        let (h, t) = (self.shares[i + 1] - self.shares[i], s - self.shares[i]);
        // two corners on one spot have no step between them
        let slope = if h > 0.0 {
            (self.points[i + 1] - self.points[i]) * (1.0 / h)
        } else {
            ORIGIN
        };
        let once = self.sums[i] + self.points[i] * t + slope * (0.5 * t * t);
        let twice = self.sums_twice[i]
            + self.sums[i] * t
            + self.points[i] * (0.5 * t * t)
            + slope * (t * t * t / 6.0);
        // the first integral ends where it began, so each round adds the same to the second
        let whole = self.sums_twice[self.sums_twice.len() - 1];
        (once, twice + whole * round)
    }

    /// How well `b` fits when it starts at this share of `self`, and how that changes with the share
    ///
    /// The fit is the mean of the products of points that meet. It is highest where the mean square
    /// of their distances is lowest, wherever and however large both are
    fn fit(&self, b: &Self, start: f64) -> Result<(f64, f64), Limit> {
        step(b.points.len())?;
        let (mut fit, mut change) = (0.0, 0.0);
        let mut last = self.sums_at(start);
        for j in 0..b.points.len() - 1 {
            let h = b.shares[j + 1] - b.shares[j];
            let next = self.sums_at(start + b.shares[j + 1]);
            if h > 0.0 {
                let slope = (b.points[j + 1] - b.points[j]) * (1.0 / h);
                change -= slope.dot(next.0 - last.0);
                fit -= slope.dot(next.1 - last.1);
            }
            last = next;
        }
        Ok((fit, change))
    }
}

/// The share of the first polygon where the second one has to start for the shortest walls between
/// them
///
/// If several are as good, the second turns counterclockwise around `up`, so that equal outlines
/// side by side turn the same way
pub(crate) fn best_start(first: &[V3], second: &[V3], up: V3) -> Result<f64, Limit> {
    let (a, b) = (WayAround::new(first), WayAround::new(second));
    let share = |i: usize| i as f64 / START_TRIES as f64;
    let changes = (0..START_TRIES)
        .map(|i| Ok(a.fit(&b, share(i))?.1))
        .collect::<Result<Vec<f64>, Limit>>()?;
    let mut best = None;
    for i in 0..START_TRIES {
        // a best place lies where the fit stops rising
        if !(changes[i] >= 0.0 && changes[(i + 1) % START_TRIES] < 0.0) {
            continue;
        }
        let (mut low, mut high) = (share(i), share(i + 1));
        for _ in 0..48 {
            let middle = 0.5 * (low + high);
            if a.fit(&b, middle)?.1 >= 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        let own = a.sums_at(low + 0.25).0 - a.sums_at(low).0;
        let next = Turn {
            start: low,
            fit: a.fit(&b, low)?.0,
            angle: turn_from(own, b.sums_at(0.25).0, up),
        };
        best = Some(Turn::better(best, next));
    }
    // one that fits as it was drawn starts exactly there
    Ok(best
        .map(|b: Turn<f64>| b.start)
        .filter(|&start| start.min(1.0 - start) >= EXACT_SHARE)
        .unwrap_or(0.0))
}

/// The angle around `up` from one direction to another, above -180 degrees and up to 180
fn turn_from(a: V3, b: V3, up: V3) -> f64 {
    atan2(a.cross(b).dot(up), a.dot(b))
}

fn around_middle(places: &[V3]) -> Vec<V3> {
    let share = 1.0 / places.len() as f64;
    let middle = places.iter().fold(ORIGIN, |sum, &p| sum + p * share);
    places.iter().map(|&p| p - middle).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trig::sin_cos_degrees;
    use crate::vector::v3;

    const UP: V3 = v3(0.0, 0.0, 1.0);

    /// An egg of 24 corners, larger toward x, that starts `turn` corners further on
    fn egg(turn: usize, at: V3) -> Vec<V3> {
        let corner = |i: usize| {
            let (s, c) = sin_cos_degrees(15.0 * ((i + turn) % 24) as f64);
            at + v3((8.0 + 2.0 * c) * c, 6.0 * s, 0.0)
        };
        (0..24).map(corner).collect()
    }

    #[test]
    fn equal_outlines_meet_where_they_are_alike() {
        let first = egg(0, ORIGIN);
        let second = egg(5, v3(40.0, -3.0, 20.0));
        // corner 19 of the second is where the first one starts
        assert_eq!(best_corner(&first, &second, UP, |_| true), Ok(Some(19)));
        assert_eq!(best_corner(&first, &second, UP, |t| t == 2), Ok(Some(2)));
        assert_eq!(best_corner(&first, &second, UP, |_| false), Ok(None));
        let start = best_start(&first, &second, UP).unwrap();
        let lengths = |ring: &[V3], n: usize| -> f64 {
            ring.windows(2).take(n).map(|w| (w[1] - w[0]).len()).sum()
        };
        let whole = lengths(&first, 24) + (first[0] - first[23]).len();
        let wanted = lengths(&first, 5) / whole;
        assert!((start - wanted).abs() < 1e-9, "{start} and not {wanted}");
        // as it was drawn
        assert_eq!(best_start(&first, &egg(0, UP * 9.0), UP), Ok(0.0));
    }

    #[test]
    fn of_equal_turns_the_counterclockwise_one_wins() {
        let square = |turned: bool| -> Vec<V3> {
            let (a, b) = if turned {
                (1.0, 0.0)
            } else {
                (0.5f64.sqrt(), 0.5f64.sqrt())
            };
            vec![
                v3(a, b, 0.0),
                v3(-b, a, 0.0),
                v3(-a, -b, 0.0),
                v3(b, -a, 0.0),
            ]
        };
        // a square that is turned by an eighth fits as well either way
        assert_eq!(
            best_corner(&square(false), &square(true), UP, |_| true),
            Ok(Some(1))
        );
        assert_eq!(
            best_corner(&square(false), &square(true), UP * -1.0, |_| true),
            Ok(Some(0))
        );
    }
}
