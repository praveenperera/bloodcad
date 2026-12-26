//! The threads of a worm

use std::f64::consts::PI;
use std::sync::Arc;

use super::WormSpec;
use crate::error::{
    ShapeError,
    ShapeErrorKind::{Tangled, TooFine},
};
use crate::faces::{SmoothPatch, SurfaceAccuracy};
use crate::gear::{GearError, GearHand, ToothPlane, involute, radians};
use crate::ids::{Id, PointId, Table};
use crate::plane::Axis;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::Soup;
use crate::tolerance::{MOST_POINTS, MOST_TRIANGLES, SPECK};
use crate::trig::{acos, atan, cos, sin, sin_cos, tan};
use crate::trimmed::fit::{helical_error, helical_surface, hermite_error};
use crate::vector::{V2, V3, v2, v3};

/// The flank of a thread, an involute in a cut across the worm
struct Flank {
    half: f64,
    along: f64,
    angle: f64,
    base: f64,
}

/// Sampled half-thread profile paired with its exact defining involute flank
pub(super) struct WormThread {
    half: Vec<V2>,
    flank: Flank,
}

impl Flank {
    /// Half the thickness of the thread along the worm at this radius
    fn at(&self, r: f64) -> f64 {
        self.half + self.along * (involute(self.angle) - involute(acos(self.base / r)))
    }

    /// Derivative of the half thickness with respect to radius
    fn slope(&self, r: f64) -> f64 {
        -self.along * ((r - self.base) * (r + self.base)).sqrt() / (self.base * r)
    }

    /// Cubic Hermite remainder over the full interval, largest near the root
    fn error(&self, r: f64, width: f64) -> f64 {
        // the magnitude of the fourth derivative decreases for r > base
        let d = (r - self.base) * (r + self.base);
        let r2 = r * r;
        let fourth =
            self.along * self.base / d.sqrt() * (6.0 / (r2 * r2) + 3.0 / (r2 * d) + 3.0 / (d * d));
        hermite_error(width, fourth)
    }
}

/// A radial cubic spline and its deviation from the defining involute
struct FlankFit {
    knots: Vec<f64>,
    controls: Vec<V3>,
    error: f64,
}

impl WormThread {
    /// The lower flank runs from root to tip. Reflection and reversal give the upper one
    fn lower_flank(&self) -> FlankFit {
        // the print mesh can span the whole flank with one chord. A single cubic then
        // adds material on every turn. Bound its axial error independently to 10 nm,
        // using the largest fourth derivative (at the root) for all uniform spans
        let inner = self.half[0].y;
        let depth = self.half[self.half.len() - 1].y - inner;
        let mut spans = (self.half.len() - 1) as u32;
        while spans < 64 && self.flank.error(inner, depth / f64::from(spans)) > 1e-5 {
            spans *= 2;
        }
        let width = depth / f64::from(spans);
        let point = |r| v3(r, 0.0, -self.flank.at(r));
        let mut knots = vec![0.0; 4];
        let mut controls = vec![point(inner)];
        let tangent = |r| v3(1.0, 0.0, -self.flank.slope(r));
        for i in 0..spans {
            let a = inner + width * f64::from(i);
            let b = inner + width * f64::from(i + 1);
            controls.extend([
                point(a) + tangent(a) * (width / 3.0),
                point(b) - tangent(b) * (width / 3.0),
                point(b),
            ]);
            knots.extend([f64::from(i + 1) / f64::from(spans); 3]);
        }
        knots.push(1.0);
        FlankFit {
            knots,
            controls,
            error: self.flank.error(inner, width),
        }
    }
}

/// `count / by`, rounded up
fn shares(count: usize, by: usize) -> usize {
    count.div_ceil(by)
}

