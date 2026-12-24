//! What a plane leaves of a solid on each side

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::plane::Plane;
use crate::solid::Solid;

/// Both sides of a solid that a plane cut through
///
/// A side is `None` where the plane leaves nothing of the solid. Each may have several bodies,
/// which [`Solid::bodies`] separates
#[derive(Clone, Debug)]
pub struct Halves {
    /// The side that the normal points to
    pub front: Option<Solid>,
    /// The side behind the plane
    pub back: Option<Solid>,
}

impl Solid {
    /// Cuts the solid along a plane
    pub fn halved(&self, by: Plane) -> Result<Halves, ShapeError> {
        let block = self.half_space(by)?;
        Ok(Halves {
            front: left_over(self.intersect(&block))?,
            back: left_over(self.cut(&block))?,
        })
    }
}

/// Nothing left of a Boolean is an answer, and any other refusal is not
pub(crate) fn left_over(made: Result<Solid, ShapeError>) -> Result<Option<Solid>, ShapeError> {
    match made {
        Ok(s) => Ok(Some(s.proven_made()?)),
        Err(e) if e.kind == Nothing => Ok(None),
        Err(e) => Err(e),
    }
}
