//! The shortest move that reaches some planes

use crate::level::Level;
use crate::vector::{ORIGIN, V3, v3};

/// Directions with a smaller sine between them give no safe way to move along one and keep the
/// place on the other
pub(super) const LEAST_TURN: f64 = 0.1;

/// Two directions closer than this are one, as a cosine of 1.5 degrees
pub(super) const ONE_WAY: f64 = 0.99966;

/// Planes that a point has to reach, to find the shortest move that does it
///
/// Holds the sums of least squares, so planes that do not quite agree share the error
#[derive(Clone, Debug, Default)]
pub(super) struct PlaneFit {
    sums: [[f64; 3]; 3],
    right: V3,
    seen: Vec<V3>,
}

impl PlaneFit {
    /// Asks for a move of `height` along the unit vector `n`. Each direction counts once
    pub(super) fn add(&mut self, n: V3, height: f64) {
        if self.seen.iter().any(|o| o.dot(n) > 1.0 - 1e-10) {
            return;
        }
        self.seen.push(n);
        let own = [n.x, n.y, n.z];
        for (row, a) in self.sums.iter_mut().zip(own) {
            for (sum, b) in row.iter_mut().zip(own) {
                *sum += a * b;
            }
        }
        self.right = self.right + n * height;
    }

    /// Whether nothing was asked for
    pub(super) fn is_free(&self) -> bool {
        self.seen.is_empty()
    }

    /// Whether a direction was asked for, or one that is as good as the same
    pub(super) fn asks_along(&self, way: V3) -> bool {
        self.seen.iter().any(|o| o.dot(way) > ONE_WAY)
    }

    /// The shortest move that fits best
    pub(super) fn solve(&self) -> V3 {
        // turns the symmetric matrix onto its axes, one pair at a time
        let mut m = self.sums;
        let mut axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for _ in 0..12 {
            for (p, q) in [(0, 1), (0, 2), (1, 2)] {
                let off = m[p][q];
                if off.abs() < 1e-300 {
                    continue;
                }
                let theta = (m[q][q] - m[p][p]) / (2.0 * off);
                let sign = if theta < 0.0 { -1.0 } else { 1.0 };
                let t = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                let turned = |a: f64, b: f64| (c * a - s * b, s * a + c * b);
                for row in &mut m {
                    (row[p], row[q]) = turned(row[p], row[q]);
                }
                for k in 0..3 {
                    (m[p][k], m[q][k]) = turned(m[p][k], m[q][k]);
                }
                for row in &mut axes {
                    (row[p], row[q]) = turned(row[p], row[q]);
                }
            }
        }
        let most = m[0][0].max(m[1][1]).max(m[2][2]);
        let mut out = ORIGIN;
        for i in 0..3 {
            // directions that no plane fixes stay where they are
            if m[i][i] <= 1e-5 * most {
                continue;
            }
            let axis = v3(axes[0][i], axes[1][i], axes[2][i]);
            out = out + axis * (axis.dot(self.right) / m[i][i]);
        }
        out
    }
}

/// The move that lies in the middle of some unit vectors, just long enough to gain 1 along each.
/// `None` if they do not all lie on one side
pub(super) fn middle_way(ways: &[V3]) -> Option<V3> {
    let mut best = None;
    let mut least = LEAST_TURN;
    // the smallest cone around them touches two or three
    for (i, &a) in ways.iter().enumerate() {
        for j in 0..i {
            let b = ways[j];
            for (k, &c) in ways.iter().enumerate().take(j + 1) {
                let axis = if k == j { a + b } else { (b - a).cross(c - a) };
                if axis.len() < 1e-12 {
                    continue;
                }
                let mut axis = axis.unit();
                let mut lean = axis.dot(a);
                if lean < 0.0 {
                    axis = axis * -1.0;
                    lean = -lean;
                }
                if lean <= least || ways.iter().any(|w| w.dot(axis) < lean - 1e-9) {
                    continue;
                }
                least = lean;
                best = Some(axis * (1.0 / lean));
            }
        }
    }
    let &first = ways.first()?;
    let is_one = || ways.iter().all(|w| w.dot(first) > 1.0 - 1e-9);
    best.or_else(|| is_one().then_some(first))
}

/// Shifts a move so that it gains exactly `height` along the unit vector `n`
pub(super) fn on_level(by: V3, n: V3, height: f64) -> V3 {
    by + n * (height - by.dot(n))
}

/// The shortest change of a move that takes it onto all these planes, whose heights count from its
/// start. Those that disagree share the error
///
/// At a seam between a cylinder and a free face, all facets around a point together would turn the
/// ridges of the cylinder
pub(super) fn on_levels_of(by: V3, planes: &[Level]) -> V3 {
    let mut fit = PlaneFit::default();
    for p in planes {
        fit.add(p.normal, p.height - p.normal.dot(by));
    }
    by + fit.solve()
}

#[cfg(test)]
mod tests {
    use super::{PlaneFit, middle_way};
    use crate::vector::{V3, v3};

    #[test]
    fn a_corner_between_facets_that_turn_along_one_line_moves_straight_up() {
        let ways = [v3(0.3, 0.0, 1.0), v3(-0.3, 0.0, 1.0), v3(0.0, 0.02, 1.0)].map(V3::unit);
        let mut far = PlaneFit::default();
        for w in ways {
            far.add(w, 1.0);
        }
        // the place on all three planes is far off to the side
        assert!(far.solve().y < -2.0);
        let way = middle_way(&ways).unwrap();
        assert!(
            way.distance_to(v3(0.0, 0.0, 1.09_f64.sqrt())) < 1e-9,
            "{way:?}"
        );
    }

    #[test]
    fn a_corner_between_facets_that_turn_both_ways_moves_to_all_of_them() {
        let (up, down) = (v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0));
        let ways = [v3(0.3, 0.0, 1.0), v3(-0.15, 0.2, 1.0), v3(-0.15, -0.2, 1.0)].map(V3::unit);
        let way = middle_way(&ways).unwrap();
        assert!(
            way.dot(ways[0]) >= 1.0 - 1e-9 && way.len() < 1.05,
            "{way:?}"
        );
        assert!(middle_way(&[up]).unwrap().distance_to(up) < 1e-12);
        assert_eq!(middle_way(&[up, down]), None);
    }
}
