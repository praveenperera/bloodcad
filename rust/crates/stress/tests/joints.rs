//! Joints of the smallest and the largest sizes, as files on the bed

use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::{
    BallJointSizes, BallJointSpec, BayonetSizes, BayonetSpec, BearingSpec, BoltLatchSizes,
    BoltLatchSpec, BoxHingeSizes, BoxHingeSpec, DovetailSizes, DovetailSpec, FileMesh,
    FlatHingeRange, FlatHingeSizes, FlatHingeSpec, Hand, HingePin, HingeSizes, HingeSpec,
    InsertSizes, InsertSpec, Joint, NutSpec, NutWay, ScrewLidSizes, ScrewLidSpec, SnapFitSizes,
    SnapFitSpec, SnapLatchSizes, SnapLatchSpec, SnapRingSizes, SnapRingSpec, SnapTongueSizes,
    SnapTongueSpec, Solid, SpringMaterial, ball_joint, bayonet, bearing_seat, bolt_latch,
    box_hinge, dovetail, flat_hinge, insert_pocket, nut_pocket, pin_hinge, print_in_place_hinge,
    screw_lid, snap_fit, snap_latch, snap_ring, snap_tongue, split_bearing_seat,
};

/// The file of every part is one closed body on the bed, without crossings
#[track_caller]
fn assert_clean(j: &Joint) {
    let extra = j.extra().map(|e| &e.solid);
    for s in [j.first(), j.second()].into_iter().chain(extra) {
        assert_part_is_clean(s);
    }
}

#[track_caller]
fn assert_part_is_clean(s: &Solid) {
    let file = FileMesh::new([s]).unwrap().to_stl();
    let read = read_bytes(&file, "part.stl", &Limits::USUAL).unwrap();
    let [part] = &read[..] else {
        panic!("{} parts", read.len())
    };
    let report = part.mesh.report();
    assert!(report.is_clean(), "{:?}", report.faults());
    assert_eq!(s.shell_count(), 1);
    assert!(part.mesh.bounds().low.z.abs() <= 1e-4);
}

/// The parts are clean, and they go together, move and hold
#[track_caller]
fn assert_works(j: &Joint) {
    assert_clean(j);
    assert_eq!(j.check(), Ok(()));
}

#[test]
fn hinges_from_6_to_400_mm_make_clean_files() {
    let sizes = [
        (6.0, 1.0, 0.8, 3),
        (60.0, 3.0, 2.0, 7),
        (400.0, 12.0, 6.0, 5),
    ];
    for (length, pin, thickness, knuckles) in sizes {
        let sizes = HingeSizes {
            length,
            pin,
            thickness,
            leaf: 3.0 * pin + 5.0,
        };
        let spec = HingeSpec {
            knuckles,
            wall: 0.8 + pin / 6.0,
            ..HingeSpec::new(sizes)
        };
        assert_works(&pin_hinge(spec, None).unwrap());
    }
    for (length, pin, knuckles) in [(16.0, 4.0, 3), (120.0, 6.0, 5), (400.0, 20.0, 9)] {
        let sizes = HingeSizes {
            length,
            pin,
            thickness: 2.0,
            leaf: 2.0 * pin + 5.0,
        };
        let spec = HingeSpec {
            knuckles,
            ..HingeSpec::new(sizes)
        };
        assert_works(&print_in_place_hinge(spec).unwrap());
    }
}

#[test]
fn box_hinges_with_every_pin_make_clean_files() {
    let snaps = |allowed_strain| HingePin::Snaps { allowed_strain };
    // the length, the pin and how it stays in, and the number of knuckles
    let every = [
        (14.0, 3.0, snaps(0.05), 3),
        (60.0, 4.0, snaps(0.02), 5),
        (300.0, 12.0, snaps(0.01), 7),
        (6.0, 1.75, HingePin::Filament, 3),
        (120.0, 2.85, HingePin::Filament, 9),
        (16.0, 2.0, HingePin::Pressed { by: 0.05 }, 3),
        (200.0, 8.0, HingePin::Pressed { by: 0.3 }, 5),
        (12.0, 2.0, HingePin::Screw { hole: 1.6 }, 3),
        (90.0, 5.0, HingePin::Screw { hole: 4.2 }, 5),
    ];
    for (length, pin, held, knuckles) in every {
        // from a box that is hardly higher than its hinge up to a deep one
        for (height, lid, clearance) in [(2.0 * pin + 5.0, 0.8, 0.05), (150.0, 2.0, 0.3)] {
            let sizes = BoxHingeSizes {
                length,
                height,
                lid,
                pin,
            };
            let spec = BoxHingeSpec {
                knuckles,
                clearance,
                wall: 1.7 + pin / 12.0,
                ..BoxHingeSpec::new(sizes, held)
            };
            assert_works(&box_hinge(spec).unwrap());
        }
    }
}

