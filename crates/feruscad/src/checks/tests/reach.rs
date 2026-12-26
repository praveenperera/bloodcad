//! How far overhangs reach

use feruscad_kernel::Affine;
use feruscad_units::Area;

use super::super::Outcome::{Failed, Passed, Warned};
use super::*;
use crate::part::{Brim, Supports};

/// A post with a shelf that hangs out on one side
fn shelf_of(wide: f64, long: f64) -> Solid {
    joined(
        &span((0.0, 20.0), (0.0, long), (0.0, 30.0)),
        &span((0.0, 20.0 + wide), (0.0, long), (25.0, 30.0)),
    )
}

/// The answers about the area and the reach
fn hanging(p: Part) -> Vec<Answer> {
    let mut all = answers(vec![p]);
    all.retain(|a| matches!(a.subject, Subject::Overhang | Subject::Reach));
    all
}

fn up_to(s: &Solid, far: f64) -> Part {
    thing(s).with_most_reach(mm(far)).unwrap()
}

#[test]
fn one_limit_in_mm_fits_a_shelf_of_any_length() {
    let shelf = shelf_of(3.0, 20.0);
    // without a limit there is one check, which says how far to go
    let plain = hanging(thing(&shelf));
    assert_eq!(plain.len(), 1);
    assert_is(&plain[0], Subject::Overhang, Warned, 60.0);
    assert_says(
        &plain[0],
        " The farthest place is 3 mm from the walls that carry it, at (",
    );
    for long in [20.0, 60.0, 200.0] {
        let all = hanging(up_to(&shelf_of(3.0, long), 3.0));
        assert_eq!(all.len(), 2);
        assert_eq!((outcome(&all[0]), all[0].limits), (Some(Passed), None));
        assert_eq!(
            (all[1].subject, outcome(&all[1])),
            (Subject::Reach, Some(Passed))
        );
        assert!(number(&all[1]).is_some_and(|far| far > 2.98 && far <= 3.0));
        assert_eq!(all[1].evidence(), crate::Evidence::Sampled);
        assert!(!all[1].holds_with(crate::Evidence::Bounded));
    }
    let wide = &hanging(up_to(&shelf_of(4.0, 20.0), 3.0))[1];
    assert_eq!(outcome(wide), Some(Failed));
    assert!(number(wide).is_some_and(|far| far > 3.97 && far <= 4.0));
    // the area keeps a limit of its own
    let limited = up_to(&shelf, 3.0).with_most_overhang(Area::mm2(59.0));
    let both = hanging(limited.unwrap());
    assert_is(&both[0], Subject::Overhang, Failed, 60.0);
    assert_eq!(outcome(&both[1]), Some(Passed));
    // nothing hangs, so nothing is far
    let post = hanging(up_to(&span((0.0, 20.0), (0.0, 20.0), (0.0, 30.0)), 0.0));
    assert_is(&post[1], Subject::Reach, Passed, 0.0);
    assert_eq!(post[1].evidence(), crate::Evidence::Exhaustive);
}

#[test]
fn an_overhang_that_prints_without_help_warns_only_with_a_limit() {
    let (narrow, wide) = (shelf_of(0.6, 60.0), shelf_of(3.0, 20.0));
    let fine = hanging(thing(&narrow));
    assert_eq!((fine.len(), fine[0].limits), (1, None));
    assert_is(&fine[0], Subject::Overhang, Passed, 36.0);
    assert_says(&fine[0], "all of it prints without supports");
    // the limits count what they always did
    let limited = thing(&narrow).with_most_overhang(Area::mm2(35.0)).unwrap();
    assert_is(&hanging(limited)[0], Subject::Overhang, Failed, 36.0);
    assert_eq!(outcome(&hanging(up_to(&narrow, 0.5))[1]), Some(Failed));
    assert_is(&hanging(thing(&wide))[0], Subject::Overhang, Warned, 60.0);
    // supports from the bed cannot stand on the foot of the shelf, and here none is needed
    for (shelf, came) in [(&narrow, Passed), (&wide, Warned)] {
        let both = joined(shelf, &span((0.0, 30.0), (0.0, 60.0), (0.0, 5.0)));
        let told = hanging(thing(&both).with_supports(Supports::FromBed).unwrap());
        assert_eq!(outcome(&told[0]), Some(came));
    }
    // beside another one the measured area is still all of it, as a limit would count it, and the
    // place is the one that needs help
    let mixed = joined(&narrow, &span((-5.0, 10.0), (10.0, 20.0), (25.0, 30.0)));
    let told = &hanging(thing(&mixed))[0];
    assert_is(told, Subject::Overhang, Warned, 86.0);
    assert_says(told, ", and 50 mm2 of it may need supports.");
    assert_says(
        told,
        "Those faces lie inside 5 x 10 x 0 mm around (-2.5, 15, 25)",
    );
}

#[test]
fn an_overhang_that_starts_in_the_air_fails_any_limit_in_mm() {
    // the tip of a hook comes down again from its arm
    let arm = joined(
        &span((0.0, 10.0), (0.0, 10.0), (0.0, 40.0)),
        &span((0.0, 40.0), (0.0, 10.0), (35.0, 40.0)),
    );
    let hook = joined(&arm, &span((35.0, 40.0), (0.0, 10.0), (20.0, 40.0)));
    let told = &hanging(up_to(&hook, 1000.0).with_brim(Brim::Auto).unwrap())[1];
    assert_eq!((outcome(told), number(told)), (Some(Failed), None));
    assert_says(told, "Nothing carries the one at (");
    // the lower side of a bridge sags 5 mm in the middle, so that it is printed before the ends
    // hold it
    let side = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 20.0),
        (20.0, 15.0),
        (30.0, 20.0),
        (30.0, 0.0),
        (40.0, 0.0),
        (40.0, 30.0),
        (0.0, 30.0),
    ];
    let bridge = prism(&side, 10.0).moved(Affine::turn_x(90.0)).unwrap();
    let told = &hanging(up_to(&bridge, 10.0))[1];
    assert_eq!((outcome(told), number(told)), (Some(Failed), None));
    assert_says(told, "Nothing carries the one at (20, ");
    for far in [-1.0, f64::NAN] {
        assert!(thing(&hook).with_most_reach(mm(far)).is_err());
    }
}

#[test]
fn what_the_first_layer_prints_reaches_nowhere_for_the_reach_as_for_mid_air() {
    // a rim 4 mm wide, 0.107 mm above the bed, and the same one a layer higher
    for (low, height, far) in [(0.107, 0.2, 0.0), (0.307, 0.2, 4.0), (0.107, 0.1, 4.0)] {
        let printer = Printer::parse(&format!(
            "{{\"format\": \"kit-printer\", \"version\": 1, \"first_layer\": {{\"height_mm\": {height}, \"relief_mm\": 0.1}}}}"
        ));
        let frame = joined(
            &span((0.0, 20.0), (0.0, 20.0), (0.0, 10.0)),
            &span((0.0, 24.0), (0.0, 20.0), (low, 10.0)),
        );
        let mut all = answers_with(&printer.unwrap(), vec![up_to(&frame, 1.0)], vec![]);
        all.retain(|a| matches!(a.subject, Subject::Reach | Subject::MidAir));
        assert_eq!((all.len(), all[0].subject), (2, Subject::Reach));
        assert!((number(&all[0]).unwrap() - far).abs() < 0.04);
        assert_eq!(outcome(&all[0]) == Some(Passed), far == 0.0);
        assert_eq!(outcome(&all[1]), Some(Passed));
    }
}
