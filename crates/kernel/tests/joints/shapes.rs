//! Joints of the kernel by themselves: their sizes, how they print, move and hold

use feruscad_kernel::{
    BallJointSizes, BallJointSpec, BayonetSizes, BayonetSpec, BoltLatchSizes, BoltLatchSpec,
    DovetailSizes, DovetailSpec, FlatHingeRange, FlatHingeSizes, FlatHingeSpec, HingeSizes,
    HingeSpec, SnapRingSizes, SnapRingSpec, SnapTongueSizes, SnapTongueSpec, ball_joint, bayonet,
    bolt_latch, dovetail, flat_hinge, print_in_place_hinge, snap_ring, snap_tongue,
};

use super::super::*;

#[test]
fn a_pin_hinge_folds_by_180_degrees_and_holds() {
    let j = pin_hinge(small_hinge(), None).unwrap();
    // the roof of the hole in every knuckle
    let hole = 1.5 + 0.25 + 0.01;
    assert_sound(&j, 2.0 * hole * EIGHTH * (24.0 - 0.5));
}

#[test]
fn a_hinge_that_prints_in_place_turns_and_holds() {
    let spec = HingeSpec::new(HingeSizes {
        length: 30.0,
        pin: 5.0,
        leaf: 12.0,
        thickness: 2.4,
    });
    let j = print_in_place_hinge(spec).unwrap();
    assert_sound(&j, 0.0);
    // both halves are apart as they come off the bed
    let gap = gap(j.first(), j.second());
    assert!((0.25..0.262).contains(&gap), "{gap}");
}

pub(super) fn flat() -> FlatHingeSpec {
    let sizes = FlatHingeSizes {
        pin: 16.0,
        neck: 6.0,
        width: 10.0,
        reach: 30.0,
        thickness: 8.0,
    };
    let range = FlatHingeRange {
        from: -20.0,
        to: 60.0,
        at: 40.0,
    };
    FlatHingeSpec::new(sizes, range)
}

#[test]
fn a_hinge_of_two_flat_bars_turns_and_holds() {
    assert_sound(&flat_hinge(flat()).unwrap(), 0.0);
}

#[test]
fn a_hinge_of_two_flat_bars_has_its_sizes() {
    let j = flat_hinge(flat()).unwrap();
    // the bar is as thick as asked for, and the first one ends in the pin on the axis
    let (a, b) = (j.first().bounds(), j.second().bounds());
    assert_near(a.low.x, -30.0, 1e-9);
    assert_near(a.high.x, 8.0, 0.01);
    assert_near(a.high.z, 8.0, 1e-9);
    assert_near(b.high.z, 8.0, 1e-9);
    // it prints at 40 degrees, so the far corner of the second bar is at 30 cos 40 + 5 sin 40
    let (s, c) = sin_cos_degrees(40.0);
    assert_near(b.high.x, 30.0 * c + 5.0 * s, 1e-9);
    assert_near(b.high.y, 30.0 * s + 5.0 * c, 1e-9);
    // the gap across the slope of the pin
    let between = gap(j.first(), j.second());
    assert!((0.2499..0.262).contains(&between), "{between}");
    // it keeps its clearance at both ends, also where the facets of the socket end at the opening
    for at in [-20.0, 60.0] {
        let end = flat_hinge(FlatHingeSpec { at, ..flat() }).unwrap();
        assert!(gap(end.first(), end.second()) >= 0.25);
    }
    // 1 degree past both ends, the neck runs into the socket or comes closer than the clearance
    let travel = j.travel().unwrap();
    for (from, to) in [(-21.0, -20.0), (60.0, 61.0)] {
        let past = j.motion(&travel.clone().with_range(from, to)).unwrap();
        assert!(past.check_clearance(0.25, 0.025).is_err());
        let within = j.motion(&travel.clone().with_range(-20.0, 60.0)).unwrap();
        assert_eq!(within.check_clearance(0.25 - 1e-6, 0.025), Ok(()));
    }
}

#[test]
fn a_cantilever_snap_fit_bends_within_its_strain_and_holds() {
    let j = snap_fit(hook()).unwrap();
    assert_sound(&j, 0.0);
    // a hook of 1 mm on a beam of 15 mm
    assert_near(j.bend().unwrap().strain, 1.5 * 1.6 * 1.0 / 225.0, 1e-12);
}

#[test]
fn an_annular_snap_fit_stretches_within_its_strain_turns_and_holds() {
    let j = snap_ring(ring()).unwrap();
    assert_sound(&j, 0.0);
    assert_near(j.bend().unwrap().strain, 0.5 / 10.2, 1e-12);
}

pub(super) fn ring() -> SnapRingSpec {
    SnapRingSpec::new(SnapRingSizes {
        diameter: 20.0,
        grip: 0.3,
        height: 14.0,
        allowed_strain: 0.06,
    })
}

pub(super) fn tail() -> DovetailSpec {
    DovetailSpec::new(DovetailSizes {
        length: 30.0,
        neck: 6.0,
        height: 3.0,
    })
}

