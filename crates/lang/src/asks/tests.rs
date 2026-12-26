//! The look for lost fits and requirements, where a model cannot steer it

use std::collections::HashSet;
use std::time::Duration;

use feruscad::{
    Clearance, Design, Direction, Follow, Length, Motion, Part, PartFit, Point3, Printer, Pushed,
    Requirement, Solid, Volume, degrees,
};

use super::{About, Known, Pace, Sort};
use crate::diagnostic::Code as ErrorCode;
use crate::host::Given as _;
use crate::machine::{Limits, Machine, Stop};
use crate::place::Places;
use crate::source::Span;

const BUILD: Span = Span { start: 3, end: 8 };

fn mm(value: f64) -> Length {
    Length::mm(value)
}

fn machine(time: Duration) -> Machine {
    let limits = Limits {
        time,
        ..Limits::default()
    };
    Machine::new(limits, &Places::default(), None)
}

fn cube(name: &str, z: f64) -> Part {
    let at = Point3::new(mm(0.0), mm(0.0), mm(z));
    let solid = Solid::block(mm(1.0), mm(1.0), mm(1.0), at).expect("it has a size");
    Part::new(name, &solid).expect("the name is free")
}

#[test]
fn a_run_without_time_ends_while_it_looks_for_lost_requirements() {
    let own = cube("own", 0.0);
    let design = Design::new(
        &Printer::unmeasured(),
        vec![own.clone()],
        Vec::new(),
        Vec::new(),
    )
    .expect("it has a part");
    // the first look at the clock comes after 1024 of them, and one that is not needed never comes
    for (count, ends) in [(1000, false), (3000, true)] {
        let mut machine = machine(Duration::ZERO);
        for at in 1..=count {
            let ask = Requirement::volume_at_least(&own, Volume::mm3(f64::from(at)));
            let made = About::new(ask.expect("it is a size"), Sort::VolumeAtLeast, [&own]);
            assert!(made.to_held(&mut machine, Span::default()).is_ok());
            machine.asks.0.last_mut().expect("it was made").given_up = !ends;
        }
        let asks = std::mem::take(&mut machine.asks);
        let found = asks.lost(&design, &mut machine, BUILD);
        match found {
            Ok(None) => assert!(!ends),
            Ok(Some(problem)) => panic!("{}", problem.message),
            Err(stop) => {
                let Stop::Halt(problem) = *stop else {
                    panic!("nothing failed");
                };
                assert!(ends);
                assert_eq!(
                    (problem.code, problem.span),
                    (ErrorCode::TooManySteps, BUILD)
                );
            }
        }
    }
}

#[test]
fn an_equal_ask_is_found_and_no_other() {
    let (own, other) = (cube("own", 0.0), cube("other", 5.0));
    let fit = |gap: f64, z: f64| {
        let gap = Clearance::new(mm(gap)).expect("the gap is wide");
        let fit = PartFit::clearance(&own, &other, gap).expect("two parts");
        let way = Point3::new(mm(z), mm(0.0), mm(1.0));
        fit.pulled(way).expect("it is a clearance")
    };
    let mut machine = machine(Duration::from_secs(60));
    let mut pace = Pace {
        machine: &mut machine,
        span: BUILD,
        done: 0,
    };
    let all = [fit(1.0, 0.0), fit(1.0, 0.0), fit(2.0, 0.5)];
    let Ok(known) = Known::new(&all, &mut pace) else {
        panic!("there is time");
    };
    let mut has = |own: &PartFit| {
        let found = known.has(own, &mut pace);
        found.unwrap_or_else(|_| panic!("there is time"))
    };
    // a zero below zero is the same way
    assert!(has(&fit(1.0, 0.0)) && has(&fit(1.0, -0.0)) && has(&fit(2.0, 0.5)));
    // the text of this one differs in the minus sign alone
    assert!(!has(&fit(2.0, -0.5)));
    assert!(!has(&fit(2.0, 0.0)) && !has(&PartFit::press(&own, &other).expect("two parts")));
}

#[test]
fn names_that_differ_in_a_dash_do_not_share_a_place() {
    let names = ["a-b-c", "ab-c", "a-bc", "abc"];
    let mut keys = HashSet::new();
    for name in names {
        let own = cube(name, 0.0);
        let limit = Requirement::volume_at_most(&own, Volume::mm3(9.0)).expect("it is a size");
        keys.insert(Known::key(&limit));
        for other in names {
            let fit = PartFit::press(&own, &cube(other, 5.0));
            keys.extend(fit.ok().map(|fit| Known::key(&fit)));
        }
    }
    // one for each part, and one for each pair of two parts
    assert_eq!(keys.len(), 4 + 12);
}

#[test]
fn a_replacement_motion_requirement_keeps_the_roles_of_its_parts() {
    let early = cube("arm", 1.0);
    let arm = cube("arm", 0.0);
    let guide = cube("guide", 5.0);
    let slide = |moving: &Part, still: &Part| {
        Motion::new(mm(0.0), mm(10.0))
            .unwrap()
            .with_part(moving, &[Pushed::along(Direction::X)])
            .unwrap()
            .with_part(still, &[])
            .unwrap()
            .keeps_clear(mm(1.0))
            .unwrap()
    };
    let turn = |moving: &Part, still: &Part| {
        Motion::new(degrees(0.0), degrees(10.0))
            .unwrap()
            .with_part(moving, &[Follow::around(Direction::Z)])
            .unwrap()
            .with_part(still, &[])
            .unwrap()
            .keeps_clear(mm(1.0))
            .unwrap()
    };
    type ClearanceRequirement = fn(&Part, &Part) -> Requirement;
    let motions: [(Sort, ClearanceRequirement); 2] =
        [(Sort::SlideClearance, slide), (Sort::TurnClearance, turn)];
    let earlier_span = Span { start: 10, end: 20 };
    for (sort, clearance) in motions {
        for (moving, still, expected) in [
            (&arm, &guide, None),
            (
                &guide,
                &arm,
                Some((ErrorCode::LostRequirement, earlier_span)),
            ),
        ] {
            let mut machine = machine(Duration::from_secs(60));
            let earlier = About::new(clearance(&early, &guide), sort, [&early, &guide]);
            assert!(earlier.to_held(&mut machine, earlier_span).is_ok());
            let requirement = clearance(moving, still);
            let replacement = About::new(requirement.clone(), sort, [moving, still]);
            assert!(replacement.to_held(&mut machine, Span::default()).is_ok());
            let design = Design::new(
                &Printer::unmeasured(),
                vec![arm.clone(), guide.clone()],
                Vec::new(),
                vec![requirement],
            )
            .unwrap();
            let asks = std::mem::take(&mut machine.asks);
            let Ok(lost) = asks.lost(&design, &mut machine, BUILD) else {
                panic!("there is time");
            };
            assert_eq!(lost.map(|problem| (problem.code, problem.span)), expected);
        }
    }
}
