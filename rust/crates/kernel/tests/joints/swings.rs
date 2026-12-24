//! A ball joint leans to every side and turns around its stem, and its check covers all of it

use bloodcad_kernel::{JointLean, ball_joint};

use super::super::*;
use super::shapes::ball;

const FIRST: JointHalf = JointHalf::First;
const SECOND: JointHalf = JointHalf::Second;

/// A post of 4 by 4 by 34 mm so far from the middle of the socket, on a bar under it
fn post(away: f64, side: f64) -> Solid {
    let bar = boxed(away + 2.0, 4.0, 1.0, v3(0.0, -2.0, 0.0));
    let post = boxed(4.0, 4.0, 34.0, v3(away - 2.0, -2.0, 0.0));
    bar.union(&post)
        .unwrap()
        .moved(Affine::turn_z(side))
        .unwrap()
}

/// How the second half stands when it comes too near, after a look at that place
#[track_caller]
fn jams(j: &Joint) -> JointLean {
    let Err(JointFault::SwingJams {
        at,
        gap: told,
        place,
    }) = j.check()
    else {
        panic!("{}", verdict(j));
    };
    let there = j.second().moved(j.swing().unwrap().at(at).map()).unwrap();
    assert_near(gap(j.first(), &there), told, 0.0011);
    assert!(told < j.clearance());
    let near = boxed(0.1, 0.1, 0.1, place - v3(0.05, 0.05, 0.05));
    assert!(
        gap(&near, j.first()) < 0.2 && gap(&near, &there) < 0.2,
        "{place:?}"
    );
    at
}

#[test]
fn a_post_on_any_side_of_a_ball_joint_is_in_the_way() {
    let j = ball_joint(ball()).unwrap();
    let most = j.swing().unwrap().most;
    for side in [0.0, 17.0, 45.0, 90.0, 180.0, 217.0] {
        let own = j.join(FIRST, &post(14.0, side)).unwrap();
        let at = jams(&own);
        assert!(at.lean > 25.0 && at.lean <= most + 1e-9, "{at:?}");
        let off = (at.toward - side + 180.0).rem_euclid(360.0) - 180.0;
        assert!(off.abs() < 25.0, "{at:?} for {side}");
        // the corner of the stem goes out by 12.5 mm at most, and the posts begin from 13 mm on
        for away in [15.0, 16.0, 18.0] {
            assert_verdict(&j.join(FIRST, &post(away, side)).unwrap(), "ok");
        }
    }
    for away in [12.0, 13.0] {
        jams(&j.join(FIRST, &post(away, 17.0)).unwrap());
    }
}

#[test]
fn a_head_that_only_touches_after_a_turn_of_the_stem_is_found() {
    let j = ball_joint(ball()).unwrap();
    let own = j.join(FIRST, &post(17.0, 90.0)).unwrap();
    // it lies along x, across the way to the post
    let top = own.second().bounds().high.z;
    let head = boxed(28.0, 2.0, 2.0, v3(-14.0, -1.0, top - 0.5));
    let own = own.join(SECOND, &head).unwrap();
    let swing = *own.swing().unwrap();
    for toward in [0.0, 45.0, 90.0, 135.0] {
        assert_eq!(met(&own.motion(&swing.toward(toward)).unwrap()), None);
    }
    let at = jams(&own);
    // so much of a turn that the end of the head comes to the post
    let turned = at.turned.rem_euclid(180.0);
    assert!((20.0..160.0).contains(&turned), "{at:?}");
    // the same lean without the turn keeps the clearance
    let straight = own
        .second()
        .moved(swing.at(JointLean { turned: 0.0, ..at }).map());
    assert!(gap(own.first(), &straight.unwrap()) > own.clearance());

    // a round head of the same reach touches without a turn, and a short one never does
    let round_head = round(14.0, 2.0, v3(0.0, 0.0, top - 0.5), Direction::Z);
    jams(
        &j.join(FIRST, &post(17.0, 90.0))
            .unwrap()
            .join(SECOND, &round_head)
            .unwrap(),
    );
    let short = boxed(8.0, 2.0, 2.0, v3(-4.0, -1.0, top - 0.5));
    let short = j
        .join(FIRST, &post(19.0, 90.0))
        .unwrap()
        .join(SECOND, &short);
    assert_verdict(&short.unwrap(), "ok");
}
