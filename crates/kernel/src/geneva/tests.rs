use super::*;
use crate::gap::Meeting;
use crate::vector::ORIGIN;

fn spec() -> GenevaSpec {
    GenevaSpec {
        gap: 0.4,
        ..GenevaSpec::new(6, 50.0, 6.0)
    }
}

/// The wheel in its place, after a turn around its own axis
fn turned(g: &GenevaDrive, degrees: f64) -> Solid {
    let place = Affine::turn_z(degrees).then(g.place.map());
    g.wheel.moved(place).unwrap()
}

fn cranked(g: &GenevaDrive, degrees: f64) -> Solid {
    g.crank.moved(Affine::turn_z(degrees)).unwrap()
}

#[test]
fn a_step_drive_has_the_sizes_of_the_formulas() {
    let g = geneva_drive(GenevaSpec {
        wheel_bore: Some(8.4),
        crank_bore: Some(8.0),
        arm_width: Some(10.0),
        ..spec()
    })
    .unwrap();
    // the pin is 50 sin 30 = 25 mm from its axis, and the rim 50 cos 30 = 43.301 mm from the other
    // one
    let (crank, wheel) = (g.crank.bounds(), g.wheel.bounds());
    assert!((crank.low.x + 30.0).abs() < 1e-6);
    assert!((crank.high.z - 4.0 - 0.4 - 6.0).abs() < 1e-9 && (wheel.high.z - 6.0).abs() < 1e-9);
    assert!((g.place.point(ORIGIN) - v3(50.0, 0.0, 4.4)).len() < 1e-9);
    // the disk keeps 25 - 3 - 0.2 - 2.4 - 0.4 = 19 mm, and lacks at least what is 43.7 mm from the
    // wheel
    assert!((crank.high.y - 19.0).abs() < 0.01);
    for (x, z, is_there) in [
        (18.9, 5.0, true),
        (19.1, 5.0, false),
        (-6.0, 5.0, true),
        (-6.3, 5.0, false),
        (-25.0, 9.9, true),
        (-25.0, 10.1, false),
        (4.6, 3.0, true),
        (3.9, 3.0, false),
    ] {
        assert_eq!(g.crank.contains(v3(x, 0.0, z)), is_there, "{x} {z}");
    }
    // the arm is a bar of 10 mm under it
    assert!(g.crank.contains(v3(0.0, 4.9, 3.9)) && !g.crank.contains(v3(0.0, 5.1, 3.9)));
    assert!(g.crank.contains(v3(6.0, 5.1, 4.1)));
    // slots 6.4 mm wide at 30, 90 degrees and so on, with an end 24.6 - 3.2 = 21.4 mm from the axis.
    // Hollows 50 - 19.4 = 30.6 mm from it
    for (x, y, is_there) in [
        (0.0, 21.3, true),
        (0.0, 21.5, false),
        (3.1, 35.0, false),
        (3.3, 35.0, true),
        (30.5, 0.0, true),
        (30.7, 0.0, false),
        (-30.5, 0.0, true),
        (-30.7, 0.0, false),
        (4.1, 0.0, false),
        (4.3, 0.0, true),
    ] {
        assert_eq!(g.wheel.contains(v3(x, y, 3.0)), is_there, "{x} {y}");
    }
    // 180 degrees point the pin at the wheel. 30 degrees before that, the wheel lacks
    // atan(12.5 / (50 - 21.6506)) = 23.794 degrees
    for (crank, wheel) in [
        (0.0, 0.0),
        (119.9, 0.0),
        (150.0, -6.206),
        (180.0, -30.0),
        (210.0, -53.794),
        (240.1, -60.0),
        (360.0, -60.0),
        (540.0, -90.0),
        (-180.0, 30.0),
    ] {
        assert!((g.wheel_turn(crank) - wheel).abs() < 1e-3, "{crank}");
    }
}

#[test]
fn coarse_curves_leave_the_gaps_of_a_step_drive_open() {
    let g = geneva_drive(GenevaSpec {
        gap: 0.05,
        tolerance: Tolerance::new(0.1, 20.0).unwrap(),
        ..spec()
    })
    .unwrap();
    // the wheel stands still at 2 degrees. Flat pieces take a quarter of the gap at most, on each
    // part
    let gap = cranked(&g, 2.0)
        .closest_points(&turned(&g, 0.0))
        .unwrap()
        .distance;
    assert!(gap > 0.024 && gap < 0.051, "{gap}");
}

#[test]
fn a_wheel_is_held_while_the_pin_is_away() {
    for (steps, pin) in [(3, 5.0), (4, 5.0), (6, 6.0), (12, 3.0)] {
        let g = geneva_drive(GenevaSpec::new(steps, 50.0, pin)).unwrap();
        let engaged = 90.0 - 180.0 / steps as f64;
        // right before the pin comes, halfway around, and right after it is gone
        for at in [178.0 - engaged, 0.0, engaged - 178.0] {
            let crank = cranked(&g, at);
            let still = crank.meeting(&turned(&g, g.wheel_turn(at))).unwrap();
            assert!(matches!(still, Meeting::Apart { .. }), "{steps} {at}");
            for way in [2.0, -2.0] {
                let moved = crank.meeting(&turned(&g, g.wheel_turn(at) + way)).unwrap();
                assert!(
                    matches!(moved, Meeting::Overlaps { .. }),
                    "the wheel of {steps} steps turns by {way} at {at}"
                );
            }
        }
    }
}