impl WormSpec {
    /// Half a thread from its flank at the root to its tip, as the distance from the middle along
    /// the worm and the radius, together with its exact defining involute flank
    pub(super) fn thread(
        &self,
        lead_angle: f64,
        radius: f64,
        pitch: f64,
    ) -> Result<WormThread, GearError> {
        let m = self.module;
        let (inner, outer) = (radius - m * (1.0 + self.clearance), radius + m);
        // in a cut across its axis, a worm is a gear with very few and very slanted teeth
        let across = match self.plane {
            ToothPlane::Normal => sin(lead_angle),
            ToothPlane::Transverse => tan(lead_angle),
        };
        let angle = atan(tan(radians(self.pressure_angle)) / across);
        let base = radius * cos(angle);
        let has_flank = inner > base;
        if !has_flank {
            return Err(GearError::BadWorm);
        }
        let flank = Flank {
            // facets of a hollow flank stand out from it by up to the tolerance
            half: pitch / 4.0 - self.flank_thinning - self.tolerance.chord,
            along: radius * tan(lead_angle),
            angle,
            base,
        };
        let has_tip = flank.at(outer) > SPECK;
        if !has_tip {
            return Err(GearError::PointedTooth);
        }
        let has_space = flank.at(inner) < pitch / 2.0 - SPECK;
        if !has_space {
            return Err(GearError::ClosedRoot);
        }
        let mut steps = 1;
        while steps < 64 {
            let step = (outer - inner) / f64::from(steps);
            let off = (0..steps).fold(0.0_f64, |off, i| {
                let r = inner + step * f64::from(i);
                let straight = (flank.at(r) + flank.at(r + step)) / 2.0;
                off.max((flank.at(r + step / 2.0) - straight).abs())
            });
            if off <= self.tolerance.chord / 2.0 {
                break;
            }
            steps *= 2;
        }
        let half = (0..=steps)
            .map(|i| {
                let r = inner + (outer - inner) * f64::from(i) / f64::from(steps);
                v2(flank.at(r), r)
            })
            .collect();
        Ok(WormThread { half, flank })
    }

