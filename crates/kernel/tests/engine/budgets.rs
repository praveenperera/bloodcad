use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use feruscad_kernel::{
    Affine, BoxPosition, Budget, Direction, Drawing, Limit, ORIGIN, Plane, RoundOptions,
    ShapeError, ShapeErrorKind, SlideError, Solid, Tolerance, block, check_budget, cylinder,
    extrude, in_parallel, v3,
};
use rayon::ThreadPoolBuilder;

use crate::support::{aside, assert_refused, circle, cornered, profile};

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

/// Every budget is told of a solid that is too large for it, also when one inside of it refuses the
/// solid first and the work between the two hides that
#[test]
fn each_of_three_budgets_keeps_its_own_limit_when_the_work_hides_the_others() {
    let few = |triangles| Budget {
        triangles: Some(triangles),
        ..Budget::default()
    };
    let rod = || cylinder(2.0, 5.0, RoundOptions::default()).map(|s| s.triangle_count());
    let count = rod().unwrap();
    let (tight, wide) = (count - 1, count);
    for outer in [tight, wide] {
        for middle in [tight, wide] {
            for inner in [tight, wide] {
                let mut ended = [None; 2];
                let outermost = few(outer).run(|| {
                    let made = few(middle).run(|| {
                        let made = few(inner).run(|| rod().is_ok());
                        ended[1] = made.err();
                    });
                    ended[0] = made.err();
                });
                let told = [outermost.err(), ended[0], ended[1]];
                // one is over by itself or with one around it, and never for one inside of it
                let is_over = [outer, outer.min(middle), outer.min(middle).min(inner)]
                    .map(|most| (most < count).then_some(Limit::Triangles));
                assert_eq!(told, is_over, "{outer}, {middle}, {inner} of {count}");
            }
        }
    }
}

#[test]
fn a_stop_that_is_taken_back_still_ends_the_run_around_one_that_is_over() {
    let stop = Arc::new(AtomicBool::new(false));
    let stoppable = Budget {
        stop: Some(stop.clone()),
        ..Budget::default()
    };
    let over = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let ended = stoppable.run(|| {
        stop.store(true, Ordering::Relaxed);
        let inner = over.run(check_budget);
        assert_eq!(inner, Err(Limit::Time));
        stop.store(false, Ordering::Relaxed);
    });
    assert_eq!(ended, Err(Limit::Stopped));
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

/// Cuts a hole into a block on each of four threads at once, within a budget. Every thread waits
/// for the others and does `before` first
fn cut_on_every_thread(
    budget: &Budget,
    before: impl Fn() + Sync,
) -> (Result<(), Limit>, Vec<Result<usize, ShapeError>>) {
    const THREADS: usize = 4;
    let pool = ThreadPoolBuilder::new().num_threads(THREADS).build();
    let solid = block(v3(10.0, 10.0, 10.0), BoxPosition::Center(ORIGIN)).unwrap();
    let drill = cylinder(2.0, 30.0, RoundOptions::default()).unwrap();
    let everyone = Barrier::new(THREADS);
    let mut made = Vec::new();
    let ended = pool.unwrap().install(|| {
        budget.run(|| {
            made = in_parallel(&[(); THREADS], |()| {
                // no thread can take two of the cuts
                everyone.wait();
                before();
                solid.cut(&drill).map(|s| s.triangle_count())
            });
        })
    });
    (ended, made)
}

#[test]
fn every_limit_ends_a_cut_on_another_thread() {
    let (ended, made) = cut_on_every_thread(&Budget::default(), || {});
    let count = *made[0].as_ref().unwrap();
    assert!(count > 100);
    assert_eq!((ended, made), (Ok(()), vec![Ok(count); 4]));

    let stop = Arc::new(AtomicBool::new(false));
    let time = Duration::from_millis(50);
    let tight = |limit| match limit {
        Limit::Time => Budget {
            time: Some(time),
            ..Budget::default()
        },
        Limit::Triangles => Budget {
            triangles: Some(count - 1),
            ..Budget::default()
        },
        Limit::Stopped => Budget {
            stop: Some(stop.clone()),
            ..Budget::default()
        },
    };
    for limit in [Limit::Time, Limit::Triangles, Limit::Stopped] {
        // time and stop come while the threads are at work already
        let (ended, made) = cut_on_every_thread(&tight(limit), || match limit {
            Limit::Time => thread::sleep(time),
            Limit::Triangles => {}
            Limit::Stopped => stop.store(true, Ordering::Relaxed),
        });
        assert_eq!(ended, Err(limit));
        for one in made {
            assert_eq!(one.unwrap_err().kind, ShapeErrorKind::OverBudget(limit));
        }
    }
}

#[test]
fn time_and_a_stop_end_one_cut_with_many_tools() {
    let plate = block(v3(400.0, 400.0, 5.0), BoxPosition::Center(ORIGIN)).unwrap();
    let drill = cylinder(2.0, 30.0, RoundOptions::default()).unwrap();
    let at = |i: i32| {
        Affine::shift(v3(
            f64::from(i % 30 - 15) * 9.0,
            f64::from(i / 30 - 15) * 9.0,
            -9.0,
        ))
    };
    let drills: Vec<Solid> = (0..900).map(|i| drill.moved(at(i)).unwrap()).collect();
    let tools: Vec<&Solid> = drills.iter().collect();
    let late = Budget {
        time: Some(Duration::from_millis(5)),
        ..Budget::default()
    };
    let mut seen = None;
    let ended = late.run(|| seen = plate.cut_all(&tools).err());
    assert_eq!(ended, Err(Limit::Time));
    assert_eq!(seen.unwrap().kind, ShapeErrorKind::OverBudget(Limit::Time));

    let stop = Arc::new(AtomicBool::new(false));
    let stoppable = Budget {
        stop: Some(stop.clone()),
        ..Budget::default()
    };
    let mut seen = None;
    let ended = thread::scope(|s| {
        s.spawn(|| {
            thread::sleep(Duration::from_millis(5));
            stop.store(true, Ordering::Relaxed);
        });
        stoppable.run(|| seen = plate.cut_all(&tools).err())
    });
    assert_eq!(ended, Err(Limit::Stopped));
    let kind = seen.unwrap().kind;
    assert_eq!(kind, ShapeErrorKind::OverBudget(Limit::Stopped));
}

#[test]
fn outlines_side_by_side_count_as_one_solid() {
    let rod = circle(2.0);
    let rods = Drawing::filled(&[aside(&rod, 10.0, 0.0), rod]).unwrap();
    let made = || {
        let floor = Plane::facing(ORIGIN, Direction::Z).unwrap();
        rods.clone().on(floor).extrude(5.0, Tolerance::STANDARD)
    };
    let count = made().unwrap().triangle_count();
    let most = |triangles| Budget {
        triangles: Some(triangles),
        ..Budget::default()
    };
    // each of the two alone has half of the triangles
    assert_eq!(
        most(count - 1).run(|| made().is_err()),
        Err(Limit::Triangles)
    );
    assert_eq!(most(count).run(|| made().is_ok()), Ok(true));
}

#[test]
fn a_slide_ends_with_the_budget() {
    let a = cylinder(2.0, 5.0, RoundOptions::default()).unwrap();
    let b = a.moved(Affine::shift(v3(20.0, 0.0, 0.0))).unwrap();
    let late = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let mut seen = None;
    let ended = late.run(|| seen = a.slide_to(&b, Direction::X).err());
    assert_eq!(ended, Err(Limit::Time));
    let over = ShapeErrorKind::OverBudget(Limit::Time);
    assert_eq!(seen, Some(SlideError::Shape(over.into())));
}
