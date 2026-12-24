//! How far a solid at rest bends under a load of 1 N, and how stressed it is where it is stressed the most
//!
//! A port of the package `strength` for a comparison, with the same steps and the same arithmetic. It leaves out what is asked
//! by a movement instead of a force, loads that last for years, the known plastics, and all words

mod answer;
mod bend;
mod cases;
mod cubes;
mod dense;
mod fronts;
mod lean;
#[cfg(feature = "faer")]
mod library;
mod lines;
mod printed;
mod stiff;
mod touch;

pub use answer::{Answer, Between, MOST_WORK, Near, Told};
pub use bend::{Bent, Case, Peak, Push, Trouble, bend};
pub use cases::{Known, Unreadable};
pub use cubes::Cubes;
pub use fronts::Plan;
pub use lines::Skin;
