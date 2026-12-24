//! What a joint says that cannot be made or does not work

use bloodcad::{
    BayonetOptions, BayonetSizes, Fault, FaultCode, FaultPlace, HingeOptions, HingePin, HingeSizes,
    Pressure, Quantity, SnapFitOptions, SnapFitSizes, SnapLatchOptions, SnapLatchSizes,
    SpringMaterial, degrees, mm,
};

use super::super::*;

fn hinge() -> HingeOptions {
    HingeOptions::new(HingeSizes {
        length: mm(40.0),
        pin: mm(5.0),
        leaf: mm(8.0),
        thickness: mm(2.4),
    })
}

fn hook() -> SnapFitOptions {
    SnapFitOptions::new(SnapFitSizes {
        length: mm(18.0),
        thickness: mm(1.6),
        width: mm(6.0),
        grip: mm(1.0),
        allowed_strain: 0.02,
    })
}

/// The fault is about a place in this box
#[track_caller]
fn assert_in(fault: &Fault, low: [f64; 3], high: [f64; 3]) {
    let Some(FaultPlace::Space(p)) = fault.place else {
        panic!("{fault:?} has no place")
    };
    let p = [p.x, p.y, p.z].map(bloodcad::Length::in_mm);
    let is_in = (0..3).all(|k| (low[k] - 0.3..=high[k] + 0.3).contains(&p[k]));
    assert!(is_in, "{p:?}");
}

#[test]
fn sizes_that_do_not_work_say_which_would() {
    // cones of a hinge that prints at once would fuse
    let tight = HingeOptions {
        clearance: mm(0.15),
        ..hinge()
    };
    let fault = tight.print_in_place().unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::OutOfRange, "hinge")
    );
    assert_eq!(fault.required, Some(Quantity::from(mm(0.2))));
    assert!(tight.with_glued_pin().is_ok());
    let made = HingeOptions {
        clearance: mm(0.2),
        ..hinge()
    };
    assert!(made.print_in_place().is_ok());

    // the first half has the knuckles at both ends
    let even = HingeOptions {
        knuckles: 4,
        ..hinge()
    };
    let fault = even.with_glued_pin().unwrap_err();
    assert_eq!(fault.code, FaultCode::BadCount);
    assert_eq!(fault.required, Some(Quantity::number(5.0)));

    // an angle is told in degrees
    let sizes = BayonetSizes {
        diameter: mm(30.0),
        grip: mm(1.5),
        height: mm(10.0),
    };
    let short = BayonetOptions {
        turn: degrees(2.0),
        ..BayonetOptions::new(sizes)
    };
    let fault = short.make().unwrap_err();
    assert_eq!(fault.code, FaultCode::BadAngle);
    assert_eq!(fault.measured, Some(Quantity::from(degrees(2.0))));
    assert_eq!(fault.required, Some(Quantity::from(degrees(5.0))));
}

#[test]
fn a_hook_that_stretches_too_much_says_by_how_much() {
    let mut stiff = hook();
    stiff.sizes.allowed_strain = 0.005;
    let fault = stiff.make().unwrap_err();
    assert_eq!(fault.code, FaultCode::TooMuchStrain);
    assert_eq!(fault.required, Some(Quantity::number(0.005)));
    // percent in place of a share
    stiff.sizes.allowed_strain = 2.0;
    let fault = stiff.make().unwrap_err();
    assert_eq!(fault.code, FaultCode::BadSize);
    assert!(fault.hints[0].contains("0.02 for 2 percent"), "{fault:?}");
}

#[test]
fn a_part_in_the_way_of_a_lid_is_found_with_its_place() {
    let j = hinge().print_in_place().unwrap();
    let lid = boxed([40.0, 30.0, 2.4], [0.0, 6.0, 0.0]);
    let floor = boxed([40.0, 30.0, 2.4], [0.0, -36.0, 0.0]);
    let whole = j
        .join_first(&floor)
        .and_then(|j| j.join_second(&lid))
        .unwrap();
    // the folded lid is 5.8 mm above the bed, and this post is taller
    let post = boxed([3.0, 3.0, 7.0], [10.0, -30.0, 0.0]);
    let fault = whole.join_first(&post).unwrap().check().unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::Collides, "hinge")
    );
    assert_in(&fault, [10.0, -30.0, 5.0], [13.0, -27.0, 7.0]);
    // a part that is beside the leaf and not on it
    let loose = boxed([3.0, 3.0, 2.0], [10.0, -50.0, 0.0]);
    let fault = whole.join_first(&loose).unwrap().check().unwrap_err();
    assert_eq!(fault.code, FaultCode::Apart);
    assert!(fault.reason.contains("first half"));
}

