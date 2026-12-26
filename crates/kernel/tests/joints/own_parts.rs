//! Your own parts on a joint, and what the check finds about them

use feruscad_kernel::{BearingSpec, bearing_seat, dovetail};

use super::super::*;
use super::shapes::tail;

#[test]
fn a_stop_that_is_added_to_a_round_joint_is_found_at_its_far_angle() {
    let j = bearing_seat(BearingSpec::B608).unwrap().joint;
    let stop = boxed(2.0, 10.0, 25.0, v3(-1.0, 12.5, 0.0));
    let side = [
        v2(8.0, 0.0),
        v2(10.0, 0.0),
        v2(10.0, 8.0),
        v2(21.0, 19.0),
        v2(21.0, 21.0),
        v2(8.0, 21.0),
    ];
    let arm = bar(&side, -0.5, 0.5).moved(Affine::turn_z(-90.0)).unwrap();
    let with_arm = j.join(JointHalf::Second, &arm).unwrap();
    // the arm goes over the rim of the seat, and the stop is in its way after a quarter
    let stopped = with_arm.join(JointHalf::First, &stop).unwrap();
    let Err(JointFault::Jams { value, .. }) = stopped.check() else {
        panic!("{}", verdict(&stopped))
    };
    assert!((60.0..95.0).contains(&value), "{value}");
}

/// A small foot below the first half, on which it stands `high` above a floor. It is at the end that
/// no joint has a spring at
fn on_a_foot(j: &Joint, high: f64) -> Joint {
    let own = j.first().bounds();
    let at = own.center();
    let low = own.low.z - high - 1.0;
    let foot = boxed(1.0, 1.0, high + 1.5, v3(own.low.x + 0.3, at.y - 0.5, low));
    j.join(JointHalf::First, &foot).unwrap()
}

/// A room without a door around both halves, from the start of the way in to its end. The first one
/// stands on its floor
fn in_a_room(j: &Joint, around: f64) -> Joint {
    let start = j.way_in()[0].clone();
    let there = j.second().moved(start.at(start.from).map()).unwrap();
    let all = j.first().bounds().join(there.bounds());
    let all = all.join(placed(j).bounds());
    let wide = v3(around, around, around);
    let (low, size) = (all.low - wide, all.size() + wide * 2.0);
    let thick = v3(2.0, 2.0, 2.0);
    let (big, corner) = (size + thick * 2.0, low - thick);
    let room = boxed(big.x, big.y, big.z, corner)
        .cut(&boxed(size.x, size.y, size.z, low))
        .unwrap();
    let stands = on_a_foot(j, around + j.first().bounds().low.z - all.low.z);
    stands.join(JointHalf::First, &room).unwrap()
}

#[test]
fn nothing_goes_into_a_room_without_a_door() {
    for j in [
        dovetail(tail()).unwrap(),
        snap_fit(hook()).unwrap(),
        pin_hinge(small_hinge(), None).unwrap(),
    ] {
        assert_verdict(&on_a_foot(&j, 3.0), "ok");
        assert_verdict(&in_a_room(&j, 3.0), "blocked 0");
    }
}

#[test]
fn a_way_in_starts_behind_all_of_your_own_parts() {
    let j = dovetail(tail()).unwrap();
    let was = j.way_in()[0].clone();
    // a beam over the way that the slider came from, and one that is higher than the slider
    let far = placed(&j).bounds().high.x + 40.0;
    for (under, want) in [(3.0, "blocked 0"), (12.0, "ok")] {
        let floor = boxed(far, 4.0, 1.0, v3(0.0, -2.0, 0.0));
        let beam = boxed(2.0, 60.0, 40.0 - under, v3(far - 2.0, -30.0, under));
        let post = boxed(2.0, 4.0, 40.0, v3(far - 2.0, 26.0, 0.0));
        let foot = boxed(2.0, 60.0, 1.0, v3(far - 2.0, -30.0, 0.0));
        let gate = [beam, post, foot]
            .iter()
            .fold(floor, |all, s| all.union(s).unwrap());
        let gated = j.join(JointHalf::First, &gate).unwrap();
        assert_verdict(&gated, want);
        let way = &gated.way_in()[0];
        let start = gated.second().moved(way.at(way.from).map()).unwrap();
        assert!(way.from < was.from);
        assert_near(start.bounds().low.x, far + 1.0, 1e-9);
    }
}

