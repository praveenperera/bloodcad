//! B-spline curve and surface fitting for exact smooth CAD geometry

mod tube;

pub(crate) use tube::TubeFit;

use super::knots::Knots;
use super::surface::SurfaceSpline;
use crate::trig::{hypot, pow, sin_cos, tan};
use crate::vector::{V3, v3};

/// Maximum half-bandwidth supported by the banded solver (cubic B-splines need at most 3)
const MAX_BAND: usize = 3;

/// Number of columns stored per row in banded LU with partial pivoting: `kl + (kl + ku) + 1`
const BAND_STRIDE: usize = 2 * MAX_BAND + MAX_BAND + 1;

/// Banded LU factorization with partial pivoting for small-bandwidth collocation systems
struct BandedLu {
    n: usize,
    kl: usize,
    ku: usize,
    /// Upper factor rows in band storage: column `j` of row `i` is at `u[i * BAND_STRIDE + (j - i)]`
    u: Vec<f64>,
    /// Lower multipliers for column `k` elimination step `i in 1..=kl`
    l: Vec<f64>,
    piv: Vec<usize>,
}

impl BandedLu {
    /// Factors an `n x n` banded matrix with `kl` subdiagonals and `ku` superdiagonals
    ///
    /// `entries` maps `(row, col)` to its coefficient; callers only fill `|col - row| <= max(kl, ku)`
    fn factor(n: usize, kl: usize, ku: usize, mut rows: Vec<[f64; BAND_STRIDE]>) -> Option<Self> {
        debug_assert!(kl <= MAX_BAND && ku <= MAX_BAND);
        let mut piv = Vec::with_capacity(n);
        let mut l = vec![0.0; n * MAX_BAND];
        let band = kl + ku;
        for k in 0..n {
            let last = (k + kl).min(n - 1);
            // partial pivoting within column k
            let mut best = k;
            let mut best_val = rows[k][0].abs();
            for (r, row) in rows.iter().enumerate().take(last + 1).skip(k + 1) {
                let v = row[0].abs();
                if v > best_val {
                    best = r;
                    best_val = v;
                }
            }
            if best_val <= 1e-14 || !best_val.is_finite() {
                return None;
            }
            piv.push(best);
            if best != k {
                rows.swap(k, best);
            }
            let pivot = rows[k][0];
            for i in (k + 1)..=last {
                let factor = rows[i][0] / pivot;
                l[k * MAX_BAND + (i - k - 1)] = factor;
                for c in 1..=band {
                    rows[i][c - 1] = rows[i][c] - factor * rows[k][c];
                }
                rows[i][band] = 0.0;
            }
        }
        let mut u = Vec::with_capacity(n * BAND_STRIDE);
        for row in rows {
            u.extend_from_slice(&row);
        }
        Some(Self {
            n,
            kl,
            ku,
            u,
            l,
            piv,
        })
    }

    /// Solves `A * x = rhs` in place for a vector of 3D points
    fn solve_v3(&self, rhs: &mut [V3]) {
        let n = self.n;
        let band = self.kl + self.ku;
        for k in 0..n {
            let p = self.piv[k];
            if p != k {
                rhs.swap(k, p);
            }
            let last = (k + self.kl).min(n - 1);
            let rk = rhs[k];
            for i in (k + 1)..=last {
                let factor = self.l[k * MAX_BAND + (i - k - 1)];
                rhs[i] = rhs[i] - rk * factor;
            }
        }
        for k in (0..n).rev() {
            let row = &self.u[k * BAND_STRIDE..(k + 1) * BAND_STRIDE];
            let mut sum = rhs[k];
            let end = band.min(n - 1 - k);
            for c in 1..=end {
                sum = sum - rhs[k + c] * row[c];
            }
            rhs[k] = sum * (1.0 / row[0]);
        }
    }
}

/// Normalized cumulative chord-length parameters in `[0, 1]`
pub(crate) fn chord_params(points: &[V3]) -> Option<Vec<f64>> {
    let n = points.len();
    if n < 2 {
        return None;
    }
    let mut dist = Vec::with_capacity(n);
    dist.push(0.0);
    let mut total = 0.0;
    for w in points.windows(2) {
        let d = w[0].distance_to(w[1]);
        if !d.is_finite() || d <= 1e-12 {
            return None;
        }
        total += d;
        dist.push(total);
    }
    if total <= 1e-12 {
        return None;
    }
    for value in &mut dist {
        *value /= total;
    }
    dist[0] = 0.0;
    dist[n - 1] = 1.0;
    Some(dist)
}

