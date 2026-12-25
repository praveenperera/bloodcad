//! Six parts as Rust programs: a nameplate, a box with a lid, a curved channel in pieces, a plate that
//! shows what a printer does to sizes, a lofted funnel, and a screw with its nut
//!
//! Each program takes a folder for its files, and sizes to change:
//!
//! ```text
//! cargo run --release --bin channel -- out radius=490mm turn=90deg
//! ```
//!
//! A model is a struct with its sizes and a function that builds a design from them. The same parts
//! in the modeling language are in `rust/models`

mod calibration;
mod channel;
mod funnel;
mod inputs;
mod nameplate;
mod run;
mod screw;
mod starter;

pub use calibration::Calibration;
pub use channel::Channel;
pub use funnel::Funnel;
pub use inputs::Inputs;
pub use nameplate::{Lettering, Nameplate};
pub use run::{Model, run};
pub use screw::Screw;
pub use starter::Starter;
