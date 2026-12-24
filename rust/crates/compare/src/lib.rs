//! Compares two exports of the same models, such as those of two engines
//!
//! Everything is read from the finished files by `bloodcad-check`, so no engine is asked about its own results. For each
//! part it tells the solids, the sizes and how far the surfaces are apart, for each 3MF file what a slicer reads from it,
//! for each STEP file its faces and names, and for each file whether the bytes are the same.
//!
//! Every number that is measured is told together with whether it was judged. There are no usual limits: a caller gives
//! each of them or says that it does not matter, and then the answer is [`Held::NotJudged`] and never [`Held::Holds`]

mod asked;
mod files;
mod finding;
mod paired;
mod project;
mod shape;
mod step;
mod steps;
mod text;

pub use asked::{Asked, BadLimit, Limit, Sameness, Spacing};
pub use files::{Problem, compare};
pub use finding::{Apart, Comparison, Finding, Group, Held, Outcome, Subject, Unit, Value, What};
pub use step::{Solid, StepError, StepModel};