/// Averaged chord-length parameters for a rectangular grid `grid[u][v]`
pub(crate) fn grid_params(grid: &[Vec<V3>]) -> Option<(Vec<f64>, Vec<f64>)> {
    let nu = grid.len();
    let nv = grid.first()?.len();
    if nu < 2 || nv < 2 || grid.iter().any(|row| row.len() != nv) {
        return None;
    }
    let mut u_sum = vec![0.0; nu];
    let mut u_count = 0usize;
    let mut col = Vec::with_capacity(nu);
    for j in 0..nv {
        col.clear();
        for row in grid {
            col.push(row[j]);
        }
        if let Some(p) = chord_params(&col) {
            for (s, v) in u_sum.iter_mut().zip(p) {
                *s += v;
            }
            u_count += 1;
        }
    }
    if u_count == 0 {
        return None;
    }
    for s in &mut u_sum {
        *s /= u_count as f64;
    }
    u_sum[0] = 0.0;
    u_sum[nu - 1] = 1.0;

    let mut v_sum = vec![0.0; nv];
    let mut v_count = 0usize;
    for row in grid {
        if let Some(p) = chord_params(row) {
            for (s, v) in v_sum.iter_mut().zip(p) {
                *s += v;
            }
            v_count += 1;
        }
    }
    if v_count == 0 {
        return None;
    }
    for s in &mut v_sum {
        *s /= v_count as f64;
    }
    v_sum[0] = 0.0;
    v_sum[nv - 1] = 1.0;
    Some((u_sum, v_sum))
}

/// Clamped averaging knot vector (Piegl & Tiller A9.1) for strictly increasing `params` in `[0, 1]`
pub(crate) fn clamped_knots(degree: usize, params: &[f64]) -> Vec<f64> {
    let n = params.len();
    let mut knots = Vec::with_capacity(n + degree + 1);
    knots.extend(std::iter::repeat_n(0.0, degree + 1));
    for j in 1..=(n - degree - 1) {
        let sum: f64 = params[j..j + degree].iter().sum();
        knots.push(sum / degree as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, degree + 1));
    knots
}

/// Builds and factors the banded B-spline collocation matrix for `params`
fn collocation_lu(degree: usize, params: &[f64]) -> Option<(Vec<f64>, BandedLu)> {
    let n = params.len();
    if n <= degree || degree == 0 || degree > MAX_BAND {
        return None;
    }
    let knot_vec = clamped_knots(degree, params);
    let knots = Knots::new(degree, n, &knot_vec).ok()?;
    // for clamped averaging knots, active basis indices satisfy `col in [i - degree, i + degree]`
    let kl = degree;
    let ku = degree;
    let width = kl + ku + 1;
    let mut mat = vec![[0.0; BAND_STRIDE]; n];
    for (i, &t) in params.iter().enumerate() {
        let mix = knots.mix(t);
        for k in 0..=degree {
            let col = mix.first + k;
            let share = mix.share[k];
            if share == 0.0 {
                continue;
            }
            if col + kl < i || col + kl - i >= width {
                return None;
            }
            mat[i][col + kl - i] = share;
        }
    }
    // left-align rows `0..kl` so column 0 sits at index 0 before elimination
    for (i, row) in mat.iter_mut().enumerate().take(kl.min(n)) {
        let shift = kl - i;
        for c in 0..(BAND_STRIDE - shift) {
            row[c] = row[c + shift];
        }
        row[(BAND_STRIDE - shift)..BAND_STRIDE].fill(0.0);
    }
    let lu = BandedLu::factor(n, kl, ku, mat)?;
    Some((knot_vec, lu))
}

/// Interpolates a 3D point sequence at given parameters `params` with a clamped B-spline of degree
/// `min(3, points.len() - 1)`
pub(crate) fn fit_curve_with_params(
    points: &[V3],
    params: &[f64],
) -> Option<(usize, Vec<f64>, Vec<V3>)> {
    let n = points.len();
    if n < 2 || params.len() != n {
        return None;
    }
    let degree = (n - 1).min(3);
    if degree == 1 {
        return Some((1, vec![0.0, 0.0, 1.0, 1.0], points.to_vec()));
    }
    let (knots, lu) = collocation_lu(degree, params)?;
    let mut controls = points.to_vec();
    lu.solve_v3(&mut controls);
    Some((degree, knots, controls))
}

