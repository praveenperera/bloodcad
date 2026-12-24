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
mod proofs {
    use crate::real::Real;
    use crate::source::Span;

    /// The most that a whole number of a model holds, as `lexer.rs` has it
    const MOST_INT: i64 = 1 << 53;

    /// The tests of the language say what an error looks like. Its texts only cost the solver time
    #[kani::proof]
    fn a_step_gives_a_finite_number_or_ends_the_run() {
        let x: f64 = kani::any();
        let span = Span { start: 0, end: 0 };
        match Real::new(x, span) {
            Ok(own) => assert!(x.is_finite() && own.get().to_bits() == x.to_bits()),
            Err(stop) => {
                assert!(!x.is_finite());
                // dropping the texts of the error is no part of the claim
                std::mem::forget(stop);
            }
        }
        kani::cover!(x.is_finite());
        kani::cover!(x.is_nan());
    }

    #[kani::proof]
    fn a_written_number_is_finite() {
        let x: f64 = kani::any();
        let found = Real::finite(x);
        assert_eq!(found.is_some(), x.is_finite());
        if let Some(own) = found {
            assert_eq!(own.get().to_bits(), x.to_bits());
            assert!((-own).get().is_finite() && own.abs().get().is_finite());
            assert!((-own).get() == -x && own.abs().get() >= 0.0);
            assert!(own.abs() == own || own.abs() == -own);
        }
        kani::cover!(found.is_some());
    }

    #[kani::proof]
    fn a_whole_number_of_a_model_stays_exact_as_a_fraction() {
        let (a, b): (i64, i64) = (kani::any(), kani::any());
        kani::assume(a.unsigned_abs() <= MOST_INT.unsigned_abs());
        kani::assume(b.unsigned_abs() <= MOST_INT.unsigned_abs());
        let (x, y) = (Real::from(a), Real::from(b));
        assert_eq!(x.get() as i64, a);
        // so two of them are alike as fractions only where they are alike
        assert_eq!(x == y, a == b);
        assert_eq!(x < y, a < b);
        kani::cover!(a == MOST_INT && b == -MOST_INT);
    }
}
