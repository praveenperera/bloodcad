//! Gears as solids

use super::{GearError, GearGeometry, GearKind, GearSpec, positive};
use crate::solid::Solid;
use crate::tolerance::Tolerance;

/// A gear around the z axis that stands on z = 0
///
/// On that plane, an external gear has a tooth on the x axis, and a ring has a space between its
/// teeth there
#[derive(Clone, Debug)]
pub struct Gear {
    /// The gear
    pub solid: Solid,
    /// Its circles and angles
    pub geometry: GearGeometry,
}

/// The hole and the facets of an external gear
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExternalGearOptions {
    /// The diameter of a hole through the middle
    pub bore: Option<f64>,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

/// The outside and the facets of a ring gear
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InternalGearOptions {
    /// The material outside the pitch circle in mm, or two modules
    pub wall: Option<f64>,
    /// How closely the facets follow the flanks
    pub tolerance: Tolerance,
}

/// A gear with teeth that point out
pub fn external_gear(
    spec: GearSpec,
    thickness: f64,
    options: ExternalGearOptions,
) -> Result<Gear, GearError> {
    let geometry = external_geometry(spec, thickness, options.bore)?;
    let bore = options.bore.map(|d| d / 2.0);
    Ok(Gear {
        solid: geometry.wound(thickness, bore, options.tolerance)?,
        geometry,
    })
}

/// The circles of a gear with teeth that point out, once its thickness and its bore fit too
pub(super) fn external_geometry(
    spec: GearSpec,
    thickness: f64,
    bore: Option<f64>,
) -> Result<GearGeometry, GearError> {
    let geometry = GearGeometry::new(spec, GearKind::External)?;
    positive(thickness, GearError::BadThickness)?;
    let most = 2.0 * geometry.root;
    match bore.map(|d| positive(d, GearError::BadBore)).transpose()? {
        Some(diameter) if diameter >= most => Err(GearError::BoreTooLarge { most }),
        _ => Ok(geometry),
    }
}

/// A ring with teeth that point in
pub fn internal_gear(
    spec: GearSpec,
    thickness: f64,
    options: InternalGearOptions,
) -> Result<Gear, GearError> {
    let geometry = GearGeometry::new(spec, GearKind::Internal)?;
    positive(thickness, GearError::BadThickness)?;
    let wall = positive(
        options.wall.unwrap_or(2.0 * spec.module),
        GearError::BadWall,
    )?;
    let outside = geometry.pitch + wall;
    if outside <= geometry.root {
        return Err(GearError::WallTooThin {
            least: geometry.root - geometry.pitch,
        });
    }
    Ok(Gear {
        solid: geometry.wound(thickness, Some(outside), options.tolerance)?,
        geometry,
    })
}
