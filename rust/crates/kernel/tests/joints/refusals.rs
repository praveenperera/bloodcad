//! Sizes that cannot be printed or put together, with the size that is named as the reason

use bloodcad_kernel::{
    BallJointSpec, BayonetSpec, BearingSpec, BoltLatchSpec, DovetailSpec, FlatHingeSpec, HingeSpec,
    InsertSpec, JointError, NutSpec, NutWay, SnapFitSpec, SnapLatchSpec, SnapRingSpec,
    SnapTongueSpec, ball_joint, bayonet, bearing_seat, bolt_latch, dovetail, flat_hinge,
    insert_pocket, nut_pocket, print_in_place_hinge, snap_latch, snap_ring, snap_tongue,
    split_bearing_seat,
};

use super::super::*;
use super::latches::tested;
use super::seats::insert;
use super::shapes::{ball, bolt, flat, lens, ring, tail, tongue};

/// What came of a spec, in a word or two
pub(super) fn said<T>(made: Result<T, JointError>) -> String {
    match made {
        Ok(_) => "made".into(),
        Err(JointError::BadSize { name }) => format!("bad {name}"),
        Err(JointError::TooSmall { name, .. }) => format!("small {name}"),
        Err(JointError::TooLarge { name, .. }) => format!("large {name}"),
        Err(JointError::BadAngle {
            name, angle, least, ..
        }) if angle < least && least > 0.0 => format!("small {name}"),
        Err(JointError::BadAngle { name, .. }) => format!("large {name}"),
        Err(JointError::BadCount { name, .. }) => format!("bad {name}"),
        Err(JointError::NoHold { .. }) => "no hold".into(),
        Err(JointError::TooMuchStrain { .. }) => "strain".into(),
        Err(JointError::WrongForce { force, .. }) => format!("force {force:.2}"),
        Err(JointError::Shape(e)) => panic!("{e}"),
        Err(JointError::Thread(e)) => panic!("{e}"),
    }
}

/// Every spec with what has to come of it
#[track_caller]
fn assert_said<S: Copy + std::fmt::Debug, T>(
    make: impl Fn(S) -> Result<T, JointError>,
    cases: &[(S, &str)],
) {
    for (spec, want) in cases {
        assert_eq!(said(make(*spec)), *want, "{spec:?}");
    }
}

#[test]
fn hinges_that_cannot_be_printed_are_refused() {
    let hinge = small_hinge();
    assert_said(
        |s| pin_hinge(s, None),
        &[
            (
                HingeSpec {
                    clearance: 0.01,
                    ..hinge
                },
                "small clearance",
            ),
            (
                HingeSpec {
                    clearance: f64::NAN,
                    ..hinge
                },
                "bad clearance",
            ),
            (
                HingeSpec {
                    knuckles: 4,
                    ..hinge
                },
                "bad knuckles",
            ),
            (HingeSpec { wall: 0.4, ..hinge }, "small wall"),
            (
                HingeSpec {
                    thickness: 3.4,
                    ..hinge
                },
                "large thickness",
            ),
            (HingeSpec { leaf: 3.0, ..hinge }, "small leaf"),
            (
                HingeSpec {
                    length: 2.5,
                    ..hinge
                },
                "small length",
            ),
        ],
    );
    // printed in place, a gap of 0.1 mm fuses, and small cones slip out
    assert_said(
        print_in_place_hinge,
        &[
            (
                HingeSpec {
                    clearance: 0.1,
                    ..hinge
                },
                "small clearance",
            ),
            (HingeSpec { pin: 2.5, ..hinge }, "no hold"),
            (
                HingeSpec {
                    pin: 8.0,
                    length: 18.0,
                    ..hinge
                },
                "small length of a knuckle",
            ),
        ],
    );
}

#[test]
fn flat_hinges_that_cannot_hold_or_turn_are_refused() {
    let flat = flat();
    let range = |from, to, at| FlatHingeSpec {
        from,
        to,
        at,
        ..flat
    };
    assert_said(
        flat_hinge,
        &[
            (flat, "made"),
            // the opening would be so wide that the pin slips out
            (FlatHingeSpec { to: 75.0, ..flat }, "no hold"),
            // the bars would meet beside the socket
            (range(100.0, 150.0, 120.0), "large to"),
            (range(-150.0, -100.0, -120.0), "large from"),
            (FlatHingeSpec { at: 61.0, ..flat }, "bad at"),
            (FlatHingeSpec { to: -20.0, ..flat }, "bad to"),
            (
                FlatHingeSpec {
                    from: f64::NAN,
                    ..flat
                },
                "bad from",
            ),
            (FlatHingeSpec { grip: 0.7, ..flat }, "no hold"),
            (FlatHingeSpec { grip: 4.1, ..flat }, "large grip"),
            (FlatHingeSpec { neck: 10.5, ..flat }, "large neck"),
            (
                FlatHingeSpec {
                    width: 21.0,
                    ..flat
                },
                "large width",
            ),
            (
                FlatHingeSpec {
                    reach: 10.0,
                    ..flat
                },
                "small reach",
            ),
            (FlatHingeSpec { pin: 3.0, ..flat }, "small pin"),
            (
                FlatHingeSpec {
                    clearance: 0.1,
                    ..flat
                },
                "small clearance",
            ),
        ],
    );
}

