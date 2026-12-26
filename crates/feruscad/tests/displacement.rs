//! Clearance of parts that are off because of play, room in a bore or a load

use std::fs;
use std::time::Duration;

use feruscad::{
    Answer, Assembly, Axis, Basis, BearingPlay, Bounds3, Budget, Design, Direction, Exceptions,
    FaultCode, FaultPlace, Follow, Length, Limits, LoadDisplacement, Motion, Move, Part, PartFit,
    PlayEnvelope, PlayEvidence, PlayFrame, PlaySource, Point3, Printer, Pushed, Requirement,
    ShaftClearance, Solid, Subject, Verdict, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], middle: [f64; 3]) -> Solid {
    let [x, y, z] = size.map(mm);
    let [a, b, c] = middle;
    Solid::block(x, y, z, at(a, b, c)).unwrap()
}

fn together(parts: &[(&str, &Solid)]) -> Assembly {
    let group = Assembly::group("device").unwrap();
    parts.iter().fold(group, |all, (name, solid)| {
        let part = Part::new(name, solid).unwrap();
        all.with(Assembly::of(&part).unwrap()).unwrap()
    })
}

/// Two blocks of 10 mm with so much between them
fn two_blocks(gap: f64) -> Assembly {
    let (frame, slide) = blocks(gap);
    together(&[("frame", &frame), ("slide", &slide)])
}

fn blocks(gap: f64) -> (Solid, Solid) {
    let size = [10.0; 3];
    (block(size, [0.0; 3]), block(size, [10.0 + gap, 0.0, 0.0]))
}

fn radial(play: f64) -> BearingPlay {
    BearingPlay::new(Direction::Z, mm(play)).unwrap()
}

fn sags(x: f64, y: f64, z: f64) -> LoadDisplacement {
    LoadDisplacement::toward(at(x, y, z)).unwrap()
}

fn near(a: Length, b: f64, within: f64) -> bool {
    (a.in_mm() - b).abs() <= within
}

/// A plate with a hole of 6.7 mm, and a shaft of 6 mm and 40 mm that goes through it
fn shaft_in_plate() -> Assembly {
    let hole = Solid::cylinder(mm(3.35), mm(20.0), at(0.0, 0.0, -10.0)).unwrap();
    let plate = block([20.0, 20.0, 10.0], [0.0; 3]).cut(&hole).unwrap();
    let shaft = Solid::cylinder(mm(3.0), mm(40.0), at(0.0, 0.0, -20.0)).unwrap();
    together(&[("plate", &plate), ("shaft", &shaft)])
}

