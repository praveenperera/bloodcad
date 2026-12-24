//! How a part bends, computed in cells that are cut exactly at its surface

mod aside;
mod balance;
mod cut;
mod equations;
mod filling;
mod inner;
mod lattice;
mod miss;
mod narrow;
mod rise;
mod section;
mod skin;
mod space;
mod stage;
mod stiff;
mod stress;
mod support;
mod thin;
mod touch;
mod worst;

pub(crate) use filling::{HOLLOW, Shell};
#[cfg(test)]
pub(crate) use narrow::held_moves;
pub(crate) use narrow::{Bent, Effort, bend};
pub(crate) use rise::EVENS;
pub(crate) use skin::{Skin, Turn};
pub(crate) use stage::{Mistakes, Setup, Trouble};
pub(crate) use stiff::Elastic;
pub(crate) use stress::Near;
pub(crate) use thin::thinnest;
pub(crate) use touch::Patch;
pub(crate) use worst::Asks;
