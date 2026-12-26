//! Pockets for bought parts: melted inserts, nuts and ball bearings

mod bearing;
mod insert;
mod nut;

pub use bearing::{BearingSpec, bearing_seat, split_bearing_seat};
pub use insert::{InsertSizes, InsertSpec, insert_pocket};
pub use nut::{NutShape, NutSizes, NutSpec, NutWay, nut_pocket};

use super::Joint;
use crate::solid::Solid;

/// A pocket for a bought part, and a block around it
#[derive(Clone, Debug)]
pub struct Pocket {
    /// The first half is the block with the pocket, and the second one the part that goes in
    pub joint: Joint,
    /// The pocket alone, in its place in the block. Cut it from your own part, and keep the
    /// direction
    pub cutter: Solid,
}
