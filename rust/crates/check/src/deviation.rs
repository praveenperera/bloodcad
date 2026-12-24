//! How far two surfaces are apart

use rayon::prelude::*;

use crate::mesh::{Mesh, Triangle};
use crate::point::Point;
use crate::tree::Tree;

/// Distances from places spread over one surface to the nearest place on another one
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deviation {
    /// How many places were measured
    pub samples: u64,
    /// The mean distance in mm
    pub mean: f64,
    /// The largest distance in mm
    pub largest: f64,
    /// Where that is
    pub at: Point,
}

/// The places would be too many to measure
#[derive(Clone, Copy, Debug, PartialEq, thiserror::Error)]
#[error(
    "a spacing of {spacing} mm takes {places:.0} places on this surface, and at most {MOST_PLACES:.0} are measured"
)]
pub struct TooFine {
    /// The spacing that was asked for, in mm
    pub spacing: f64,
    /// How many places it takes
    pub places: f64,
}

/// The most places that are measured on one surface, which take some minutes
pub const MOST_PLACES: f64 = 2e9;

impl Mesh {
    /// The distance from places of this surface, at most `spacing` mm apart and with all corners, to another one
    pub fn deviation(&self, other: &Self, spacing: f64) -> Result<Deviation, TooFine> {
        self.deviation_from(&Tree::new(other), spacing)
    }

    /// The distance of each of these places from the surface, in mm
    pub fn distances(&self, places: &[Point]) -> Vec<f64> {
        let tree = Tree::new(self);
        let far = |&p| tree.distance2(p, f64::INFINITY).sqrt();
        places.par_iter().map(far).collect()
    }

    pub(crate) fn deviation_from(&self, tree: &Tree, spacing: f64) -> Result<Deviation, TooFine> {
        let places: f64 = self
            .triangles()
            .iter()
            .map(|t| (steps(t, spacing) + 1.0) * (steps(t, spacing) + 2.0) / 2.0)
            .sum();
        if places > MOST_PLACES || places.is_nan() {
            return Err(TooFine { spacing, places });
        }
        let parts: Vec<Deviation> = self
            .triangles()
            .par_iter()
            .map(|t| samples(t, steps(t, spacing) as u64, tree))
            .collect();
        let mut all = Deviation {
            samples: 0,
            mean: 0.0,
            largest: -1.0,
            at: self.triangles()[0].at[0],
        };
        let mut total = 0.0;
        for p in parts {
            all.samples += p.samples;
            total += p.mean * p.samples as f64;
            if p.largest > all.largest {
                (all.largest, all.at) = (p.largest, p.at);
            }
        }
        all.mean = total / all.samples as f64;
        Ok(all)
    }
}

/// Into how many pieces the sides of a triangle are cut
fn steps(t: &Triangle, spacing: f64) -> f64 {
    (t.longest() / spacing).ceil().max(1.0)
}

fn samples(t: &Triangle, steps: u64, other: &Tree) -> Deviation {
    let (u, v) = t.sides();
    let mut sum = 0.0;
    let mut out = Deviation {
        samples: 0,
        mean: 0.0,
        largest: -1.0,
        at: t.at[0],
    };
    let (mut last, mut reach) = (t.at[0], f64::INFINITY);
    for i in 0..=steps {
        for j in 0..=(steps - i) {
            let p = t.at[0]
                .along(u, i as f64 / steps as f64)
                .along(v, j as f64 / steps as f64);
            // the surface can be no farther away than from the last place plus the step between them
            let bound = reach + (p - last).len() + 1e-9;
            let gap = other.distance2(p, bound * bound).sqrt();
            (last, reach) = (p, gap);
            out.samples += 1;
            sum += gap;
            if gap > out.largest {
                (out.largest, out.at) = (gap, p);
            }
        }
    }
    out.mean = sum / out.samples as f64;
    out
}