    /// A worm that is longer than `length` on both ends, with the middle of a thread on the x axis
    /// at z = 0
    ///
    /// The points of its columns, one above the other, follow the thread upwards from one column to
    /// the next. After each start, they jump back by one thread
    pub(super) fn screw(
        &self,
        worm_thread: &WormThread,
        pitch: f64,
        length: f64,
    ) -> Result<Solid, ShapeError> {
        let half = &worm_thread.half;
        let starts = self.starts;
        let around = self.tolerance.facets(half[half.len() - 1].y, 2.0 * PI);
        if around > MOST_POINTS || starts > MOST_POINTS {
            return Err(TooFine.into());
        }
        let steps = shares(around, starts).max(shares(4, starts));
        let columns = steps * starts;
        // one thread from the middle of the space below it
        let mut thread = vec![v2(-pitch / 2.0, half[0].y)];
        thread.extend(half.iter().map(|p| v2(-p.x, p.y)));
        thread.extend(half.iter().rev());
        let rows = thread.len();
        let threads = (length / pitch).ceil() + 4.0;
        let is_small = threads * rows as f64 * columns as f64 * 2.0 <= MOST_TRIANGLES as f64;
        if !is_small {
            return Err(TooFine.into());
        }
        let count = threads as usize;

        let hand = match self.hand {
            GearHand::Right => 1.0,
            GearHand::Left => -1.0,
        };
        let mut points: Table<PointId, _> = Table::new();
        // the first point of every column
        let mut foot = Vec::with_capacity(columns);
        for k in 0..columns {
            foot.push(points.len());
            let (s, c) = sin_cos(hand * 2.0 * PI * k as f64 / columns as f64);
            let rise = pitch * (k % steps) as f64 / steps as f64;
            // the column where a start ends and the next begins has the thread of both
            let last = rows * if k % steps == 0 { count + 1 } else { count };
            for i in 0..=last {
                let p = thread[i % rows];
                points.push(v3(
                    p.y * c,
                    p.y * s,
                    p.x + rise + pitch * ((i / rows) as f64 - 2.0),
                ));
            }
        }
        // seen from the middle of a thread, no part of its outline hides another
        let low = points.push(v3(0.0, 0.0, -2.0 * pitch)).row();
        let high = points.push(v3(0.0, 0.0, (threads - 2.0) * pitch)).row();
        let mut soup = Soup::of(points);
        let m = half.len();
        let inner = half[0].y;
        let outer = half[m - 1].y;
        let col_pair = |k: usize| {
            let next = (k + 1) % columns;
            let jump = if next.is_multiple_of(steps) { rows } else { 0 };
            (foot[k], foot[next] + jump)
        };

        // root cylinder bands (row index 0 and row index 2 * m of each thread)
        soup.begin(Surface::Cylinder {
            axis: Axis::default(),
            radius: inner,
            hollow: false,
        });
        for k in 0..columns {
            let (a, b) = col_pair(k);
            for th in 0..count {
                let base = th * rows;
                for r_idx in [0usize, 2 * m] {
                    let i = base + r_idx;
                    soup.quad([a + i, b + i, b + i + 1, a + i + 1].map(PointId::new));
                }
            }
        }

        // crest cylinder band (row index m of each thread)
        soup.begin(Surface::Cylinder {
            axis: Axis::default(),
            radius: outer,
            hollow: false,
        });
        for k in 0..columns {
            let (a, b) = col_pair(k);
            for th in 0..count {
                let i = th * rows + m;
                soup.quad([a + i, b + i, b + i + 1, a + i + 1].map(PointId::new));
            }
        }

        // both flanks use the same uniform radial intervals, in opposite directions
        let fit = worm_thread.lower_flank();
        let upper: Vec<_> = fit
            .controls
            .iter()
            .rev()
            .map(|p| v3(p.x, 0.0, -p.z))
            .collect();
        let chunks_per_start = 4usize.div_ceil(starts).min(steps);
        let z_per_rad = hand * (starts as f64 * pitch) / (2.0 * PI);

        for (controls, r_start, r_end) in [(&fit.controls, 1usize, m), (&upper, m + 1, 2 * m)] {
            for th in 0..count {
                let base = th * rows;
                for st in 0..starts {
                    for chunk in 0..chunks_per_start {
                        let c0 = chunk * steps / chunks_per_start;
                        let c1 = (chunk + 1) * steps / chunks_per_start;
                        if c0 == c1 {
                            continue;
                        }
                        let k0 = st * steps + c0;
                        let k1 = st * steps + c1;
                        let theta_from = hand * 2.0 * PI * k0 as f64 / columns as f64;
                        let sweep = hand * 2.0 * PI * (k1 - k0) as f64 / columns as f64;
                        let z_from = pitch * (c0 as f64 / steps as f64) + pitch * (th as f64 - 2.0);
                        let max_error = fit.error + helical_error(outer, sweep, z_per_rad);
                        if max_error <= self.tolerance.chord
                            && let Some(spline) = helical_surface(
                                3,
                                fit.knots.clone(),
                                controls,
                                outer,
                                theta_from,
                                sweep,
                                z_from,
                                z_per_rad,
                            )
                        {
                            soup.begin_patch(SmoothPatch::from_spline(
                                Arc::new(spline),
                                true,
                                SurfaceAccuracy::Approximate { max_error },
                            ));
                        } else {
                            soup.begin(Surface::Free);
                        }
                        for k in k0..k1 {
                            let (a, b) = col_pair(k);
                            for r_idx in r_start..r_end {
                                let i = base + r_idx;
                                soup.quad([a + i, b + i, b + i + 1, a + i + 1].map(PointId::new));
                            }
                        }
                    }
                }
            }
        }

        // end fan caps (trimmed away when WormSpec::worm intersects with the sleeve)
        soup.begin(Surface::Free);
        let top = rows * count;
        for k in 0..columns {
            let next = (k + 1) % columns;
            let jump = if next.is_multiple_of(steps) { rows } else { 0 };
            let (a, b) = (foot[k], foot[next] + jump);
            soup.triangle([low, b, a].map(PointId::new));
            soup.triangle([high, a + top, b + top].map(PointId::new));
            if jump > 0 {
                for i in 0..rows {
                    soup.triangle([low, foot[next] + i, foot[next] + i + 1].map(PointId::new));
                    soup.triangle(
                        [high, foot[next] + top + i + 1, foot[next] + top + i].map(PointId::new),
                    );
                }
            }
        }
        if hand < 0.0 {
            soup.flip();
        }
        soup.orient_splines();
        let s = soup.into_solid()?;
        match s.self_crossing()? {
            Some(place) => Err(Tangled.at(place)),
            None => Ok(s),
        }
    }
}
