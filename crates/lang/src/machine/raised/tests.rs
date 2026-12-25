//! The list of open failures, at the most that a run can have

use std::time::Instant;

use super::{Cause, Raised, Ran, Wanted};
use crate::machine::{Limits, Machine, Text};
use crate::place::Places;
use crate::source::Span;

#[test]
fn a_look_at_as_many_failures_as_a_run_can_have_is_short() {
    let most = Limits::default().elements;
    let mut machine = Machine::new(Limits::default(), &Places::default(), None);
    for at in 0..most {
        let span = Span {
            start: (at % 1000) as u32,
            end: 1000,
        };
        let raised = Raised::new(Cause::Own(Text::of_source("no")), span);
        assert!(
            raised
                .into_value(Wanted::Nothing, &mut machine, span)
                .is_ok()
        );
    }
    let start = Instant::now();
    let told = machine.unanswered(Ran::Through);
    println!("{most} failures: {:?}", start.elapsed());
    assert_eq!(told.len(), 21);
    assert!(
        told[0]
            .message
            .ends_with("The same place failed 999 more times"),
        "{}",
        told[0].message
    );
    // one more is beyond the limit
    let one = Raised::new(Cause::Own(Text::of_source("no")), Span::default());
    assert!(
        one.into_value(Wanted::Nothing, &mut machine, Span::default())
            .is_err()
    );
}
