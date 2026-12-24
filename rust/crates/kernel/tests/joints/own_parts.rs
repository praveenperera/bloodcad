//! Your own parts on a joint, and what the check finds about them

use bloodcad_kernel::{BearingSpec, bearing_seat};

use super::super::*;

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
    let Err(JointFault::Jams { value }) = stopped.check() else {
        panic!("{}", verdict(&stopped))
    };
    assert!((60.0..95.0).contains(&value), "{value}");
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
