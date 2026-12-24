//! Makes a solid of fewer triangles that stays within a proven distance of the old one

mod error;
mod ground;
mod opposite;
mod pieces;
mod plane_sum;
mod proof;
mod thinning;

use crate::budget::check_budget;
use crate::faces::Faces;
use crate::ids::Table;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::vector::V3;

pub use error::{SimplifyError, SimplifyErrorKind};

use ground::Ground;
use thinning::{Caution, Thinning};

/// How often places where the proof fails are pinned before the call gives up
const THINNING_ROUNDS: usize = 12;

/// In how many of these rounds a closer check is all that a place gets that came out too far
const CAREFUL_ROUNDS: usize = 2;

/// How [`Solid::with_fewer_triangles`] treats edges
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FewerOptions {
    /// An edge that turns by at least this many degrees stays
    ///
    /// Where the faces beside it are narrower than the allowed distance, the surface around it has to
    /// turn too, up to twice that distance away. Noise does not
    pub sharp: f64,
}

impl FewerOptions {
    /// The least distance that can be asked for, in mm. Below it, [`Solid::simplified`] is the right
    /// tool
    pub const LEAST_WITHIN: f64 = 1e-4;
    /// The largest distance that can be asked for, in mm
    pub const MOST_WITHIN: f64 = 10.0;
}

impl Default for FewerOptions {
    fn default() -> Self {
        Self { sharp: 30.0 }
    }
}

/// A solid with fewer triangles, and how far that moved its surface
#[derive(Clone, Debug)]
pub struct FewerTriangles {
    /// The new solid. Its points are points of the old one, and [`Solid::grid_error`] of every face
    /// that is not flat has grown by `farthest`
    pub solid: Solid,
    /// How many triangles went
    pub removed: usize,
    /// No point of either surface is farther than this from the other surface, in mm
    ///
    /// This is proven for every point, not measured at samples. The real distance can be a little
    /// smaller
    pub farthest: f64,
}

impl Solid {
    /// The same solid with fewer triangles, at most `within` mm away from the old surface
    ///
    /// The distance holds in both directions: no point of the new surface is farther than that from
    /// the old one, and no point of the old one is farther from the new one. Sharp edges stay edges,
    /// no new ones appear, and a flat face stays flat with its outline, which may lose points within
    /// the same distance. Where the solid or a gap is thin, the surface moves by at most a quarter of
    /// that thickness, so walls neither vanish nor touch.
    ///
    /// For dense scans and solids from fields. It cannot make a coarse solid smoother. To merge only
    /// flat faces, without moving anything, use [`Solid::simplified`]
    pub fn with_fewer_triangles(
        &self,
        within: f64,
        options: &FewerOptions,
    ) -> Result<FewerTriangles, SimplifyError> {
        if !(FewerOptions::LEAST_WITHIN..=FewerOptions::MOST_WITHIN).contains(&within) {
            return Err(SimplifyErrorKind::BadDistance.into());
        }
        if !(1.0..=90.0).contains(&options.sharp) {
            return Err(SimplifyErrorKind::BadAngle.into());
        }
        if let Some(place) = self.self_crossing() {
            return Err(SimplifyErrorKind::Tangled.at(place));
        }
        check_budget()?;
        let ground = Ground::new(self, within, options.sharp);
        check_budget()?;
        let mut caution = Caution {
            pinned: ground.corners_of_creases(),
            careful: Table::filled(self.triangle_count(), false),
        };
        let mut fault: Option<V3> = None;
        let mut reach = within;
        for round in 0..THINNING_ROUNDS {
            let mut t = Thinning::new(&ground, &caution);
            t.run()?;
            let solid = t.solid()?;
            let found = ground.judge(&solid)?;
            fault = found.fault();
            if fault.is_none() {
                // the search above is the same one, so this only guards the promise of the result
                let crossing = solid.self_crossing();
                check_budget()?;
                if !solid.has_outside_out() || crossing.is_some() {
                    fault = crossing;
                    break;
                }
                return Ok(FewerTriangles {
                    removed: self.triangle_count() - solid.triangle_count(),
                    farthest: found.farthest,
                    solid: solid.moved_by(found.farthest),
                });
            }
            // the next round leaves the points around a crossing alone, and checks distances as it
            // goes around a place that came out too far. A place that stays too far even so keeps its
            // points too. The areas grow, so that every round settles more
            let stubborn: &[V3] = if round < CAREFUL_ROUNDS {
                &[]
            } else {
                &found.far_off
            };
            for &x in found.crossings.iter().chain(stubborn) {
                for h in ground.near(x, reach).flat_map(|t| t.sides()) {
                    caution.pinned[self.corners()[h]] = true;
                }
            }
            for &x in &found.far_off {
                for t in ground.near(x, reach) {
                    caution.careful[t] = true;
                }
            }
            reach *= 2.0;
        }
        Err(SimplifyError {
            kind: SimplifyErrorKind::Unproven,
            place: fault,
        })
    }

    /// Adds how far the surface moved to the error of each face. A flat one stayed in its plane, and
    /// less than a speck is what every step may do
    fn moved_by(self, farthest: f64) -> Self {
        if farthest <= SPECK {
            return self;
        }
        let old = self.faces();
        let blur = old
            .blur
            .moved_on(self.face_count(), |f| match old.surfaces[f] {
                Surface::Flat { .. } => 0.0,
                _ => farthest,
            });
        let faces = Faces {
            blur,
            ..old.clone()
        };
        self.with_faces(faces)
    }
}
