//! Parts that several tests read and write, and what they compare

use bloodcad_files::{FilePlace, ImportError, ImportErrorKind};
use bloodcad_kernel::{BoxPosition, ORIGIN, RoundOptions, Solid, V3, block, cylinder, v3};

/// A cube around a place
pub(crate) fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

/// A box from its lowest corner
pub(crate) fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

/// A box from the origin
pub(crate) fn plate(x: f64, y: f64, z: f64) -> Solid {
    stood(x, y, z, ORIGIN)
}

/// A rod that stands on a place
pub(crate) fn rod(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// An error on a line
pub(crate) fn on_line(kind: ImportErrorKind, n: usize) -> ImportError {
    ImportError {
        kind,
        place: Some(FilePlace::Line(n)),
        file: None,
    }
}

#[track_caller]
pub(crate) fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}
