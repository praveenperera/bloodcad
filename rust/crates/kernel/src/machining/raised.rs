//! Drawings cut into a flat face or raised from it

use super::error::{FeatureError, FeatureErrorKind::BadSize};
use crate::affine::Affine;
use crate::chosen::ChosenFaces;
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{Section, loft};
use crate::tolerance::{LEVEL, REACH, SPECK, Tolerance};

impl Solid {
    /// Cuts a profile into a flat face, by default the one whose middle is highest
    ///
    /// The sketch origin sits on the middle of the face. [`Solid::sketch_plane`] tells which face
    /// that is, and when it fails
    pub fn pocket(
        &self,
        profile: &Profile,
        depth: f64,
        face: Option<&ChosenFaces>,
        tolerance: Tolerance,
    ) -> Result<Self, FeatureError> {
        // a hair above the face, so that rounding on a slanted one leaves no skin
        let tool = self.face_tool(profile, [-depth, self.over_face()], depth, face, tolerance)?;
        self.machined_by(&tool)
    }

    /// Raises a profile from a flat face, by default the one whose middle is highest
    ///
    /// [`Solid::sketch_plane`] tells when that fails
    pub fn boss(
        &self,
        profile: &Profile,
        height: f64,
        face: Option<&ChosenFaces>,
        tolerance: Tolerance,
    ) -> Result<Self, FeatureError> {
        // a hair into the face, so that rounding on a slanted one leaves no gap
        let tool = self.face_tool(
            profile,
            [-self.over_face(), height],
            height,
            face,
            tolerance,
        )?;
        Ok(self.union(&tool)?.proven_near(self, tool.bounds())?)
    }

    fn over_face(&self) -> f64 {
        LEVEL.max(2.0 * self.file_rounding())
    }

    /// A prism between two rising heights over a face, of which `size` is the one that was asked for
    fn face_tool(
        &self,
        profile: &Profile,
        heights: [f64; 2],
        size: f64,
        face: Option<&ChosenFaces>,
        tolerance: Tolerance,
    ) -> Result<Self, FeatureError> {
        if !(size > SPECK && size <= REACH) {
            return Err(BadSize.into());
        }
        let on = self.sketch_plane(face)?;
        let ends = heights.map(|z| Section::at_height(profile.clone(), z));
        Ok(loft(&ends, tolerance)?.moved(Affine::onto(on))?)
    }
}
