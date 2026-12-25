//! Why sweeps, lofts, threads, springs and pipes are refused, and what would work

use feruscad_kernel::{self as kernel, SweepError, V3};
use feruscad_units::Length;

use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::field::InGridStep;
use crate::solid::Solid;

/// Adds the name of the step to an error of a sweep
pub(crate) trait SweptStep {
    /// For steps without a path of their own
    fn swept(self, step: &str) -> Result<Solid>;

    /// The same with a path, so that the fault names the place on it
    fn along(self, step: &str, path: &kernel::Wire) -> Result<Solid>;
}

impl SweptStep for std::result::Result<kernel::Solid, SweepError> {
    fn swept(self, step: &str) -> Result<Solid> {
        self.map(Solid::from_kernel)
            .map_err(|e| Fault::of_sweep(step, e, None))
    }

    fn along(self, step: &str, path: &kernel::Wire) -> Result<Solid> {
        self.map(Solid::from_kernel)
            .map_err(|e| Fault::of_sweep(step, e, Some(path)))
    }
}

/// The point on a path so many mm from its start
fn place_on(path: Option<&kernel::Wire>, along: f64) -> Option<V3> {
    let path = path?;
    path.at((along / path.length()).clamp(0.0, 1.0)).ok()
}

/// A length as it was measured, without the last digits that only the arithmetic made
fn measured(x: f64) -> Length {
    Length::mm((x * 1e6).round() / 1e6)
}

impl Fault {
    /// The fault for a sweep. Distances from the start of the path become places on it, where the
    /// step has one
    pub(crate) fn of_sweep(step: &str, e: SweepError, path: Option<&kernel::Wire>) -> Self {
        let plain = |code| Self::new(code, step, e.to_string());
        let on_path = |code, along| {
            let fault = plain(code);
            match place_on(path, along) {
                Some(p) => fault.at(FaultPlace::Space(p.into())),
                None => fault,
            }
        };
        match e {
            SweepError::Shape(e) => Self::of_shape(step, e),
            SweepError::Blend(e) => match Err::<(), _>(e).on_grid(step) {
                Err(fault) => fault,
                Ok(()) => plain(FaultCode::NoSeam),
            },
            SweepError::BadSize => plain(FaultCode::BadSize),
            SweepError::BadAngle => plain(FaultCode::BadAngle),
            SweepError::BadPath => plain(FaultCode::BadPath),
            SweepError::Mismatch => plain(FaultCode::BadSections),
            SweepError::TightBend {
                along,
                radius,
                least,
            } => on_path(FaultCode::BendTooTight, along)
                .at_least(measured(radius), Length::mm(least))
                .hint(
                    "bend the path less, or use a smaller drawing. A wall in a drawing that changes can need a \
                     wider bend than that",
                ),
            SweepError::TurnsBack { along } => on_path(FaultCode::BadPath, along),
            SweepError::ShortPiece {
                along,
                length,
                least,
            } => {
                on_path(FaultCode::ShortPiece, along).at_least(measured(length), Length::mm(least))
            }
            SweepError::MeetsItself { along, .. } => on_path(FaultCode::MeetsItself, along)
                .hint("move the parts of the path apart, or use a smaller drawing"),
            SweepError::NoRoom { along, .. } | SweepError::UnevenWall { along, .. } => {
                on_path(FaultCode::NoWallRoom, along).hint("use a thinner wall, or bend the path less")
            }
            SweepError::CoilsTouch { pitch, least } => plain(FaultCode::CoilsTouch)
                .at_least(measured(pitch), Length::mm(least))
                .hint("make the spring longer, or use fewer turns or thinner wire"),
            SweepError::TooLarge => plain(FaultCode::NoRoom).hint("use a smaller size"),
            SweepError::Missed => plain(FaultCode::Missed),
            SweepError::Buried => plain(FaultCode::Buried),
            SweepError::Hidden => plain(FaultCode::Blocked)
                .hint("make each area that ends on another surface on its own"),
            SweepError::Bulges { at, .. } => plain(FaultCode::Bulges)
                .at(FaultPlace::Space(at.into()))
                .hint("add an outline there, or allow more with `bulge`"),
        }
    }
}
