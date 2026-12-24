//! Movements that are told as free and are not. Each of these is a fault that is still there, and
//! loses its `ignore` once it is repaired

use super::super::*;
use bloodcad_kernel::{
    ExternalGearOptions, GearSpec, RackSpec, cone, external_gear, gear_rack, mesh_rack,
};

#[test]
#[ignore = "GearDrive::motion ends after one tooth, and a rack goes on"]
fn a_rack_does_not_go_through_what_lies_in_its_way() {
    let gear = GearSpec {
        flank_thinning: 0.1,
        ..GearSpec::new(20, 2.0)
    };
    let teeth = RackSpec {
        flank_thinning: 0.1,
        ..RackSpec::new(20, 2.0)
    };
    let gear = external_gear(gear, 6.0, ExternalGearOptions::default()).unwrap();
    let drive = mesh_rack(&gear, &gear_rack(teeth, 6.0).unwrap()).unwrap();
    let rack = drive.second.moved(drive.place.map()).unwrap();
    // 20 mm beyond the end of the rack, which it reaches after a sixth of a turn
    let end = rack.bounds().high;
    let middle = v3(end.x, end.y + 25.0, 3.0);
    let stop = block(v3(10.0, 10.0, 10.0), BoxPosition::Center(middle)).unwrap();
    let m = drive
        .motion()
        .unwrap()
        .with_part("stop", stop, &[])
        .unwrap();
    let told = m.check_clearance(0.05, 0.01);
    assert!(matches!(told, Err(MotionError::Collision(_))), "{told:?}");
}

#[test]
#[ignore = "the skin has a hole below the tip of a dent that is a cone"]
fn a_pin_does_not_go_through_the_tip_of_a_drilled_dent() {
    // the tip of a drill of 118 degrees, at the origin, with 9 mm of material below it
    let (radius, deep) = (11.0, 6.6);
    let size = v3(40.0, 40.0, 15.0);
    let dent = cone(0.0, radius, deep + 0.1, RoundOptions::default()).unwrap();
    let plate = block(size, BoxPosition::Center(v3(0.0, 0.0, deep - 7.5)))
        .unwrap()
        .cut(&dent)
        .unwrap();
    let pin = cylinder(0.6, 30.0, RoundOptions::default())
        .unwrap()
        .moved(Affine::shift(v3(0.0, 0.0, 10.0)))
        .unwrap();
    let down = PartMove::Slide {
        along: Direction::Z.reversed(),
        ratio: 1.0,
    };
    let m = Motion::new(0.0, 15.0)
        .and_then(|m| m.with_part("plate", plate, &[]))
        .and_then(|m| m.with_part("pin", pin, &[down]))
        .and_then(|m| m.with_touching("plate", "pin", 1.0))
        .unwrap();
    // at 11 mm a ball of 1 mm fits into both, and at 15 one of 1.2 mm
    let met = m.collisions().unwrap();
    assert!(met.first().is_some_and(|a| a.value < 11.1), "{met:?}");
}

#[test]
#[ignore = "the looks at joined parts are all whole turns apart then"]
fn parts_that_spin_against_each_other_are_never_joined() {
    let bar = |size| block(size, BoxPosition::Center(ORIGIN)).unwrap();
    let across = bar(v3(2.0, 20.0, 2.0))
        .moved(Affine::shift(v3(9.0, 0.0, 0.0)))
        .unwrap();
    let spin = PartMove::Turn {
        around: Axis::default(),
        ratio: 1000.0,
    };
    let m = Motion::new(0.0, 360.0)
        .and_then(|m| m.with_part("bar", bar(v3(20.0, 2.0, 2.0)), &[spin]))
        .and_then(|m| m.with_part("across", across, &[]))
        .unwrap();
    let joined = m.with_joined("bar", "across");
    assert!(matches!(joined, Err(MotionError::Torn { .. })));
}
