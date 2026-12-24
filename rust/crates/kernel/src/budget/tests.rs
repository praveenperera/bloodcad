use std::f64::consts::TAU;
use std::fmt::Debug;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Instant;

use super::{Budget, Limit};
use crate::affine::{Affine, Affine2};
use crate::drawing::{CornerJoin, Drawing, FillRule};
use crate::error::{ShapeError, ShapeErrorKind::OverBudget};
use crate::ids::{Id, Table, Triangle};
use crate::mesh::Mesh;
use crate::path::Loop;
use crate::primitive::{RingOptions, sphere};
use crate::profile::Profile;
use crate::repair::{RepairErrorKind, RepairOptions};
use crate::simplify::{FewerOptions, SimplifyErrorKind};
use crate::solid::Draft;
use crate::sweep::{Section, loft};
use crate::tolerance::{SPECK, Tolerance};
use crate::trig::sin_cos;
use crate::vector::{v2, v3};

/// Asks long work to stop from another thread once a quarter of it is done. The work has to find
/// out by itself, long before it would have ended
#[track_caller]
fn assert_stops<T: Debug>(work: impl Fn() -> Result<T, ShapeError>) {
    let begun = Instant::now();
    work().unwrap();
    let whole = begun.elapsed();
    let stop = Arc::new(AtomicBool::new(false));
    let stoppable = Budget {
        stop: Some(stop.clone()),
        ..Budget::default()
    };
    let mut seen = None;
    let (ended, late) = thread::scope(|s| {
        let asking = s.spawn(|| {
            thread::sleep(whole / 4);
            stop.store(true, Ordering::Relaxed);
            Instant::now()
        });
        let ended = stoppable.run(|| seen = work().err());
        (ended, asking.join().unwrap().elapsed())
    });
    assert_eq!(ended, Err(Limit::Stopped));
    assert_eq!(seen.map(|e| e.kind), Some(OverBudget(Limit::Stopped)));
    // it takes a thousandth of this, but the machine can have much else to do
    assert!(late < whole / 3, "{late:?} of {whole:?}");
    println!("{late:?} late, of {whole:?}");
}

/// A smooth ring that goes in and out
fn waves(count: i32) -> Loop {
    let at = |i: i32| {
        let (s, c) = sin_cos(TAU * f64::from(i) / f64::from(count));
        v2(c, s) * if i % 2 == 0 { 100.0 } else { 103.0 }
    };
    Loop::through(&(0..count).map(at).collect::<Vec<_>>()).unwrap()
}

#[test]
fn a_long_offset_ends_soon_after_another_thread_asks() {
    let ring = Drawing::from_loops(&[waves(400)], FillRule::EvenOdd).unwrap();
    assert_stops(|| ring.offset(-0.5, CornerJoin::Round));
}

#[test]
fn a_long_cut_of_drawings_ends_soon_after_another_thread_asks() {
    let place = |i: i32| Affine2::shift(f64::from(i % 60) * 3.0, f64::from(i / 60) * 3.0);
    let disc = Loop::circle(1.0).unwrap();
    let discs: Vec<Loop> = (0..3600).map(|i| disc.moved(place(i)).unwrap()).collect();
    let discs = Drawing::from_loops(&discs, FillRule::EvenOdd).unwrap();
    let aside = discs.moved(Affine2::shift(0.4, 0.3)).unwrap();
    assert_stops(|| discs.cut(&aside));
}

#[test]
fn a_long_loft_ends_soon_after_another_thread_asks() {
    let profile = Profile::new(Loop::ellipse(20.0, 15.0).unwrap()).unwrap();
    let section = |i: i32| Section {
        profile: profile.clone(),
        place: Affine::turn_z(f64::from(i) * 2.0).then(Affine::shift(v3(0.0, 0.0, f64::from(i)))),
    };
    let sections: Vec<Section> = (0..150).map(section).collect();
    let fine = Tolerance::new(0.002, 0.4).unwrap();
    assert_stops(|| loft(&sections, fine));
}

#[test]
fn a_long_cleaning_ends_soon_after_another_thread_asks() {
    let fine = RingOptions {
        tolerance: Tolerance::new(0.0005, 0.4).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(10.0, fine).unwrap();
    let all = Table::filled(ball.triangle_count(), true);
    assert_stops(|| {
        let cleaned = Draft::from(ball.clone()).cleaned(&all, SPECK)?;
        Ok(cleaned.map(|c| c.solid.triangle_count()))
    });
}

#[test]
fn a_long_search_for_surfaces_ends_soon_after_another_thread_asks() {
    let fine = RingOptions {
        tolerance: Tolerance::new(0.005, 1.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(60.0, fine).unwrap();
    let row = |t: Triangle| t.sides().map(|h| ball.corners()[h].row() as u32);
    let rows = ball.triangles().map(row).collect();
    let mesh = Mesh::new(ball.points().iter().copied().collect(), rows).unwrap();
    let read = mesh.to_solid().unwrap();
    assert_eq!(read.find_surfaces(None).unwrap().len(), 1);
    assert_stops(|| read.find_surfaces(None));
}

#[test]
fn a_long_thinning_ends_soon_after_another_thread_asks() {
    let fine = RingOptions {
        tolerance: Tolerance::new(0.002, 2.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(20.0, fine).unwrap();
    assert_stops(|| {
        let made = ball.with_fewer_triangles(0.05, &FewerOptions::default());
        made.map(|made| made.removed).map_err(|e| match e.kind {
            SimplifyErrorKind::OverBudget(limit) => limit.into(),
            other => panic!("{other}"),
        })
    });
}

#[test]
fn a_long_repair_ends_soon_after_another_thread_asks() {
    let fine = RingOptions {
        tolerance: Tolerance::new(0.0005, 0.6).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(20.0, fine).unwrap();
    let places: Vec<_> = ball.places().skip(1).collect();
    let open = Mesh::from_places(&places).unwrap();
    let options = RepairOptions::default();
    assert_eq!(open.repair(&options).unwrap().report.holes.len(), 1);
    assert_stops(|| {
        let made = open.repair(&options);
        made.map(|made| made.solid.triangle_count())
            .map_err(|e| match e.kind {
                RepairErrorKind::Shape(kind) => kind.into(),
                other => panic!("{other}"),
            })
    });
}
