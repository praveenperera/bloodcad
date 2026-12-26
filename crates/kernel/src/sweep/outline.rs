//! The outline of a sweep at every share of the way, flat and before its size and twist

use super::error::SweepError;
use super::laws::Motion;
use super::rings::twist_steps;
use super::shaped::MatchedRings;
use super::smooth::SmoothWalls;
use crate::affine::Affine;
use crate::budget::Limit;
use crate::bulge::{LOFT_BULGE, LoftReach, Ring};
use crate::error::ShapeErrorKind::TooFine;
use crate::region::Region;
use crate::tolerance::{MOST_POINTS, Tolerance, whole_steps};
use crate::vector::{V3, v3};

/// How a profile changes between two stops of `sweep_between`
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SweepChange {
    /// On smooth curves through the outlines of all stops. Fails with `Bulges` where they swing past
    /// them by more than `bulge` mm, before any size or twist
    Smooth {
        /// How far they may
        bulge: f64,
    },
    /// Straight from stop to stop, with a crease at each
    Straight,
    /// Slowly near every stop. Two equal profiles leave a straight piece between them, such as a
    /// collar for a hose
    Eased,
}

impl SweepChange {
    /// On smooth curves that may swing past the outlines by [`LOFT_BULGE`]
    pub const SMOOTH: Self = Self::Smooth { bulge: LOFT_BULGE };
}

/// How the points of an outline go from stop to stop
enum Course {
    Straight,
    Eased,
    Smooth(SmoothWalls),
}

/// Where smooth walls swing past the outlines of the stops, as a share of the way, and by how much
#[derive(Clone, Copy, Debug)]
pub(super) struct SwingPast {
    pub(super) share: f64,
    pub(super) by: f64,
}

/// The outlines at the stops of a path, with the same number of points in each
pub(super) struct SweepOutline {
    /// The points per loop
    pub(super) outline: Vec<usize>,
    pub(super) first: Region,
    pub(super) last: Region,
    /// The shares of the stops, from 0 to 1
    pub(super) way: Vec<f64>,
    rows: Vec<Vec<V3>>,
    course: Course,
    /// How the points move from each stop to the next, over the whole path
    motion: Vec<Motion>,
    /// Shares between two stops where the outlines turn against each other
    pub(super) extra: Vec<f64>,
    /// The farthest that any point is from the path
    pub(super) reach: f64,
}

/// The farthest point from the sketch origin
fn reach_of(rows: &[Vec<V3>]) -> f64 {
    rows.iter().flatten().fold(0.0, |far, p| far.max(p.len()))
}

impl SweepOutline {
    /// The same outline all the way
    pub(super) fn still(flat: &Region) -> Self {
        let row = flat.placed(Affine::IDENTITY);
        let rows = vec![row.clone(), row];
        Self {
            outline: flat.outline(),
            first: flat.clone(),
            last: flat.clone(),
            way: vec![0.0, 1.0],
            reach: reach_of(&rows),
            rows,
            course: Course::Straight,
            motion: vec![Motion::default()],
            extra: Vec::new(),
        }
    }

    /// How many points a ring has
    pub(super) fn point_count(&self) -> usize {
        self.outline.iter().sum()
    }