/// Interpolates a 3D point sequence with chord-length parameterization
pub(crate) fn fit_curve(points: &[V3]) -> Option<(usize, Vec<f64>, Vec<V3>)> {
    let params = chord_params(points)?;
    fit_curve_with_params(points, &params)
}

/// Interpolates along `v` for precomputed `u`-direction B-spline control rows (`u_rows x nv`)
/// using shared `v` parameters derived from `section_rows`, preserving exact `u` curves.
/// Returns the surface and its maximum deviation bound from the walls between those curves
pub(crate) fn fit_v_over_u_controls(
    u_deg: usize,
    u_knots: &[f64],
    u_controls: &[Vec<V3>],
    section_rows: &[Vec<V3>],
    midpoints: Option<&[Vec<V3>]>,
) -> Option<(SurfaceSpline, f64)> {
    let nu = u_controls.len();
    let nv = u_controls.first()?.len();
    if nu <= u_deg || nv < 2 || u_controls.iter().any(|row| row.len() != nv) {
        return None;
    }
    let (_, v_params) = grid_params(section_rows)?;
    let v_deg = (nv - 1).min(3);
    let mut controls = u_controls.to_vec();
    let v_knots = if v_deg == 1 {
        vec![0.0, 0.0, 1.0, 1.0]
    } else {
        let (v_knots, v_lu) = collocation_lu(v_deg, &v_params)?;
        for row in &mut controls {
            v_lu.solve_v3(row);
        }
        v_knots
    };
    let spline = SurfaceSpline::new([u_deg, v_deg], &controls, u_knots, &v_knots).ok()?;
    // the u basis forms convex combinations, so a bound on every control row holds at every u
    let mut error = 0.0_f64;
    if let Some(midpoints) = midpoints {
        let params = with_midpoints(&v_params, v_params.windows(2).map(|w| (w[0] + w[1]) * 0.5));
        for ((source, fitted), mids) in u_controls.iter().zip(&controls).zip(midpoints) {
            let reference = with_midpoints(source, mids.iter().copied());
            error = error.max(row_error(spline.v(), &params, &reference, fitted));
        }
    } else if v_deg > 1 {
        for (source, fitted) in u_controls.iter().zip(&controls) {
            error = error.max(row_error(spline.v(), &v_params, source, fitted));
        }
    }
    Some((spline, error))
}

fn with_midpoints<T: Copy>(points: &[T], mids: impl Iterator<Item = T>) -> Vec<T> {
    let mut row = vec![points[0]];
    for (mid, &end) in mids.zip(&points[1..]) {
        row.extend([mid, end]);
    }
    row
}

/// Bounds the departure of a fitted row from each chord of the matched ring
fn row_error(knots: &Knots, params: &[f64], source: &[V3], fitted: &[V3]) -> f64 {
    let mut error = 0.0_f64;
    for (i, span) in params.windows(2).enumerate() {
        let (a, b) = (span[0], span[1]);
        let slope = (source[i + 1] - source[i]) * (1.0 / (b - a));
        let residual = |v| {
            let mix = knots.mix(v);
            let mut delta = slope * (a - v);
            let mut derivative = -slope;
            for j in 0..=knots.degree() {
                let p = fitted[mix.first + j] - source[i];
                delta = delta + p * mix.share[j];
                derivative = derivative + p * mix.slope[j];
            }
            (delta, derivative)
        };
        // a knot can lie inside a chord. On either side the difference is at most cubic,
        // so the four Bezier controls on each half bound even a peak away from the middle
        for k in knots.piece(a)..=knots.piece(b) {
            let lo = a.max(knots.row()[k]);
            let hi = b.min(knots.row()[k + 1]);
            if lo >= hi {
                continue;
            }
            let (left, dl) = residual(lo);
            let (mid, dm) = residual((lo + hi) * 0.5);
            let (right, dr) = residual(hi);
            let h = (hi - lo) / 6.0;
            for p in [
                left,
                left + dl * h,
                mid - dm * h,
                mid,
                mid + dm * h,
                right - dr * h,
                right,
            ] {
                error = error.max(p.len());
            }
        }
    }
    error
}

