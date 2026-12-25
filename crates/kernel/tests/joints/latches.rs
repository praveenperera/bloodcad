//! Arms that keep a lid shut

use feruscad_kernel::{
    JointError, LatchChange, SnapLatch, SnapLatchSizes, SnapLatchSpec, SpringMaterial,
    print_in_place_hinge, snap_latch,
};

use super::super::*;

const FIRST: JointHalf = JointHalf::First;
const SECOND: JointHalf = JointHalf::Second;

pub(super) fn tested() -> SnapLatchSpec {
    let sizes = SnapLatchSizes {
        length: 26.0,
        thickness: 1.6,
        height: 12.4,
        lid: 2.0,
        grip: 0.9,
    };
    let material = SpringMaterial {
        allowed_strain: 0.02,
        modulus: 2400.0,
    };
    SnapLatchSpec::new(sizes, material)
}

#[test]
fn a_latch_bends_by_its_beam_and_holds_its_lid() {
    let l = snap_latch(tested()).unwrap();
    // the level part of the nose reaches 0.9 + 0.0828 mm over 6 mm
    assert_sound(&l.joint, 5.9);
    // 1.5 x 1.6 x 1.1 / 26^2
    assert_near(l.joint.bend().unwrap().strain, 0.0039053, 1e-6);
    // the arm is 12.4 + 0.2 + 0.4 + 1.3 mm high: 2400 x 14.3 x 1.6^3 x 1.1 / (4 x 26^3)
    assert_near(l.force, 2.19949, 1e-4);
    // the end of the tab is 40 mm from the wall: 2 x 26 / (3 x 40 - 26) of that
    assert_near(l.tab_force, 1.21674, 1e-4);
    // 0.9 x 2400 x 1.6^3 / (3 x 2.7 x 1.65 x 26)
    assert_near(l.hold, 25.4615, 1e-3);
    let b = l.arm.bounds();
    // the tab goes out by 8 mm, and its outer side ends a thickness / sqrt 2 beside the inner one
    assert_near(b.low.x, -3.2, 1e-9);
    assert_near(b.high.x, 40.0, 1e-9);
    assert_near(b.high.z, 14.3, 1e-9);
    assert_near(b.low.z, 0.0, 1e-9);
    assert_near(b.high.y, 0.9, 1e-9);
    assert_near(b.low.y, -0.4 - 8.0 - 1.6 / SLANT, 1e-9);
    // at rest the nose is over the lid, and once pulled it is 0.2 mm in front of it
    assert!(l.arm.contains(v3(29.0, 0.85, 12.7)));
    assert!(!l.arm.contains(v3(29.0, 0.85, 12.5)));
    assert!(!l.pulled.contains(v3(26.2, -0.1, 12.7)));
    assert!(l.pulled.contains(v3(26.2, -0.25, 12.7)));
    // 2 x 1.1 x 40^3 / (26^2 x (3 x 40 - 26))
    assert_near(l.swing, 2.21576, 1e-4);
    // the tab gets there. Its outer corner is 1.13 mm before the end and turns a little, which takes
    // off 0.12 mm
    let went = b.low.y - l.pulled.bounds().low.y;
    assert!(went < l.swing);
    assert_near(went, 2.09, 0.02);
}

fn card_hinge() -> HingeSpec {
    let sizes = HingeSizes {
        length: 92.0,
        pin: 8.0,
        leaf: 12.0,
        thickness: 2.0,
    };
    HingeSpec {
        wall: 2.2,
        knuckles: 5,
        clearance: 0.3,
        ..HingeSpec::new(sizes)
    }
}

fn in_place() -> Joint {
    print_in_place_hinge(card_hinge()).unwrap()
}

/// A flat box for ten bank cards with its lid, in one print. The latch is `lift` too high, and the
/// lid ends at `lid_to`
fn card_box(lift: f64, lid_to: f64) -> Joint {
    let spec = SnapLatchSpec {
        height: 12.4 + lift,
        lid: 2.0 + lift,
        ..tested()
    };
    box_on(&in_place(), spec, lid_to)
}

