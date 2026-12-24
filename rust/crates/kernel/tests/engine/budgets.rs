use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bloodcad_kernel::{
    BoxPosition, Budget, Limit, ORIGIN, RoundOptions, ShapeErrorKind, Tolerance, block,
    check_budget, cylinder, extrude, in_parallel, v3,
};

use crate::support::{assert_refused, circle, cornered, profile};

#[test]
fn a_solid_may_not_have_more_triangles_than_the_budget() {
    let few = |triangles| Budget {
        triangles: Some(triangles),
        ..Budget::default()
    };
    let made = few(12).run(|| cornered(1.0, 2.0, 3.0).triangle_count());
    assert_eq!(made, Ok(12));
    let rod =
        || extrude(&profile(circle(2.0)), 5.0, Tolerance::STANDARD).map(|s| s.triangle_count());
    let mut seen = None;
    let over = few(12).run(|| seen = rod().err());
    assert_eq!(over, Err(Limit::Triangles));
    assert_eq!(
        seen.map(|e| e.kind),
        Some(ShapeErrorKind::OverBudget(Limit::Triangles))
    );
    // the limit is gone with the budget
    assert!(rod().unwrap() > 12);
}

#[test]
fn nobody_goes_on_by_hiding_the_error_or_with_a_wider_budget_inside() {
    let tight = Budget {
        triangles: Some(20),
        ..Budget::default()
    };
    let small = || block(v3(1.0, 1.0, 1.0), BoxPosition::Center(ORIGIN));
    let round = || cylinder(2.0, 5.0, RoundOptions::default());
    let made = tight.run(|| {
        let inner = Budget::default().run(|| {
            assert_refused(round(), ShapeErrorKind::OverBudget(Limit::Triangles));
        });
        assert_eq!(inner, Err(Limit::Triangles));
        // even a small shape comes too late now
        assert_refused(small(), ShapeErrorKind::OverBudget(Limit::Triangles));
    });
    assert_eq!(made, Err(Limit::Triangles));
}

#[test]
fn time_and_a_stop_from_outside_end_the_work() {
    let over = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let asked =
        over.run(|| assert_refused(check_budget(), ShapeErrorKind::OverBudget(Limit::Time)));
    assert_eq!(asked, Err(Limit::Time));
    let stop = Arc::new(AtomicBool::new(false));
    let stoppable = Budget {
        stop: Some(stop.clone()),
        ..Budget::default()
    };
    assert_eq!(stoppable.run(check_budget), Ok(Ok(())));
    stop.store(true, Ordering::Relaxed);
    let asked = stoppable
        .run(|| assert_refused(check_budget(), ShapeErrorKind::OverBudget(Limit::Stopped)));
    assert_eq!(asked, Err(Limit::Stopped));
    assert_eq!(check_budget(), Ok(()));
}

#[test]
fn work_on_other_threads_counts_for_the_budget_that_asked_for_it() {
    let tight = Budget {
        triangles: Some(50),
        ..Budget::default()
    };
    let round = |radius: f64| cylinder(radius, 5.0, RoundOptions::default()).map(|s| s.volume());
    let sizes: Vec<f64> = (1..40).map(f64::from).collect();
    let made = tight.run(|| in_parallel(&sizes, |&r| round(r)));
    assert_eq!(made, Err(Limit::Triangles));
    // each answer is in the place of its question, and no thread keeps the limit
    let volumes = in_parallel(&sizes, |&r| round(r).unwrap());
    let alone: Vec<f64> = sizes.iter().map(|&r| round(r).unwrap()).collect();
    assert_eq!(volumes, alone);
}