#[test]
fn snaps_that_break_or_do_not_hold_are_refused() {
    let hook = hook();
    assert_said(
        snap_fit,
        &[
            (
                SnapFitSpec {
                    length: 12.0,
                    ..hook
                },
                "made",
            ),
            (
                SnapFitSpec {
                    length: 10.0,
                    ..hook
                },
                "strain",
            ),
            (
                SnapFitSpec {
                    length: 4.0,
                    ..hook
                },
                "small length",
            ),
            (SnapFitSpec { grip: 0.1, ..hook }, "no hold"),
            (SnapFitSpec { lead: 80.0, ..hook }, "large lead"),
            (
                SnapFitSpec {
                    allowed_strain: 2.0,
                    ..hook
                },
                "bad allowed strain",
            ),
        ],
    );
    let ring = ring();
    assert_said(
        snap_ring,
        &[
            (
                SnapRingSpec {
                    allowed_strain: 0.04,
                    ..ring
                },
                "strain",
            ),
            (
                SnapRingSpec {
                    height: 6.0,
                    ..ring
                },
                "small height",
            ),
            (SnapRingSpec { grip: 6.0, ..ring }, "large grip"),
        ],
    );
    let tongue = tongue();
    assert_said(
        snap_tongue,
        &[
            (tongue, "made"),
            // 1.5 x 1.4 x 1.5 / (12.5 x 12.5) is 0.0202
            (
                SnapTongueSpec {
                    length: 12.5,
                    ..tongue
                },
                "strain",
            ),
            (
                SnapTongueSpec {
                    length: 4.0,
                    ..tongue
                },
                "small length",
            ),
            (
                SnapTongueSpec {
                    grip: 0.2,
                    ..tongue
                },
                "no hold",
            ),
            (
                SnapTongueSpec {
                    grip: 2.1,
                    ..tongue
                },
                "large grip",
            ),
            (
                SnapTongueSpec {
                    thickness: 0.6,
                    ..tongue
                },
                "small thickness",
            ),
            (SnapTongueSpec { gap: 0.0, ..tongue }, "small gap"),
            (
                SnapTongueSpec {
                    lead: 70.0,
                    ..tongue
                },
                "large lead",
            ),
        ],
    );
}

#[test]
fn slides_that_fuse_or_slip_are_refused() {
    let tail = tail();
    assert_said(
        dovetail,
        &[
            (
                DovetailSpec {
                    height: 0.8,
                    clearance: 0.3,
                    ..tail
                },
                "no hold",
            ),
            (DovetailSpec { neck: 0.4, ..tail }, "small neck"),
        ],
    );
    let bolt = bolt();
    assert_said(
        bolt_latch,
        &[
            (
                BoltLatchSpec {
                    clearance: 0.1,
                    ..bolt
                },
                "small clearance",
            ),
            (
                BoltLatchSpec {
                    height: 3.0,
                    ..bolt
                },
                "small height",
            ),
            (
                BoltLatchSpec {
                    travel: 2.0,
                    ..bolt
                },
                "small travel",
            ),
        ],
    );
}

#[test]
fn round_joints_without_room_are_refused() {
    let ball = ball();
    assert_said(
        ball_joint,
        &[
            (
                BallJointSpec {
                    allowed_strain: 0.01,
                    ..ball
                },
                "strain",
            ),
            (BallJointSpec { stem: 13.0, ..ball }, "large stem"),
            (BallJointSpec { fingers: 2, ..ball }, "bad fingers"),
            (
                BallJointSpec {
                    fingers: 20,
                    ..ball
                },
                "small width of a finger",
            ),
            (BallJointSpec { reach: 8.0, ..ball }, "small reach"),
        ],
    );
    let lens = lens();
    assert_said(
        bayonet,
        &[
            (
                BayonetSpec {
                    turn: 110.0,
                    ..lens
                },
                "small width of a lug",
            ),
            (
                BayonetSpec {
                    height: 3.0,
                    ..lens
                },
                "small height",
            ),
            (BayonetSpec { lugs: 1, ..lens }, "bad lugs"),
        ],
    );
}