fn box_on(j: &Joint, spec: SnapLatchSpec, lid_to: f64) -> Joint {
    // the shut lid is as far above the bed as the barrel is wide: 12.4 mm. The rim ends 0.3 mm
    // below it
    let tray = boxed(92.0, 61.0, 10.1, v3(0.0, -69.0, 0.0))
        .cut(&boxed(88.0, 57.0, 10.0, v3(2.0, -67.0, 2.0)))
        .unwrap();
    let lid = boxed(92.0, lid_to - 8.0, 2.0, v3(0.0, 8.0, 0.0));
    let j = j.join(FIRST, &tray).unwrap().join(SECOND, &lid).unwrap();
    let latch = snap_latch(spec).unwrap();
    j.with_latch(&latch, there(30.0, -69.0, 0.0)).unwrap()
}

/// A cut through the nose of the latch of the card box
fn nose() -> Solid {
    boxed(20.0, 4.0, 4.0, v3(50.0, -69.2, 12.45))
}

#[test]
fn a_box_that_prints_with_its_lid_stays_shut_and_opens_with_a_finger() {
    let j = card_box(0.0, 69.0);
    // cones of 45 degrees and the nose, whose level part is 5.9 mm²
    assert_sound(&j, 6.0);
    assert!(j.is_in_place());
    assert_eq!(
        [j.first(), j.second()].map(|s| s.bodies().unwrap().len()),
        [1, 1]
    );
    // with the arm at rest, the lid meets the nose before it is shut
    let shut = met(&j.motion(j.travel().unwrap()).unwrap()).unwrap();
    assert_near(shut, 177.32, 0.05);
    // your own parts also reach the arm that is pulled out
    let far = j
        .join(FIRST, &boxed(4.0, 4.0, 4.0, v3(-3.0, -20.0, 0.0)))
        .unwrap();
    assert_near(far.pulled().volume() - j.pulled().volume(), 48.0, 1e-3);
}

#[test]
fn a_lid_that_prints_beside_its_box_snaps_shut_on_a_pin() {
    // the barrel stays 12.4 mm wide around a pin of 3 mm
    let hinge = HingeSpec {
        pin: 3.0,
        wall: 4.39,
        ..card_hinge()
    };
    let j = box_on(&pin_hinge(hinge, None).unwrap(), tested(), 69.0);
    assert!(!j.is_in_place() && j.extra().is_some());
    assert_verdict(&j, "ok");
    let b = j.second().bounds();
    assert_near(b.low.z, 0.0, 1e-9);
    assert_near(b.high.y, 69.0, 1e-9);
}

#[test]
fn a_latch_that_does_not_reach_its_lid_is_found() {
    // a nose 1 mm above the lid, and a lid that ends 1 mm behind the front
    assert_verdict(&card_box(1.0, 69.0), "open at 180");
    assert_verdict(&card_box(0.0, 68.0), "open at 180");
    // a lid that comes out in front runs into the arm, also when a finger holds it
    let found = verdict(&card_box(0.0, 69.3));
    assert!(found.starts_with("jams at 179"), "{found}");
    // without its nose, the arm holds nothing
    let cropped = card_box(0.0, 69.0).cut(FIRST, &nose()).unwrap();
    assert_verdict(&cropped, "open at 180");
    // a cut near the foot leaves the arm loose, and an arm in front of the wall never was a part of
    // the box
    let foot = boxed(0.5, 4.0, 20.0, v3(32.0, -72.0, -1.0));
    let loose = card_box(0.0, 69.0).cut(FIRST, &foot).unwrap();
    assert_eq!(loose.first().bodies().unwrap().len(), 2);
    assert_verdict(&loose, "loose");
}

#[test]
fn a_latch_needs_a_joint_that_moves() {
    let still = snap_fit(hook()).unwrap();
    let latch = snap_latch(tested()).unwrap();
    let refused = still.with_latch(&latch, there(0.0, 0.0, 0.0)).unwrap_err();
    let name = "travel of the joint";
    assert_eq!(refused, JointError::BadSize { name });
}

#[test]
fn a_latch_holds_with_what_is_left_once_its_lid_has_slid_back() {
    // the nose reaches 0.9 mm over a lid that is flush, and the hinge gives way by 0.42 mm. 0.3 mm
    // have to be left
    assert_verdict(&card_box(0.0, 68.85), "ok");
    for lid_to in [68.79, 68.14] {
        assert_verdict(&card_box(0.0, lid_to), "open at 180");
    }
    // a hinge with a gap of 0.5 mm gives way by 0.7
    let wide = print_in_place_hinge(HingeSpec {
        clearance: 0.5,
        ..card_hinge()
    });
    assert_verdict(&box_on(&wide.unwrap(), tested(), 69.0), "open at 180");
}

