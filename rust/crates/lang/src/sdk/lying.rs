//! How a part and its pieces lie as they print
//!
//! Both options have types of their own. A text or a list without a name goes to the parameter that it
//! fits, so beside a plain `FaceName` the name of a part would be unclear, and beside a plain list of
//! moves the seams of a split part

use bloodcad::{FaceName, Move};

use super::Describe;
use crate::host::{List, Opaque, Registry};

/// The named face that a part stands on
#[derive(Clone, Debug)]
pub struct BedFace(pub(super) FaceName);

/// The turns of the first pieces of a split part
#[derive(Clone, Debug)]
pub struct PieceTurns(pub(super) Vec<Move>);

impl Describe for BedFace {
    fn describe(&self) -> String {
        self.0.to_string()
    }
}

impl Describe for PieceTurns {
    fn describe(&self) -> String {
        format!("PieceTurns({})", self.0.len())
    }
}

impl Opaque for BedFace {}
impl Opaque for PieceTurns {}

pub(super) fn register(all: &mut Registry) {
    all.widening(BedFace);
    all.widening(|turns: List<Move>| PieceTurns(turns.0));
}