#[test]
fn a_wall_that_is_added_to_a_snap_fit_is_in_the_way_of_the_bent_hook_too() {
    let first = JointHalf::First;
    let j = snap_fit(hook()).unwrap();
    let far = boxed(2.0, 8.0, 6.0, v3(-2.0, -8.0, 0.0));
    let bridge = boxed(27.0, 2.0, 6.0, v3(-2.0, -8.0, 0.0));
    let wall = boxed(1.0, 14.0, 6.0, v3(24.0, -8.0, 0.0));
    let own = far.union(&bridge).and_then(|s| s.union(&wall)).unwrap();
    let walled = j.join(first, &own).unwrap();
    assert_verdict(&walled, "blocked 0");
    // and is out of the way once it is cut off again, together with the bridge that holds it
    let bared = walled
        .cut(first, &boxed(40.0, 5.0, 8.0, v3(-3.0, -9.0, -1.0)))
        .and_then(|j| j.cut(first, &boxed(3.0, 20.0, 8.0, v3(23.0, -9.0, -1.0))))
        .unwrap();
    assert_verdict(&bared, "ok");
}

const FIRST: JointHalf = JointHalf::First;
const SECOND: JointHalf = JointHalf::Second;

/// The check says that something is so far from what has to spring aside
#[track_caller]
fn assert_no_room(j: &Joint, at: std::ops::Range<f64>) {
    match j.check() {
        Err(JointFault::SpringBlocked { gap, .. }) => assert!(at.contains(&gap), "{gap}"),
        _ => panic!("{}", verdict(j)),
    }
}

#[test]
fn a_hook_that_cannot_bend_is_found() {
    // the hook goes down by 1 mm, 15 mm from its root, and the tip by 1.4 mm
    let j = snap_fit(hook()).unwrap();
    let with = |own: &Solid| j.join(FIRST, own).unwrap();
    // a web along the side of the beam makes it stiff
    let web = boxed(9.0, 1.6, 3.0, v3(-1.0, 0.0, 5.0));
    assert_no_room(&with(&web), 0.0..1e-9);
    // a stop below the beam, on a bridge that goes around the socket
    let stop = |under: f64| {
        boxed(1.0, 8.0 - under, 6.0, v3(9.0, -8.0, 0.0))
            .union(&boxed(12.0, 1.0, 6.0, v3(-2.0, -8.0, 0.0)))
            .and_then(|s| s.union(&boxed(1.0, 5.0, 6.0, v3(-2.0, -8.0, 0.0))))
            .unwrap()
    };
    // at 10 mm the beam comes down by 0.52 mm
    assert_no_room(&with(&stop(0.3)), 0.0..0.02);
    assert_verdict(&with(&stop(0.6)), "ok");
    // closer than this, a printer joins both
    assert_no_room(&with(&stop(0.15)), 0.149..0.151);
    // a part may go up to the round corner at the root
    let root = boxed(2.8, 1.6, 3.0, v3(-2.0, 0.0, 5.0));
    assert_verdict(&with(&root), "ok");
}

#[test]
fn a_part_of_the_other_half_in_the_way_of_a_hook_is_found() {
    let j = snap_fit(hook()).unwrap();
    // a thin tab on the back wall of the socket. The bent tip passes below it, and the one at rest
    // is above, so the hook cannot spring back
    let back = j.second().bounds().high.x;
    let tab = |from: f64| boxed(back - from, 0.1, 6.0, v3(from, -0.34, 0.0));
    assert_no_room(&j.join(SECOND, &tab(18.4)).unwrap(), 0.0..0.02);
    // this one ends behind the tip
    assert_verdict(&j.join(SECOND, &tab(18.8)).unwrap(), "ok");
}

#[test]
fn a_tongue_that_cannot_bend_is_found() {
    use feruscad_kernel::snap_tongue;
    let j = snap_tongue(super::shapes::tongue()).unwrap().joint;
    // the plate is 2 mm thick, and the tongue behind y = -0.3 swings away from the wall by 1.7 mm
    // at its tip
    let wall = |away: f64| boxed(8.0, 1.0, 14.0, v3(-4.0, -1.7 - away - 1.0, 1.0));
    let with = |away| {
        let base = boxed(8.0, away + 3.0, 2.0, v3(-4.0, -1.7 - away - 1.0, 0.0));
        j.join(FIRST, &wall(away).union(&base).unwrap()).unwrap()
    };
    assert_no_room(&with(1.0), 0.0..0.02);
    assert_verdict(&with(2.2), "ok");
}

#[test]
fn a_rim_that_cannot_widen_is_found() {
    use feruscad_kernel::snap_ring;
    let j = snap_ring(super::shapes::ring()).unwrap();
    // knobs on the side of a cap, at its closed end and at its rim. The cap prints with its opening
    // up
    let b = j.second().bounds();
    let knob = |from: f64, to: f64| {
        let knob = boxed(4.0, 4.0, to - from, v3(b.high.x - 0.5, -2.0, from));
        j.join(SECOND, &knob).unwrap()
    };
    assert_verdict(&knob(0.0, 6.0), "ok");
    assert_no_room(&knob(0.0, b.high.z), 0.0..1e-9);
}