/// The hinge of the card box with a solid block and lid
fn corner() -> Joint {
    in_place()
        .join(FIRST, &boxed(92.0, 61.0, 10.1, v3(0.0, -69.0, 0.0)))
        .and_then(|j| j.join(SECOND, &boxed(92.0, 61.0, 2.0, v3(0.0, 8.0, 0.0))))
        .unwrap()
}

#[test]
fn an_arm_that_is_not_on_its_wall_is_found() {
    // the foot goes on for 3.2 mm behind the start of the arm, and here only its side touches the
    // corner of the box
    let latch = snap_latch(tested()).unwrap();
    for (x, want) in [(0.0, "loose"), (1.0, "loose"), (3.2, "ok")] {
        let j = corner().with_latch(&latch, there(x, -69.0, 0.0)).unwrap();
        assert_verdict(&j, want);
    }
}

#[test]
fn an_arm_that_has_something_in_its_way_is_found() {
    let tray = card_box(0.0, 69.0);
    let with = |own: &Solid| verdict(&tray.join(FIRST, own).unwrap());
    // a flange below the wall that fuses with the arm, and a web in the gap
    let flange = boxed(92.0, 3.5, 2.0, v3(0.0, -72.0, 0.0));
    assert_eq!(with(&flange), "blocked at 0.00");
    let web = boxed(2.0, 1.0, 5.0, v3(52.0, -69.7, 0.0));
    assert_eq!(with(&web), "blocked at 0.00");
    // a block 0.5 mm in front of the nose
    let front = boxed(4.0, 4.0, 1.0, v3(20.0, -72.5, 0.0))
        .union(&boxed(40.0, 1.0, 1.0, v3(20.0, -72.5, 0.0)))
        .unwrap();
    assert!(with(&front).starts_with("blocked at 0.0"));
    // a stop that only the tab passes: 0.4 mm away at rest and clear of the arm that is pulled out,
    // but not on its way
    let stop = boxed(4.35, 0.8, 5.0, v3(69.65, -79.15, 0.0))
        .union(&boxed(1.0, 10.65, 5.0, v3(73.0, -79.15, 0.0)))
        .unwrap();
    assert!(with(&stop).starts_with("blocked at 0.0"));
    // the same flange with a slot around the arm
    let slotted = boxed(92.0, 14.0, 2.0, v3(0.0, -82.0, 0.0))
        .cut(&boxed(48.0, 12.0, 4.0, v3(26.0, -81.0, -1.0)))
        .and_then(|s| s.union(&boxed(92.0, 1.0, 2.0, v3(0.0, -82.0, 0.0))))
        .unwrap();
    assert_eq!(with(&slotted), "ok");
}

#[test]
fn two_latches_need_their_own_room() {
    let latch = snap_latch(tested()).unwrap();
    let close = card_box(0.0, 69.0).with_latch(&latch, there(50.0, -69.0, 0.0));
    assert_verdict(&close.unwrap(), "blocked at 0.00");
    let short = snap_latch(SnapLatchSpec {
        length: 22.0,
        ..tested()
    })
    .unwrap();
    let two = corner()
        .with_latch(&short, there(5.0, -69.0, 0.0))
        .and_then(|j| j.with_latch(&short, there(48.0, -69.0, 0.0)))
        .unwrap();
    assert_verdict(&two, "ok");
}

/// A box whose latch starts 12 mm from its corner, with something in front of the arm
fn with_stop(latch: &SnapLatch, stop: &Solid) -> Joint {
    corner()
        .join(FIRST, stop)
        .unwrap()
        .with_latch(latch, there(12.0, -69.0, 0.0))
        .unwrap()
}

fn long_tab() -> SnapLatchSpec {
    SnapLatchSpec {
        tab: 30.0,
        least_force: 0.0,
        ..tested()
    }
}

