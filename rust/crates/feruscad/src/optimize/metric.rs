//! Objective measurements and their provenance.

use std::time::Duration;

use serde::Serialize;

use super::ProblemError;
use crate::{Density, PrintedPiece, Verdict, Verified};

/// An objective to minimize.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    /// Sum of the volumes of the pieces that print, in mm³.
    Volume,
    /// Filament mass in grams.
    Mass,
    /// Material cost in the currency of the price input.
    Cost,
    /// Tallest printed piece in millimeters.
    Height,
    /// Sliced or estimated seconds when available, otherwise a height proxy in millimeters.
    PrintTime,
}

impl Objective {
    pub(super) fn uses_slicer(self) -> bool {
        matches!(self, Self::Mass | Self::Cost | Self::PrintTime)
    }
}

/// What an objective measurement is based on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricBasis {
    /// Volume of the facets that print.
    SolidVolume,
    /// Fully solid volume times the configured filament density.
    RoughSolidMass,
    /// Fully solid mass times the configured filament price.
    RoughMaterialCost,
    /// Height of the tallest printed piece.
    PrintedHeight,
    /// Height of the tallest piece as a proxy for print time.
    HeightProxy,
    /// Time from a custom estimator.
    EstimatedTime,
    /// Filament mass from a slicer.
    SlicedMass,
    /// Sliced filament mass times the configured filament price.
    SlicedMaterialCost,
    /// Print time from a slicer.
    SlicedTime,
}

impl MetricBasis {
    /// A human-readable description.
    pub fn label(self) -> &'static str {
        match self {
            Self::SolidVolume => "solid facet volume",
            Self::RoughSolidMass => "rough solid mass",
            Self::RoughMaterialCost => "rough solid material cost",
            Self::PrintedHeight => "tallest printed piece",
            Self::HeightProxy => "height proxy for print time",
            Self::EstimatedTime => "estimated print time",
            Self::SlicedMass => "sliced filament mass",
            Self::SlicedMaterialCost => "sliced material cost",
            Self::SlicedTime => "sliced print time",
        }
    }
}

/// A score in a known unit with its provenance.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Metric {
    /// Numeric score, minimized within the stated basis.
    pub value: f64,
    /// Unit of the score.
    pub unit: &'static str,
    /// Source of the score.
    pub basis: MetricBasis,
}

impl Metric {
    pub(super) fn new(value: f64, basis: MetricBasis) -> Option<Self> {
        use MetricBasis::*;
        let unit = match basis {
            SolidVolume => "mm³",
            RoughSolidMass | SlicedMass => "g",
            PrintedHeight | HeightProxy => "mm",
            RoughMaterialCost | SlicedMaterialCost => "currency units",
            EstimatedTime | SlicedTime => "s",
        };
        (value.is_finite() && value >= 0.0).then_some(Self { value, unit, basis })
    }
}

/// Filament assumptions for rough mass and material cost.
#[derive(Clone, Copy, Debug)]
pub struct Material {
    /// Uniform density for all slots. The default is a PLA-like 1.24 g/cm³.
    pub density: Density,
    /// Price per kilogram in a caller-selected currency. Required to score cost.
    pub price_per_kg: Option<f64>,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            density: Density::grams_per_cm3(1.24),
            price_per_kg: None,
        }
    }
}

impl Material {
    pub(super) fn validate(self) -> Result<(), ProblemError> {
        let density = self.density.in_grams_per_cm3();
        if density.is_finite()
            && density > 0.0
            && self
                .price_per_kg
                .is_none_or(|price| price.is_finite() && price >= 0.0)
        {
            Ok(())
        } else {
            Err(ProblemError::InvalidMaterial)
        }
    }

    pub(super) fn rough(self, goal: Objective, pieces: &[PrintedPiece]) -> Option<Metric> {
        use MetricBasis::*;
        let volume = || {
            pieces
                .iter()
                .map(|piece| piece.volume)
                .sum::<crate::Volume>()
        };
        let mass = || (volume() * self.density).in_grams();
        let height = || {
            pieces
                .iter()
                .map(|piece| piece.size.z.in_mm())
                .max_by(f64::total_cmp)
        };
        match goal {
            Objective::Volume => Metric::new(volume().in_mm3(), SolidVolume),
            Objective::Mass => Metric::new(mass(), RoughSolidMass),
            Objective::Cost => Metric::new(mass() / 1000.0 * self.price_per_kg?, RoughMaterialCost),
            Objective::Height => Metric::new(height()?, PrintedHeight),
            Objective::PrintTime => Metric::new(height()?, HeightProxy),
        }
    }

    pub(super) fn sliced(self, goal: Objective, slice: &Slice) -> Option<Metric> {
        use MetricBasis::*;
        let mass = || {
            slice
                .mass_grams
                .filter(|mass| mass.is_finite() && *mass >= 0.0)
        };
        match goal {
            Objective::Mass => Metric::new(mass()?, SlicedMass),
            Objective::Cost => {
                Metric::new(mass()? / 1000.0 * self.price_per_kg?, SlicedMaterialCost)
            }
            Objective::PrintTime => Metric::new(slice.time?.as_secs_f64(), SlicedTime),
            _ => None,
        }
    }
}

/// A print-time estimate and the assumptions or reason it was unavailable.
#[derive(Clone, Debug)]
pub struct Estimate {
    /// Predicted time, when the estimator has sufficient evidence.
    pub time: Option<Duration>,
    /// The basis for the estimate.
    pub detail: String,
}

/// Optional print-time model for an already verified build.
pub trait Estimator {
    /// Estimate a print's duration. Return within the supplied remaining time.
    fn estimate(&self, design: &Verified, remaining: Duration) -> Estimate;
}

/// A slicer's measurements and verdict for the exact verified geometry.
#[derive(Clone, Debug)]
pub struct Slice {
    /// All slicer checks must hold for a candidate to be feasible.
    pub verdict: Verdict,
    /// Slicer and profile identification or the reason there is no verdict.
    pub detail: String,
    /// Total loaded filament used in grams, including supports if printed.
    pub mass_grams: Option<f64>,
    /// Total duration for all plates.
    pub time: Option<Duration>,
    /// Slicer warnings.
    pub warnings: Vec<String>,
}

/// Optional check of the verified geometry with a headless slicer.
pub trait SlicerCheck {
    /// Check the exact build. Implementations must enforce the remaining time, including
    /// cancelling subprocesses, and return `NotClear` on an incomplete run.
    fn check(&self, design: &Verified, remaining: Duration) -> Slice;
}
