//! Whether a printed part holds a load, in this filament, printed this way, for this long
//!
//! ```text
//! Question + Profile -> Evidence -> Limit ┐
//!                    -> bending  -> Range ┴-> decide -> Answer
//! ```
//!
//! A wrong [`Verdict::Holds`] is the worst thing that can happen here, so the types do not let one
//! come about by accident:
//!
//! - A [`Limit`] can only be made from measurements that fit the question. What is missing is a
//!   [`Gap`], and no number stands in for it
//! - [`decide`] is the only way to a verdict. It is a small pure function over [`Findings`], which
//!   has a field for everything that has to be looked at, so nothing can be left out
//! - An [`Answer`] shows the profile with its warnings, the assumptions, the weakest place and every gap
//!
//! Nothing here has been compared with a part that somebody printed and broke, so an answer never
//! says more than that a part holds within the model

mod answer;
mod bend;
mod careful;
mod decide;
mod evidence;
mod gap;
mod limit;
mod pieces;
mod profile;
#[cfg(kani)]
mod proofs;
mod question;
mod solve;
mod warning;

pub use answer::{Answer, Assumption, Weakest, Weakness};
pub use decide::{
    Coverage, Finding, Findings, LimitRange, Range, Safety, Standing, Verdict, decide,
};
pub use evidence::{
    Date, Endured, Known, LineWay, Meaning, Measurement, Outcome, PrintSettings, Property, Pulled,
    Reading, Source, Specimen, Spread, Temperature, Treated, Values, Water, WhoseData,
};
pub use gap::{Beyond, Gap, Need, Unfit, UnfitData};
pub use limit::{Limit, Stiffness};
pub use pieces::{InPieces, Pieces};
pub use profile::{Product, Profile, ProfileError, ProfileKind};
pub use question::{
    Ask, Lasts, Lines, Load, LoadCase, Place, Print, Question, QuestionError, Service, Stacked,
    Supports,
};
pub use warning::{EditionsDiffer, OldAndNew, Warning};