/// An angle that comes from the wall and ends in front of the tab
#[track_caller]
fn assert_tab_needs_room(latch: &SnapLatch, stops: f64) {
    let b = latch.arm.bounds();
    for (away, want) in [
        (latch.swing + 1.0, "ok"),
        (stops, "blocked"),
        (3.0, "blocked"),
    ] {
        let (front, from) = (-69.0 + b.low.y - away, 12.0 + b.high.x - 10.0);
        let stop = boxed(92.0 - from, 2.0, 5.0, v3(from, front - 2.0, 0.0))
            .union(&boxed(4.0, -66.0 - front, 5.0, v3(88.0, front - 2.0, 0.0)))
            .unwrap();
        let found = verdict(&with_stop(latch, &stop));
        assert!(found.starts_with(want), "{found} at {away}");
    }
}

#[test]
fn a_block_that_only_a_long_tab_meets_is_found() {
    let latch = snap_latch(long_tab()).unwrap();
    // the end of the tab goes out by 2 x 0.9 x 62^3 / (26^2 x (3 x 62 - 26)) once the nose has gone
    // out by its grip. A push at the nose alone gets it out by no more than 3.38 mm, even with the
    // clearance
    assert_near(latch.swing * 0.9 / 1.1, 3.96626, 1e-4);
    // the outer edge of a tab that leans over is up to 0.4 mm behind that
    assert_tab_needs_room(&latch, 3.57);
}

#[test]
fn a_block_that_only_the_tab_of_a_short_arm_meets_is_found() {
    // the usual tab of 8 mm on a short arm goes out much farther than its nose too
    let spec = SnapLatchSpec {
        length: 10.0,
        thickness: 1.0,
        ..tested()
    };
    let latch = snap_latch(spec).unwrap();
    // 2 x 0.9 x 24^3 / (10^2 x (3 x 24 - 10)), and 3.41 mm by a push at the nose
    assert_near(latch.swing * 0.9 / 1.1, 4.01342, 1e-4);
    assert_tab_needs_room(&latch, 3.41);
}

#[test]
fn a_block_that_only_the_middle_of_the_arm_meets_is_found() {
    let latch = snap_latch(long_tab()).unwrap();
    // an angle in front of the arm, up to 15 mm from its start. A finger at the tab moves the arm by
    // 0.39 mm there, and the lid that pushes the nose by
    // 1.1 x (3 x (15 / 26)^2 - (15 / 26)^3) / 2 = 0.44 mm
    for (away, want) in [(0.5, "ok"), (0.43, "blocked")] {
        let front = -69.0 - 0.4 - 1.6 - away;
        let stop = boxed(27.0, 2.0, 5.0, v3(0.0, front - 2.0, 0.0))
            .union(&boxed(3.0, -66.0 - front, 5.0, v3(0.0, front - 2.0, 0.0)))
            .unwrap();
        let found = verdict(&with_stop(&latch, &stop));
        assert!(found.starts_with(want), "{found} at {away}");
    }
}

/// A joint with a hook on its lid, drawn where it is once the lid is shut
fn with_hook(plain: &Joint, hook: &Solid) -> Joint {
    let t = plain.travel().unwrap();
    let back = t.at(t.to).inverse().map();
    plain.join(SECOND, &hook.moved(back).unwrap()).unwrap()
}

#[test]
fn a_hook_on_the_lid_that_the_arm_meets_on_its_way_is_found() {
    let latch = snap_latch(long_tab()).unwrap();
    let plain = with_stop(&latch, &boxed(1.0, 1.0, 1.0, v3(0.0, -20.0, 0.0)));
    // it hangs on the shut lid and reaches around the end of the tab. The arm is more than 1 mm away
    // from it at rest and once it is out, and runs through it in between
    let slant = [
        v2(68.0, -99.0),
        v2(68.6, -98.4),
        v2(80.0, -109.8),
        v2(79.4, -110.4),
    ];
    let hook = raised(&slant, 2.0)
        .moved(shift(0.0, 0.0, 10.4))
        .and_then(|bar| boxed(0.6, 0.6, 2.0, v3(68.0, -99.0, 10.4)).union(&bar))
        .and_then(|s| s.union(&boxed(0.8, 43.4, 2.0, v3(79.4, -110.4, 10.4))))
        .unwrap();
    for arm in [&latch.arm, &latch.pulled] {
        assert!(gap(&arm.moved(shift(12.0, -69.0, 0.0)).unwrap(), &hook) > 1.0);
    }
    assert_verdict(&plain, "ok");
    let found = verdict(&with_hook(&plain, &hook));
    assert!(found.starts_with("jams at 17"), "{found}");
}

