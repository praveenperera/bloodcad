//! Pieces of a split part that print another way up than the rest

use std::borrow::Cow;

use feruscad_kernel::Id;

use super::{CellId, Whole};
use crate::fault::{Fault, FaultCode, Result};
use crate::part::PartOptions;

#[cfg(test)]
mod tests;

impl Whole<'_> {
    /// Refuses turns for pieces that there are not, which would do nothing
    pub(super) fn check_prints(&self, pieces: usize) -> Result<()> {
        let turns = self.prints.len();
        if turns <= pieces {
            return Ok(());
        }
        let reason = format!(
            "it has turns for {turns} pieces, and its seams give {pieces}, so some would do nothing"
        );
        let fault = Fault::new(FaultCode::BadCount, format!("part {}", self.name), reason);
        Err(fault.hint("give at most one turn for each piece, in the order of their numbers"))
    }

    /// How a piece prints
    pub(super) fn options_of(&self, piece: CellId) -> Cow<'_, PartOptions> {
        match self.prints.get(piece.row()) {
            // its own turn counts in place of the common one, however that was given
            Some(&print) => Cow::Owned(PartOptions {
                print,
                bed: None,
                ..self.options.clone()
            }),
            None => Cow::Borrowed(self.options),
        }
    }
}
