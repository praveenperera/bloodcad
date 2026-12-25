//! Screw threads and their ridges

use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine, Hand, Meeting, ORIGIN, RidgeOptions, RoundOptions, Solid, SweepError, ThreadOptions,
    ThreadSize, cylinder, thread_cutter, thread_ridge, threaded_rod, v3,
};

use super::support::{STANDARD, assert_near, assert_shape, refused, sound, tolerance};

/// M8 over 10 mm
const M8: ThreadSize = ThreadSize {
    diameter: 8.0,
    pitch: 1.25,
    length: 10.0,
    clearance: 0.0,
};

/// Volume per turn of a ridge with straight flanks, from the area at every height
fn turn_volume(inner: f64, outer: f64, pitch: f64, crest: f64, root: f64) -> f64 {
    let flanks = (1.0 - crest - root) * pitch;
    PI * (inner * inner * root * pitch
        + outer * outer * crest * pitch
        + flanks * (inner * inner + inner * outer + outer * outer) / 3.0)
}

fn rod(radius: f64, height: f64, z: f64) -> Solid {
    let options = RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

#[test]
fn a_threaded_rod_has_the_volume_and_the_radii_of_its_thread() {
    let handed = |hand| {
        let options = ThreadOptions {
            lead_in: false,
            hand,
            tolerance: tolerance(0.002, 4.0),
            ..ThreadOptions::default()
        };
        sound(threaded_rod(M8, &options))
    };
    let right = handed(Hand::Right);
    let depth = 0.625 / 2.0 * 1.25 * 3f64.sqrt();
    let wanted = 8.0 * turn_volume(4.0 - depth, 4.0, 1.25, 0.125, 0.25);
    assert_near(right.volume(), wanted, 0.6);
    assert_eq!((right.shell_count(), right.euler()), (1, 2));
    assert_near(right.bounds().low.z, 0.0, 1e-9);
    assert_near(right.bounds().high.z, 10.0, 1e-9);
    assert_near(right.bounds().high.x, 4.0, 0.01);
    let left = handed(Hand::Left);
    assert_near(left.volume(), right.volume(), 0.02);
    // a mirror of the right-handed rod is the left-handed one
    let mirrored = right.moved(Affine::scale(1.0, -1.0, 1.0, ORIGIN)).unwrap();
    let shared = left.intersect(&mirrored).unwrap();
    assert!(shared.volume() > right.volume() - 0.1);
}

#[test]
fn a_printed_bolt_turns_in_its_nut_with_the_clearance_on_all_sides() {
    let options = ThreadOptions::default();
    let size = |length, clearance| ThreadSize {
        diameter: 10.0,
        pitch: 2.0,
        length,
        clearance,
    };
    let whole = rod(9.0, 8.0, 0.0);
    let nut = |clearance| {
        let tool = sound(thread_cutter(size(8.0, clearance), &options));
        whole.cut(&tool).unwrap()
    };
    // one pitch lower is the same place in the thread
    let seated = |clearance| {
        let bolt = sound(threaded_rod(size(12.0, clearance), &options));
        bolt.moved(Affine::shift(v3(0.0, 0.0, -2.0))).unwrap()
    };
    let loose = sound(Ok(nut(0.4)));
    assert_eq!((loose.shell_count(), loose.euler()), (1, 0));
    // the gap of 0.4 between crest and groove is half as wide between the flanks
    match seated(0.4).meeting(&loose).unwrap() {
        Meeting::Apart { gap } => assert_near(gap, 0.2, 0.01),
        other => panic!("{other:?}"),
    }
    // without clearance only the facets keep them apart
    match seated(0.0).meeting(&nut(0.0)).unwrap() {
        Meeting::Apart { gap } => assert!(gap < 0.01, "{gap}"),
        Meeting::Unclear => (),
        other => panic!("{other:?}"),
    }
}

#[test]
fn facets_take_nothing_of_the_gap_between_the_flanks() {
    let coarse = tolerance(0.1, 20.0);
    let cases = [
        (10.0, 2.0, 0.02, STANDARD),
        (36.6, 3.84, 0.05, STANDARD),
        (33.6, 3.72, 0.072, STANDARD),
        (33.6, 3.72, 0.1, coarse),
    ];
    for (diameter, pitch, clearance, tolerance) in cases {
        for hand in [Hand::Right, Hand::Left] {
            let options = ThreadOptions {
                lead_in: false,
                hand,
                tolerance,
                ..ThreadOptions::default()
            };
            let size = ThreadSize {
                diameter,
                pitch,
                length: 2.0 * pitch,
                clearance,
            };
            // both stand on the same place
            let bolt = sound(threaded_rod(size, &options));
            let tool = sound(thread_cutter(size, &options));
            let nut = rod(0.6 * diameter, pitch, 0.5 * pitch).cut(&tool).unwrap();
            // the flanks lean sideways as well, most of all at the crests of the nut, and that takes
            // some of the way between them
            let crests = 0.5 * diameter + 0.5 * clearance - 0.3125 * 3f64.sqrt() * pitch;
            let climb = pitch / (TAU * crests);
            let true_gap = 0.5 * clearance / (1.0 + 0.75 * climb * climb).sqrt();
            // how deep the facets are
            let most = 4.0 * if tolerance == STANDARD { 0.01 } else { 0.1 };
            match bolt.meeting(&nut).unwrap() {
                Meeting::Apart { gap } => {
                    assert!(gap > true_gap - 1e-6, "{diameter} {gap} {true_gap}");
                    assert!(gap < true_gap + most, "{diameter} {gap}");
                }
                other => panic!("{diameter}: {other:?}"),
            }
        }
    }
}

#[test]
fn ridges_join_a_rod() {
    let options = RidgeOptions {
        tolerance: tolerance(0.002, 4.0),
        ..RidgeOptions::default()
    };
    let ridge = sound(thread_ridge(6.0, 2.5, 7.5, &options));
    assert_near(ridge.bounds().low.z, -1.05, 1e-9);
    assert_near(ridge.bounds().high.z, 8.55, 1e-9);
    // a triangle 1.8 high and 2.1 wide, whose middle circles at 5.7 + 0.6
    let wanted = 0.5 * 1.8 * 2.1 * TAU * 6.3 * 3.0;
    assert_near(ridge.volume(), wanted, 0.3);
    let whole = rod(6.15, 7.5, 0.0).union(&ridge).unwrap();
    assert_eq!(whole.shell_count(), 1);
    let options = RidgeOptions {
        inward: true,
        crest: 0.5,
        hand: Hand::Left,
        ..RidgeOptions::default()
    };
    let square = sound(thread_ridge(6.0, 2.5, 5.0, &options));
    assert!(square.bounds().high.x < 6.31 && square.bounds().high.x > 6.29);
}

#[test]
fn a_ridge_is_as_wide_at_its_wall_as_asked() {
    let tooth = |inward| {
        let options = RidgeOptions {
            depth: Some(1.5),
            half_width: Some(1.3),
            crest: 0.4,
            inward,
            ..RidgeOptions::default()
        };
        sound(thread_ridge(6.0, 4.0, 10.0, &options))
    };
    let wall = rod(6.0, 30.0, -10.0);
    // only what shows, on the outside of a neck and on the inside of a lid
    let outward = tooth(false).cut(&wall).unwrap();
    let inward = tooth(true).intersect(&wall).unwrap();
    assert_near(outward.bounds().high.x, 7.5, 1e-9);
    for shown in [outward, inward] {
        let shown = sound(Ok(shown));
        assert_near(shown.bounds().low.z, -1.3, 0.005);
        assert_near(shown.bounds().high.z, 11.3, 0.005);
    }
    // the flanks go on into the wall at the same slope
    let whole = tooth(false).bounds();
    assert_near(whole.low.z, -1.48, 1e-9);
    assert_near(whole.high.z, 11.48, 1e-9);
}

#[test]
fn threads_refuse_sizes_that_leave_no_core() {
    let rod = |diameter, pitch, length| {
        let size = ThreadSize {
            diameter,
            pitch,
            length,
            clearance: 0.0,
        };
        let options = ThreadOptions::default();
        let e = refused(threaded_rod(size, &options));
        assert_eq!(refused(thread_cutter(size, &options)), e);
        e
    };
    assert_eq!(rod(8.0, 0.0, 10.0), SweepError::BadSize);
    assert_eq!(rod(2.0, 3.0, 10.0), SweepError::TooLarge);
    assert_eq!(rod(8.0, 1.25, 0.5), SweepError::TooLarge);
    let plain = RidgeOptions::default();
    let ridge = |options| thread_ridge(6.0, 2.0, 8.0, &options);
    let blunt = RidgeOptions {
        crest: 2.0,
        ..plain
    };
    assert_eq!(refused(ridge(blunt)), SweepError::BadSize);
    let wide = |half_width| RidgeOptions {
        half_width: Some(half_width),
        ..plain
    };
    assert_eq!(refused(ridge(wide(1.2))), SweepError::TooLarge);
    assert_eq!(refused(ridge(wide(0.0))), SweepError::BadSize);
    // apart at the wall, but not 0.3 mm further in, where each is 1.0625 to either side
    assert_eq!(refused(ridge(wide(0.85))), SweepError::TooLarge);
    sound(ridge(wide(0.75)));
    let inward = RidgeOptions {
        inward: true,
        ..plain
    };
    let e = refused(thread_ridge(1.0, 2.0, 8.0, &inward));
    assert_eq!(e, SweepError::TooLarge);
}

#[test]
fn a_ridge_that_needs_more_facets_than_a_curve_may_have_is_refused() {
    // 400 turns with 36 facets each. Fewer would leave the tolerance
    let e = refused(thread_ridge(6.0, 1.0, 400.0, &RidgeOptions::default()));
    assert_shape(e, feruscad_kernel::ShapeErrorKind::TooFine);
}
