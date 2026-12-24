//! Compares two exports of the same models, such as those of two engines
//!
//! Everything is read from the finished files by `bloodcad-check`, so no engine is asked about its own results. For each
//! part it tells the solids, the sizes and how far the surfaces are apart, for each 3MF file what a slicer reads from it,
//! for each STEP file its faces and names, and for each file whether the bytes are the same.
//!
//! Every number that is measured is told together with whether it was judged. There are no usual limits: a caller gives
//! each of them or says that it does not matter, and then the answer is [`Held::NotJudged`] and never [`Held::Holds`]

mod against;
mod asked;
mod files;
mod finding;
mod frozen;
mod make;
mod paired;
mod pictures;
mod project;
mod shape;
mod step;
mod steps;
mod text;

pub use against::{AskedOfCases, CaseAnswer, CaseAnswers, against};
pub use asked::{Asked, BadLimit, Limit, Precision, Sameness};
pub use files::{OUTCOME, Problem, compare};
pub use finding::{Apart, Comparison, Finding, Group, Held, Subject, Unit, Value, Verdict, What};
pub use frozen::{
    Body, Built, Case, Checked, Checksum, Facts, Frozen, FrozenError, Named, Outcome, Outside,
    Part, Quantity, Reference, Said, Within,
};
pub use make::{MakeError, Maker, Set};
pub use pictures::{PictureAnswer, PictureAnswers, PictureProblem, compare_pictures};
pub use project::{Told, ToldBody, ToldItem, ToldPlate};
pub use shape::{Inside, Measured, State};
pub use step::{Solid, StepError, StepModel};
