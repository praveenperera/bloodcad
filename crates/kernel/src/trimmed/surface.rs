//! The exact surfaces of faces, before they become triangles

use super::edge_spline::EdgeSpline;
use super::knots::{Knots, Mix, check_controls, even_weights};
use super::sheet::SplineSheet;
use crate::affine::Affine;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Degenerate, Mismatch, Singular},
};
use crate::surface::Surface;
use crate::surface::beside::RoundGap;
use crate::tolerance::{SPECK, Tolerance};
use crate::vector::{ORIGIN, V3};

/// The exact surface of a face, before it becomes triangles
#[derive(Clone, Debug, PartialEq)]
#[expect(missing_docs, reason = "the variants explain their fields")]
pub enum TrimmedSurface {
    /// One of the five plain ones: `Flat`, `Cylinder`, `Cone`, `Sphere` or `Torus`
    Plain(Surface),
    /// A free shape. `outward` means that u cross v points away from the material
    Spline {
        spline: SurfaceSpline,
        outward: bool,
    },
}

impl TrimmedSurface {
    /// What a solid keeps on record about it
    pub(super) fn record(&self) -> Surface {
        match self {
            Self::Plain(s) => *s,
            Self::Spline { .. } => Surface::Free,
        }
    }

    /// The same surface with the material on its other side
    pub(super) fn other_side(&self) -> Self {
        match self {
            Self::Plain(s) => Self::Plain(s.flipped()),
            Self::Spline { spline, outward } => Self::Spline {
                spline: spline.clone(),
                outward: !outward,
            },
        }
    }

    /// What it takes to find places on a free shape, and none for a plain one
    pub(super) fn sheet(&self, tolerance: Tolerance) -> Option<SplineSheet> {
        match self {
            Self::Plain(_) => None,
            Self::Spline { spline, outward } => Some(SplineSheet::new(spline, *outward, tolerance)),
        }
    }
}

/// A spline surface with any degrees, knots and weights
///
/// It counts u over the rows of its controls, and v along each row
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSpline {
    u: Knots,
    v: Knots,
    /// Row by row, as `v` counts
    controls: Vec<V3>,
    weights: Vec<f64>,
}

/// A place on a surface, and how it moves with u and with v
#[derive(Clone, Copy, Debug)]
pub(super) struct SurfacePlace {
    pub(super) at: V3,
    pub(super) by_u: V3,
    pub(super) by_v: V3,
}

/// A first look at a surface takes no more places than this, or one for each control
const MOST_LOOKS: usize = 250_000;

impl SurfaceSpline {
    /// A surface whose controls all count alike, with its degree along u and along v
    ///
    /// Takes the controls row by row. Every knot counts as often as it is there, so each direction
    /// has its degree + 1 more knots than controls
    ///
    /// Fails with `Mismatch` when the numbers do not fit together or a degree is not from 1 to 25,
    /// and with `Degenerate` when knots go back, when a piece is more than a billion times shorter
    /// than the whole, or when the surface has no width one way
    pub fn new(
        degrees: [usize; 2],
        rows: &[Vec<V3>],
        u_knots: &[f64],
        v_knots: &[f64],
    ) -> Result<Self, ShapeError> {
        let alike = vec![1.0; rows.iter().map(Vec::len).sum()];
        Self::weighted(degrees, rows, u_knots, v_knots, &alike)
    }

    /// A surface with one weight for each control, row by row, of which only the ratios count
    ///
    /// Fails like [`new`](Self::new), and with `Degenerate` too when a weight is not above zero or
    /// more than a million times smaller than another
    pub fn weighted(
        degrees: [usize; 2],
        rows: &[Vec<V3>],
        u_knots: &[f64],
        v_knots: &[f64],
        weights: &[f64],
    ) -> Result<Self, ShapeError> {
        let wide = rows.first().ok_or(Mismatch)?.len();
        let controls = rows.concat();
        if rows.iter().any(|r| r.len() != wide) || weights.len() != controls.len() {
            return Err(Mismatch.into());
        }
        check_controls(&controls)?;
        let is_apart = |a: &V3, b: &V3| a.distance_to(*b) > SPECK;
        let along_u = controls
            .iter()
            .zip(controls.iter().skip(wide))
            .any(|(a, b)| is_apart(a, b));
        let along_v = rows
            .iter()
            .any(|r| r.windows(2).any(|p| is_apart(&p[0], &p[1])));
        if !along_u || !along_v {
            return Err(Degenerate.into());
        }
        Ok(Self {
            u: Knots::new(degrees[0], rows.len(), u_knots)?,
            v: Knots::new(degrees[1], wide, v_knots)?,
            weights: even_weights(weights)?,
            controls,
        })
    }

