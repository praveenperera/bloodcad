//! Joints that are made, checked and refused

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    Affine, Assembly, BoxPosition, Direction, HingeSizes, HingeSpec, Joint, JointFault, JointHalf,
    Loop, Motion, MotionReport, OverhangAngle, PartMove, Placement, Plane, Profile, RoundOptions,
    ShapeErrorKind, SnapFitSizes, SnapFitSpec, Solid, Tolerance, V2, V3, block, cylinder, extrude,
    pin_hinge, snap_fit, v2, v3,
};

mod joints {
    mod box_hinges;
    mod latches;
    mod lids;
    mod own_parts;
    mod refusals;
    mod seats;
    mod shapes;
    mod swings;
}

/// The tangent of 22.5 degrees and the square root of 2, for level roofs and slopes of 45 degrees
const EIGHTH: f64 = 0.414_213_562_373_095_05;
const SLANT: f64 = std::f64::consts::SQRT_2;

fn near(a: f64, b: f64, slack: f64) -> bool {
    (a - b).abs() <= slack
}

#[track_caller]
fn assert_near(a: f64, b: f64, slack: f64) {
    assert!(near(a, b, slack), "{a} instead of {b}");
}

fn boxed(x: f64, y: f64, z: f64, corner: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(corner)).unwrap()
}

fn round(radius: f64, height: f64, at: V3, axis: Direction) -> Solid {
    let there = RoundOptions {
        at,
        axis,
        ..RoundOptions::default()
    };
    cylinder(radius, height, there).unwrap()
}

/// A solid along x, whose section is drawn as seen from +x
fn bar(section: &[V2], from: f64, to: f64) -> Solid {
    let side = Plane::new(v3(from, 0.0, 0.0), Direction::Y, Direction::X).unwrap();
    raised(section, to - from)
        .moved(Affine::onto(side))
        .unwrap()
}

fn raised(outline: &[V2], height: f64) -> Solid {
    let outline = Profile::new(Loop::polygon(outline).unwrap()).unwrap();
    extrude(&outline, height, Tolerance::STANDARD).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Affine {
    Affine::shift(v3(x, y, z))
}

fn there(x: f64, y: f64, z: f64) -> Placement {
    Placement::shift(v3(x, y, z)).unwrap()
}

fn shared_volume(a: &Solid, b: &Solid) -> f64 {
    match a.intersect(b) {
        Ok(both) => both.volume(),
        Err(e) if e.kind == ShapeErrorKind::Nothing => 0.0,
        Err(e) => panic!("{e}"),
    }
}

/// The distance of two solids, 0 if they meet
fn gap(a: &Solid, b: &Solid) -> f64 {
    a.gap_to(b).unwrap().unwrap_or(0.0)
}

/// Where the drive is when the first parts meet
fn met(m: &Motion) -> Option<f64> {
    match m.check(0.01).unwrap() {
        MotionReport::Collides(a) => Some(a.value),
        MotionReport::Clear { .. } => None,
    }
}

/// One solid that stays, and one that follows the drive
fn pair(from: f64, to: f64, still: &Solid, moving: Solid, moves: &[PartMove]) -> Motion {
    Motion::new(from, to)
        .unwrap()
        .with_part("still", still.clone(), &[])
        .unwrap()
        .with_part("moving", moving, moves)
        .unwrap()
}

fn slide(along: Direction) -> [PartMove; 1] {
    [PartMove::Slide { along, ratio: 1.0 }]
}

/// The second half in its place
fn placed(j: &Joint) -> Solid {
    j.second().moved(j.place().map()).unwrap()
}

/// What the check says about a joint, in a word or two
fn verdict(j: &Joint) -> String {
    let Err(e) = j.check() else {
        return "ok".into();
    };
    match e {
        JointFault::Blocked { step, .. } => format!("blocked {step}"),
        JointFault::Jams { value, .. } => format!("jams at {value:.2}"),
        JointFault::SwingJams { .. } => "swing jams".into(),
        JointFault::SwingUnclear { .. } => "swing unclear".into(),
        JointFault::Tight { .. } => "tight".into(),
        JointFault::Slips { hold } => format!("slips {hold}"),
        JointFault::Unlatched { value, .. } => format!("open at {value:.0}"),
        JointFault::ArmLoose => "loose".into(),
        JointFault::SpringBlocked { gap, .. } => format!("blocked at {gap:.2}"),
        JointFault::FallsOut => "falls out".into(),
        JointFault::InPieces { half } => format!("{half:?} in pieces"),
        JointFault::Motion(e) => format!("not known: {e}"),
    }
}

#[track_caller]
fn assert_verdict(j: &Joint, want: &str) {
    assert_eq!(verdict(j), want);
}

/// Checks a joint, and says what does not print without support or stand on the bed
///
/// `bridges` is the area of flat roofs over small holes in mm², which only have to be bridged
#[track_caller]
fn assert_sound(j: &Joint, bridges: f64) {
    assert_verdict(j, "ok");
    assert_prints(j, bridges);
}

#[track_caller]
fn assert_prints(j: &Joint, bridges: f64) {
    let extra = j.extra().map(|e| &e.solid);
    let mut hanging = 0.0;
    for (k, s) in [j.first(), j.second()].into_iter().chain(extra).enumerate() {
        assert_on_bed(s, &format!("part {k}"));
        assert!(s.bed_contact() >= 1.0, "part {k} stands on a point");
        hanging += s.overhang(steep());
    }
    assert!(
        near(hanging, bridges, 0.05 * bridges + 1e-6),
        "{hanging} mm² hang over instead of {bridges}"
    );
}

/// One clean body that starts at z = 0
#[track_caller]
fn assert_on_bed(s: &Solid, name: &str) {
    assert!(s.bounds().low.z.abs() <= 1e-9, "{name} is off the bed");
    assert_eq!(s.shell_count(), 1, "{name} is in pieces");
    assert_eq!(s.self_crossing(), Ok(None), "{name} is tangled");
}

/// Slopes of 45 degrees print without support
fn steep() -> OverhangAngle {
    OverhangAngle::new(44.5).unwrap()
}

/// A hinge for two flat parts of 24 mm
fn small_hinge() -> HingeSpec {
    HingeSpec::new(HingeSizes {
        length: 24.0,
        pin: 3.0,
        leaf: 12.0,
        thickness: 2.4,
    })
}

fn hook() -> SnapFitSpec {
    SnapFitSpec::new(SnapFitSizes {
        length: 15.0,
        thickness: 1.6,
        width: 6.0,
        grip: 0.8,
        allowed_strain: 0.02,
    })
}

#[test]
fn a_joint_goes_into_an_assembly_with_others() {
    let j = pin_hinge(small_hinge(), None).unwrap();
    let whole = Assembly::new("box")
        .and_then(|a| a.with_child(j.assembly("left")?))
        .and_then(|a| a.with_child(j.assembly("right")?))
        .unwrap();
    let names: Vec<&str> = whole.walk().map(|v| v.node.name()).collect();
    assert_eq!(
        names,
        [
            "box",
            "left",
            "left-first",
            "left-second",
            "left-extra",
            "right",
            "right-first",
            "right-second",
            "right-extra"
        ]
    );
}
