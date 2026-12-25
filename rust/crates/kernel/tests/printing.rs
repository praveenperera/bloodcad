//! What a part stands on, what hangs and what starts in the air, measured against arithmetic

use bloodcad_kernel::{
    Affine, BoxPosition, Direction, LayerHeight, Loop, ORIGIN, OverhangAngle, Profile,
    RoundOptions, Section, Solid, Tolerance, V2, V3, block, cone, cylinder, extrude, loft, v2, v3,
};

mod printing {
    mod air;
    mod contact;
    mod directions;
    mod edges;
    mod ledges;
    mod reach;
    mod support;
}

/// From here a slicer supports what looks down
const STANDARD: f64 = 40.0;

fn angle(degrees: f64) -> OverhangAngle {
    OverhangAngle::new(degrees).unwrap()
}

fn layer(mm: f64) -> LayerHeight {
    LayerHeight::new(mm).unwrap()
}

/// A box with its lowest corner in a place
fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

fn boxed(x: f64, y: f64, z: f64) -> Solid {
    stood(x, y, z, ORIGIN)
}

/// A box from its sides
fn slab(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Solid {
    stood(x[1] - x[0], y[1] - y[0], z[1] - z[0], v3(x[0], y[0], z[0]))
}

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

fn moved(s: &Solid, by: Affine) -> Solid {
    s.moved(by).unwrap()
}

fn shifted(s: &Solid, x: f64, y: f64, z: f64) -> Solid {
    moved(s, Affine::shift(v3(x, y, z)))
}

fn union(a: &Solid, b: &Solid) -> Solid {
    a.union(b).unwrap()
}

fn cut(a: &Solid, b: &Solid) -> Solid {
    a.cut(b).unwrap()
}

fn cone_at(bottom: f64, top: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cone(bottom, top, height, options).unwrap()
}

fn polygon(outline: &[V2]) -> Profile {
    Profile::new(Loop::polygon(outline).unwrap()).unwrap()
}

/// A prism along z
fn prism(outline: &[V2], long: f64) -> Solid {
    extrude(&polygon(outline), long, Tolerance::STANDARD).unwrap()
}

/// A prism along x from an outline of y and z
fn bar(outline: &[V2], long: f64) -> Solid {
    moved(&prism(outline, long), along_x(ORIGIN))
}

/// Takes y and z of a sketch to y and z of space
fn along_x(origin: V3) -> Affine {
    Affine {
        x: v3(0.0, 1.0, 0.0),
        y: v3(0.0, 0.0, 1.0),
        z: v3(1.0, 0.0, 0.0),
        origin,
    }
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// A round rod along y that starts at a place
fn rod_along_y(radius: f64, long: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        axis: Direction::Y,
        ..RoundOptions::default()
    };
    cylinder(radius, long, options).unwrap()
}

/// An upright rod that starts at a place
fn round_post(radius: f64, high: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, high, options).unwrap()
}

/// Two walls 20 mm apart with a roof between them, whose lower side has these heights at the first
/// wall, in the middle and at the other
fn roofed(first: f64, middle: f64, other: f64) -> Solid {
    let outline = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(10.0, first),
        v2(20.0, middle),
        v2(30.0, other),
        v2(30.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 40.0),
        v2(0.0, 40.0),
    ];
    moved(&prism(&outline, 10.0), Affine::turn_x(90.0))
}