#[test]
fn flat_hinges_from_6_to_200_mm_make_clean_files() {
    let sizes = [
        (6.0, 2.0, 1.0, 0.0),
        (30.0, 12.0, 1.5, 45.0),
        (200.0, 40.0, 10.0, -33.0),
    ];
    for (pin, thickness, grip, at) in sizes {
        let sizes = FlatHingeSizes {
            pin,
            thickness,
            neck: pin / 3.0,
            width: pin / 2.0,
            reach: 2.0 * pin,
        };
        let range = FlatHingeRange {
            from: at - 10.0,
            to: at + 30.0,
            at,
        };
        let spec = FlatHingeSpec {
            grip,
            wall: 0.8 + pin / 10.0,
            clearance: 0.2,
            ..FlatHingeSpec::new(sizes, range)
        };
        assert_works(&flat_hinge(spec).unwrap());
    }
}

#[test]
fn hooks_and_tongues_from_4_to_200_mm_make_clean_files() {
    for (length, thickness, width) in [(8.0, 0.8, 0.8), (30.0, 2.0, 10.0), (200.0, 6.0, 60.0)] {
        for grip in [0.3, thickness] {
            let sizes = SnapFitSizes {
                length,
                thickness,
                width,
                grip,
                allowed_strain: 0.05,
            };
            let wall = 0.8 + thickness / 2.0;
            let spec = SnapFitSpec {
                wall,
                ..SnapFitSpec::new(sizes)
            };
            assert_works(&snap_fit(spec).unwrap());
        }
    }
    let tongues = [
        (4.0, 0.8, 0.8, 0.8, 0.3),
        (30.0, 2.0, 20.0, 3.0, 3.0),
        (200.0, 6.0, 60.0, 10.0, 8.0),
    ];
    for (length, thickness, width, wall, grip) in tongues {
        let spec = SnapTongueSpec::new(SnapTongueSizes {
            length,
            thickness,
            width,
            wall,
            grip,
            allowed_strain: 0.06,
        });
        assert_works(&snap_tongue(spec).unwrap().joint);
    }
}

#[test]
fn spring_arms_from_8_to_200_mm_make_clean_files() {
    // the soft arm of a watch box, and one for a chest
    let arms = [
        (8.0, 0.8, 6.5, 0.8, 0.3),
        (60.0, 4.0, 40.0, 6.0, 0.9),
        (200.0, 10.0, 120.0, 10.0, 0.6),
    ];
    let material = SpringMaterial {
        allowed_strain: 0.02,
        modulus: 2000.0,
    };
    for (length, thickness, height, lid, grip) in arms {
        for (clearance, lead, tab) in [(0.05, 10.0, 3.0), (0.2, 60.0, 20.0)] {
            let sizes = SnapLatchSizes {
                length,
                thickness,
                height: height + 3.0,
                lid,
                grip,
            };
            let spec = SnapLatchSpec {
                clearance,
                lead,
                tab,
                least_force: 0.1,
                most_force: 100.0,
                ..SnapLatchSpec::new(sizes, material)
            };
            assert_works(&snap_latch(spec).unwrap().joint);
        }
    }
}

#[test]
fn rings_from_5_to_200_mm_make_clean_files() {
    for (diameter, height, grip) in [(5.0, 8.0, 0.3), (60.0, 20.0, 1.0), (200.0, 40.0, 3.0)] {
        let spec = SnapRingSpec::new(SnapRingSizes {
            diameter,
            height,
            grip,
            allowed_strain: 0.3,
        });
        assert_works(&snap_ring(spec).unwrap());
    }
}