#[test]
fn a_web_on_a_beam_leaves_no_room_to_bend() {
    let j = hook().make().unwrap();
    let web = boxed([9.0, 1.6, 3.0], [-1.0, 0.0, 5.0]);
    let fault = j.join_first(&web).unwrap().check().unwrap_err();
    assert_eq!(fault.code, FaultCode::SpringBlocked);
    assert_in(&fault, [-1.0, 0.0, 5.0], [8.0, 1.6, 8.0]);
}

#[test]
fn a_wall_in_the_way_in_is_found() {
    let j = hook().make().unwrap();
    // a bridge around the socket to a wall that the second half would have to pass
    let own = boxed([2.0, 8.0, 6.0], [-2.0, -8.0, 0.0])
        .join(&boxed([30.0, 2.0, 6.0], [-2.0, -8.0, 0.0]))
        .and_then(|s| s.join(&boxed([1.0, 14.0, 6.0], [27.0, -8.0, 0.0])))
        .unwrap();
    let fault = j.join_first(&own).unwrap().check().unwrap_err();
    assert_eq!(fault.code, FaultCode::CannotAssemble);
    assert_in(&fault, [20.0, -8.0, 0.0], [28.0, 6.0, 6.0]);
}

#[test]
fn a_pin_that_nothing_holds_is_found() {
    let pressed = HingePin::Pressed { by: mm(0.1) };
    let j = hinge().with_pin(pressed).unwrap();
    j.check().unwrap();
    // the last knuckle is cut off
    let cut = boxed([14.0, 30.0, 20.0], [27.0, -15.0, 3.0]);
    let fault = j.cut_first(&cut).unwrap().check().unwrap_err();
    assert_eq!(fault.code, FaultCode::NoHold);
}

#[test]
fn a_latch_that_ends_beside_its_lid_names_the_height_that_fits() {
    let j = HingeOptions {
        wall: mm(2.2),
        knuckles: 5,
        clearance: mm(0.3),
        ..HingeOptions::new(HingeSizes {
            length: mm(92.0),
            pin: mm(8.0),
            leaf: mm(12.0),
            thickness: mm(2.0),
        })
    };
    let tray = boxed([92.0, 61.0, 10.1], [0.0, -69.0, 0.0])
        .cut(&boxed([88.0, 57.0, 10.0], [2.0, -67.0, 2.0]))
        .unwrap();
    let lid = boxed([92.0, 61.0, 2.0], [0.0, 8.0, 0.0]);
    let hinged = j
        .print_in_place()
        .and_then(|j| j.join_first(&tray))
        .and_then(|j| j.join_second(&lid))
        .unwrap();
    let material = SpringMaterial {
        allowed_strain: 0.02,
        modulus: Pressure::mpa(2400.0),
    };
    let latched = |height: f64, lid: f64| {
        let sizes = SnapLatchSizes {
            length: mm(26.0),
            thickness: mm(1.6),
            height: mm(height),
            lid: mm(lid),
            grip: mm(0.9),
        };
        let latch = SnapLatchOptions::new(sizes, material).make().unwrap();
        hinged.with_latch(&latch, at(17.0, -69.0, 0.0)).unwrap()
    };
    let fault = latched(13.0, 2.6).check().unwrap_err();
    assert_eq!(fault.code, FaultCode::NoHold, "{fault:?}");
    assert!(
        fault.hints[0].starts_with("give the latch a height of 12.4mm"),
        "{:?}",
        fault.hints
    );
    // the nose is 26 mm along the arm, over the front edge of the lid
    assert_in(&fault, [43.0, -69.0, 12.0], [49.0, -68.0, 14.0]);
    // and that one does
    latched(12.4, 2.6).check().unwrap();
}
