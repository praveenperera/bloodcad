//! Triangles that lie in one plane, before round faces are put together

use super::net::PatchId;
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::ids::{Id as _, Table, Triangle};
use crate::order::by_key;
use crate::solid::Solid;
use crate::vector::{ORIGIN, V3};

/// How often the plane of a flat piece is measured again from all triangles found so far
const FLAT_ROUNDS: usize = 4;

/// A flat piece of a solid
pub(super) struct FlatPatch {
    /// In rising order, at least one
    pub(super) triangles: Vec<Triangle>,
    pub(super) normal: V3,
    pub(super) area: f64,
    pub(super) bounds: Bounds,
}

/// All triangles of a solid in flat pieces
pub(super) struct FlatPatches {
    pub(super) pieces: Table<PatchId, FlatPatch>,
    /// The piece of each triangle
    pub(super) owner: Table<Triangle, PatchId>,
}

impl Solid {
    /// Whether a triangle lies in a plane and looks the same way
    fn lies_level(&self, t: Triangle, normal: V3, at: V3, flat: f64) -> bool {
        let mut longest = 0f64;
        for h in t.sides() {
            if (self.corner(h) - at).dot(normal).abs() > flat {
                return false;
            }
            longest = longest.max((self.corner(h.after()) - self.corner(h)).len());
        }
        // the thinner a triangle, the less its own direction means
        let m = self.normal(t);
        let slack = (4.0 * flat * longest / m.len().max(1e-300)).max(1e-3);
        slack >= 1.0 || m.dot(normal) >= 0.0 && m.cross(normal).len() <= slack * m.len()
    }

    /// Splits all triangles into patches that are flat to within `flat` mm
    pub(super) fn flat_patches(&self, flat: f64) -> Result<FlatPatches, Limit> {
        let mut owner: Table<Triangle, Option<PatchId>> =
            Table::filled(self.triangle_count(), None);
        let size = |t: Triangle| (-self.normal(t).len(), t);
        // the largest triangle gives the most reliable plane
        let mut seeds: Vec<(f64, Triangle)> = self.triangles().map(size).collect();
        seeds.sort_unstable_by(by_key);
        let mut patches: Table<PatchId, FlatPatch> = Table::new();
        let mut stack: Vec<Triangle> = Vec::new();
        for (_, seed) in seeds {
            step(1)?;
            if owner[seed].is_some() {
                continue;
            }
            let id = PatchId::new(patches.len());
            let mut normal = self.normal(seed).unit();
            let mut at = self.triangle(seed)[0];
            let mut triangles = vec![seed];
            owner[seed] = Some(id);
            for _ in 0..FLAT_ROUNDS {
                let before = triangles.len();
                stack.extend(&triangles);
                while let Some(t) = stack.pop() {
                    step(8)?;
                    for h in t.sides() {
                        let other = self.pair()[h].triangle();
                        if owner[other].is_some() || !self.lies_level(other, normal, at, flat) {
                            continue;
                        }
                        owner[other] = Some(id);
                        triangles.push(other);
                        stack.push(other);
                    }
                }
                if triangles.len() == before {
                    break;
                }
                // rounding tilts a single triangle, and all of them together much less
                let (mut sum, mut middle) = (ORIGIN, ORIGIN);
                for &t in &triangles {
                    sum = sum + self.normal(t);
                    for p in self.triangle(t) {
                        middle = middle + (p - at);
                    }
                }
                normal = sum.unit();
                at = at + middle * (1.0 / (3.0 * triangles.len() as f64));
            }
            let mut area = 0.0;
            let mut bounds = Bounds::point(at);
            for &t in &triangles {
                area += self.normal(t).len() / 2.0;
                for p in self.triangle(t) {
                    bounds = bounds.with(p);
                }
            }
            triangles.sort_unstable();
            patches.push(FlatPatch {
                triangles,
                normal,
                area,
                bounds,
            });
        }
        let owner = owner.map(|p| p.expect("each triangle was a seed or joined one"));
        Ok(FlatPatches {
            pieces: patches,
            owner,
        })
    }
}