#[test]
fn slides_and_bolts_up_to_400_mm_make_clean_files() {
    for (length, neck, height) in [(5.0, 1.0, 0.8), (400.0, 20.0, 10.0)] {
        for clearance in [0.05, 0.2] {
            let spec = DovetailSpec {
                clearance,
                ..DovetailSpec::new(DovetailSizes {
                    length,
                    neck,
                    height,
                })
            };
            assert_works(&dovetail(spec).unwrap());
        }
    }
    for (travel, width, height) in [(3.0, 1.6, 4.0), (100.0, 30.0, 40.0)] {
        let spec = BoltLatchSpec::new(BoltLatchSizes {
            travel,
            width,
            height,
        });
        assert_works(&bolt_latch(spec).unwrap());
    }
}

#[test]
fn ball_joints_from_6_to_60_mm_make_clean_files() {
    for (ball, grip, fingers) in [(6.0, 0.3, 4), (30.0, 0.8, 8), (60.0, 1.4, 8)] {
        let sizes = BallJointSizes {
            ball,
            grip,
            stem: ball / 3.0,
            reach: ball,
            allowed_strain: 0.3,
        };
        let spec = BallJointSpec {
            fingers,
            ..BallJointSpec::new(sizes)
        };
        assert_clean(&ball_joint(spec).unwrap());
    }
}

#[test]
fn bayonets_from_8_to_200_mm_make_clean_files() {
    let sizes = [
        (8.0, 0.5, 2, 60.0),
        (50.0, 2.0, 3, 20.0),
        (200.0, 3.0, 6, 15.0),
    ];
    for (diameter, grip, lugs, turn) in sizes {
        let sizes = BayonetSizes {
            diameter,
            grip,
            height: 5.0 + 3.0 * grip,
        };
        let spec = BayonetSpec {
            lugs,
            turn,
            ..BayonetSpec::new(sizes)
        };
        assert_clean(&bayonet(spec).unwrap());
    }
}

#[test]
fn lids_from_8_to_200_mm_make_clean_files() {
    let sizes = [
        (8.0, 1.5, 3.0, 0.8, 0.1),
        (40.0, 3.0, 12.0, 1.6, 0.25),
        (200.0, 6.0, 20.0, 0.8, 0.4),
    ];
    for (diameter, pitch, height, wall, clearance) in sizes {
        let hand = if pitch == 3.0 {
            Hand::Left
        } else {
            Hand::Right
        };
        let spec = ScrewLidSpec {
            pitch,
            wall,
            clearance,
            hand,
            ..ScrewLidSpec::new(ScrewLidSizes { diameter, height })
        };
        assert_clean(&screw_lid(spec).unwrap());
    }
}

#[test]
fn pockets_for_bought_parts_make_clean_files() {
    for screw in [3.0, 4.0, 5.0, 6.0, 8.0] {
        for nut in [NutSpec::hex(screw), NutSpec::square(screw)] {
            let nut = nut.unwrap();
            assert_works(&nut_pocket(nut).unwrap().joint);
            let behind = NutSpec {
                way: NutWay::Along,
                tip: 0.0,
                ..nut
            };
            assert_works(&nut_pocket(behind).unwrap().joint);
        }
    }
    let every = [
        BearingSpec::B608,
        BearingSpec::B623,
        BearingSpec::B625,
        BearingSpec::new(100.0, 150.0, 24.0),
    ];
    for b in every {
        assert_works(&bearing_seat(b).unwrap().joint);
        for closed in [false, true] {
            let split = BearingSpec { closed, ..b };
            assert_works(&split_bearing_seat(split).unwrap().joint);
        }
    }
    for (diameter, length, hole, thread) in [(3.2, 3.0, 2.8, 2.0), (8.0, 12.7, 7.2, 6.0)] {
        let spec = InsertSpec::new(InsertSizes {
            diameter,
            length,
            hole,
            thread,
        });
        assert_works(&insert_pocket(spec).unwrap().joint);
    }
}
