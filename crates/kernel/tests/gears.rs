//! Gears against the formulas of the textbooks, and how they run together

use std::f64::consts::PI;

use feruscad_kernel::trig::{acos, cos, tan};
use feruscad_kernel::{
    Affine, ExternalGearOptions, Gear, GearError, GearGeometry, GearHand, GearKind, GearMesh,
    GearSpec, InternalGearOptions, OverhangAngle, RingWall, Solid, Teeth, Tolerance, ToothPlane,
    external_gear, internal_gear, mesh_gears,
};

mod gears {
    mod drives;
    mod pairs;
    mod planets;
    mod running;
    mod shapes;
}

const TWENTY: f64 = 20.0 * PI / 180.0;

fn involute(angle: f64) -> f64 {
    tan(angle) - angle
}

fn radians(degrees: f64) -> f64 {
    degrees * PI / 180.0
}

#[track_caller]
fn assert_near(a: f64, b: f64, slack: f64) {
    assert!((a - b).abs() <= slack, "{a} instead of {b}");
}

fn external(spec: GearSpec) -> GearGeometry {
    GearGeometry::new(spec, GearKind::External).unwrap()
}

fn internal(spec: GearSpec) -> GearGeometry {
    GearGeometry::new(spec, GearKind::Internal).unwrap()
}

fn spur(spec: GearSpec, thickness: f64) -> Gear {
    external_gear(spec, thickness, ExternalGearOptions::default()).unwrap()
}

fn helical(degrees: f64, hand: GearHand) -> Teeth {
    Teeth::Helical { degrees, hand }
}

fn arrow(degrees: f64, hand: GearHand) -> Teeth {
    Teeth::Herringbone { degrees, hand }
}

fn is_sound(s: &Solid) -> bool {
    s.self_crossing().unwrap().is_none()
}

/// A part that prints as it lies: in one clean piece on the bed, with nothing that needs support
#[track_caller]
fn assert_prints(s: &Solid) {
    assert!(s.bounds().low.z.abs() < 1e-9 && s.bed_contact() >= 1.0);
    assert!(s.shell_count() == 1 && is_sound(s));
    let hanging = s.overhang(OverhangAngle::new(44.5).unwrap());
    assert!(hanging < 1e-6, "{hanging} mm² hang over");
}

/// How far two parts are apart, or minus the volume that they share
fn room(a: &Solid, b: &Solid) -> f64 {
    use feruscad_kernel::Interference::{Clear, Overlapping, Tight, Touching, Unknown};
    match a.interference(b, 0.0).unwrap() {
        Clear(c) | Tight(c) => c.distance,
        Touching(_) => 0.0,
        Overlapping(volume) => -volume,
        Unknown(c) => panic!("{c:?}"),
    }
}

/// The least gap of two gears at six places of one tooth, or minus the largest shared volume
fn gap(first: &Gear, second: &Gear, mesh: &GearMesh) -> f64 {
    let teeth = |g: &Gear| g.geometry.spec().teeth as f64;
    // a gear next to the first turns against it, and a ring turns with it
    let against = match second.geometry.kind() {
        GearKind::Internal => teeth(first) / teeth(second),
        GearKind::External => -teeth(first) / teeth(second),
    };
    (0..6)
        .map(|k| {
            let turn = 60.0 / teeth(first) * f64::from(k);
            let a = first.solid.moved(Affine::turn_z(turn)).unwrap();
            let place = Affine::turn_z(turn * against).then(mesh.place.map());
            room(&a, &second.solid.moved(place).unwrap())
        })
        .fold(f64::INFINITY, f64::min)
}

/// A ring whose teeth end where those of the gear inside can touch them
fn ring_around(inner: &Gear, teeth: usize, thickness: f64) -> Gear {
    let spec = GearSpec {
        teeth,
        ..inner.geometry.spec()
    };
    let full = mesh_gears(&inner.geometry, &internal(spec), thickness).unwrap();
    let short = GearSpec {
        tip_cut: full.tip_cut,
        ..spec
    };
    let ring = internal_gear(short, thickness, InternalGearOptions::default()).unwrap();
    let mesh = mesh_gears(&inner.geometry, &ring.geometry, thickness).unwrap();
    assert_eq!(mesh.tip_cut, 0.0);
    ring
}