    /// The degree along u (across rows)
    pub fn u_degree(&self) -> usize {
        self.u.degree()
    }

    /// The degree along v (along each row)
    pub fn v_degree(&self) -> usize {
        self.v.degree()
    }

    /// Every u knot as often as it counts, normalized to 0..=1 across the domain
    pub fn u_knots(&self) -> &[f64] {
        self.u.row()
    }

    /// Every v knot as often as it counts, normalized to 0..=1 across the domain
    pub fn v_knots(&self) -> &[f64] {
        self.v.row()
    }

    /// Control points arranged row by row along u
    pub fn control_rows(&self) -> Vec<&[V3]> {
        self.controls.chunks_exact(self.v.control_count()).collect()
    }

    /// Weights of the controls, row by row
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// Whether any control has a different weight from the rest
    pub fn is_rational(&self) -> bool {
        self.weights.iter().any(|&w| (w - 1.0).abs() > 1e-12)
    }

    /// Moves, turns, mirrors or stretches the spline surface
    ///
    /// Fails with `Singular` when `m` flattens space and with `OutOfReach` when any moved control
    /// leaves reach
    pub fn moved(&self, m: Affine) -> Result<Self, ShapeError> {
        if m.flattens() {
            return Err(Singular.into());
        }
        let controls: Vec<V3> = self.controls.iter().map(|&p| m.point(p)).collect();
        check_controls(&controls)?;
        Ok(Self {
            u: self.u.clone(),
            v: self.v.clone(),
            controls,
            weights: self.weights.clone(),
        })
    }

    /// The four corners of the parameter domain
    pub fn corners(&self) -> [V3; 4] {
        let (u0, u1) = (self.u.low(), self.u.high());
        let (v0, v1) = (self.v.low(), self.v.high());
        [
            self.at(u0, v0).at,
            self.at(u0, v1).at,
            self.at(u1, v0).at,
            self.at(u1, v1).at,
        ]
    }

    /// Non-degenerate isoparametric boundary curves at clamped full-domain edges of the surface
    pub fn boundary_curves(&self) -> Vec<EdgeSpline> {
        let rows = self.u.control_count();
        let cols = self.v.control_count();
        let mut out = Vec::with_capacity(4);
        let non_pole = |pts: &[V3]| {
            pts.first()
                .is_some_and(|&first| pts.iter().any(|p| p.distance_to(first) > SPECK))
        };
        // only read outer control rows when `u` is clamped over its full domain and `v` is full
        if self.u.is_clamped_full() && self.v.is_clamped_full() {
            for row_idx in [0, rows - 1] {
                let start = row_idx * cols;
                let pts = &self.controls[start..start + cols];
                let wts = &self.weights[start..start + cols];
                if non_pole(pts)
                    && let Ok(curve) =
                        EdgeSpline::weighted(self.v.degree(), pts.to_vec(), self.v.row(), wts)
                {
                    out.push(curve);
                }
            }
            for col_idx in [0, cols - 1] {
                let pts: Vec<V3> = (0..rows)
                    .map(|r| self.controls[r * cols + col_idx])
                    .collect();
                let wts: Vec<f64> = (0..rows)
                    .map(|r| self.weights[r * cols + col_idx])
                    .collect();
                if non_pole(&pts)
                    && let Ok(curve) =
                        EdgeSpline::weighted(self.u.degree(), pts, self.u.row(), &wts)
                {
                    out.push(curve);
                }
            }
        }
        out
    }

    /// Precomputed closest-point and normal evaluator for repeated queries
    pub fn query(&self, outward: bool) -> SplineQuery {
        SplineQuery(SplineSheet::new(self, outward, Tolerance::STANDARD))
    }

    /// Closest point distance and outward normal from `p` to the surface
    pub fn gap(&self, p: V3, outward: bool) -> Option<RoundGap> {
        self.query(outward).gap(p)
    }

    /// The same surface, of which only a part of v is there
    pub(super) fn with_v_ends(self, ends: (f64, f64)) -> Self {
        Self {
            v: self.v.with_ends(ends),
            ..self
        }
    }

    pub(super) fn u(&self) -> &Knots {
        &self.u
    }

    pub(super) fn v(&self) -> &Knots {
        &self.v
    }