#[test]
fn fingers_that_cannot_spread_are_found() {
    use feruscad_kernel::ball_joint;
    let j = ball_joint(super::shapes::ball()).unwrap();
    let b = j.first().bounds();
    // a collar on the foot around all fingers, low enough for the stem to swing
    let high = 0.65 * b.high.z;
    let collar = |inner: f64| {
        round(inner + 1.5, high, v3(0.0, 0.0, 0.0), Direction::Z)
            .cut(&round(inner, b.high.z, v3(0.0, 0.0, 1.0), Direction::Z))
            .unwrap()
    };
    // the fingers go out by a grip of 0.4 mm and the clearance
    let give = j.bend().unwrap().by;
    assert_near(give, 0.4 + j.clearance(), 1e-12);
    let near = j.join(FIRST, &collar(b.high.x + 0.21)).unwrap();
    assert_no_room(&near, 0.0..0.02);
    let far = j.join(FIRST, &collar(b.high.x + give + 0.1)).unwrap();
    assert_verdict(&far, "ok");
}

#[test]
fn a_joint_that_gives_way_says_by_how_much() {
    use feruscad_kernel::{HingePin, snap_latch, snap_ring, snap_tongue};
    let by = |j: &Joint| j.bend().map(|b| b.by);
    // the grip and the gap that is left beside it: 0.8 + 0.2, 0.3 + 0.2 and 1.2 + 0.3
    let mm = [
        by(&snap_fit(hook()).unwrap()),
        by(&snap_ring(super::shapes::ring()).unwrap()),
        by(&snap_tongue(super::shapes::tongue()).unwrap().joint),
        by(&snap_latch(super::latches::tested()).unwrap().joint),
    ];
    for (found, want) in mm.into_iter().zip([1.0, 0.5, 1.5, 1.1]) {
        assert_near(found.unwrap(), want, 1e-12);
    }
    // each prong gives way by 0.3 mm and the clearance of 0.25 mm
    let snaps = HingePin::Snaps {
        allowed_strain: 0.05,
    };
    let sizes = HingeSpec {
        pin: 4.0,
        thickness: 2.0,
        ..small_hinge()
    };
    let hinge = pin_hinge(sizes, Some(snaps)).unwrap();
    assert_near(by(&hinge).unwrap(), 0.55, 1e-12);
    assert_eq!(by(&pin_hinge(sizes, None).unwrap()), None);
}

/// Where the check finds the fault, in the first half
fn place_of(j: &Joint) -> V3 {
    match j.check().unwrap_err() {
        JointFault::Blocked { place, .. }
        | JointFault::Jams { place, .. }
        | JointFault::SwingJams { place, .. }
        | JointFault::Tight { place, .. }
        | JointFault::Unlatched { place, .. }
        | JointFault::SpringBlocked { place, .. } => place,
        e => panic!("{e} has no place"),
    }
}

#[test]
fn a_fault_says_where_it_is_in_the_first_half() {
    use feruscad_kernel::snap_ring;
    let is_in = |p: V3, low: V3, high: V3| {
        let (from, to) = (p - low, high - p);
        [from.x, from.y, from.z, to.x, to.y, to.z]
            .iter()
            .all(|&d| d > -0.3)
    };
    // the leaf of the hinge comes down on a post, whose top is 8 mm above the bed
    let hinge = pin_hinge(small_hinge(), None).unwrap();
    let post = boxed(3.0, 3.0, 8.0, v3(2.0, -9.0, 0.0));
    let p = place_of(&hinge.join(FIRST, &post).unwrap());
    assert!(is_in(p, v3(2.0, -9.0, 0.0), v3(5.0, -6.0, 8.0)), "{p:?}");
    // a knob at the rim of a cap, which is upside down on its plug
    let cap = snap_ring(super::shapes::ring()).unwrap();
    let b = cap.second().bounds();
    let knob = boxed(4.0, 4.0, b.high.z, v3(b.high.x - 0.5, -2.0, 0.0));
    let place = cap.place();
    let ends = [
        v3(b.high.x - 0.5, -2.0, 0.0),
        v3(b.high.x + 3.5, 2.0, b.high.z),
    ]
    .map(|p| place.point(p));
    let low = v3(
        ends[0].x.min(ends[1].x),
        ends[0].y.min(ends[1].y),
        ends[0].z.min(ends[1].z),
    );
    let high = ends[0] + (ends[1] - low);
    let p = place_of(&cap.join(SECOND, &knob).unwrap());
    assert!(is_in(p, low, high), "{p:?} from {low:?} to {high:?}");
}
