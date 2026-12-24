//! How a part lies as it prints
//!
//! The face has a type of its own. A text without a name goes to the parameter that it fits, so beside
//! a plain `FaceName` the name of a part would be unclear

use bloodcad::FaceName;

use super::Describe;
use crate::host::{Opaque, Registry};

/// The named face that a part stands on
#[derive(Clone, Debug)]
pub struct BedFace(pub(super) FaceName);

impl Describe for BedFace {
    fn describe(&self) -> String {
        self.0.to_string()
    }
}

impl Opaque for BedFace {}

pub(super) fn register(all: &mut Registry) {
    all.widening(BedFace);
}
