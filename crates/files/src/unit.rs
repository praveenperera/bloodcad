//! What the numbers of a file mean

use feruscad_kernel::{Affine, ShapeErrorKind::Singular, V3};

use crate::error::ImportErrorKind;

/// The unit of the numbers in a file
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say it")]
pub enum FileUnit {
    Micron,
    Millimeter,
    Centimeter,
    Inch,
    Foot,
    Meter,
}

impl FileUnit {
    /// Millimeters in one unit
    pub const fn millimeters(self) -> f64 {
        match self {
            Self::Micron => 0.001,
            Self::Millimeter => 1.0,
            Self::Centimeter => 10.0,
            Self::Inch => 25.4,
            Self::Foot => 304.8,
            Self::Meter => 1000.0,
        }
    }
}

/// Who says what the numbers of a file mean
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ScaleSource {
    /// The file names a unit or a real size
    File,
    /// The caller, whatever the file says
    Caller,
    /// Nobody. The file leaves it out, so its numbers were taken as millimeters
    Assumed,
}

/// The largest scale. A thousandth of its unit is 1 km long, so no shape fits
const MOST_SCALE: f64 = 1e9;

/// Refuses a scale that nothing fits. Numbers that large also hide whether a transform is flat
pub(crate) fn check_scale(ways: &[f64]) -> Result<(), ImportErrorKind> {
    let is_fine = ways.iter().all(|&long| long <= MOST_SCALE);
    is_fine.then_some(()).ok_or(ImportErrorKind::ScaleTooLarge)
}

/// Refuses a transform that nothing fits or that flattens what it moves. The ones around each other
/// have to be checked as one, since many small steps make a large one
pub(crate) fn check_place(at: Affine) -> Result<(), ImportErrorKind> {
    let [x, y, z] = [at.x, at.y, at.z].map(V3::len);
    check_scale(&[x, y, z])?;
    let is_solid = at.x.cross(at.y).dot(at.z).abs() > 1e-9 * x * y * z;
    is_solid
        .then_some(())
        .ok_or(ImportErrorKind::Shape(Singular.into()))
}

/// How long one unit of a drawing is
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    /// Millimeters in one unit
    pub millimeters: f64,
    /// Who says so
    pub source: ScaleSource,
}

impl Scale {
    /// The scale of a file that names no unit
    pub(crate) const ASSUMED: Self = Self {
        millimeters: 1.0,
        source: ScaleSource::Assumed,
    };
}

impl From<FileUnit> for Scale {
    /// The unit that a caller names
    fn from(unit: FileUnit) -> Self {
        Self {
            millimeters: unit.millimeters(),
            source: ScaleSource::Caller,
        }
    }
}
