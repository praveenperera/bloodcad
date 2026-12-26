//! The FerusCAD modeling language: checked before it runs, and never compiled

mod asks;
mod calls;
mod check;
pub mod diagnostic;
mod explain;
mod format;
mod hint;
mod host;
pub mod json;
mod kinds;
mod lexer;
mod machine;
mod model_tests;
pub mod nearest;
mod parser;
mod place;
pub mod ranges;
mod run;
mod sdk;
pub mod source;
mod syntax;
mod types;
mod visible;

pub use calls::{CallInfo, calls, calls_that_tell, known_elsewhere};
pub use explain::{Explanation, codes, explain};
pub use format::format;
pub use hint::{hint_of, place_text, said_here, without_noise};
pub use machine::Limits;
pub use model_tests::{TestFinding, TestJob, TestResult, TestStatus, run_tests};
pub use run::{
    BuildOutcome, Checked, FileName, InputInfo, InputRule, InputRuleViolation, Job, OptimizeError,
    Outcome, ReadFile, check_only, check_sizes, optimize, run,
};