#[test]
fn a_dovetail_slides_its_whole_length_and_holds_sideways() {
    assert_sound(&dovetail(tail()).unwrap(), 0.0);
}

pub(super) fn bolt() -> BoltLatchSpec {
    BoltLatchSpec::new(BoltLatchSizes {
        travel: 8.0,
        width: 6.0,
        height: 6.0,
    })
}

#[test]
fn a_bolt_latch_prints_in_place_and_holds_its_keeper() {
    let j = bolt_latch(bolt()).unwrap();
    assert_sound(&j, 0.0);
    // with the bolt out, the keeper is caught in every direction but away from the housing
    let keeper = j.extra().unwrap();
    let shut = j.second().moved(shift(8.0, 0.0, 0.0)).unwrap();
    let keeper = keeper.solid.moved(keeper.place.map()).unwrap();
    let [y, z] = [Direction::Y, Direction::Z];
    for along in [y, y.reversed(), z, z.reversed()] {
        assert!(met(&pair(0.0, 0.6, &shut, keeper.clone(), &slide(along))).is_some());
        // and is free with the bolt in
        let open = pair(0.0, 30.0, j.second(), keeper.clone(), &slide(along));
        assert_eq!(met(&open), None);
    }
}

pub(super) fn ball() -> BallJointSpec {
    BallJointSpec::new(BallJointSizes {
        ball: 14.0,
        stem: 6.0,
        grip: 0.4,
        reach: 16.0,
        allowed_strain: 0.04,
    })
}

#[test]
fn a_ball_joint_snaps_in_swings_and_holds() {
    let j = ball_joint(ball()).unwrap();
    // no single way is all that it does
    assert_eq!(j.travel(), None);
    let travel = j.swing().unwrap().toward(-90.0);
    assert!(travel.from == -travel.to && travel.to > 35.0);
    assert_sound(&j, 0.0);
    // a bit farther, the stem meets the rim
    let end = travel.to;
    let past = j.motion(&travel.with_range(end, end + 5.0)).unwrap();
    assert!(met(&past).is_some());
}

pub(super) fn lens() -> BayonetSpec {
    BayonetSpec::new(BayonetSizes {
        diameter: 24.0,
        grip: 1.2,
        height: 8.0,
    })
}

#[test]
fn a_bayonet_goes_in_locks_and_holds() {
    let j = bayonet(lens()).unwrap();
    assert_sound(&j, 0.0);
    // it goes straight down and then turns
    assert_eq!(j.way_in().len(), 2);
    // without the turn, the socket comes off again
    let ready = &j.way_in()[0];
    let up = pair(
        0.0,
        12.0,
        j.first(),
        j.second().moved(ready.place.map()).unwrap(),
        &slide(Direction::Z),
    );
    assert_eq!(met(&up), None);
}

pub(super) fn tongue() -> SnapTongueSpec {
    SnapTongueSpec::new(SnapTongueSizes {
        length: 13.0,
        thickness: 1.4,
        width: 8.0,
        wall: 2.0,
        grip: 1.2,
        allowed_strain: 0.02,
    })
}

#[test]
fn a_tongue_snaps_into_a_window_of_its_wall_and_holds_it() {
    let spec = SnapTongueSpec {
        length: 12.6,
        lead: 45.0,
        ..tongue()
    };
    let s = snap_tongue(spec).unwrap();
    // the underside of the hook is 1.5 x 8 mm, and the roof of the window 2 x 8.6 mm
    assert_sound(&s.joint, 29.2);
    // 1.5 x 1.4 x 1.5 / (12.6 x 12.6)
    assert_near(s.joint.bend().unwrap().strain, 0.019841, 1e-6);
    // the hook reaches 1.2 mm into the wall, 0.3 mm from a tongue that is 1.4 mm thick. 1.5 mm of
    // slope come after 1 mm
    let (b, w) = (s.tongue.bounds(), s.window.bounds());
    assert_near(b.low.y, -1.7, 1e-9);
    assert_near(b.high.y, 1.2, 1e-9);
    assert_near(b.high.z, 15.1, 1e-9);
    assert_near(b.low.z, -1.0, 1e-9);
    assert_near(b.high.x, 4.0, 1e-9);
    let area = 1.4 * 16.1 + 1.5 * 1.0 + 1.5 * 1.5 / 2.0;
    assert_near(s.tongue.volume(), 8.0 * area, 1e-6);
    // from 0.2 mm below the hook to 0.5 mm above it
    assert_near(w.low.z, 12.4, 1e-9);
    assert_near(w.high.z, 15.6, 1e-9);
    assert_near(w.high.x, 4.3, 1e-9);
    assert!(w.low.y < 0.0 && w.high.y > 2.0);
    // the tip goes on straight from the hook, at a slope of 1.5 x 1.5 / 12.6
    assert_near(s.swing, 1.5 + 1.5 * 1.5 / 12.6 * 2.5, 0.05);
}