#[test]
fn a_gap_that_is_wider_than_all_play_together_is_proven() {
    let both = two_blocks(0.4);
    let bearing = PlayEnvelope::new("slide", radial(0.1)).unwrap();
    let loose = [bearing.and(sags(-0.05, 0.0, 0.0))];
    let found = both
        .check_clearance_with_play(mm(0.15), &[], &loose)
        .unwrap();
    let PlayEvidence::Proven {
        nominal_min_gap,
        max_displacement_margin,
        shape_error,
        proven_min_gap,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert!(near(*nominal_min_gap, 0.4, 1e-9), "{found}");
    assert!(near(*max_displacement_margin, 0.15, 1e-9), "{found}");
    assert_eq!(*shape_error, mm(0.0));
    assert!(*proven_min_gap >= mm(0.25 - 1e-9), "{found}");
    assert_eq!(found.verdict(), Verdict::Holds(Basis::Proof));
    // exactly what is left is still enough, and a little more is not
    let ask = |gap| both.play_evidence(mm(gap), &[], &loose).unwrap();
    assert_eq!(ask(0.25).verdict(), Verdict::Holds(Basis::Proof));
    assert_eq!(ask(0.251).verdict(), Verdict::Fails(Basis::Sampled));
}

#[test]
fn the_facets_of_round_parts_count_against_a_proof() {
    let both = shaft_in_plate();
    let loose = PlayEnvelope::new("shaft", radial(0.1)).unwrap();
    let found = both.play_evidence(mm(0.2), &[], &[loose]).unwrap();
    let PlayEvidence::Proven { shape_error, .. } = found else {
        panic!("{found}");
    };
    assert!(near(shape_error, 0.02, 1e-9));
}

#[test]
fn a_play_of_nothing_passes_what_passes_without_play() {
    let both = shaft_in_plate();
    let none = [PlayEnvelope::new("shaft", radial(0.0)).unwrap()];
    for gap in [0.33, 0.34, 0.35, 0.36] {
        let plain = both.check_clearance(mm(gap), &[]).is_ok();
        let found = both.play_evidence(mm(gap), &[], &none).unwrap();
        assert_eq!(
            found.verdict() == Verdict::Holds(Basis::Proof),
            plain,
            "{found}"
        );
    }
}

#[test]
fn a_shaft_that_is_off_its_center_and_leans_hits_its_hole() {
    let both = shaft_in_plate();
    both.check_clearance(mm(0.1), &[]).unwrap();
    let room = ShaftClearance::radial_gap(Direction::Z, mm(0.25)).unwrap();
    let straight = PlayEnvelope::new("shaft", room).unwrap();
    both.check_clearance_with_play(mm(0.05), &[], &[straight])
        .unwrap();
    let tilted = room.with_tilt(degrees(2.0)).unwrap();
    let leaning = [PlayEnvelope::new("shaft", tilted).unwrap()];
    let found = both.play_evidence(mm(0.1), &[], &leaning).unwrap();
    let PlayEvidence::Collides {
        first,
        second,
        at_drive,
        off_center_pose,
        penetration_or_gap,
        shared,
        place,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert_eq!((first.as_str(), second.as_str()), ("plate", "shaft"));
    assert_eq!(*at_drive, None);
    assert_eq!(*penetration_or_gap, mm(0.0));
    assert!(shared.unwrap().in_mm3() > 0.0);
    let [off] = &off_center_pose.parts[..] else {
        panic!("{off_center_pose}");
    };
    assert_eq!(off.part, "shaft");
    assert!(near(off.shift.distance_to(Point3::ORIGIN), 0.25, 1e-6));
    assert!((off.turn.in_degrees() - 2.0).abs() < 1e-6);
    // they meet at an edge of the hole
    let far = feruscad_trig::hypot(place.x.in_mm(), place.y.in_mm());
    assert!((far - 3.35).abs() < 0.2, "{place:?}");
    assert!((place.z.in_mm().abs() - 5.0).abs() < 0.6, "{place:?}");

    // the pose is one that anybody can make again
    let all = both.parts().unwrap();
    let shaft = all.iter().find(|p| p.name().as_str() == "shaft").unwrap();
    let moved = shaft.with_place(off.place).unwrap();
    let again = Assembly::group("again")
        .and_then(|a| a.with(Assembly::of(&all[0])?))
        .and_then(|a| a.with(Assembly::of(&moved)?))
        .unwrap();
    let fault = again.check_clearance(mm(0.0), &[]).unwrap_err();
    assert_eq!(fault.code, FaultCode::Overlap);

    let fault = both
        .check_clearance_with_play(mm(0.1), &[], &leaning)
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    assert_eq!(fault.place, Some(FaultPlace::Space(*place)));
    assert!(fault.reason.contains("turned by 2"), "{fault}");
}

#[test]
fn a_shaft_that_its_bore_holds_is_not_off_and_tilted_by_the_most_of_both() {
    // both limits alone leave room, and so do they together, since the bore couples them
    let both = shaft_in_plate();
    let room = ShaftClearance::radial_gap(Direction::Z, mm(0.25)).unwrap();
    let held = room.over(mm(10.0)).unwrap();
    let free = room.with_tilt(held.tilt()).unwrap();
    let ask = |shaft: ShaftClearance| {
        let loose = PlayEnvelope::new("shaft", shaft).unwrap();
        both.play_evidence(mm(0.05), &[], &[loose]).unwrap()
    };
    assert_eq!(ask(held).verdict(), Verdict::NotClear, "{}", ask(held));
    assert_eq!(
        ask(free).verdict(),
        Verdict::Fails(Basis::Sampled),
        "{}",
        ask(free)
    );
}

/// A slider of 4 mm that goes 20 mm to the right, past a post that is 0.5 mm behind it
fn passes_a_post() -> Motion<Length> {
    Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| {
            let slider = block([4.0; 3], [0.0; 3]);
            m.with_moving("slider", &slider, &[Pushed::along(Direction::X)])
        })
        .and_then(|m| m.with_still("post", &block([4.0; 3], [10.0, 4.5, 0.0])))
        .unwrap()
}

#[test]
fn play_makes_a_slider_hit_a_post_in_the_middle_of_its_way() {
    let motion = passes_a_post();
    motion.check(mm(0.2)).unwrap();
    let play = ShaftClearance::radial_gap(Direction::X, mm(0.3)).unwrap();
    let load = LoadDisplacement::between(at(0.0, -0.1, 0.0), at(0.0, 0.3, 0.0)).unwrap();
    // each of the two alone leaves room
    let alone: [PlaySource; 2] = [play.into(), load.into()];
    for source in alone {
        let found = motion.clone().with_play("slider", source).unwrap();
        let found = found.check(mm(0.1)).unwrap();
        assert_eq!(found.verdict(), Verdict::Holds(Basis::Proof), "{found}");
    }
    let loose = motion.clone().with_play("slider", alone).unwrap();
    let found = loose.evidence(mm(0.1)).unwrap();
    let PlayEvidence::Collides {
        at_drive,
        off_center_pose,
        place,
        penetration_or_gap,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    // its front reaches the side of the post after 6 mm
    let drive: Length = at_drive.unwrap().typed().unwrap();
    assert!(near(drive, 6.0, 0.001), "{drive}");
    assert_eq!(*penetration_or_gap, mm(0.0));
    let off = &off_center_pose.parts[0];
    assert!(near(off.shift.y, 0.6, 1e-6), "{off}");
    assert!(
        near(place.x, 8.0, 0.01) && near(place.y, 2.5, 0.2),
        "{found}"
    );

    let fault = loose.check(mm(0.1)).unwrap_err();
    assert_eq!(fault.code, FaultCode::Collides);
    assert!(fault.reason.contains("the drive is at 6mm"), "{fault}");
}

#[test]
fn a_turning_arm_with_play_hits_a_wall_at_an_exact_angle() {
    // the corner at (20, 1) is on a circle of 20.025 mm, and the wall is 0.5 mm above that
    let arm = block([20.0, 2.0, 2.0], [10.0, 0.0, 0.0]);
    let top = feruscad_trig::hypot(20.0, 1.0);
    let wall = block([60.0, 4.0, 10.0], [0.0, top + 2.5, 0.0]);
    let motion = Motion::new(degrees(0.0), degrees(90.0))
        .and_then(|m| m.with_moving("arm", &arm, &[Follow::around(Direction::Z)]))
        .and_then(|m| m.with_still("wall", &wall))
        .unwrap();
    motion.check(mm(0.4)).unwrap();
    // the axis is in the wall of a housing, and a pull goes up wherever the arm is
    let play = radial(0.4).in_frame(PlayFrame::World);
    let loose = motion
        .with_play("arm", [play.into(), sags(0.0, 0.2, 0.0).into()])
        .unwrap();
    let found = loose.evidence(mm(0.0)).unwrap();
    let PlayEvidence::Collides {
        at_drive,
        off_center_pose,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert!(near(off_center_pose.parts[0].shift.y, 0.6, 1e-4), "{found}");
    // the corner is as high as the wall, less the shift, at this angle
    let high = (top + 0.5 - 0.6) / top;
    let lean = feruscad_trig::atan2(1.0, 20.0).to_degrees();
    let exact = feruscad_trig::asin(high).to_degrees() - lean;
    let drive: feruscad::Angle = at_drive.unwrap().typed().unwrap();
    assert!((drive.in_degrees() - exact).abs() < 0.05, "{drive} {exact}");
}

#[test]
fn poses_that_all_have_room_are_no_proof() {
    // a post near the pivot sees little of the tilt, and the bound knows only the ends of the bar
    let bar = block([4.0, 4.0, 100.0], [0.0; 3]);
    let post = block([4.0, 4.0, 4.0], [4.4, 0.0, 0.0]);
    let both = together(&[("bar", &bar), ("post", &post)]);
    let tilts = radial(0.1).with_tilt(degrees(0.5)).unwrap();
    let loose = [PlayEnvelope::new("bar", tilts).unwrap()];
    let found = both.play_evidence(mm(0.15), &[], &loose).unwrap();
    let PlayEvidence::Sampled {
        nominal_min_gap,
        worst_sampled_gap,
        poses_checked,
        worst_pose,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert!(near(nominal_min_gap.unwrap(), 0.4, 1e-9));
    // the gap is that at the end of the post, 2 mm from the pivot
    let left = 0.3 - 2.0 * feruscad_trig::sin(0.5f64.to_radians());
    assert!(near(*worst_sampled_gap, left, 1e-3), "{found}");
    assert!(*poses_checked > 20 && !worst_pose.is_as_modeled());
    assert_eq!(found.verdict(), Verdict::NotClear);
    let fault = both
        .check_clearance_with_play(mm(0.15), &[], &loose)
        .unwrap_err();
    assert_eq!(fault.code, FaultCode::Undecided);

    // the same goes for parts that move
    let motion = Motion::new(mm(0.0), mm(1.0))
        .and_then(|m| m.with_moving("bar", &bar, &[Pushed::along(Direction::Y)]))
        .and_then(|m| m.with_still("post", &post))
        .and_then(|m| m.with_play("bar", tilts))
        .unwrap();
    let found = motion.evidence(mm(0.15)).unwrap();
    assert!(matches!(found, PlayEvidence::Sampled { .. }), "{found}");
    assert_eq!(found.verdict(), Verdict::NotClear);
    assert_eq!(
        motion.check(mm(0.15)).unwrap_err().code,
        FaultCode::Undecided
    );
}

#[test]
fn a_gap_that_is_too_small_as_modeled_is_told_as_such() {
    let loose = [PlayEnvelope::new("slide", radial(0.1)).unwrap()];
    let found = two_blocks(0.4).play_evidence(mm(0.5), &[], &loose).unwrap();
    let PlayEvidence::Collides {
        off_center_pose,
        penetration_or_gap,
        ..
    } = &found
    else {
        panic!("{found}");
    };
    assert!(off_center_pose.is_as_modeled());
    assert!(near(*penetration_or_gap, 0.4, 1e-9));
}

#[test]
fn both_parts_with_play_take_from_the_gap() {
    let loose = [
        PlayEnvelope::new("slide", radial(0.1)).unwrap(),
        PlayEnvelope::new("frame", radial(0.2)).unwrap(),
    ];
    let both = two_blocks(0.4);
    let ask = |gap| both.play_evidence(mm(gap), &[], &loose).unwrap();
    let found = ask(0.1);
    assert!(near(found.gap().unwrap(), 0.1, 1e-9), "{found}");
    assert_eq!(found.verdict(), Verdict::Holds(Basis::Proof));
    let PlayEvidence::Collides {
        off_center_pose,
        penetration_or_gap,
        ..
    } = ask(0.2)
    else {
        panic!("{}", ask(0.2));
    };
    assert!(near(penetration_or_gap, 0.1, 1e-9));
    let shifts: Vec<f64> = off_center_pose
        .parts
        .iter()
        .map(|p| p.shift.x.in_mm())
        .collect();
    assert!((shifts[0] - 0.2).abs() < 1e-9 && (shifts[1] + 0.1).abs() < 1e-9);
}

#[test]
fn parts_of_one_envelope_go_together() {
    let (frame, slide) = blocks(0.4);
    let knob = block([4.0; 3], [10.4, 7.1, 0.0]);
    let all = together(&[("frame", &frame), ("slide", &slide), ("knob", &knob)]);
    let loose = |names: &[&str]| [PlayEnvelope::new(names, radial(0.1)).unwrap()];
    // the knob is 0.1 mm above the slide, and stays there
    let ask = |names: &[&str]| all.play_evidence(mm(0.05), &[], &loose(names)).unwrap();
    assert_eq!(
        ask(&["slide", "knob"]).verdict(),
        Verdict::Holds(Basis::Proof)
    );
    assert_eq!(ask(&["slide"]).verdict(), Verdict::Fails(Basis::Sampled));
}

#[test]
fn a_pair_that_may_touch_is_only_compared_as_modeled() {
    let both = two_blocks(0.0);
    let loose = [PlayEnvelope::new("slide", radial(0.1)).unwrap()];
    let pair = [["slide", "frame"]];
    let found = both.play_evidence(mm(0.1), &pair, &loose).unwrap();
    assert!(matches!(found, PlayEvidence::NotProven { .. }), "{found}");
    let third = block([10.0; 3], [-10.5, 0.0, 0.0]);
    let (frame, slide) = blocks(0.0);
    let all = together(&[("frame", &frame), ("slide", &slide), ("wall", &third)]);
    let found = all.play_evidence(mm(0.1), &pair, &loose).unwrap();
    assert_eq!(found.verdict(), Verdict::Holds(Basis::Proof), "{found}");
    // in each other is still in each other
    let deep = two_blocks(-0.5).play_evidence(mm(0.1), &pair, &loose);
    assert_eq!(deep.unwrap().verdict(), Verdict::Fails(Basis::Sampled));
}

#[test]
fn a_play_goes_along_with_the_part_or_stays_in_the_world() {
    // the arm turns by 90 degrees, so what pulls its tip along y pulls it back along x then
    let arm = block([20.0, 2.0, 2.0], [10.0, 0.0, 0.0]);
    let wall = block([2.0, 60.0, 10.0], [21.0 + 0.5 + 0.1, 0.0, 0.0]);
    let motion = Motion::new(degrees(-90.0), degrees(0.0))
        .and_then(|m| m.with_moving("arm", &arm, &[Follow::around(Direction::Z)]))
        .and_then(|m| m.with_still("wall", &wall))
        .unwrap();
    // toward the far end of the arm it hits the wall, and away from it along the wall it does not
    let ask = |frame| {
        let slack = sags(0.0, -0.9, 0.0).in_frame(frame);
        motion
            .clone()
            .with_play("arm", slack)
            .and_then(|m| m.evidence(mm(0.2)))
            .unwrap()
    };
    let along = ask(PlayFrame::Part);
    let still = ask(PlayFrame::World);
    assert_ne!(still.verdict(), Verdict::Fails(Basis::Sampled), "{still}");
    assert_ne!(along.verdict(), Verdict::Holds(Basis::Proof), "{along}");
}

#[test]
fn parts_that_move_alike_are_compared_once_play_parts_them() {
    let (one, other) = blocks(0.3);
    let goes = [Pushed::along(Direction::Y)];
    let motion = Motion::new(mm(0.0), mm(5.0))
        .and_then(|m| m.with_moving("one", &one, &goes))
        .and_then(|m| m.with_moving("other", &other, &goes))
        .unwrap();
    let ask = |play: f64| {
        motion
            .clone()
            .with_play("one", radial(play))
            .and_then(|m| m.evidence(mm(0.1)))
            .unwrap()
    };
    assert_eq!(
        ask(0.1).verdict(),
        Verdict::Holds(Basis::Proof),
        "{}",
        ask(0.1)
    );
    assert_eq!(
        ask(0.4).verdict(),
        Verdict::Fails(Basis::Sampled),
        "{}",
        ask(0.4)
    );
}

#[test]
fn a_part_on_a_path_can_have_play_too() {
    let slider = block([4.0; 3], [0.0; 3]);
    let motion = Motion::new(degrees(0.0), degrees(180.0))
        .and_then(|m| {
            m.with_path("slider", &slider, |angle| {
                Move::shift(at(20.0 * angle.sin(), 0.0, 0.0))
            })
        })
        .and_then(|m| m.with_still("post", &block([4.0; 3], [10.0, 4.5, 0.0])))
        .unwrap();
    for frame in [PlayFrame::Part, PlayFrame::World] {
        let ask = |play: f64| {
            let play = ShaftClearance::radial_gap(Direction::X, mm(play)).unwrap();
            motion
                .clone()
                .with_play("slider", play.in_frame(frame))
                .and_then(|m| m.evidence(mm(0.1)))
                .unwrap()
        };
        assert_eq!(
            ask(0.3).verdict(),
            Verdict::Holds(Basis::Proof),
            "{}",
            ask(0.3)
        );
        let PlayEvidence::Collides { at_drive, .. } = ask(0.6) else {
            panic!("{}", ask(0.6));
        };
        // it is at 6 mm there
        let drive: feruscad::Angle = at_drive.unwrap().typed().unwrap();
        assert!((drive.in_degrees() - 17.4576).abs() < 0.05, "{drive}");
    }
}

#[test]
fn the_bound_of_an_envelope_holds_for_all_of_its_extreme_poses() {
    let part = block([10.0, 30.0, 8.0], [5.0, 2.0, 20.0]);
    let bounds: Bounds3 = part.bounds();
    let bearing = radial(0.1)
        .with_axial(mm(0.05))
        .and_then(|b| b.with_tilt(degrees(1.0)))
        .unwrap();
    let play = PlayEnvelope::new("part", bearing)
        .unwrap()
        .and(sags(0.0, 0.0, -0.2));
    let most = play.max_point_shift(bounds);
    let poses = play.extreme_poses(bounds);
    assert!(poses.len() > 30, "{}", poses.len());
    let (low, high) = (bounds.low(), bounds.high());
    let mut farthest = mm(0.0);
    for pose in poses {
        assert!(pose.is_rigid());
        let moved = part.moved(pose).unwrap().bounds();
        for (a, b) in [(moved.low(), low), (moved.high(), high)] {
            farthest = farthest.max((a.x - b.x).abs().max((a.z - b.z).abs()));
        }
    }
    assert!(
        farthest <= most && farthest > most * 0.5,
        "{farthest} {most}"
    );
}

#[test]
fn a_play_that_is_none_is_refused() {
    let code = |r: feruscad::Result<PlaySource>| r.unwrap_err().code;
    let bearing = |r: f64| BearingPlay::new(Direction::Z, mm(r)).map(PlaySource::from);
    for bad in [-0.1, f64::NAN, f64::INFINITY, 1e7] {
        assert_eq!(code(bearing(bad)), FaultCode::OutOfRange, "{bad}");
        let axial = radial(0.1).with_axial(mm(bad)).map(PlaySource::from);
        assert_eq!(code(axial), FaultCode::OutOfRange, "{bad}");
        let shaft = ShaftClearance::diametral(Direction::Z, mm(bad)).map(PlaySource::from);
        assert_eq!(code(shaft), FaultCode::OutOfRange, "{bad}");
    }
    let shaft = ShaftClearance::radial_gap(Direction::Z, mm(0.1)).unwrap();
    for bad in [-1.0, f64::NAN, 90.0] {
        let tilted = radial(0.1).with_tilt(degrees(bad)).map(PlaySource::from);
        assert_eq!(code(tilted), FaultCode::BadAngle, "{bad}");
        let tilted = shaft.with_tilt(degrees(bad)).map(PlaySource::from);
        assert_eq!(code(tilted), FaultCode::BadAngle, "{bad}");
        let turned = sags(0.0, 0.0, 0.0).with_turn(Direction::X, degrees(0.0), degrees(bad));
        assert_eq!(code(turned.map(PlaySource::from)), FaultCode::BadAngle);
    }
    for bad in [0.0, -1.0, f64::NAN] {
        let held = shaft.over(mm(bad)).map(PlaySource::from);
        assert_eq!(code(held), FaultCode::NotPositive, "{bad}");
    }
    let nowhere = Axis {
        through: at(f64::NAN, 0.0, 0.0),
        direction: Direction::Z,
    };
    assert_eq!(
        BearingPlay::new(nowhere, mm(0.1)).unwrap_err().code,
        FaultCode::OutOfReach
    );
    let load = LoadDisplacement::toward(at(0.0, f64::NAN, 0.0));
    assert_eq!(load.unwrap_err().code, FaultCode::OutOfReach);
    // without its load, a part is where it is modeled
    let load = LoadDisplacement::between(at(0.1, 0.0, 0.0), at(0.2, 0.0, 0.0));
    assert_eq!(load.unwrap_err().code, FaultCode::OutOfRange);
    // the sign of a zero changes nothing
    assert_eq!(bearing(-0.0).unwrap(), bearing(0.0).unwrap());
}

#[test]
fn an_envelope_is_about_parts_that_are_there() {
    let both = two_blocks(0.4);
    let loose = |names: &[&str]| PlayEnvelope::new(names, radial(0.1));
    let code = |play: &[PlayEnvelope]| both.play_evidence(mm(0.1), &[], play).unwrap_err().code;
    assert_eq!(code(&[loose(&["lid"]).unwrap()]), FaultCode::UnknownPart);
    assert_eq!(code(&[]), FaultCode::BadCount);
    let twice = [
        loose(&["slide"]).unwrap(),
        loose(&["frame", "slide"]).unwrap(),
    ];
    assert_eq!(code(&twice), FaultCode::NameTaken);
    assert_eq!(loose(&[]).unwrap_err().code, FaultCode::BadCount);
    assert_eq!(
        loose(&["slide", "slide"]).unwrap_err().code,
        FaultCode::NameTaken
    );
    let none = PlayEnvelope::new("slide", Vec::new());
    assert_eq!(none.unwrap_err().code, FaultCode::BadCount);

    let play = [loose(&["slide"]).unwrap()];
    let pair = both.play_evidence(mm(0.1), &[["slide", "lid"]], &play);
    assert_eq!(pair.unwrap_err().code, FaultCode::UnknownPart);
    for bad in [-0.1, f64::NAN, 1e7] {
        let gap = both.play_evidence(mm(bad), &[], &play);
        assert_eq!(gap.unwrap_err().code, FaultCode::OutOfRange);
    }
    let motion = passes_a_post();
    let other = motion.clone().with_play("lid", radial(0.1));
    assert_eq!(other.unwrap_err().code, FaultCode::UnknownPart);
    // a bearing in a slider that goes along with a post that stays is in two places
    let both = motion.clone().with_play(["slider", "post"], radial(0.1));
    assert_eq!(both.unwrap_err().code, FaultCode::Torn);
    let world = radial(0.1).in_frame(PlayFrame::World);
    let both = motion.with_play(["slider", "post"], world).unwrap();
    assert_eq!(
        both.evidence(mm(0.4)).unwrap().verdict(),
        Verdict::Holds(Basis::Proof)
    );
}

#[test]
fn play_does_not_part_what_holds_together() {
    let knob = block([4.0; 3], [0.0, -4.0, 0.0]);
    let goes = [Pushed::along(Direction::X)];
    let motion = passes_a_post()
        .with_moving("knob", &knob, &goes)
        .and_then(|m| m.with_joined("slider", "knob"))
        .unwrap();
    let torn = motion.clone().with_play("slider", radial(0.1));
    assert_eq!(torn.unwrap_err().code, FaultCode::Torn);
    let whole = motion.with_play(["slider", "knob"], radial(0.1)).unwrap();
    whole.check(mm(0.3)).unwrap();
}

#[test]
fn a_check_that_runs_out_of_time_never_holds() {
    let both = shaft_in_plate();
    let loose = [PlayEnvelope::new("shaft", radial(0.1)).unwrap()];
    let motion = passes_a_post().with_play("slider", radial(0.1)).unwrap();
    let spent = Budget::new().time(Duration::ZERO);
    let still = spent.run(|| both.check_clearance_with_play(mm(0.2), &[], &loose));
    assert_eq!(still.unwrap_err().code, FaultCode::OverBudget);
    let moving = spent.run(|| motion.check(mm(0.1)));
    assert_eq!(moving.unwrap_err().code, FaultCode::OverBudget);
    let evidence = spent.run(|| motion.evidence(mm(0.1)));
    assert_eq!(evidence.unwrap_err().code, FaultCode::OverBudget);
    // whatever time there is, what comes out is a proof or no word of one
    for micros in [50, 200, 1000, 5000, 20_000] {
        let short = Budget::new().time(Duration::from_micros(micros));
        match short.run(|| motion.evidence(mm(0.45))) {
            Ok(found) => assert_ne!(found.verdict(), Verdict::Holds(Basis::Proof)),
            Err(fault) => assert_eq!(fault.code, FaultCode::OverBudget),
        }
    }
}

fn part(name: &str, solid: &Solid) -> Part {
    Part::new(name, solid).unwrap()
}

fn answers(made: Design) -> Vec<Answer> {
    let report = match made.verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    let found = report.answers.into_iter();
    found
        .filter(|a| a.subject == Subject::PlayClearance)
        .collect()
}

#[test]
fn a_design_asks_for_clearance_with_play() {
    let (frame, slide) = blocks(0.4);
    let (frame, slide) = (part("frame", &frame), part("slide", &slide));
    let loose = |play| [PlayEnvelope::new(&slide, radial(play)).unwrap()];
    let ask = |gap, play: f64| {
        let parts = [&frame, &slide];
        Requirement::clearance_with_play(&parts, mm(gap), &[], &loose(play)).unwrap()
    };
    let design = |rules: Vec<Requirement>| {
        let parts = vec![frame.clone(), slide.clone()];
        Design::new(&Printer::unmeasured(), parts, vec![], rules)
    };
    let found = answers(design(vec![ask(0.2, 0.1)]).unwrap());
    let [a] = &found[..] else { panic!("{found:?}") };
    assert_eq!(a.id(), "play-clearance:frame+slide/loose:slide");
    assert_eq!(a.verdict, Verdict::Holds(Basis::Proof), "{a}");
    assert_eq!(a.limits, Some(Limits::AtLeast(mm(0.2).into())));
    assert!(matches!(a.evidence, Some(PlayEvidence::Proven { .. })));
    assert!(a.assumptions.iter().any(|t| t.contains("0.1mm of radial")));

    let found = answers(design(vec![ask(0.2, 0.3)]).unwrap());
    assert_eq!(
        found[0].verdict,
        Verdict::Fails(Basis::Sampled),
        "{}",
        found[0]
    );
    assert!(found[0].text.contains("slide shifted by"), "{}", found[0]);

    // asked twice for the same, and asked about a part that is not there
    let twice = design(vec![ask(0.2, 0.1), ask(0.1, 0.1)]);
    assert!(twice.is_err());
    let alone = Design::new(
        &Printer::unmeasured(),
        vec![frame.clone()],
        vec![],
        vec![ask(0.2, 0.1)],
    );
    assert_eq!(alone.unwrap_err().code, FaultCode::UnknownPart);

    // the digest is that of what was asked for
    let digest = |rules| design(rules).unwrap().digest();
    assert_eq!(digest(vec![ask(0.2, 0.1)]), digest(vec![ask(0.2, 0.1)]));
    assert_ne!(digest(vec![ask(0.2, 0.1)]), digest(vec![ask(0.2, 0.11)]));
    assert_ne!(digest(vec![ask(0.2, 0.1)]), digest(vec![ask(0.21, 0.1)]));
    assert_ne!(digest(vec![ask(0.2, 0.1)]), digest(vec![]));
}

#[test]
fn a_design_without_time_has_no_proof() {
    let (frame, slide) = blocks(0.4);
    let (frame, slide) = (part("frame", &frame), part("slide", &slide));
    let loose = [PlayEnvelope::new(&slide, radial(0.1)).unwrap()];
    let still = Requirement::clearance_with_play(&[&frame, &slide], mm(0.2), &[], &loose).unwrap();
    let moves = Motion::new(mm(0.0), mm(5.0))
        .and_then(|m| m.with_part(&frame, &[]))
        .and_then(|m| m.with_part(&slide, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.keeps_clear_with_play(mm(0.2), &loose))
        .unwrap();
    let made = Design::new(
        &Printer::unmeasured(),
        vec![frame, slide],
        vec![],
        vec![still, moves],
    )
    .unwrap();
    let mut found = Vec::new();
    let spent = Budget::new().time(Duration::ZERO).run(|| {
        found = answers(made.clone());
        Ok(())
    });
    assert_eq!(spent.unwrap_err().code, FaultCode::OverBudget);
    assert!(found.iter().all(|a| a.verdict == Verdict::NotClear));
    assert!(
        answers(made)
            .iter()
            .all(|a| a.verdict == Verdict::Holds(Basis::Proof))
    );
}

#[test]
fn a_design_asks_for_clearance_with_play_while_parts_move() {
    let slider = part("slider", &block([4.0; 3], [0.0; 3]));
    let post = part("post", &block([4.0; 3], [10.0, 4.5, 0.0]));
    let motion = Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| m.with_part(&slider, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&post, &[]))
        .unwrap();
    let play = |far: f64| {
        let shaft = ShaftClearance::radial_gap(Direction::X, mm(far)).unwrap();
        PlayEnvelope::new(&slider, shaft).unwrap()
    };
    let design = |far: f64| {
        let rule = motion.keeps_clear_with_play(mm(0.1), &[play(far)]).unwrap();
        assert_eq!(rule.part(), None);
        let parts = vec![slider.clone(), post.clone()];
        Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]).unwrap()
    };
    let found = answers(design(0.3));
    let [a] = &found[..] else { panic!("{found:?}") };
    assert_eq!(a.id(), "play-clearance:slider+post/moving/loose:slider");
    assert_eq!(a.verdict, Verdict::Holds(Basis::Proof), "{a}");
    assert!(a.text.starts_with("from 0mm to 20mm, proven:"), "{a}");

    let found = answers(design(0.6));
    assert_eq!(
        found[0].verdict,
        Verdict::Fails(Basis::Sampled),
        "{}",
        found[0]
    );
    assert!(
        found[0].text.contains("the drive is at 6mm"),
        "{}",
        found[0]
    );
    assert_ne!(design(0.3).digest(), design(0.6).digest());
}

#[test]
fn a_press_fit_of_the_design_goes_along() {
    let shaft = part("shaft", &block([4.0, 4.0, 20.0], [0.0; 3]));
    let hub = part("hub", &{
        let hole = block([4.0, 4.0, 30.0], [0.0; 3]);
        block([12.0, 12.0, 6.0], [0.0; 3]).cut(&hole).unwrap()
    });
    let wall = part("wall", &block([4.0, 20.0, 20.0], [8.5, 0.0, 0.0]));
    let ask = |names: &[&str]| {
        let loose = [PlayEnvelope::new(names, radial(0.1)).unwrap()];
        let rule =
            Requirement::clearance_with_play(&[&shaft, &hub, &wall], mm(0.3), &[], &loose).unwrap();
        Design::new(
            &Printer::unmeasured(),
            vec![shaft.clone(), hub.clone(), wall.clone()],
            vec![PartFit::press(&shaft, &hub).unwrap()],
            vec![rule],
        )
    };
    assert_eq!(ask(&["shaft"]).unwrap_err().code, FaultCode::Torn);
    let found = answers(ask(&["shaft", "hub"]).unwrap());
    assert_eq!(
        found[0].verdict,
        Verdict::Holds(Basis::Proof),
        "{}",
        found[0]
    );
    let told = &found[0].assumptions;
    assert!(told.iter().any(|t| t.contains("hold together")), "{told:?}");
}

#[test]
fn a_report_has_the_evidence_for_programs() {
    let (frame, slide) = blocks(0.4);
    let (frame, slide) = (part("frame", &frame), part("slide", &slide));
    let loose = [PlayEnvelope::new(&slide, radial(0.1)).unwrap()];
    let rule = Requirement::clearance_with_play(&[&frame, &slide], mm(0.2), &[], &loose).unwrap();
    let made = Design::new(
        &Printer::unmeasured(),
        vec![frame, slide],
        vec![],
        vec![rule],
    )
    .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let done = made.verify(&Exceptions::none()).unwrap();
    done.export(folder.path()).unwrap();
    let text = fs::read_to_string(folder.path().join("report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_str(&text).unwrap();
    let found: Vec<_> = report["answers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a.get("play_evidence").is_some())
        .collect();
    let [a] = &found[..] else { panic!("{found:?}") };
    assert_eq!(a["subject"], "play-clearance");
    assert_eq!(a["evidence"], "proof");
    let evidence = &a["play_evidence"];
    assert_eq!(evidence["kind"], "proven");
    assert_eq!(evidence["is_proven"], true);
    assert_eq!(evidence["nominal_min_gap_mm"], 0.4);
    assert_eq!(evidence["max_displacement_margin_mm"], 0.1);
    assert_eq!(evidence["proven_min_gap_mm"], 0.3);
    assert!(evidence.get("pose").is_none());
}

#[test]
fn a_press_fit_that_the_drive_tears_apart_fails_with_play_as_without() {
    let slider = part("slider", &block([4.0; 3], [0.0; 3]));
    let post = part("post", &block([4.0; 3], [10.0, 4.5, 0.0]));
    let motion = Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| m.with_part(&slider, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&post, &[]))
        .unwrap();
    let loose = [PlayEnvelope::new(&slider, radial(0.1)).unwrap()];
    let made = Design::new(
        &Printer::unmeasured(),
        vec![slider.clone(), post.clone()],
        vec![PartFit::press(&slider, &post).unwrap()],
        vec![
            motion.keeps_clear(mm(0.1)).unwrap(),
            motion.keeps_clear_with_play(mm(0.1), &loose).unwrap(),
        ],
    )
    .unwrap();
    let report = made.verify(&Exceptions::none()).unwrap_err().report;
    let of = |subject| {
        let found = report.answers.iter().find(|a| a.subject == subject);
        found.unwrap()
    };
    let (plain, played) = (of(Subject::Motion), of(Subject::PlayClearance));
    assert_eq!(plain.verdict, Verdict::Fails(Basis::Bounded), "{plain}");
    assert_eq!(played.verdict, Verdict::Fails(Basis::Bounded), "{played}");
    assert_eq!(played.text, plain.text);
    assert_eq!(
        played.id(),
        "play-clearance:slider+post/moving/loose:slider"
    );
    assert_eq!(played.limits, Some(Limits::AtLeast(mm(0.1).into())));
    // nothing looked at the play, so nothing says how sure that is
    assert_eq!(played.evidence, None);
    let told = &played.assumptions;
    assert!(
        told.iter().any(|t| t.contains("0.1mm of radial")),
        "{told:?}"
    );
}

#[test]
fn a_pair_that_may_touch_is_told_once() {
    let slider = part("slider", &block([4.0; 3], [0.0; 3]));
    let rail = part("rail", &block([40.0, 4.0, 4.0], [10.0, -4.0, 0.0]));
    let post = part("post", &block([4.0; 3], [10.0, 4.5, 0.0]));
    let motion = Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| m.with_part(&slider, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&rail, &[]))
        .and_then(|m| m.with_part(&post, &[]))
        .and_then(|m| m.with_touching("slider", "rail", mm(0.05)))
        .unwrap();
    let play = ShaftClearance::radial_gap(Direction::X, mm(0.1)).unwrap();
    let loose = [PlayEnvelope::new(&slider, play).unwrap()];
    let rule = motion.keeps_clear_with_play(mm(0.2), &loose).unwrap();
    let parts = vec![slider, rail, post];
    let found = answers(Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]).unwrap());
    assert_eq!(
        found[0].verdict,
        Verdict::Holds(Basis::Proof),
        "{}",
        found[0]
    );
    let touch: Vec<&String> = found[0]
        .assumptions
        .iter()
        .filter(|t| t.contains("slider and rail"))
        .collect();
    let [only] = touch[..] else {
        panic!("{touch:?}");
    };
    // both how deep they may be and that play has no part in it
    assert!(
        only.contains("0.05mm deep") && only.contains("where they are modeled"),
        "{only}"
    );
}

#[test]
fn what_is_left_of_a_gap_is_never_less_than_nothing() {
    let loose = [PlayEnvelope::new("slide", radial(0.1)).unwrap()];
    let found = two_blocks(0.099_999_5)
        .play_evidence(mm(0.0), &[], &loose)
        .unwrap();
    assert!(matches!(found, PlayEvidence::Proven { .. }), "{found}");
    assert_eq!(found.gap(), Some(mm(0.0)));
    assert!(!found.to_string().contains('-'), "{found}");
}

#[test]
fn a_play_of_next_to_nothing_is_like_none() {
    let both = shaft_in_plate();
    let speck = [PlayEnvelope::new("shaft", radial(5e-10)).unwrap()];
    for gap in [0.33, 0.34, 0.35, 0.36] {
        let plain = both.check_clearance(mm(gap), &[]).is_ok();
        let found = both.play_evidence(mm(gap), &[], &speck).unwrap();
        assert_eq!(
            found.verdict() == Verdict::Holds(Basis::Proof),
            plain,
            "{found}"
        );
    }

    // parts that move alike do not touch at a distance at which others would
    let (one, other) = blocks(5e-5);
    let goes = [Pushed::along(Direction::Y)];
    let alike = Motion::new(mm(0.0), mm(5.0))
        .and_then(|m| m.with_moving("one", &one, &goes))
        .and_then(|m| m.with_moving("other", &other, &goes))
        .unwrap();
    for play in [0.0, 5e-10] {
        let found = alike.clone().with_play("one", radial(play)).unwrap();
        let found = found.evidence(mm(0.0)).unwrap();
        assert_eq!(found.verdict(), Verdict::Holds(Basis::Proof), "{found}");
    }
}

#[test]
fn half_a_turn_of_several_loads_is_told_as_one() {
    let arm = block([10.0, 2.0, 2.0], [6.0, 0.0, 0.0]);
    let wall = block([2.0; 3], [-10.0, 0.0, 0.0]);
    let both = together(&[("arm", &arm), ("wall", &wall)]);
    let turns = sags(0.0, 0.0, 0.0)
        .with_turn(Direction::Z, degrees(0.0), degrees(60.0))
        .unwrap();
    let loose = [PlayEnvelope::new("arm", vec![turns.into(); 3]).unwrap()];
    let found = both.play_evidence(mm(0.1), &[], &loose).unwrap();
    let PlayEvidence::Collides {
        off_center_pose, ..
    } = &found
    else {
        panic!("{found}");
    };
    let off = &off_center_pose.parts[0];
    assert!((off.turn.in_degrees() - 180.0).abs() < 1e-6, "{found}");
    let axis = off.turn_axis.unwrap();
    assert!((axis.z().abs() - 1.0).abs() < 1e-9, "{axis}");
    assert!(near(off.shift.x, -12.0, 1e-6), "{off}");
}

#[test]
fn the_sign_of_a_zero_is_no_other_wish() {
    let (frame, slide) = blocks(0.4);
    let (frame, slide) = (part("frame", &frame), part("slide", &slide));
    let motion = Motion::new(mm(0.0), mm(5.0))
        .and_then(|m| m.with_part(&frame, &[]))
        .and_then(|m| m.with_part(&slide, &[Pushed::along(Direction::X)]))
        .unwrap();
    let digests = |zero: f64| {
        let axis = Axis {
            through: at(zero, zero, zero),
            direction: Direction::Z,
        };
        let sources: [PlaySource; 4] = [
            BearingPlay::new(axis, mm(0.1)).unwrap().into(),
            ShaftClearance::radial_gap(axis, mm(0.1)).unwrap().into(),
            sags(0.1, zero, zero).into(),
            LoadDisplacement::between(at(-0.1, zero, zero), at(zero, 0.1, zero))
                .and_then(|l| l.with_turn(axis, degrees(zero), degrees(1.0)))
                .unwrap()
                .into(),
        ];
        let mut rules: Vec<Requirement> = Vec::new();
        for source in sources {
            let loose = [PlayEnvelope::new(&slide, source).unwrap()];
            let parts = [&frame, &slide];
            rules.push(Requirement::clearance_with_play(&parts, mm(0.1), &[], &loose).unwrap());
        }
        let loose = [PlayEnvelope::new(&slide, radial(0.1)).unwrap()];
        let parts = [&frame, &slide];
        rules.push(Requirement::clearance_with_play(&parts, mm(zero), &[], &loose).unwrap());
        rules.push(motion.keeps_clear_with_play(mm(zero), &loose).unwrap());
        rules.into_iter().map(|rule| {
            let parts = vec![frame.clone(), slide.clone()];
            let made = Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]);
            made.unwrap().digest()
        })
    };
    for (k, (minus, plus)) in digests(-0.0).zip(digests(0.0)).enumerate() {
        assert_eq!(minus, plus, "rule {k}");
    }
}

#[test]
fn a_bound_that_is_out_of_reach_leaves_the_poses() {
    // each is 650 m from the middle, and a load can bring both there
    let gap = 1.3e6 + 0.0005;
    let far = gap / 2.0 + 5.0;
    let (left, right) = (
        block([10.0; 3], [-far, 0.0, 0.0]),
        block([10.0; 3], [far, 0.0, 0.0]),
    );
    let motion = Motion::new(mm(0.0), mm(1.0))
        .and_then(|m| m.with_moving("left", &left, &[Pushed::along(Direction::Y)]))
        .and_then(|m| m.with_still("right", &right))
        .and_then(|m| m.with_play("left", sags(6.5e5, 0.0, 0.0)))
        .and_then(|m| m.with_play("right", sags(-6.5e5, 0.0, 0.0)))
        .unwrap();
    let found = motion.evidence(mm(0.0)).unwrap();
    let PlayEvidence::Sampled {
        worst_sampled_gap, ..
    } = found
    else {
        panic!("{found}");
    };
    assert!(near(worst_sampled_gap, 0.0005, 1e-6), "{found}");
}
