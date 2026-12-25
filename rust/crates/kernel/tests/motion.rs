//! Parts that move together: when they meet, how close they come and how far they go

use feruscad_kernel::{
    Affine, Approach, Axis, BoxPosition, Direction, Interference, Motion, MotionError,
    MotionReport, ORIGIN, PartMove, RoundOptions, Solid, Tolerance, V3, block, cylinder, v3,
};

mod motion {
    mod checks;
    mod cured;
    mod drives;
    mod errors;
    mod paths;
    mod plays;
    mod promises;
    mod rests;
    mod ways;
}

const Z_AXIS: Axis = Axis {
    through: ORIGIN,
    direction: Direction::Z,
};

/// A turn around the z axis, one degree for each unit
const SPIN: PartMove = PartMove::Turn {
    around: Z_AXIS,
    ratio: 1.0,
};

/// A slide along x, one mm for each unit
const ALONG_X: PartMove = PartMove::Slide {
    along: Direction::X,
    ratio: 1.0,
};

/// How exact a smallest gap is unless a test needs it better
const FINE: f64 = 0.01;

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// A box between two places along each axis
fn span((x0, x1): (f64, f64), (y0, y1): (f64, f64), (z0, z1): (f64, f64)) -> Solid {
    let size = v3(x1 - x0, y1 - y0, z1 - z0);
    block(size, BoxPosition::Corner(v3(x0, y0, z0))).unwrap()
}

/// A box around a place
fn around(at: V3, x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

fn centered(x: f64, y: f64, z: f64) -> Solid {
    around(ORIGIN, x, y, z)
}

fn shifted(s: &Solid, by: V3) -> Solid {
    s.moved(Affine::shift(by)).unwrap()
}

/// A pin that stands on a place
fn pin(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn rough_pin(radius: f64, height: f64, at: V3, tolerance: Tolerance) -> Solid {
    let options = RoundOptions {
        at,
        tolerance,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// Two parts where the first one moves
fn against(from: f64, to: f64, one: (&str, &Solid, &[PartMove]), two: (&str, &Solid)) -> Motion {
    Motion::new(from, to)
        .and_then(|m| m.with_part(one.0, one.1.clone(), one.2))
        .and_then(|m| m.with_part(two.0, two.1.clone(), &[]))
        .unwrap()
}

/// Where the parts meet first
#[track_caller]
fn hit(m: &Motion) -> Approach {
    match m.check(FINE).unwrap() {
        MotionReport::Collides(a) => a,
        MotionReport::Clear { closest } => panic!("nothing meets, and the closest is {closest:?}"),
    }
}

/// Where the parts come closest without meeting
#[track_caller]
fn closest(m: &Motion, accuracy: f64) -> Approach {
    match m.check(accuracy).unwrap() {
        MotionReport::Clear { closest: Some(a) } => a,
        other => panic!("{other:?}"),
    }
}

/// How far two solids are apart, or None when they share a volume
fn gap(a: &Solid, b: &Solid) -> Option<f64> {
    match a.interference(b, 0.0).unwrap() {
        Interference::Clear(c) | Interference::Tight(c) => Some(c.distance),
        Interference::Touching(_) => Some(0.0),
        Interference::Overlapping(_) => None,
        Interference::Unknown(c) => panic!("{c:?}"),
    }
}

/// What a check of the clearance says in a few words
fn told(m: &Motion, clearance: f64) -> String {
    match m.check_clearance(clearance, FINE) {
        Ok(()) => "clear".into(),
        Err(MotionError::Collision(a)) => format!("{} meets {}", a.first, a.second),
        Err(MotionError::TooClose(a)) => {
            format!("{} and {} {:.3}", a.first, a.second, a.gap)
        }
        Err(MotionError::BadSize) => "bad size".into(),
        Err(e) => panic!("{e}"),
    }
}