    /// Outlines that change into each other at the shares `way`. `length` is that of the whole path
    pub(super) fn between(
        rings: MatchedRings,
        way: Vec<f64>,
        length: f64,
        change: SweepChange,
        tolerance: Tolerance,
    ) -> Result<Self, SweepError> {
        let MatchedRings {
            outline,
            rows,
            flats,
        } = rings;
        let course = match change {
            SweepChange::Smooth { .. } => {
                Course::Smooth(SmoothWalls::at_stops(rows.clone(), way.clone()))
            }
            SweepChange::Straight => Course::Straight,
            SweepChange::Eased => Course::Eased,
        };
        let mut motion = Vec::with_capacity(rows.len() - 1);
        let mut extra = Vec::new();
        for (w, s) in rows.windows(2).zip(way.windows(2)) {
            let h = s[1] - s[0];
            let far = w[0]
                .iter()
                .zip(&w[1])
                .fold(0f64, |far, (&a, &b)| far.max((b - a).len()));
            let own = match &course {
                Course::Straight => Motion {
                    rate: far / h,
                    bend: 0.0,
                },
                Course::Eased => Motion {
                    rate: 1.5 * far / h,
                    bend: 6.0 * far / (h * h),
                },
                Course::Smooth(walls) => {
                    let most = walls.sharpest();
                    Motion {
                        rate: far / h + most * h / 3.0,
                        bend: most,
                    }
                }
            };
            // where outlines turn against each other from stop to stop, only the way between those
            // two needs more rings
            let high: Vec<V3> = w[1].iter().map(|p| v3(p.x, p.y, length * h)).collect();
            // the change is faster at some place than on average. Two outlines within a chord of
            // each other cannot twist past it, so dividing a spline bend from other stops by
            // rounding or a tiny step must not turn a trace of twist into millions of rings
            let speed = match &course {
                Course::Straight => 1.0,
                Course::Eased => 1.5,
                Course::Smooth(_) if far > tolerance.chord => own.rate * h / far,
                Course::Smooth(_) => 1.0,
            };
            let steps = whole_steps(twist_steps(&outline, &w[0], &high, tolerance, speed));
            if steps > MOST_POINTS {
                return Err(TooFine.into());
            }
            extra.extend((1..steps).map(|j| s[0] + h * j as f64 / steps as f64));
            motion.push(own);
        }
        Ok(Self {
            outline,
            first: flats[0].clone(),
            last: flats[flats.len() - 1].clone(),
            way,
            reach: reach_of(&rows),
            rows,
            course,
            motion,
            extra,
        })
    }

    /// Where smooth walls swing past the outlines of the stops by more than allowed
    pub(super) fn swing_past(&self, allowed: f64) -> Result<Option<SwingPast>, Limit> {
        let Course::Smooth(_) = self.course else {
            return Ok(None);
        };
        // the height tells the share of the way, and rises evenly
        let rings: Vec<Vec<V3>> = self
            .rows
            .iter()
            .zip(&self.way)
            .map(|(r, &s)| r.iter().map(|p| v3(p.x, p.y, s)).collect())
            .collect();
        let flat: Vec<Ring<'_>> = rings
            .iter()
            .map(|points| Ring {
                points,
                is_tip: false,
            })
            .collect();
        let normals = vec![v3(0.0, 0.0, 1.0); rings.len()];
        let mut reach = LoftReach::new(&self.outline, &flat, &normals, &[]);
        let walls = SmoothWalls::at_stops(rings.clone(), self.way.clone());
        for k in 0..rings.len() - 1 {
            let poles = walls.poles(k);
            reach.look(poles.each_ref().map(Vec::as_slice), false, allowed)?;
        }
        Ok(reach.beyond(allowed).map(|worst| SwingPast {
            share: worst.at.z.clamp(0.0, 1.0),
            by: worst.by,
        }))
    }

    /// The outline at a share of the way
    pub(super) fn at(&self, share: f64) -> Vec<V3> {
        let inner = &self.way[1..self.way.len() - 1];
        let k = inner.partition_point(|&s| s < share);
        let h = self.way[k + 1] - self.way[k];
        let t = ((share - self.way[k]) / h).clamp(0.0, 1.0);
        let along = |t: f64| {
            self.rows[k]
                .iter()
                .zip(&self.rows[k + 1])
                .map(|(&a, &b)| a + (b - a) * t)
                .collect()
        };
        match &self.course {
            Course::Smooth(walls) => walls.ring(k, t),
            Course::Straight => along(t),
            Course::Eased => along(t * t * (3.0 - 2.0 * t)),
        }
    }

    /// The largest motion between two shares
    pub(super) fn motion_between(&self, from: f64, to: f64) -> Motion {
        let mut most = Motion::default();
        for (k, &own) in self.motion.iter().enumerate() {
            let is_before = self.way[k + 1] <= from + 1e-9 && k + 1 < self.motion.len();
            let is_after = self.way[k] >= to - 1e-9 && k > 0;
            if !is_before && !is_after {
                most = most.or(own);
            }
        }
        most
    }

    /// The shares between both ends at which the outline changes its direction at once
    pub(super) fn creases(&self) -> &[f64] {
        match self.course {
            Course::Straight => &self.way[1..self.way.len() - 1],
            Course::Eased | Course::Smooth(_) => &[],
        }
    }
}