#[test]
fn the_play_of_a_wheel_is_that_of_its_solids() {
    for spec in [
        spec(),
        GenevaSpec {
            gap: 0.2,
            ..GenevaSpec::new(4, 40.0, 4.0)
        },
    ] {
        let g = geneva_drive(spec).unwrap();
        let (half, d) = (PI / spec.steps as f64, spec.distance);
        let (reach, away) = (spec.reach(), d * cos(half) + spec.pin / 2.0);
        let before = acos((reach * reach + d * d - away * away) / (2.0 * reach * d));
        // the pin comes to the rim, and is seen a little beside the slot from the wheel
        let crank = cranked(&g, 180.0 - before.to_degrees());
        let pin = atan2(reach * sin(before), d - reach * cos(before));
        let mut most = 0.0_f64;
        for way in [1.0, -1.0] {
            let quarters = (1..40)
                .take_while(|&i| {
                    let wheel = turned(&g, way * 0.25 * f64::from(i));
                    matches!(crank.meeting(&wheel).unwrap(), Meeting::Apart { .. })
                })
                .count();
            let play = (0.25 * quarters as f64).to_radians();
            most = most.max(away * sin((pin - half - way * play).abs()));
        }
        let disk = reach - spec.pin / 2.0 - spec.clearance - spec.wall - spec.gap;
        // a quarter of a degree is 0.2 mm there
        let told = spec.stray(disk, spec.relief(disk) + spec.gap);
        assert!((most - told).abs() < 0.25 && most > 1.0, "{most} {told}");
    }
}

#[test]
fn a_thin_step_drive_has_its_pin_on_the_arm_and_in_the_wheel() {
    let g = geneva_drive(GenevaSpec {
        thickness: 1.3,
        arm_thickness: 0.8,
        ..spec()
    })
    .unwrap();
    // the wheel lies from 1.2 to 2.5 mm, and the pin ends 0.4 mm before that
    assert_eq!(g.crank.shell_count(), 1);
    assert!((turned(&g, 0.0).bounds().low.z - 1.2).abs() < 1e-9);
    assert!((g.crank.bounds().high.z - 2.5).abs() < 1e-9);
    for (z, is_there) in [(0.05, true), (2.05, true), (2.15, false)] {
        assert_eq!(g.crank.contains(v3(-25.0, 0.0, z)), is_there);
    }
}

/// A refusal without its numbers
fn refused(spec: GenevaSpec) -> String {
    match geneva_drive(spec) {
        Ok(_) => "made".into(),
        Err(JointError::BadSize { name }) => format!("bad {name}"),
        Err(JointError::TooSmall { name, size, least }) => {
            assert!(size < least);
            format!("small {name}")
        }
        Err(JointError::TooLarge { name, size, most }) => {
            assert!(size > most);
            format!("large {name}")
        }
        Err(JointError::NoHold { overlap, least }) => {
            assert!(overlap < least);
            "no hold".into()
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn step_drives_that_cannot_work_are_refused() {
    let s = spec();
    for (spec, wanted) in [
        (s, "made"),
        (GenevaSpec { steps: 2, ..s }, "bad steps"),
        (GenevaSpec { steps: 25, ..s }, "bad steps"),
        (
            GenevaSpec {
                distance: f64::NAN,
                ..s
            },
            "bad distance",
        ),
        (
            GenevaSpec {
                clearance: 0.0,
                ..s
            },
            "small clearance",
        ),
        (GenevaSpec { gap: 0.0, ..s }, "small gap"),
        (
            GenevaSpec {
                thickness: 1.7,
                gap: 1.0,
                ..s
            },
            "small thickness",
        ),
        (GenevaSpec { pin: 1.0, ..s }, "small pin"),
        // the slots are 24.6 sin 30 = 12.3 mm from each other at their ends
        (GenevaSpec { pin: 23.5, ..s }, "large pin"),
        // 25 - 8 - 0.2 - 15 - 0.4 leave 1.4 mm for the disk
        (
            GenevaSpec {
                pin: 16.0,
                wall: 15.0,
                ..s
            },
            "small disk",
        ),
        // the ends of the slots are 21.4 mm from the axis
        (
            GenevaSpec {
                wheel_bore: Some(41.4),
                ..s
            },
            "large wheel bore",
        ),
        // the rim of the wheel comes within 6.3 mm of the axis of the crank, and the disk needs
        // 0.8 mm around the hole
        (
            GenevaSpec {
                crank_bore: Some(11.2),
                ..s
            },
            "large crank bore",
        ),
        (
            GenevaSpec {
                arm_width: Some(5.0),
                ..s
            },
            "small arm width",
        ),
        // the hole would cut the arm off
        (
            GenevaSpec {
                arm_width: Some(11.5),
                crank_bore: Some(10.0),
                ..s
            },
            "small arm width",
        ),
        // the wheel turns by 7 degrees before a thin pin comes, which is 4.8 mm at its rim
        (
            GenevaSpec {
                steps: 4,
                pin: 2.0,
                ..s
            },
            "no hold",
        ),
        (
            GenevaSpec {
                pin: 3.0,
                gap: 1.0,
                ..s
            },
            "no hold",
        ),
        // the wheel stays 50 - 43.301 = 6.699 mm from the axis of the crank, so a disk of 5.4 mm
        // holds nothing, nor one of 6.9 mm
        (GenevaSpec { wall: 16.0, ..s }, "no hold"),
        (GenevaSpec { wall: 14.5, ..s }, "no hold"),
        // the pin is 6.5 mm from its axis then, and its disk of 5 mm lets go 16 degrees early
        (
            GenevaSpec {
                steps: 24,
                pin: 2.0,
                ..s
            },
            "no hold",
        ),
    ] {
        assert_eq!(refused(spec), wanted, "{spec:?}");
    }
}
