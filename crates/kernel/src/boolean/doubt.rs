//! Why a Boolean may not do what is wanted

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::solid::Solid;

/// Something to know before joining or cutting two solids
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BooleanDoubt {
    /// The solids share no volume. A union keeps them as separate parts, a cut changes nothing
    Apart,
    /// A cut would leave nothing of the first solid
    FirstInsideSecond,
    /// A union would change nothing
    SecondInsideFirst,
    /// Both are the same body, so a cut leaves nothing and a union changes nothing
    Same,
}

impl Solid {
    /// Looks for a reason why a Boolean with another solid may not do what is wanted. There is none
    /// for a normal pair
    ///
    /// Fails where a Boolean of the two is refused, which would have refused the wanted one too
    pub fn boolean_doubt(&self, other: &Self) -> Result<Option<BooleanDoubt>, ShapeError> {
        if is_empty(self.intersect(other))? {
            return Ok(Some(BooleanDoubt::Apart));
        }
        let first_inside = is_empty(self.cut(other))?;
        let second_inside = is_empty(other.cut(self))?;
        Ok(match (first_inside, second_inside) {
            (true, true) => Some(BooleanDoubt::Same),
            (true, false) => Some(BooleanDoubt::FirstInsideSecond),
            (false, true) => Some(BooleanDoubt::SecondInsideFirst),
            (false, false) => None,
        })
    }
}

/// Whether nothing is left. Any other refusal is no answer
fn is_empty(made: Result<Solid, ShapeError>) -> Result<bool, ShapeError> {
    match made {
        Ok(_) => Ok(false),
        Err(e) if e.kind == Nothing => Ok(true),
        Err(e) => Err(e),
    }
}
