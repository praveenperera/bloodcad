//! Which of several places goes with which of others

use super::{AS_GOOD, around_middle};
use crate::budget::{Limit, step};
use crate::trig::{hypot, sin_cos};
use crate::vector::V3;

/// A turn of less than this, in radians, changes nothing but which of two equal ways is found
const NO_TURN: f64 = 1e-4;

/// Which of the second places goes with each of the first, so that the sum of the squared distances
/// is smallest
///
/// The choice does not change when all places of one side move or grow together. `open` tells which
/// pairs are allowed. None if they do not come out even
pub(crate) fn pair_up(
    a: &[V3],
    b: &[V3],
    open: impl Fn(usize, usize) -> bool,
) -> Result<Option<Vec<usize>>, Limit> {
    let n = a.len();
    if b.len() != n {
        return Ok(None);
    }
    // around their middles, as places far from the origin would leave no digits for the distances
    let (a, b) = (around_middle(a), around_middle(b));
    let widest = |places: &[V3]| places.iter().fold(1f64, |far, p| far.max(p.len()));
    // more than all allowed pairs together can save
    let barred = 4.0 * widest(&a) * widest(&b) * (n + 1) as f64;
    let cost = |i: usize, j: usize| {
        if open(i, j) { -a[i].dot(b[j]) } else { barred }
    };
    let row = |i: usize| {
        step(n)?;
        Ok((0..n).map(|j| cost(i, j)).collect())
    };
    let costs: Vec<Vec<f64>> = (0..n).map(row).collect::<Result<_, Limit>>()?;
    let out = cheapest(&costs)?;
    let is_open = out.iter().enumerate().all(|(i, &j)| open(i, j));
    Ok(is_open.then_some(out))
}

/// The column of each row, so that the sum of their costs is smallest
///
/// The Hungarian method: rows join one by one along the cheapest chain of changes. Place 0 of the
/// prices and columns stands for none
fn cheapest(costs: &[Vec<f64>]) -> Result<Vec<usize>, Limit> {
    let n = costs.len();
    let mut row_price = vec![0.0; n + 1];
    let mut column_price = vec![0.0; n + 1];
    let mut row_of = vec![0; n + 1];
    for i in 1..=n {
        row_of[0] = i;
        let mut column = 0;
        let mut least = vec![f64::INFINITY; n + 1];
        let mut came_from = vec![0; n + 1];
        let mut done = vec![false; n + 1];
        while row_of[column] != 0 {
            step(2 * n)?;
            done[column] = true;
            let row = row_of[column];
            let mut change = f64::INFINITY;
            let mut next = 0;
            for j in (1..=n).filter(|&j| !done[j]) {
                let over = costs[row - 1][j - 1] - row_price[row] - column_price[j];
                if over < least[j] {
                    least[j] = over;
                    came_from[j] = column;
                }
                if least[j] < change {
                    change = least[j];
                    next = j;
                }
            }
            for j in 0..=n {
                if done[j] {
                    row_price[row_of[j]] += change;
                    column_price[j] -= change;
                } else {
                    least[j] -= change;
                }
            }
            column = next;
        }
        while column != 0 {
            let from = came_from[column];
            row_of[column] = row_of[from];
            column = from;
        }
    }
    let mut out = vec![0; n];
    for (j, &row) in row_of.iter().enumerate().skip(1) {
        out[row - 1] = j - 1;
    }
    Ok(out)
}

/// `pair_up` for places inside an outline whose walls turn by `turn` radians around `up`
///
/// The places go straight to the nearest ones, or turn with the outline if they fit together at
/// least as well that way. If two ways are as good, they turn counterclockwise
pub(crate) fn pair_turned(
    a: &[V3],
    b: &[V3],
    up: V3,
    turn: f64,
    open: impl Fn(usize, usize) -> bool,
) -> Result<Option<Vec<usize>>, Limit> {
    let turned = |by: f64| -> Vec<V3> { b.iter().map(|&q| rotated(q, up, by)).collect() };
    let Some(straight) = pair_up(a, &turned(-AS_GOOD), &open)? else {
        return Ok(None);
    };
    if turn.abs() < NO_TURN {
        return Ok(Some(straight));
    }
    let Some(along) = pair_up(a, &turned(-turn - AS_GOOD), &open)? else {
        return Ok(None);
    };
    let worth = |order: &[usize]| turned_worth(a, b, order, up);
    Ok(Some(
        if worth(&along) >= worth(&straight) * (1.0 - AS_GOOD) {
            along
        } else {
            straight
        },
    ))
}

/// How well the pairs fit when the second places turn around `up` as they like. Only pairs of the
/// same places compare
fn turned_worth(a: &[V3], b: &[V3], order: &[usize], up: V3) -> f64 {
    let (a, b) = (around_middle(a), around_middle(b));
    let (mut along, mut across) = (0.0, 0.0);
    for (p, &j) in a.iter().zip(order) {
        along += p.dot(b[j]);
        across += up.dot(p.cross(b[j]));
    }
    hypot(along, across)
}

fn rotated(p: V3, up: V3, angle: f64) -> V3 {
    let (s, c) = sin_cos(angle);
    p * c + up.cross(p) * s + up * (up.dot(p) * (1.0 - c))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::{ORIGIN, v3};

    #[test]
    fn places_pair_up_by_the_smallest_sum_of_squares() {
        let grid: Vec<V3> = (0..25)
            .map(|i| v3(f64::from(i % 5) * 10.0, f64::from(i / 5) * 10.0, 0.0))
            .collect();
        // the same grid, shrunk, far away and backwards
        let small: Vec<V3> = grid
            .iter()
            .rev()
            .map(|&p| p * 0.3 + v3(500.0, -80.0, 0.0))
            .collect();
        let backwards: Vec<usize> = (0..25).rev().collect();
        assert_eq!(
            pair_up(&grid, &small, |_, _| true).unwrap(),
            Some(backwards)
        );
        // 0.01 mm apart and 5 km away
        let close = [0.0, 1.0, 2.0, 3.0].map(|i| v3(0.01 * i, 0.0, 0.0));
        let away: Vec<V3> = close.iter().rev().map(|&p| p + v3(5e6, 5e6, 0.0)).collect();
        assert_eq!(
            pair_up(&close, &away, |_, _| true).unwrap(),
            Some(vec![3, 2, 1, 0])
        );
        let same: Vec<usize> = (0..25).collect();
        assert_eq!(pair_up(&grid, &small, |i, j| i == j).unwrap(), Some(same));
        assert_eq!(pair_up(&grid, &small, |i, _| i != 3).unwrap(), None);
        assert_eq!(pair_up(&grid, &[ORIGIN], |_, _| true).unwrap(), None);
    }
}
