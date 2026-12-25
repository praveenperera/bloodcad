//! Heights as solids

use feruscad_kernel::{FeatureErrorKind, ReliefOptions, ShapeErrorKind, relief};

use crate::support::assert_near;

#[test]
fn heights_make_a_relief() {
    let options = ReliefOptions {
        base: 2.0,
        ..ReliefOptions::default()
    };
    let rows = [vec![0.0; 3], vec![0.0, 3.0, 0.0], vec![0.0; 3]];
    let hill = relief(&rows, options).unwrap();
    // the peak is a pyramid over four squares, cut along the diagonal between their low corners
    assert_eq!(hill.euler(), 2);
    let b = hill.bounds();
    assert_eq!((b.low.z, b.high.z), (-2.0, 3.0));
    assert_near(hill.volume(), 8.0 + 2.0, 1e-9);
    let options = ReliefOptions {
        width: Some(10.0),
        depth: Some(4.0),
        ..ReliefOptions::default()
    };
    let ramp = [vec![0.0, 2.0], vec![0.0, 2.0]];
    assert_near(relief(&ramp, options).unwrap().volume(), 80.0, 1e-9);
    // turned over, the ramp falls and has the same size
    let scale_z = -1.0;
    let fallen = relief(&ramp, ReliefOptions { scale_z, ..options }).unwrap();
    assert_near(fallen.volume(), 80.0, 1e-9);
    assert_eq!(fallen.bounds().low.z, -3.0);
}

#[test]
fn heights_that_are_no_grid_are_refused() {
    let plain = ReliefOptions::default();
    let why = |rows: &[Vec<f64>], options| relief(rows, options).unwrap_err().kind;
    for rows in [
        vec![],
        vec![vec![0.0, 1.0]],
        vec![vec![0.0], vec![1.0]],
        vec![vec![0.0, 1.0], vec![0.0]],
    ] {
        assert_eq!(why(&rows, plain), FeatureErrorKind::Mismatch);
    }
    let flat = [vec![0.0; 2], vec![0.0; 2]];
    for options in [
        ReliefOptions { base: 0.0, ..plain },
        ReliefOptions {
            scale_z: 0.0,
            ..plain
        },
        ReliefOptions {
            width: Some(-1.0),
            ..plain
        },
        ReliefOptions {
            depth: Some(f64::NAN),
            ..plain
        },
    ] {
        assert_eq!(why(&flat, options), FeatureErrorKind::BadSize);
    }
    let out = FeatureErrorKind::Shape(ShapeErrorKind::OutOfReach);
    assert_eq!(why(&[vec![0.0, 2e6], vec![0.0; 2]], plain), out);
    assert_eq!(why(&[vec![0.0, f64::NAN], vec![0.0; 2]], plain), out);
}

#[test]
fn a_relief_without_a_usable_size_is_refused_before_it_is_built() {
    let rows = [vec![0.0, 1.0], vec![0.0, 1.0]];
    let plain = ReliefOptions::default();
    let why = |options| relief(&rows, options).unwrap_err().kind;
    for bad in [f64::NAN, f64::INFINITY, 2e6, 0.0, -1.0] {
        let width = Some(bad);
        assert_eq!(
            why(ReliefOptions { width, ..plain }),
            FeatureErrorKind::BadSize
        );
        let depth = Some(bad);
        assert_eq!(
            why(ReliefOptions { depth, ..plain }),
            FeatureErrorKind::BadSize
        );
        let base = bad;
        assert_eq!(
            why(ReliefOptions { base, ..plain }),
            FeatureErrorKind::BadSize
        );
    }
    for scale_z in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0] {
        assert_eq!(
            why(ReliefOptions { scale_z, ..plain }),
            FeatureErrorKind::BadSize
        );
    }
}