/// Extrudes a fitted curve in the x-y plane (or any 3D profile) along `+z` by `height`
pub(crate) fn extruded_spline(profile_points: &[V3], height: f64) -> Option<SurfaceSpline> {
    let (u_deg, u_knots, controls_low) = fit_curve(profile_points)?;
    let shift = v3(0.0, 0.0, height);
    let controls: Vec<Vec<V3>> = controls_low
        .into_iter()
        .map(|p| vec![p, p + shift])
        .collect();
    SurfaceSpline::new([u_deg, 1], &controls, &u_knots, &[0.0, 0.0, 1.0, 1.0]).ok()
}

/// Error of a cubic matching both values and slopes over a full interval
pub(crate) fn hermite_error(width: f64, max_fourth: f64) -> f64 {
    // max (x-a)²(x-b)² / 4! on [a,b] is (b-a)⁴ / 384
    let square = width * width;
    max_fourth * square * square / 384.0
}

/// Count, angle and tangent handle length of the cubic arcs of a helix
fn helix_steps(max_radius: f64, sweep: f64) -> (usize, f64, f64) {
    // choose span angle alpha so max_radius * (alpha / 4)^6 / 6 < 1e-9 and alpha <= 0.16 rad
    let eps_rel = 1e-9 / max_radius.max(1.0);
    let alpha_max = (4.0 * pow(6.0 * eps_rel, 1.0 / 6.0)).min(0.16);
    let spans = (sweep.abs() / alpha_max).ceil().max(1.0) as usize;
    let d = sweep / spans as f64;
    (spans, d, (4.0 / 3.0) * tan(d / 4.0))
}

/// Maximum displacement from the true helix at the same angle parameter
pub(crate) fn helical_error(max_radius: f64, sweep: f64, z_per_rad: f64) -> f64 {
    let (_, d, k) = helix_steps(max_radius, sweep);
    // the fourth derivative by angle has length r, so cubic Hermite error is <= r d⁴ / 384
    // the circular arc handles differ from Hermite handles by k - d/3 times the velocity
    // their two Bernstein weights sum to 3t(1-t), at most 3/4
    let speed = hypot(max_radius, z_per_rad);
    hermite_error(d, max_radius) + 0.75 * (k - d / 3.0).abs() * speed
}

/// C1 cubic helical sweep of a profile B-spline curve around the Z axis
///
/// The profile curve `(X(v), Y(v), Z(v))` is rotated around Z by `theta` from `theta_from` to
/// `theta_from + sweep` while rising in Z by `z_from + z_per_rad * (theta - theta_from)`.
/// [`helical_error`] bounds the displacement due to the sweep
#[allow(clippy::too_many_arguments)]
pub(crate) fn helical_surface(
    profile_deg: usize,
    profile_knots: Vec<f64>,
    profile_controls: &[V3],
    max_radius: f64,
    theta_from: f64,
    sweep: f64,
    z_from: f64,
    z_per_rad: f64,
) -> Option<SurfaceSpline> {
    if sweep.abs() <= 1e-12 || profile_controls.len() <= profile_deg {
        return None;
    }
    let (spans, d, k) = helix_steps(max_radius, sweep);

    // C1 cubic B-spline with multiplicity-2 internal knots has 2 * spans + 2 control points
    let mut u_knots = Vec::with_capacity(2 * spans + 6);
    u_knots.extend_from_slice(&[0.0, 0.0, 0.0, 0.0]);
    for s in 1..spans {
        let u = s as f64 / spans as f64;
        u_knots.push(u);
        u_knots.push(u);
    }
    u_knots.extend_from_slice(&[1.0, 1.0, 1.0, 1.0]);

    let mut helix_u = Vec::with_capacity(2 * spans + 2);
    for s in 0..spans {
        let a0 = theta_from + s as f64 * d;
        let a1 = a0 + d;
        let (s0, c0) = sin_cos(a0);
        let (s1, c1) = sin_cos(a1);
        let z0 = z_from + (a0 - theta_from) * z_per_rad;
        let z1 = z_from + (a1 - theta_from) * z_per_rad;
        if s == 0 {
            helix_u.push((c0, s0, z0));
        }
        helix_u.push((c0 - k * s0, s0 + k * c0, z0 + k * z_per_rad));
        helix_u.push((c1 + k * s1, s1 - k * c1, z1 - k * z_per_rad));
        if s + 1 == spans {
            helix_u.push((c1, s1, z1));
        }
    }

    let controls: Vec<Vec<V3>> = helix_u
        .into_iter()
        .map(|(c, s, h)| {
            profile_controls
                .iter()
                .map(|&p| v3(p.x * c - p.y * s, p.x * s + p.y * c, p.z + h))
                .collect()
        })
        .collect();

    SurfaceSpline::new([3, profile_deg], &controls, &u_knots, &profile_knots).ok()
}