#[test]
fn a_hook_on_the_lid_that_meets_the_arm_while_the_lid_pushes_it_is_found() {
    // the latch stands 3 mm above the bed, so that a hook gets below its nose
    let latch = snap_latch(SnapLatchSpec {
        height: 9.4,
        ..long_tab()
    })
    .unwrap();
    let plain = corner()
        .with_latch(&latch, there(12.0, -69.0, 3.0))
        .unwrap();
    // a bar in front of the arm, which hangs on the lid. At 178.5 degrees it is clear of an arm that
    // a finger pulls at the tab, and not of one that the lid pushes at the nose
    let hook = boxed(16.0, 0.5, 1.0, v3(70.0, -102.68, 1.0))
        .union(&boxed(1.0, 33.18, 1.0, v3(85.0, -102.68, 1.0)))
        .and_then(|s| s.union(&boxed(1.0, 0.5, 10.5, v3(85.0, -70.0, 1.0))))
        .and_then(|s| s.union(&boxed(1.0, 1.5, 0.6, v3(85.0, -70.0, 10.8))))
        .unwrap();
    assert_verdict(&plain, "ok");
    let found = verdict(&with_hook(&plain, &hook));
    assert!(found.starts_with("jams at 17"), "{found}");
}

/// What the check says to change on a latch that lets go
#[track_caller]
fn change(j: &Joint) -> LatchChange {
    match j.check() {
        Err(JointFault::Unlatched { change, .. }) => change,
        _ => panic!("{}", verdict(j)),
    }
}

#[test]
fn a_latch_that_lets_go_names_the_size_to_change_and_holds_with_it() {
    // the lid is 12.4 mm above the bed, and slides back by 0.42 mm. 0.3 mm have to be left
    let short = SnapLatchSpec {
        grip: 0.5,
        least_force: 0.5,
        ..tested()
    };
    let high = SnapLatchSpec {
        height: 13.0,
        lid: 2.6,
        ..tested()
    };
    let (height, grip) = (12.4, 0.76);
    for (spec, want) in [
        (high, LatchChange::Height(height)),
        (short, LatchChange::Grip(grip)),
        (
            SnapLatchSpec {
                height: 13.0,
                lid: 2.6,
                ..short
            },
            LatchChange::Both { height, grip },
        ),
    ] {
        assert_eq!(change(&box_on(&in_place(), spec, 69.0)), want);
        let next = match want {
            LatchChange::Height(height) => SnapLatchSpec { height, ..spec },
            LatchChange::Grip(grip) => SnapLatchSpec { grip, ..spec },
            _ => SnapLatchSpec {
                height,
                grip,
                ..spec
            },
        };
        assert_verdict(&box_on(&in_place(), next, 69.0), "ok");
    }
}

#[test]
fn a_lid_that_no_nose_reaches_says_how_far_it_is_behind() {
    // no nose that prints reaches a lid that ends 1 mm behind the wall
    let back = change(&card_box(0.0, 68.0));
    let want = LatchChange::Lid {
        behind: 1.0,
        play: 0.43,
        most: 0.61,
    };
    assert_eq!(back, want);
    // 1 mm alone is too much, and a hinge with less clearance leaves that as it is
    let end = "bring the edge of the lid forward. A smaller clearance of the joint is not enough";
    assert!(back.to_string().ends_with(end), "{back}");
    let near_miss = change(&card_box(0.0, 68.6));
    let LatchChange::Lid { behind, .. } = near_miss else {
        panic!("{near_miss}")
    };
    assert_near(behind, 0.4, 1e-6);
    let end = "bring the edge of the lid forward, or make the clearance of the joint smaller";
    assert!(near_miss.to_string().ends_with(end), "{near_miss}");
}

#[test]
fn a_nose_that_your_own_cut_took_away_is_named() {
    let cropped = card_box(0.0, 69.0).cut(FIRST, &nose()).unwrap();
    assert_eq!(change(&cropped), LatchChange::OwnCut);
    // also when a size is wrong, as the size that is right would not hold with that cut either
    let high = SnapLatchSpec {
        height: 13.0,
        lid: 2.6,
        ..tested()
    };
    let both = box_on(&in_place(), high, 69.0).cut(FIRST, &nose()).unwrap();
    assert_eq!(change(&both), LatchChange::OwnCut);
}