#[test]
fn seats_that_do_not_hold_what_goes_in_are_refused() {
    let insert = insert();
    assert_said(
        insert_pocket,
        &[
            (
                InsertSpec {
                    hole: 4.6,
                    ..insert
                },
                "large hole",
            ),
            (
                InsertSpec {
                    hole: 2.0,
                    ..insert
                },
                "small hole",
            ),
        ],
    );
    let nut = NutSpec::hex(3.0).unwrap();
    let way = NutWay::Along;
    assert_said(
        nut_pocket,
        &[
            // the nut would turn with its screw
            (
                NutSpec {
                    clearance: 0.4,
                    ..nut
                },
                "large clearance",
            ),
            (NutSpec { across: 3.0, ..nut }, "small across"),
            (
                NutSpec {
                    way,
                    clearance: 0.4,
                    ..nut
                },
                "large clearance",
            ),
            (
                NutSpec {
                    way,
                    tip: -1.0,
                    ..nut
                },
                "small tip",
            ),
        ],
    );
    let skate = BearingSpec::B608;
    assert_said(
        bearing_seat,
        &[
            (
                BearingSpec {
                    outer: 9.0,
                    ..skate
                },
                "small outer",
            ),
            (BearingSpec { wall: 0.0, ..skate }, "small wall"),
        ],
    );
    let with_hole = |hole| BearingSpec {
        hole: Some(hole),
        ..skate
    };
    assert_said(
        split_bearing_seat,
        &[
            // the shaft needs room in the hole, and the outer ring a ledge
            (with_hole(8.2), "small hole"),
            (with_hole(21.0), "large hole"),
            (
                BearingSpec {
                    clearance: 0.0,
                    ..skate
                },
                "small clearance",
            ),
            // a recess of 0.5 mm in a closed wall leaves 0.8 mm
            (
                BearingSpec {
                    closed: true,
                    wall: 1.2,
                    ..skate
                },
                "small wall",
            ),
        ],
    );
}

#[test]
fn latches_that_break_or_open_wrong_are_refused() {
    let arm = tested();
    assert_said(
        snap_latch,
        &[
            (arm, "made"),
            // 1.5 x 1.6 x 1.1 / (11 x 11) is 0.0218
            (
                SnapLatchSpec {
                    length: 11.0,
                    ..arm
                },
                "strain",
            ),
            // five times the stiffness, or twice the thickness, takes more than 10 N
            (
                SnapLatchSpec {
                    modulus: 12000.0,
                    ..arm
                },
                "force 11.00",
            ),
            (
                SnapLatchSpec {
                    thickness: 3.2,
                    ..arm
                },
                "force 17.60",
            ),
            (
                SnapLatchSpec {
                    thickness: 3.2,
                    most_force: 25.0,
                    ..arm
                },
                "made",
            ),
            // the end of the tab opens an arm this soft
            (
                SnapLatchSpec {
                    length: 40.0,
                    ..arm
                },
                "force 0.40",
            ),
            (
                SnapLatchSpec {
                    length: 40.0,
                    least_force: 0.3,
                    ..arm
                },
                "made",
            ),
            (SnapLatchSpec { length: 4.5, ..arm }, "small length"),
            (
                SnapLatchSpec {
                    modulus: 0.0,
                    ..arm
                },
                "bad modulus",
            ),
            (
                SnapLatchSpec {
                    modulus: f64::NAN,
                    ..arm
                },
                "bad modulus",
            ),
            (
                SnapLatchSpec {
                    least_force: 12.0,
                    ..arm
                },
                "bad force",
            ),
            (SnapLatchSpec { grip: 0.2, ..arm }, "no hold"),
            // the underside of the nose would reach out by more than 1 mm
            (SnapLatchSpec { grip: 0.95, ..arm }, "large grip"),
            (SnapLatchSpec { gap: 0.1, ..arm }, "small gap"),
            (
                SnapLatchSpec {
                    clearance: 0.45,
                    ..arm
                },
                "small gap",
            ),
            (
                SnapLatchSpec {
                    thickness: 0.7,
                    ..arm
                },
                "small thickness",
            ),
            (SnapLatchSpec { lid: 0.6, ..arm }, "small lid"),
            // the wall below the lid would hold less than half of the arm
            (SnapLatchSpec { height: 6.0, ..arm }, "small height"),
            (SnapLatchSpec { lead: 70.0, ..arm }, "large lead"),
            (SnapLatchSpec { nose: 1.0, ..arm }, "small nose"),
            (SnapLatchSpec { tab: 2.0, ..arm }, "small tab"),
        ],
    );
}

#[test]
fn a_refused_angle_or_count_says_what_works() {
    use bloodcad_kernel::{BayonetSpec, FlatHingeSpec, bayonet, flat_hinge};
    let said = |made: Result<Joint, JointError>| made.unwrap_err().to_string();
    let turned = |turn| {
        said(bayonet(BayonetSpec {
            turn,
            ..super::shapes::lens()
        }))
    };
    assert_eq!(
        turned(3.0),
        "the turn is 3 degrees and has to be from 5 to 170 degrees"
    );
    let lugs = said(bayonet(BayonetSpec {
        lugs: 1,
        ..super::shapes::lens()
    }));
    assert_eq!(lugs, "the number of lugs is 1 and has to be from 2 to 12");
    let hinge = said(pin_hinge(
        HingeSpec {
            knuckles: 4,
            ..small_hinge()
        },
        None,
    ));
    assert_eq!(
        hinge,
        "the number of knuckles is 4 and has to be an odd number from 3 to 99"
    );
    // both ends of the range are named with their sign
    let Err(JointError::BadAngle {
        name: "from",
        angle: -150.0,
        least,
        most,
    }) = flat_hinge(FlatHingeSpec {
        from: -150.0,
        to: -100.0,
        at: -120.0,
        ..flat()
    })
    else {
        panic!("a bar that turns into the other one")
    };
    assert!(
        least == -most && (90.0..150.0).contains(&most),
        "{least} {most}"
    );
}