/// Determines `outward` orientation of a `SurfaceSpline` against a sample point and outward mesh
/// normal, returning `None` when the surface normal is undefined or perpendicular to the mesh
pub(crate) fn spline_outward(
    spline: &SurfaceSpline,
    sample_point: V3,
    mesh_normal: V3,
) -> Option<bool> {
    let gap = spline.gap(sample_point, true)?;
    let dot = gap.way.dot(mesh_normal);
    (dot.abs() > 1e-6).then_some(dot > 0.0)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::{FRAC_PI_2, PI};

    use super::*;

    #[test]
    fn cubic_curve_interpolates_every_sample_point() {
        let pts: Vec<V3> = (0..12)
            .map(|i| {
                let t = i as f64 / 11.0 * PI;
                let (st, ct) = sin_cos(t);
                v3(5.0 * ct, 5.0 * st, 2.0 * t)
            })
            .collect();
        let params = chord_params(&pts).unwrap();
        let (deg, knots, controls) = fit_curve_with_params(&pts, &params).unwrap();
        let rows: Vec<Vec<V3>> = controls
            .into_iter()
            .map(|p| vec![p, p + v3(0.0, 0.0, 1.0)])
            .collect();
        let surface = SurfaceSpline::new([deg, 1], &rows, &knots, &[0.0, 0.0, 1.0, 1.0]).unwrap();
        let query = surface.query(true);
        for &p in &pts {
            assert!(query.distance(p) < 1e-11, "distance {}", query.distance(p));
        }
    }

    #[test]
    fn helical_surface_meets_cylinder_and_helix_within_nanometer() {
        let r_in = 4.0;
        let r_out = 6.0;
        let pitch = 2.0;
        let z_per_rad = pitch / (2.0 * PI);
        let spline = helical_surface(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            &[v3(r_in, 0.0, 0.0), v3(r_out, 0.0, 0.5)],
            r_out,
            0.3,
            FRAC_PI_2,
            1.0,
            z_per_rad,
        )
        .unwrap();
        let query = spline.query(true);
        for s in 0..=20 {
            let theta = 0.3 + FRAC_PI_2 * s as f64 / 20.0;
            let (si, co) = sin_cos(theta);
            let z_shift = 1.0 + (theta - 0.3) * z_per_rad;
            for k in 0..=5 {
                let v = k as f64 / 5.0;
                let r = r_in + (r_out - r_in) * v;
                let p = v3(r * co, r * si, 0.5 * v + z_shift);
                let d = query.distance(p);
                assert!(d < 1e-8, "helical error {d} at s={s}, k={k}");
            }
        }
    }

    #[test]
    fn rational_tube_halves_are_exact_circles_and_share_seams() {
        let mut centers = Vec::new();
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for i in 0..=16 {
            let t = i as f64 / 16.0 * PI;
            let (s, c) = sin_cos(t);
            centers.push(v3(10.0 * c, 10.0 * s, 3.0 * t));
            let radial = v3(c, s, 0.0);
            let tangent = v3(-10.0 * s, 10.0 * c, 3.0).unit();
            let binormal = tangent.cross(radial).unit();
            xs.push(radial * 1.2);
            ys.push(binormal * 1.2);
        }
        let [h0, h1] = TubeFit::new(&centers, &xs, &ys).unwrap().halves().unwrap();
        let q0 = h0.query(true);
        let q1 = h1.query(true);
        for i in 0..centers.len() {
            for k in 0..=8 {
                let a = k as f64 / 8.0 * PI;
                let (sa, ca) = sin_cos(a);
                let p0 = centers[i] + xs[i] * ca + ys[i] * sa;
                let p1 = centers[i] - xs[i] * ca - ys[i] * sa;
                assert!(q0.distance(p0) < 1e-11, "h0 err {}", q0.distance(p0));
                assert!(q1.distance(p1) < 1e-11, "h1 err {}", q1.distance(p1));
            }
        }
        // seam boundary curves at v=0 and v=1 match between both halves
        let b0 = h0.boundary_curves();
        let b1 = h1.boundary_curves();
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!(b0[2].evaluate(t).distance_to(b1[3].evaluate(t)) < 1e-12);
            assert!(b0[3].evaluate(t).distance_to(b1[2].evaluate(t)) < 1e-12);
        }
    }
}
