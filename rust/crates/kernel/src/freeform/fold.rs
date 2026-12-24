//! Where the rows or columns of a surface stop and run back over the way they came
//!
//! Facets follow how far a surface leaves its tangent plane, and a straight wall that turns back
//! does not leave it. So they would step over the fold and give a wall that ends too early

use super::net::{Net, Pole};
use crate::budget::{Limit, step};
use crate::vector::{ORIGIN, V3};

/// A path that turns back within this length turns at once. A tight bend turns bit by bit when seen
/// from this close
const SAME_PLACE: f64 = 1e-6;
/// Shorter steps between control points come from rounding, so they show no way to go
const STILL: f64 = 1e-10;
/// How often a strip of a surface is halved, across and along, to find the part that turns back
const HALVINGS: usize = 5;

/// Two paths that meet closer to straight back than this turn back there
const STRAIGHT_BACK: f64 = -0.999_999;

/// The control points of a Bezier curve
type Curve = Vec<Pole>;

/// One piece of a surface with the paths that may turn back, each through `path + 1` control points
///
/// `poles` has the numbers for one step along the paths after the other, `across + 1` for each
#[derive(Clone)]
struct Patch {
    path: usize,
    across: usize,
    poles: Vec<Pole>,
}

impl Net {
    /// Where a path along the columns or the rows turns back
    ///
    /// No fold along a path is too short to be found. One that is narrower than a thirty-second of
    /// a piece may be missed. Fails only when the budget is used up
    pub(crate) fn turns_back(&self) -> Result<Option<V3>, Limit> {
        let (rows, columns) = (self.pieces_up(), self.pieces_along());
        let up = |c: usize| (0..rows).map(|r| self.patch_up(r, c)).collect();
        let along = |r: usize| (0..columns).map(|c| self.patch_along(r, c)).collect();
        for c in 0..columns {
            if let Some(at) = fold_in(up(c))? {
                return Ok(Some(at));
            }
        }
        for r in 0..rows {
            if let Some(at) = fold_in(along(r))? {
                return Ok(Some(at));
            }
        }
        Ok(None)
    }

    fn patch_up(&self, row: usize, column: usize) -> Patch {
        self.patch(
            row,
            column,
            [self.degree_up, self.along],
            [self.degree_along, 1],
        )
    }

    fn patch_along(&self, row: usize, column: usize) -> Patch {
        self.patch(
            row,
            column,
            [self.degree_along, 1],
            [self.degree_up, self.along],
        )
    }

    /// `path` and `across` hold the degree that way and how far apart two poles lie that way
    fn patch(
        &self,
        row: usize,
        column: usize,
        [path, on]: [usize; 2],
        [across, aside]: [usize; 2],
    ) -> Patch {
        let first = row * self.degree_up * self.along + column * self.degree_along;
        let poles = (0..=path)
            .flat_map(|i| (0..=across).map(move |j| first + i * on + j * aside))
            .map(|p| self.poles[p])
            .collect();
        Patch {
            path,
            across,
            poles,
        }
    }
}

/// The two halves of a Bezier curve
fn halves(curve: &[Pole]) -> [Curve; 2] {
    let last = curve.len() - 1;
    let mut rest = curve.to_vec();
    let mut first = vec![curve[0]];
    let mut second = vec![curve[last]];
    for left in 0..last {
        for i in 0..last - left {
            rest[i] = rest[i].mix(rest[i + 1], 0.5);
        }
        first.push(rest[0]);
        second.push(rest[last - left - 1]);
    }
    second.reverse();
    [first, second]
}

impl Patch {
    /// The path at a place across, given by the number of its control points there
    fn curve(&self, across: usize) -> Curve {
        let row = self.across + 1;
        self.poles[across..].iter().step_by(row).copied().collect()
    }

    fn with(&self, poles: Vec<Pole>) -> Self {
        Self {
            path: self.path,
            across: self.across,
            poles,
        }
    }

    fn halves_along(&self) -> [Self; 2] {
        let (mut a, mut b) = (self.poles.clone(), self.poles.clone());
        for j in 0..=self.across {
            let [first, second] = halves(&self.curve(j));
            for i in 0..=self.path {
                a[i * (self.across + 1) + j] = first[i];
                b[i * (self.across + 1) + j] = second[i];
            }
        }
        [self.with(a), self.with(b)]
    }

    fn halves_across(&self) -> [Self; 2] {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for row in self.poles.chunks_exact(self.across + 1) {
            let [first, second] = halves(row);
            a.extend(first);
            b.extend(second);
        }
        [self.with(a), self.with(b)]
    }