    /// Numbers of u and of v from end to end for a first look at the surface, which can miss a bump
    /// between them if there would be very many
    pub(super) fn stops(&self) -> [Vec<f64>; 2] {
        let looks = |k: &Knots| {
            k.parted(if k.control_count() > 100 {
                1
            } else {
                k.degree() + 1
            })
        };
        let (us, vs) = (looks(&self.u), looks(&self.v));
        if us.len() * vs.len() <= MOST_LOOKS {
            [us, vs]
        } else {
            [self.u.parted(1), self.v.parted(1)]
        }
    }

    pub(super) fn at(&self, u: f64, v: f64) -> SurfacePlace {
        self.mixed(&self.u.mix(u), &self.v.mix(v))
    }

    pub(super) fn mixed(&self, a: &Mix, b: &Mix) -> SurfacePlace {
        let wide = self.v.control_count();
        let (mut at, mut by_u, mut by_v) = (ORIGIN, ORIGIN, ORIGIN);
        let (mut w, mut w_u, mut w_v) = (0.0, 0.0, 0.0);
        for i in 0..=self.u.degree() {
            let (mut row, mut turn) = (ORIGIN, ORIGIN);
            let (mut r, mut t) = (0.0, 0.0);
            let first = (a.first + i) * wide + b.first;
            for j in 0..=self.v.degree() {
                let (own, control) = (self.weights[first + j], self.controls[first + j]);
                row = row + control * (own * b.share[j]);
                turn = turn + control * (own * b.slope[j]);
                r += own * b.share[j];
                t += own * b.slope[j];
            }
            at = at + row * a.share[i];
            by_u = by_u + row * a.slope[i];
            by_v = by_v + turn * a.share[i];
            w += r * a.share[i];
            w_u += r * a.slope[i];
            w_v += t * a.share[i];
        }
        let place = at * (1.0 / w);
        SurfacePlace {
            at: place,
            by_u: (by_u - place * w_u) * (1.0 / w),
            by_v: (by_v - place * w_v) * (1.0 / w),
        }
    }

    /// The direction of u cross v, or none where u or v leads nowhere or both lead the same way
    pub(super) fn direction(&self, s: SurfacePlace) -> Option<V3> {
        let n = s.by_u.cross(s.by_v);
        let is_still = s.by_u.len() * self.u.long() <= 1e-9 || s.by_v.len() * self.v.long() <= 1e-9;
        let has_none = is_still || n.len() <= 1e-9 * s.by_u.len() * s.by_v.len();
        (!has_none).then(|| n.unit())
    }

    /// The places for each pair of these numbers, a row of v for each u
    pub(super) fn places(&self, us: &[f64], vs: &[f64]) -> Vec<SurfacePlace> {
        let row: Vec<Mix> = vs.iter().map(|&v| self.v.mix(v)).collect();
        us.iter()
            .flat_map(|&u| {
                let own = self.u.mix(u);
                row.iter().map(move |r| self.mixed(&own, r))
            })
            .collect()
    }

    /// The same surface with u and v in each other's place, so u cross v turns around
    pub(super) fn swapped(&self) -> Self {
        let (tall, wide) = (self.u.control_count(), self.v.control_count());
        let order = (0..wide).flat_map(|j| (0..tall).map(move |i| i * wide + j));
        Self {
            u: self.v.clone(),
            v: self.u.clone(),
            controls: order.clone().map(|k| self.controls[k]).collect(),
            weights: order.map(|k| self.weights[k]).collect(),
        }
    }
}

/// Precomputed evaluator for closest-point distance and outward normal on a [`SurfaceSpline`]
#[derive(Clone, Debug)]
pub struct SplineQuery(SplineSheet);

impl SplineQuery {
    /// Closest point on the bounded surface and signed tangent-plane gap along the outward normal
    pub fn closest(&self, p: V3) -> Option<(V3, RoundGap)> {
        let uv = self.0.nearest(p, None);
        let (at, normal) = self.0.faced(uv);
        let way = normal?;
        Some((
            at,
            RoundGap {
                off: (p - at).dot(way),
                way,
            },
        ))
    }

    /// Signed distance along the outward normal and the outward unit normal at the closest point
    pub fn gap(&self, p: V3) -> Option<RoundGap> {
        self.closest(p).map(|(_, gap)| gap)
    }

    /// True Euclidean distance from `p` to the bounded surface
    pub fn distance(&self, p: V3) -> f64 {
        let uv = self.0.nearest(p, None);
        self.0.at(uv).at.distance_to(p)
    }
}
