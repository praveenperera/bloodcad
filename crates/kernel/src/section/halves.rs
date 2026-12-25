//! Solids cut into pieces, by planes and by other solids

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::plane::Plane;
use crate::solid::Solid;

/// What lies on both sides of a plane
#[derive(Clone, Debug)]
pub struct Halves {
    /// The side that the normal points to
    pub front: Option<Solid>,
    /// The other side
    pub back: Option<Solid>,
}

impl Solid {
    /// Cuts a solid along a plane. Each half may have several parts, which
    /// [`bodies`](Self::bodies) separates
    pub fn halved(&self, by: Plane) -> Result<Halves, ShapeError> {
        let block = self.half_space(by)?;
        Ok(Halves {
            front: unless_empty(self.intersect(&block))?,
            back: unless_empty(self.cut(&block))?,
        })
    }

    /// Cuts a solid into the pieces inside and outside of every tool. No tools leave it whole
    ///
    /// Where tools overlap, their shared part is a piece of its own
    pub fn split_by(&self, tools: &[&Self]) -> Result<Vec<Self>, ShapeError> {
        let mut row = vec![self.clone()];
        for tool in tools {
            let mut next = Vec::with_capacity(2 * row.len());
            for part in &row {
                next.extend(unless_empty(part.intersect(tool))?);
                next.extend(unless_empty(part.cut(tool))?);
            }
            row = next;
        }
        let mut pieces = Vec::with_capacity(row.len());
        for part in &row {
            pieces.extend(part.bodies()?);
        }
        Ok(pieces)
    }
}

/// Nothing on one side is an answer, and any other refusal is not
pub(crate) fn unless_empty(made: Result<Solid, ShapeError>) -> Result<Option<Solid>, ShapeError> {
    match made {
        Err(e) if e.kind == Nothing => Ok(None),
        made => made?.proven_made().map(Some),
    }
}
