//! The move of a point that takes it to a height over several planes at once

use crate::moments::{Moments, Turning};
use crate::vector::{ORIGIN, V3};

/// Two directions with a larger cosine between them than this count once
const SAME_WAY: f64 = 1.0 - 1e-10;

/// This many Jacobi rounds settle every matrix of three rows
const ROUNDS: usize = 12;

/// A direction with a smaller share of the largest value than this is fixed by no plane
const LEAST_SHARE: f64 = 1e-5;

/// The planes around a point that moves, and how far it should get along the normal of each
#[derive(Clone, Debug, Default)]
pub(crate) struct PlaneFit {
    spread: Moments,
    right: V3,
    normals: Vec<V3>,
}

impl PlaneFit {
    /// Asks for a move of `height` along a normal of length one. Each direction counts once
    pub(crate) fn add(&mut self, normal: V3, height: f64) {
        if self.normals.iter().any(|n| n.dot(normal) > SAME_WAY) {
            return;
        }
        self.normals.push(normal);
        self.spread.add(normal, 1.0);
        self.right = self.right + normal * height;
    }

    /// The directions so far
    pub(crate) fn normals(&self) -> &[V3] {
        &self.normals
    }

    /// The shortest move that fits best. Directions that no plane fixes stay where they are
    pub(crate) fn solve(&self) -> V3 {
        let mut turning = Turning::new(self.spread);
        for _ in 0..ROUNDS {
            turning.round();
        }
        let axes = turning.axes();
        let most = axes[0].value.max(axes[1].value).max(axes[2].value);
        axes.iter()
            .filter(|a| a.value > LEAST_SHARE * most)
            .fold(ORIGIN, |sum, a| {
                sum + a.axis * (a.axis.dot(self.right) / a.value)
            })
    }
}

/// Shifts a move so that it gains exactly `height` along a normal of length one
pub(crate) fn on_level(by: V3, normal: V3, height: f64) -> V3 {
    by + normal * (height - by.dot(normal))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::v3;

    fn move_over(planes: &[(V3, f64)]) -> V3 {
        let mut fit = PlaneFit::default();
        for &(normal, height) in planes {
            fit.add(normal, height);
        }
        fit.solve()
    }

    #[test]
    fn a_move_reaches_the_height_over_every_plane() {
        let (x, y, z) = (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0));
        // one plane leaves the way beside it alone, also when it is named twice
        assert!((move_over(&[(z, 2.0), (z, 2.0)]) - v3(0.0, 0.0, 2.0)).len() < 1e-12);
        assert!((move_over(&[(x, 1.0), (y, 2.0), (z, 3.0)]) - v3(1.0, 2.0, 3.0)).len() < 1e-12);
        // two that lean by 30 degrees to both sides meet farther up
        let (s, c) = (0.5, 0.75_f64.sqrt());
        let up = move_over(&[(v3(s, 0.0, c), 1.0), (v3(-s, 0.0, c), 1.0)]);
        assert!((up - v3(0.0, 0.0, 1.0 / c)).len() < 1e-12, "{up:?}");
        let level = on_level(v3(1.0, 0.0, 0.5), z, 2.0);
        assert_eq!(level, v3(1.0, 0.0, 2.0));
    }
}
