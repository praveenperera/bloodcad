//! The real file `machine/real.rs` of the language, and proofs about every number that it lets in
//!
//! The crate of the language needs more memory under Kani than one computer spares. So this one takes in the file itself, with the
//! files that it needs, and stands only for what `machine.rs` adds: the end of a run

#[path = "../../../../../crates/lang/src/diagnostic.rs"]
pub mod diagnostic;
#[path = "../../../../../crates/lang/src/json.rs"]
pub mod json;
#[path = "../../../../../crates/lang/src/source.rs"]
pub mod source;
#[path = "../../../../../crates/lang/src/visible.rs"]
pub mod visible;

use crate::diagnostic::Diagnostic;

#[path = "../../../../../crates/lang/src/machine/real.rs"]
pub mod real;

/// Why a step has no value
pub enum Stop {
    /// The run ends
    Halt(Diagnostic),
}

/// The value of a step, or why there is none
pub type Flow<T> = Result<T, Box<Stop>>;

/// Ends the run
pub fn halt<T>(problem: Diagnostic) -> Flow<T> {
    Err(Box::new(Stop::Halt(problem)))
}

#[cfg(kani)]
mod proofs;
