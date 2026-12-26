//! A circular spring wire fitted as two rational half tubes

use std::f64::consts::{FRAC_1_SQRT_2, PI};

use super::{Knots, SurfaceSpline, chord_params, collocation_lu};
use crate::trig::{cos, hypot};
use crate::vector::{ORIGIN, V3};
use crate::wire::SpaceCurve;

/// Center and two radius vectors on a common basis, shared by both halves
pub(crate) struct TubeFit {
    params: Vec<f64>,
    knots: Knots,
    guides: [Vec<V3>; 3],
}

impl TubeFit {
    /// Interpolates all three guides with the same station parameters
    pub(crate) fn new(centers: &[V3], xs: &[V3], ys: &[V3]) -> Option<Self> {
        let n = centers.len();
        if xs.len() != n || ys.len() != n {
            return None;
        }
        let params = chord_params(centers)?;
        let degree = (n - 1).min(3);
        let (row, lu) = collocation_lu(degree, &params)?;
        let knots = Knots::new(degree, n, &row).ok()?;
        let mut guides = [centers.to_vec(), xs.to_vec(), ys.to_vec()];
        for guide in &mut guides {
            lu.solve_v3(guide);
        }
        Some(Self {
            params,
            knots,
            guides,
        })
    }

    /// Two rational quadratic quarters per half, with common seams at center +/- x
    pub(crate) fn halves(&self) -> Option<[SurfaceSpline; 2]> {
        let [centers, xs, ys] = &self.guides;
        let mut weights = Vec::with_capacity(5 * centers.len());
        for _ in centers {
            weights.extend([1.0, FRAC_1_SQRT_2, 1.0, FRAC_1_SQRT_2, 1.0]);
        }
        let half = |sign| {
            let rows: Vec<_> = (0..centers.len())
                .map(|i| {
                    let (c, x, y) = (centers[i], xs[i] * sign, ys[i] * sign);
                    vec![c + x, c + x + y, c + y, c - x + y, c - x]
                })
                .collect();
            let v_knots = [0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0];
            SurfaceSpline::weighted(
                [self.knots.degree(), 2],
                &rows,
                self.knots.row(),
                &v_knots,
                &weights,
            )
            .ok()
        };
        Some([half(1.0)?, half(-1.0)?])
    }

    fn at(&self, u: f64) -> [V3; 3] {
        let mix = self.knots.mix(u);
        self.guides.each_ref().map(|guide| {
            (0..=self.knots.degree()).fold(ORIGIN, |p, i| p + guide[mix.first + i] * mix.share[i])
        })
    }

    /// Bounds both halves from station i to i+1 against the original circular wire
    pub(crate) fn error_on(
        &self,
        i: usize,
        curve: SpaceCurve,
        from: f64,
        to: f64,
        radius: f64,
    ) -> Option<f64> {
        if matches!(curve, SpaceCurve::Turn { .. }) || from >= to {
            return None;
        }
        // the velocity is quadratic. Its three Bezier controls bound its projection
        // along the middle tangent from below, hence also the speed
        let a = curve.velocity(from);
        let b = curve.velocity(to);
        let mid = curve.velocity((from + to) * 0.5);
        let handle = mid * 2.0 - (a + b) * 0.5;
        let direction = mid.unit();
        let speed = a
            .dot(direction)
            .min(handle.dot(direction))
            .min(b.dot(direction));
        if speed <= 0.0 {
            return None;
        }

        // the center error is cubic, dot products have degree at most six on each
        // knot span. For any such polynomial p, q(angle) = p(cos(angle)) satisfies
        // |q''| <= degree² max|q| by Bernstein's inequality. A maximum has zero
        // slope and is within pi/(2N) of a node. Taylor's bound gives the factor
        // below, also for vector norms by projection along a maximizing direction
        const DEGREE: usize = 6;
        const N: usize = 2 * DEGREE;
        const STEP: f64 = PI / N as f64;
        const HALF: f64 = DEGREE as f64 * STEP / 2.0;
        const FACTOR: f64 = 1.0 / (1.0 - HALF * HALF / 2.0);
        let (start, end) = (self.params[i], self.params[i + 1]);
        let mut center = 0.0_f64;
        let mut squared_radius = 0.0_f64;
        let mut axial = 0.0_f64;
        for span in self.knots.row().windows(2) {
            let (lo, hi) = (span[0].max(start), span[1].min(end));
            if lo >= hi {
                continue;
            }
            for j in 0..=N {
                let u = lo + (hi - lo) * (1.0 - cos(STEP * j as f64)) * 0.5;
                let t = from + (to - from) * ((u - start) / (end - start));
                let [c, x, y] = self.at(u);
                let v = curve.velocity(t);
                center = center.max(c.distance_to(curve.at(t)));
                // for every unit pair (s,t), bound |sx+ty|² - radius² and its axial component
                let xx = x.dot(x) - radius * radius;
                let yy = y.dot(y) - radius * radius;
                squared_radius = squared_radius.max(xx.abs().max(yy.abs()) + x.dot(y).abs());
                axial = axial.max(hypot(x.dot(v), y.dot(v)));
            }
        }
        // projecting onto the normal plane removes at most axial² from the squared
        // radius. The projected ellipse differs from the circle by at most the
        // largest radius error, |length² - radius²| / (length + radius)
        let axial = FACTOR * axial / speed;
        let radial = (FACTOR * squared_radius + axial * axial) / radius;
        Some(FACTOR * center + hypot(axial, radial))
    }
}
