//! Work on a finished solid: holes, pockets and raised shapes on its faces

mod drill;
mod error;
mod ground;
mod raised;
mod relief;

use crate::error::ShapeErrorKind::Nothing;
use crate::solid::Solid;

pub use drill::{DrillHead, DrillOptions};
pub use error::{FeatureError, FeatureErrorKind};
pub use relief::{ReliefOptions, relief};

/// A cut that takes less than this part of a solid, and less than 0.001 mm³, may have missed it
const HARDLY: f64 = 1e-6;

impl Solid {
    /// The solid without the tool, which has to take something away
    fn machined_by(&self, tool: &Self) -> Result<Self, FeatureError> {
        let made = self.cut(tool);
        // only where nothing seems to change is it worth the time to look whether the two meet at
        // all
        let gone = made
            .as_ref()
            .map_or(0.0, |left| self.volume() - left.volume());
        if gone < HARDLY * self.volume() + 0.001 {
            self.check_reached(tool)?;
        }
        Ok(made?.proven_near(self, tool.bounds())?)
    }

    /// Refuses a tool that misses the solid
    fn check_reached(&self, tool: &Self) -> Result<(), FeatureError> {
        match self.intersect(tool) {
            Err(e) if e.kind == Nothing => Err(FeatureErrorKind::Missed.at(tool.bounds().center())),
            _ => Ok(()),
        }
    }
}