    /// Whether some part of the piece has steps between control points that do not all go one way.
    /// Every path goes on where they do, as it goes no other way than they do
    fn may_turn(&self, halvings: usize) -> bool {
        let row = self.across + 1;
        let steps: Vec<V3> = self
            .poles
            .iter()
            .zip(&self.poles[row..])
            .map(|(&p, &q)| step_between(p, q))
            .filter(|s| s.len() > STILL)
            .collect();
        if go_one_way(&steps) {
            return false;
        }
        halvings == 0
            || self
                .halves_along()
                .iter()
                .any(|half| half.may_turn(halvings - 1))
    }
}

fn step_between(p: Pole, q: Pole) -> V3 {
    q.place() - p.place()
}

fn go_one_way(steps: &[V3]) -> bool {
    let sum = steps.iter().fold(ORIGIN, |sum, &s| sum + s);
    steps.iter().all(|s| s.dot(sum) > 0.0)
}

/// The steps of cutting a patch in half
const HALVED: usize = 32;

/// Where a path of a strip turns back. The pieces of the strip follow each other along the paths
fn fold_in(strip: Vec<Patch>) -> Result<Option<V3>, Limit> {
    let paths =
        |part: &[Patch], j: usize| -> Vec<Curve> { part.iter().map(|p| p.curve(j)).collect() };
    let Some(across) = strip.first().map(|p| p.across) else {
        return Ok(None);
    };
    if let Some(at) = [0, across]
        .into_iter()
        .find_map(|j| fold_on(&paths(&strip, j)))
    {
        return Ok(Some(at));
    }
    let mut todo = vec![(strip, HALVINGS)];
    while let Some((part, halvings)) = todo.pop() {
        step(HALVED * part.len())?;
        if !part.iter().any(|p| p.may_turn(HALVINGS)) {
            continue;
        }
        let (left, right): (Vec<Patch>, Vec<Patch>) = part
            .iter()
            .map(|p| {
                let [a, b] = p.halves_across();
                (a, b)
            })
            .unzip();
        if let Some(at) = fold_on(&paths(&right, 0)) {
            return Ok(Some(at));
        }
        if halvings > 0 {
            todo.push((left, halvings - 1));
            todo.push((right, halvings - 1));
        }
    }
    Ok(None)
}

/// Where a path of Bezier curves turns back at once
///
/// A curve goes no other way than the steps between its control points, and starts and ends along the
/// first and the last of them. So it is halved until they go one way, or until it is so short that a
/// turn in it is one place
fn fold_on(path: &[Curve]) -> Option<V3> {
    let mut last: Option<V3> = None;
    for curve in path {
        // two curves may meet in a corner, which is a fold only if it goes straight back
        let mut least = STRAIGHT_BACK;
        let mut todo = vec![curve.clone()];
        while let Some(c) = todo.pop() {
            let all = c.windows(2).map(|w| step_between(w[0], w[1]));
            let length = all.clone().fold(0.0, |sum, s| sum + s.len());
            let steps: Vec<V3> = all.filter(|s| s.len() > STILL).collect();
            let (Some(&start), Some(&end)) = (steps.first(), steps.last()) else {
                continue;
            };
            let one_way = go_one_way(&steps);
            if !one_way && length > SAME_PLACE {
                let [first, second] = halves(&c);
                todo.push(second);
                todo.push(first);
                continue;
            }
            if let Some(way) = last {
                let turn = way.dot(start) / (way.len() * start.len());
                if turn < least {
                    return Some(c[0].place());
                }
            }
            if !one_way && start.dot(end) < 0.0 {
                return Some(c[0].place());
            }
            last = Some(end);
            least = 0.0;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::v3;

    /// A straight curve of two control points with a weight of 2
    fn line(p: V3, q: V3) -> Curve {
        [p, q]
            .map(|at| Pole {
                at: at * 2.0,
                weight: 2.0,
            })
            .to_vec()
    }

    #[test]
    fn a_path_that_goes_straight_back_folds_and_a_sharp_corner_does_not() {
        let tip = v3(5.0, 0.0, 0.0);
        assert_eq!(fold_on(&[line(ORIGIN, tip), line(tip, ORIGIN)]), Some(tip));
        let sharp = [line(ORIGIN, tip), line(tip, v3(0.0, 0.1, 0.0))];
        assert_eq!(fold_on(&sharp), None);
    }
}
