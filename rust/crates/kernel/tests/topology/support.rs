//! Parts that several tests group, and what they compare

use bloodcad_kernel::{
    Affine, BoxPosition, Direction, Loop, ORIGIN, Path, Profile, RoundOptions, Solid, Surface,
    Tolerance, Topology, V3, block, cylinder, extrude, v2, v3,
};

/// A box from the origin
pub(crate) fn stood(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(ORIGIN)).unwrap()
}

/// A box around a place
pub(crate) fn around(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(at)).unwrap()
}

/// A rod whose middle is at a place
pub(crate) fn rod(radius: f64, height: f64, at: V3, axis: Direction) -> Solid {
    let options = RoundOptions {
        at,
        axis,
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

/// The solid of an outline
pub(crate) fn raised(outline: Loop, height: f64, tolerance: Tolerance) -> Solid {
    extrude(&Profile::new(outline).unwrap(), height, tolerance).unwrap()
}

pub(crate) fn shifted(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    s.moved(Affine::shift(v3(x, y, z))).unwrap()
}

/// How often each kind of face occurs: flat, cylinder, cone, sphere, any other
pub(crate) fn kinds(t: &Topology<'_>) -> [usize; 5] {
    let mut n = [0; 5];
    for f in t.faces() {
        n[match f.surface() {
            Surface::Flat { .. } => 0,
            Surface::Cylinder { .. } => 1,
            Surface::Cone { .. } => 2,
            Surface::Sphere { .. } => 3,
            Surface::Torus { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => 4,
        }] += 1;
    }
    n
}

/// A bar with round corners, twice `x` by twice `y` in size
pub(crate) fn rounded_bar(x: f64, y: f64, r: f64, height: f64, tolerance: Tolerance) -> Solid {
    let mut p = Path::start(v2(-x + r, -y)).unwrap();
    for (line, arc) in [
        (v2(x - r, -y), v2(x, -y + r)),
        (v2(x, y - r), v2(x - r, y)),
        (v2(-x + r, y), v2(-x, y - r)),
        (v2(-x, -y + r), v2(-x + r, -y)),
    ] {
        p.line_to(line).unwrap().tangent_arc_to(arc).unwrap();
    }
    raised(p.close().unwrap(), height, tolerance)
}

#[track_caller]
pub(crate) fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[track_caller]
pub(crate) fn assert_at(found: V3, wanted: V3, off: f64) {
    assert!(
        (found - wanted).len() <= off,
        "{found:?} instead of {wanted:?}"
    );
}
