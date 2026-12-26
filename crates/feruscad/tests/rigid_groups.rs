//! Parts that are bound together: they move, mate, slide and get checked as one

use feruscad::{
    Assembly, Axis, Design, Direction, Exceptions, Fault, FaultCode, Follow, Length, Mate, Motion,
    Move, Part, PartPlay, Plane, Point3, Printer, Pushed, Reach, Requirement, Result, RigidGroup,
    Seat, Solid, Subject, Verdict, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A box between two corners
fn span(low: [f64; 3], high: [f64; 3]) -> Solid {
    let size = |i: usize| mm(high[i] - low[i]);
    let middle = |i: usize| (low[i] + high[i]) / 2.0;
    Solid::block(
        size(0),
        size(1),
        size(2),
        at(middle(0), middle(1), middle(2)),
    )
    .unwrap()
}

fn part(name: &str, solid: &Solid) -> Part {
    Part::new(name, solid).unwrap()
}

#[track_caller]
fn fault<T>(made: Result<T>, code: FaultCode, subject: &str) -> Fault {
    let fault = made.err().expect("a fault");
    assert_eq!((fault.code, &*fault.subject), (code, subject), "{fault}");
    fault
}

/// A bracket of 20 x 20 x 4 mm with a pin that stands on it, and a nested group of a clamp and its
/// screw, which lies askew
fn bracket() -> RigidGroup {
    let base = part("bracket", &span([-10.0, -10.0, 0.0], [10.0, 10.0, 4.0]));
    let pin = Solid::cylinder(mm(2.0), mm(8.0), Point3::ORIGIN).unwrap();
    let pin = part("pin", &pin).with_place(at(6.0, 0.0, 4.0)).unwrap();
    let clamp = part("clamp", &span([-3.0, -3.0, 0.0], [3.0, 3.0, 2.0]));
    let screw = Solid::cylinder(mm(1.0), mm(5.0), Point3::ORIGIN).unwrap();
    let screw = part("screw", &screw).with_place(at(0.0, 0.0, 2.0)).unwrap();
    let askew = Move::turn(degrees(33.0), Direction::Z).then(at(-5.0, 1.0, 4.0));
    let clamped = RigidGroup::new("clamped")
        .and_then(|g| g.with_parts([&clamp, &screw]))
        .and_then(|g| g.with_place(askew))
        .unwrap();
    RigidGroup::new("carrier")
        .and_then(|g| g.with_part(&base))
        .and_then(|g| g.with_part(&pin))
        .and_then(|g| g.with_group(&clamped))
        .unwrap()
}

const MEMBERS: [&str; 4] = ["bracket", "pin", "clamp", "screw"];

/// Where four marks of each part are in the finished object: its origin and a point along each axis
fn marks(place_of: impl Fn(&str) -> Move) -> Vec<Point3> {
    let own = [
        at(0.0, 0.0, 0.0),
        at(10.0, 0.0, 0.0),
        at(0.0, 10.0, 0.0),
        at(0.0, 0.0, 10.0),
    ];
    MEMBERS
        .iter()
        .flat_map(|name| {
            let place = place_of(name);
            own.map(|mark| {
                let plane = Plane::facing(mark, Direction::Z).unwrap();
                plane.moved(place).unwrap().origin()
            })
        })
        .collect()
}

/// The most that any distance between two marks of the parts has changed. All distances together give
/// all angles too
fn drift(before: &[Point3], after: &[Point3]) -> Length {
    let mut most = mm(0.0);
    for (i, _) in before.iter().enumerate() {
        for j in 0..i {
            let far = before[i].distance_to(before[j]);
            let off = (after[i].distance_to(after[j]) - far).abs();
            most = most.max(off);
        }
    }
    most
}

#[test]
fn a_group_keeps_its_parts_together_however_it_goes() {
    let start = bracket();
    let before = marks(|name| start.place_of(name).unwrap());
    let slanted = Axis {
        through: at(3.0, -7.0, 2.0),
        direction: Direction::toward(at(1.0, 2.0, -1.0)).unwrap(),
    };
    let mut now = start.clone();
    for i in 0..60 {
        let by = Move::turn(degrees(17.0), slanted).then(at(0.3, -0.2, f64::from(i) * 0.01));
        now = now.moved(by).unwrap();
        let after = marks(|name| now.place_of(name).unwrap());
        assert!(drift(&before, &after) < mm(1e-12), "after {i}");
    }
    // it did move
    let away = now
        .place_of("pin")
        .map(|p| marks(|_| p)[0])
        .unwrap()
        .distance_to(before[4]);
    assert!(away > mm(1.0), "{away}");

    // a known move, and the same place from the parts themselves
    let turned = start
        .moved(Move::turn(degrees(90.0), Direction::Z))
        .and_then(|g| g.moved(at(100.0, 0.0, 0.0)))
        .unwrap();
    let parts = turned.parts().unwrap();
    let names: Vec<&str> = parts.iter().map(|p| p.name().as_str()).collect();
    assert_eq!(
        (names, turned.member_names()),
        (MEMBERS.to_vec(), MEMBERS.to_vec())
    );
    let pin = parts[1].bodies()[0]
        .solid()
        .moved(turned.place_of("pin").unwrap())
        .unwrap();
    let low = pin.bounds().low();
    assert!(low.distance_to(at(98.0, 4.0, 4.0)) < mm(0.01), "{low}");
    // `with_place` starts anew, and `moved` goes on
    let back = turned.with_place(Move::NONE).unwrap();
    assert_eq!(back.place_of("screw"), start.place_of("screw"));
    // the assembly has every part at the same place, to the last bit
    let tree = turned_tree(&start);
    for name in MEMBERS {
        assert_eq!(tree.place_of(name), start.place_of(name), "{name}");
    }
}

fn turned_tree(group: &RigidGroup) -> Assembly {
    let all = Assembly::group("all").unwrap();
    all.with_rigid_group(group).unwrap()
}

#[test]
fn a_group_refuses_names_and_places_that_make_no_sense() {
    let start = bracket();
    let again = part("screw", &span([0.0; 3], [1.0; 3]));
    let taken = start.clone().with_part(&again);
    let told = fault(taken, FaultCode::NameTaken, "part screw");
    assert!(told.reason.contains("carrier"), "{told}");
    // the name of a group inside, and its own one
    for name in ["clamped", "carrier"] {
        let same = part(name, &span([0.0; 3], [1.0; 3]));
        let subject = format!("part {name}");
        fault(
            start.clone().with_part(&same),
            FaultCode::NameTaken,
            &subject,
        );
    }
    let other = RigidGroup::new("other").unwrap().with_part(&again).unwrap();
    fault(
        start.clone().with_group(&other),
        FaultCode::NameTaken,
        "part screw",
    );
    fault(
        RigidGroup::new("Big One"),
        FaultCode::BadName,
        "\"Big One\"",
    );
    fault(RigidGroup::new(""), FaultCode::BadName, "\"\"");

    let empty = RigidGroup::new("empty").unwrap();
    let nothing = "rigid group empty";
    fault(empty.parts(), FaultCode::BadCount, nothing);
    fault(empty.to_assembly(), FaultCode::BadCount, nothing);
    fault(
        start.clone().with_group(&empty),
        FaultCode::BadCount,
        nothing,
    );
    let slide = Motion::new(mm(0.0), mm(1.0)).unwrap();
    fault(slide.with_fixed_group(&empty), FaultCode::BadCount, nothing);
    let asked = PartPlay::group_along(&empty, Direction::X, Reach::Free);
    fault(asked, FaultCode::BadCount, nothing);

    let mirrored = Move::mirror(Plane::facing(Point3::ORIGIN, Direction::X).unwrap());
    fault(start.moved(mirrored), FaultCode::BadPlace, "carrier");
    let larger = Move::stretch(1.1, 1.1, 1.1, Point3::ORIGIN);
    fault(start.moved(larger), FaultCode::BadPlace, "carrier");
    let known = fault(start.place_of("nut"), FaultCode::UnknownPart, "part nut");
    assert_eq!(
        known.hints,
        ["the names are carrier, bracket, pin, clamped, clamp, screw"]
    );
    // nothing gets into it behind its back
    let closed = start.to_assembly().unwrap();
    let nut = Assembly::of(&part("nut", &span([0.0; 3], [1.0; 3]))).unwrap();
    fault(
        closed.with(nut),
        FaultCode::BadOptions,
        "rigid group carrier",
    );
}

/// The carrier beside a rail that stays
fn on_rail() -> Assembly {
    let rail = part("rail", &span([-50.0, -5.0, -20.0], [50.0, 5.0, -10.0]));
    let all = Assembly::group("all").unwrap();
    let all = all.with(Assembly::of(&rail).unwrap()).unwrap();
    all.with_rigid_group(&bracket()).unwrap()
}

#[test]
fn a_mate_of_one_part_takes_its_group_along() {
    let tree = on_rail();
    let before = marks(|name| tree.place_of(name).unwrap());
    let side = Seat::axis(
        "rail",
        Axis {
            through: at(30.0, 0.0, -10.0),
            direction: Direction::Y,
        },
    );
    // by a part in the nested group, by another part and by the group itself
    for moves in ["screw", "pin", "carrier"] {
        let own = Seat::axis(moves, Direction::Z);
        let mates = [Mate::concentric(&side, &own).unwrap()];
        let mated = tree.mated(&["rail"], &mates).unwrap();
        let after = mated.assembly();
        let places = marks(|name| after.place_of(name).unwrap());
        assert!(drift(&before, &places) < mm(1e-12), "{moves}");
        // the axis of the part is where the mate wants it
        let there = after.place_of(moves).unwrap();
        let foot = Plane::facing(Point3::ORIGIN, Direction::Z).unwrap();
        let foot = foot.moved(there).unwrap();
        assert!(foot.origin().distance_to(at(30.0, 0.0, -10.0)) < mm(1e-6));
        assert!(foot.normal().angle_to(Direction::Y) < degrees(1e-6));
        // a turn around the axis and a slide along it are left, for all of them alike
        for name in MEMBERS {
            assert_eq!(mated.freedom_of(name).unwrap(), 2, "{moves} {name}");
        }
        // the group comes out where the mates put it
        let group = after.rigid_group("carrier").unwrap();
        for name in MEMBERS {
            assert_eq!(group.place_of(name), after.place_of(name), "{name}");
        }
        let inner = after.rigid_group("clamped").unwrap();
        assert_eq!(inner.place_of("screw"), after.place_of("screw"));
    }
    fault(
        tree.rigid_group("rail"),
        FaultCode::UnknownPart,
        "rigid group rail",
    );
    fault(tree.rigid_group("nut"), FaultCode::UnknownPart, "part nut");
}

#[test]
fn mates_that_would_tear_a_group_are_refused() {
    let tree = on_rail();
    let top = Seat::plane(
        "rail",
        Plane::facing(at(0.0, 0.0, -10.0), Direction::Z).unwrap(),
    );
    let foot = |of: &str| Seat::plane(of, Plane::facing(Point3::ORIGIN, Direction::Z).unwrap());
    let lift = |of: &str, far: f64| Mate::distance(&top, &foot(of), mm(far)).unwrap();
    // the pin stands 4 mm above the foot of the bracket, and 5 mm are asked for
    let torn = fault(
        tree.mated(&["rail"], &[lift("bracket", 1.0), lift("pin", 6.0)]),
        FaultCode::Torn,
        "bracket, pin",
    );
    assert!(torn.reason.contains("rigid group carrier"), "{torn}");
    let agreed = [lift("bracket", 1.0), lift("pin", 5.0)];
    assert!(tree.mated(&["rail"], &agreed).is_ok());
    // a mate between two of its parts
    let inner = Mate::distance(&foot("bracket"), &foot("screw"), mm(3.0)).unwrap();
    let torn = tree.mated(&["rail"], &[lift("bracket", 1.0), inner]);
    fault(torn, FaultCode::Torn, "bracket, screw");
    // to hold one part holds the group
    let held = tree.mated(&["rail", "bracket"], &[lift("pin", 30.0)]);
    fault(held, FaultCode::Torn, "bracket, pin");
    // one part that is pulled two ways is a plain conflict
    let twice = tree.mated(&["rail"], &[lift("pin", 1.0), lift("pin", 2.0)]);
    fault(twice, FaultCode::Conflict, "rail, pin");
}

#[test]
fn a_clearance_lets_a_group_touch_itself_and_nothing_else() {
    let tree = on_rail();
    // the pin stands on the bracket, and the rail is 10 mm below
    tree.check_clearance(mm(9.0), &[]).unwrap();
    tree.check_inter_group_clearance(mm(9.0), &[]).unwrap();
    for near in [
        tree.check_clearance(mm(11.0), &[]),
        tree.check_inter_group_clearance(mm(11.0), &[]),
    ] {
        fault(near, FaultCode::TooClose, "rail, bracket");
    }
    // the group itself can ask for more
    let group = bracket();
    let inside = [["bracket", "pin"], ["bracket", "clamp"], ["clamp", "screw"]];
    group.check_clearance(mm(0.2), &inside).unwrap();
    let near = group.check_clearance(mm(0.2), &inside[..2]);
    fault(near, FaultCode::TooClose, "clamp, screw");

    // a bolt that is pressed into its plate overlaps it, which only the check between groups leaves out
    let plate = part("plate", &span([0.0; 3], [10.0, 10.0, 3.0]));
    let bolt = part("bolt", &span([4.0, 4.0, 2.9], [6.0, 6.0, 9.0]));
    let pressed = RigidGroup::new("pressed")
        .and_then(|g| g.with_parts([&plate, &bolt]))
        .unwrap();
    let tree = turned_tree(&pressed);
    let deep = tree.check_clearance(mm(0.1), &[]);
    fault(deep, FaultCode::Overlap, "plate, bolt");
    tree.check_inter_group_clearance(mm(0.1), &[]).unwrap();
}

/// A carriage of 10 x 10 x 10 mm with a pin that sticks out 5 mm at its top, on x from 0 to 10
fn carriage() -> RigidGroup {
    let body = part("carriage", &span([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]));
    let pin = Solid::cylinder(mm(1.0), mm(5.0), Point3::ORIGIN).unwrap();
    let pin = part("pin", &pin).with_place(at(5.0, 5.0, 10.0)).unwrap();
    RigidGroup::new("slider")
        .and_then(|g| g.with_parts([&body, &pin]))
        .unwrap()
}

/// A floor under the way of the carriage and a roof over it at a height, with a lip at x = 40 that
/// hangs down to another one
fn housing(roof: f64, lip: f64) -> Part {
    let floor = span([-5.0, -5.0, -3.0], [70.0, 15.0, -0.5]);
    let back = span([-5.0, 14.0, -3.0], [70.0, 16.0, roof + 2.0]);
    let top = span([-5.0, -5.0, roof], [70.0, 15.0, roof + 2.0]);
    let edge = span([40.0, -5.0, lip], [42.0, 15.0, roof + 1.0]);
    let whole = Solid::join_all(&[floor, back, top, edge]).unwrap();
    part("housing", &whole)
}

#[test]
fn a_sliding_group_is_checked_with_every_part_of_it() {
    let slide = |lip: f64| {
        Motion::new(mm(0.0), mm(50.0))
            .and_then(|m| m.with_group(&carriage(), &[Pushed::along(Direction::X)]))
            .and_then(|m| m.with_part(&housing(20.0, lip), &[]))
            .unwrap()
    };
    // the pin touches the carriage all the way, and both pass 0.5 mm above the floor
    let clear = slide(16.0);
    clear.check(mm(0.45)).unwrap();
    assert_eq!(clear.collisions().unwrap(), vec![]);
    let near = clear.closest().unwrap().unwrap();
    assert!((near.gap - mm(0.5)).abs() < mm(0.02), "{near:?}");
    // the lip ends 2 mm above the carriage and 3 mm below the tip of the pin
    let clipped = slide(12.0);
    fault(clipped.check(mm(0.1)), FaultCode::Collides, "pin, housing");
    let met = clipped.collisions().unwrap();
    assert_eq!(met.len(), 1);
    assert_eq!((&*met[0].first, &*met[0].second), ("pin", "housing"));
    // the front of the pin starts at x = 6
    assert!((met[0].at - mm(34.0)).abs() < mm(0.02), "{:?}", met[0]);
    let place = met[0].place;
    assert!(
        place.z >= mm(12.0) - mm(0.01) && place.z <= mm(15.01),
        "{place}"
    );
    // the carriage alone passes, so it is the pin that is found
    let alone = Motion::new(mm(0.0), mm(50.0))
        .and_then(|m| m.with_part(&carriage().parts()?[0], &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&housing(20.0, 12.0), &[]))
        .unwrap();
    alone.check(mm(0.45)).unwrap();
}

#[test]
fn a_turning_group_meets_what_only_its_pin_reaches() {
    // an arm along x with a pin at its end, and a post beside the circle of the arm
    let arm = part("arm", &span([-2.0, -2.0, 0.0], [20.0, 2.0, 4.0]));
    let pin = Solid::cylinder(mm(1.0), mm(6.0), at(18.0, 0.0, 4.0)).unwrap();
    let lever = RigidGroup::new("lever")
        .and_then(|g| g.with_parts([&arm, &part("pin", &pin)]))
        .unwrap();
    let turn = |post: &Part| {
        Motion::new(degrees(0.0), degrees(180.0))
            .and_then(|m| m.with_group(&lever, &[Follow::around(Direction::Z)]))
            .and_then(|m| m.with_fixed_group(&RigidGroup::new("fixed")?.with_part(post)?))
            .unwrap()
    };
    let high = part("post", &span([-1.0, 17.0, 5.0], [1.0, 19.0, 12.0]));
    let met = turn(&high).collisions().unwrap();
    assert_eq!(met.len(), 1);
    assert_eq!((&*met[0].first, &*met[0].second), ("pin", "post"));
    assert!(
        met[0].at > degrees(80.0) && met[0].at < degrees(90.0),
        "{:?}",
        met[0]
    );
    let above = part("post", &span([-1.0, 17.0, 10.5], [1.0, 19.0, 12.0]));
    turn(&above).check(mm(0.4)).unwrap();
}

#[test]
fn two_groups_that_move_do_not_excuse_each_other() {
    let sled = |name: &str, tip: &str, x: f64| {
        let low = part(name, &span([x, 0.0, 0.0], [x + 5.0, 5.0, 5.0]));
        let top = part(tip, &span([x, 0.0, 5.0], [x + 5.0, 5.0, 8.0]));
        RigidGroup::new(&format!("{name}-group"))
            .and_then(|g| g.with_parts([&low, &top]))
            .unwrap()
    };
    let (left, right) = (
        sled("left", "left-tip", 0.0),
        sled("right", "right-tip", 30.0),
    );
    let push = |ratio: f64| Pushed::Slide {
        along: Direction::X,
        ratio,
    };
    let meet = |far: f64| {
        Motion::new(mm(0.0), mm(far))
            .and_then(|m| m.with_group(&left, &[push(1.0)]))
            .and_then(|m| m.with_group(&right, &[push(-1.0)]))
            .unwrap()
    };
    meet(10.0).check(mm(4.9)).unwrap();
    // each of the four pairs across the two groups meets where 25 mm are used up from both sides
    let met = meet(15.0).collisions().unwrap();
    assert_eq!(met.len(), 4);
    assert!(
        met.iter().all(|a| (a.at - mm(12.5)).abs() < mm(0.01)),
        "{met:?}"
    );
}

#[test]
fn an_assembly_moves_its_groups_as_a_whole() {
    let tree = |lip: f64| {
        let all = Assembly::group("all").unwrap();
        let all = all.with_rigid_group(&carriage()).unwrap();
        all.with(Assembly::of(&housing(20.0, lip)).unwrap())
            .unwrap()
    };
    let push = [Pushed::along(Direction::X)];
    // by its own name, or by that of any part in it
    for name in ["slider", "carriage", "pin"] {
        let slide = |lip: f64| {
            let motion = Motion::new(mm(0.0), mm(50.0)).unwrap();
            motion.with_assembly(&tree(lip), &[(name, &push)]).unwrap()
        };
        slide(16.0).check(mm(0.45)).unwrap();
        let met = slide(12.0).check(mm(0.1));
        fault(met, FaultCode::Collides, "pin, housing");
    }
    // two parts of it cannot go two ways
    let back = [Pushed::along(-Direction::X)];
    let motion = Motion::new(mm(0.0), mm(5.0)).unwrap();
    let torn = motion.with_assembly(&tree(16.0), &[("carriage", &push), ("pin", &back)]);
    fault(torn, FaultCode::Torn, "carriage, pin");
}

#[test]
fn a_group_goes_until_any_part_of_it_is_stopped() {
    let slider = carriage();
    // an end at x = 60 stops the carriage, and the lip the pin before that
    let end = part("end", &span([60.0, 0.0, 0.0], [62.0, 10.0, 10.0]));
    let play = |lip: f64| {
        slider
            .play_along(&[&housing(20.0, lip), &end], Direction::X)
            .unwrap()
    };
    let far = play(16.0);
    let stop = far.stop.unwrap();
    assert_eq!((&*stop.member, &*stop.part), ("carriage", "end"));
    assert!((far.travel - mm(50.0)).abs() < mm(0.01), "{}", far.travel);
    let near = play(12.0);
    let stop = near.stop.unwrap();
    assert_eq!((&*stop.member, &*stop.part), ("pin", "housing"));
    assert!((near.travel - mm(34.0)).abs() < mm(0.05), "{}", near.travel);
    assert!((stop.place.x - mm(40.0)).abs() < mm(0.1), "{}", stop.place);
    // nothing is above, so it comes free once the lower end of the carriage has passed the end
    let up = slider.play_along(&[&end], Direction::Z).unwrap();
    assert_eq!((up.travel, up.stop), (mm(10.0), None));
    let around = slider.play_around(&[&end], Direction::Z).unwrap();
    assert_eq!((around.travel, around.stop), (degrees(360.0), None));
    assert_eq!(slider.play_along(&[], Direction::Z).unwrap().stop, None);
    let own = &slider.parts().unwrap()[1];
    let twice = slider.play_along(&[own], Direction::X);
    fault(twice, FaultCode::NameTaken, "part pin");
}

fn design(parts: Vec<Part>, rules: Vec<Requirement>) -> Design {
    Design::new(&Printer::unmeasured(), parts, vec![], rules).unwrap()
}

#[test]
fn a_design_asks_how_far_a_group_goes() {
    let slider = carriage();
    let mut parts = slider.parts().unwrap();
    parts.push(housing(20.0, 12.0));
    let motion = Motion::new(mm(0.0), mm(30.0))
        .and_then(|m| m.with_group(&slider, &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&parts[2], &[]))
        .unwrap();
    let rules = vec![
        PartPlay::group_along(&slider, Direction::X, Reach::AtMost(mm(35.0)))
            .unwrap()
            .into(),
        PartPlay::along(&parts[2], -Direction::X, Reach::AtMost(mm(35.0)))
            .and_then(|p| p.without_group(&slider))
            .unwrap()
            .into(),
        motion.keeps_clear(mm(0.4)).unwrap(),
    ];
    let whole = design(parts.clone(), rules)
        .with_rigid_group(&slider)
        .unwrap();
    let report = match whole.verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    let found = |subject: Subject| -> Vec<_> {
        let own = report.answers.iter().filter(|a| a.subject == subject);
        own.collect()
    };
    let plays = found(Subject::Play);
    assert_eq!(plays[0].id(), "play:carriage+pin/+x/at-most");
    assert!(matches!(plays[0].verdict, Verdict::Holds(_)));
    assert!(
        plays[0].text.contains("until pin meets housing"),
        "{}",
        plays[0].text
    );
    assert!(matches!(plays[1].verdict, Verdict::Fails(_)));
    let moves = found(Subject::Motion);
    assert!(
        matches!(moves[0].verdict, Verdict::Holds(_)),
        "{}",
        moves[0].text
    );
    let told = "carriage and pin hold together, and are not compared";
    assert!(moves[0].assumptions.iter().any(|a| a == told));
}

#[test]
fn a_design_knows_its_groups_and_older_ones_keep_their_digest() {
    let slider = carriage();
    let parts = || {
        let mut parts = slider.parts().unwrap();
        parts.push(housing(20.0, 12.0));
        parts
    };
    let plain = design(parts(), vec![]);
    assert!(plain.rigid_groups().is_empty());
    let before = plain.digest();
    let bound = plain.clone().with_rigid_group(&slider).unwrap();
    assert_eq!(plain.digest(), before);
    assert_ne!(bound.digest(), before);
    let [only] = bound.rigid_groups() else {
        panic!("one group");
    };
    assert_eq!(only.member_names(), ["carriage", "pin"]);

    let other = RigidGroup::new("other").unwrap();
    let other = other.with_part(&slider.parts().unwrap()[1]).unwrap();
    fault(
        bound.with_rigid_group(&other),
        FaultCode::NameTaken,
        "part pin",
    );
    let away = slider.moved(at(1.0, 0.0, 0.0)).unwrap();
    let moved = plain.clone().with_rigid_group(&away);
    fault(moved, FaultCode::WrongSolid, "part carriage");
    let unknown = design(vec![housing(20.0, 12.0)], vec![]).with_rigid_group(&slider);
    fault(unknown, FaultCode::UnknownPart, "part carriage");
    let named = RigidGroup::new("housing").unwrap();
    let named = named.with_parts(&slider.parts().unwrap()).unwrap();
    let same = plain.with_rigid_group(&named);
    fault(same, FaultCode::NameTaken, "rigid group housing");
}

#[test]
fn a_design_refuses_a_requirement_that_tears_a_group() {
    let slider = carriage();
    let mut parts = slider.parts().unwrap();
    parts.push(housing(20.0, 12.0));
    // the pin alone would come out, and nothing pulls it out of the carriage
    let pin = PartPlay::along(&parts[1], Direction::X, Reach::AtMost(mm(40.0))).unwrap();
    let torn = design(parts.clone(), vec![pin.clone().into()]).with_rigid_group(&slider);
    fault(torn, FaultCode::Torn, "carriage, pin");
    let both = pin.with(&[&parts[0]]).unwrap();
    let whole = design(parts.clone(), vec![both.into()]);
    assert!(whole.with_rigid_group(&slider).is_ok());
    let motion = Motion::new(mm(0.0), mm(3.0))
        .and_then(|m| m.with_part(&parts[0], &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&parts[1], &[]))
        .and_then(|m| m.with_part(&parts[2], &[]))
        .unwrap();
    let rule = motion.keeps_clear(mm(0.0)).unwrap();
    let torn = design(parts, vec![rule]).with_rigid_group(&slider);
    fault(torn, FaultCode::Torn, "carriage, pin");
}

/// An assembly in a motion over 5 mm
fn moved(all: &Assembly, moving: &[(&str, &[Pushed])]) -> Result<Motion<Length>> {
    Motion::new(mm(0.0), mm(5.0))?.with_assembly(all, moving)
}

#[test]
fn a_group_in_an_assembly_goes_one_way_whoever_names_it() {
    let push: &[Pushed] = &[Pushed::along(Direction::X)];
    let back: &[Pushed] = &[Pushed::along(-Direction::X)];
    let slider = turned_tree(&carriage());
    let nested = turned_tree(&bracket());
    let only = RigidGroup::new("only")
        .and_then(|g| g.with_part(&part("block", &span([0.0; 3], [5.0; 3]))))
        .unwrap();
    let only = turned_tree(&only);
    // two groups, a group and a part, two parts, and a group of one part, each in every order
    for (tree, [first, second]) in [
        (&nested, ["carrier", "clamped"]),
        (&slider, ["slider", "pin"]),
        (&slider, ["slider", "carriage"]),
        (&slider, ["carriage", "pin"]),
        (&nested, ["carrier", "screw"]),
        (&nested, ["pin", "clamped"]),
        (&only, ["only", "block"]),
    ] {
        for other in [back, &[]] {
            for moving in [
                [(first, push), (second, other)],
                [(second, other), (first, push)],
                [(first, other), (second, push)],
                [(second, push), (first, other)],
            ] {
                let subject = format!("{first}, {second}");
                let torn = fault(moved(tree, &moving), FaultCode::Torn, &subject);
                assert!(torn.reason.contains("two ways"), "{torn}");
            }
        }
        // both may say the same, also in other words
        let half = Pushed::Slide {
            along: Direction::X,
            ratio: 0.5,
        };
        moved(tree, &[(first, push), (second, push)]).unwrap();
        moved(tree, &[(second, &[half, half]), (first, push)]).unwrap();
    }
    // one name with two ways is no better, and a loose part is as much one body as a group
    let rail = on_rail();
    for name in ["rail", "carrier"] {
        let twice = moved(&rail, &[(name, push), (name, back)]);
        fault(twice, FaultCode::Torn, name);
    }
    fault(
        moved(&rail, &[("carrier", push), ("nut", push)]),
        FaultCode::UnknownPart,
        "part nut",
    );
}

#[test]
fn the_nearest_way_counts_for_a_group_among_others() {
    // all of the machine goes along x, and the group in it stays or goes back
    let machine = |moving: &[(&str, &[Pushed])]| {
        let lid = part("lid", &span([20.0, 0.0, 0.0], [30.0, 10.0, 10.0]));
        let machine = Assembly::group("machine")
            .and_then(|m| m.with(Assembly::of(&lid)?))
            .and_then(|m| m.with_rigid_group(&carriage()))
            .unwrap();
        let wall = part("wall", &span([32.0, 0.0, 0.0], [34.0, 10.0, 10.0]));
        let all = Assembly::group("all")
            .and_then(|a| a.with(machine))
            .and_then(|a| a.with(Assembly::of(&wall)?))
            .unwrap();
        let met = moved(&all, moving).unwrap().collisions().unwrap();
        met.iter()
            .map(|a| (a.first.clone(), a.second.clone()))
            .collect::<Vec<_>>()
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    let push: &[Pushed] = &[Pushed::along(Direction::X)];
    let fast: &[Pushed] = &[Pushed::Slide {
        along: Direction::X,
        ratio: 3.0,
    }];
    assert_eq!(machine(&[("machine", push)]), [pair("lid", "wall")]);
    // by its name or that of a part in it, before or after the group around it
    for name in ["slider", "carriage", "pin"] {
        for moving in [
            [("machine", push), (name, fast)],
            [(name, fast), ("machine", push)],
        ] {
            let met = [pair("lid", "carriage"), pair("lid", "wall")];
            assert_eq!(machine(&moving), met, "{name}");
        }
    }
    assert_eq!(machine(&[("machine", push), ("lid", &[])]), []);
}

#[test]
fn a_design_refuses_a_motion_that_leaves_out_a_part_of_a_group() {
    let slider = carriage();
    let mut parts = slider.parts().unwrap();
    parts.push(housing(20.0, 12.0));
    let push = [Pushed::along(Direction::X)];
    let rules = |motion: &Motion<Length>| {
        [
            motion.keeps_clear(mm(0.1)).unwrap(),
            motion
                .stays_down(&["housing"], &[("standing", Direction::Z)], mm(0.5))
                .unwrap(),
            motion.skips_rest("a rail guides it").unwrap(),
        ]
    };
    // the carriage passes below the lip, and the pin that nobody added does not
    for (there, missing) in [(0, 1), (1, 0)] {
        let motion = Motion::new(mm(0.0), mm(50.0))
            .and_then(|m| m.with_part(&parts[there], &push))
            .and_then(|m| m.with_part(&parts[2], &[]))
            .unwrap();
        let names = [there, missing].map(|i| parts[i].name().as_str());
        for rule in rules(&motion) {
            let torn = design(parts.clone(), vec![rule]).with_rigid_group(&slider);
            let torn = fault(torn, FaultCode::Torn, &names.join(", "));
            assert!(torn.reason.contains("rigid group slider"), "{torn}");
        }
    }
    // a motion with none of them is about something else
    let lid = part("lid", &span([0.0, 0.0, 30.0], [10.0, 10.0, 32.0]));
    parts.push(lid);
    let motion = Motion::new(mm(0.0), mm(5.0))
        .and_then(|m| m.with_part(&parts[3], &push))
        .and_then(|m| m.with_part(&parts[2], &[]))
        .unwrap();
    for rule in rules(&motion) {
        let whole = design(parts.clone(), vec![rule]);
        assert!(whole.with_rigid_group(&slider).is_ok());
    }
}

fn answers(design: &Design, subject: Subject) -> Vec<feruscad::Answer> {
    let report = match design.clone().verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    let own = report.answers.into_iter().filter(|a| a.subject == subject);
    own.collect()
}

#[test]
fn a_design_has_the_parts_of_a_group_as_one_in_its_motions() {
    // a bolt hangs in its plate with nothing under it, 0.1 mm deep in it, and a table is below
    let plate = part("plate", &span([0.0, 0.0, 10.0], [20.0, 20.0, 13.0]));
    let bolt = part("bolt", &span([25.0, 5.0, 11.0], [30.0, 10.0, 20.0]));
    let arm = part("arm", &span([19.9, 5.0, 11.0], [25.1, 10.0, 13.0]));
    let table = part("table", &span([-5.0, -5.0, 0.0], [24.0, 25.0, 9.5]));
    let bound = RigidGroup::new("bound")
        .and_then(|g| g.with_parts([&plate, &bolt, &arm]))
        .unwrap();
    let parts = vec![plate, bolt, arm, table];
    // nobody joins them in the motion itself
    let push = [Pushed::along(Direction::Y)];
    let motion = parts[..3]
        .iter()
        .try_fold(Motion::new(mm(0.0), mm(2.0)).unwrap(), |m, own| {
            m.with_part(own, &push)
        })
        .and_then(|m| m.with_part(&parts[3], &[]))
        .unwrap();
    let up = [("standing", Direction::Z)];
    let rules = vec![
        motion.keeps_clear(mm(0.2)).unwrap(),
        motion.stays_down(&["table"], &up, mm(0.1)).unwrap(),
    ];
    let loose = design(parts.clone(), rules);
    let whole = loose.clone().with_rigid_group(&bound).unwrap();
    for subject in [Subject::Motion, Subject::Rest] {
        // the arm is in both others, and the bolt falls
        let [before] = &answers(&loose, subject)[..] else {
            panic!("one answer")
        };
        assert!(
            matches!(before.verdict, Verdict::Fails(_)),
            "{}",
            before.text
        );
        let [after] = &answers(&whole, subject)[..] else {
            panic!("one answer")
        };
        assert!(matches!(after.verdict, Verdict::Holds(_)), "{}", after.text);
        let told = "plate and bolt hold together, and are not compared";
        let said = &after.assumptions;
        assert!(said.iter().any(|a| a == told), "{said:?}");
    }

    // how deep two of them may be in each other is still looked at when the motion says it
    let shallow = motion.clone().with_touching("plate", "arm", mm(0.05));
    let rule = shallow.unwrap().keeps_clear(mm(0.2)).unwrap();
    let deep = design(parts.clone(), vec![rule]).with_rigid_group(&bound);
    let deep = answers(&deep.unwrap(), Subject::Motion);
    assert!(
        matches!(deep[0].verdict, Verdict::Fails(_)),
        "{}",
        deep[0].text
    );

    // to hold one of them holds all, and then nothing is left that could sink
    let held = motion.stays_down(&["table", "arm"], &up, mm(0.1)).unwrap();
    let held = design(parts, vec![held]).with_rigid_group(&bound);
    fault(held, FaultCode::BadCount, "motion");
}

#[test]
fn a_zero_has_no_sign_in_the_place_of_a_group() {
    // somebody who writes `-x` for an x of zero has a -0. This half of a handle is mirrored there, and its
    // corners at the mirror keep the sign only if every sum on their way does
    let none = at(-0.0, -0.0, -0.0);
    let mirror = Move::mirror(Plane::facing(none, Direction::X).unwrap());
    let half = span([-10.0; 3], [0.0; 3]).moved(mirror).unwrap();
    let half = part("half", &half).with_place(none).unwrap();
    let group = RigidGroup::new("handle")
        .and_then(|g| g.with_part(&half))
        .and_then(|g| g.with_place(none))
        .unwrap();
    // the parts of an assembly and those of a group take different sums to the same place
    for tree in [group.to_assembly().unwrap(), turned_tree(&group)] {
        let found = tree.rigid_group("handle").unwrap();
        for parts in [tree.parts().unwrap(), group.parts().unwrap()] {
            for own in [&group, &found] {
                let whole = design(parts.clone(), vec![]).with_rigid_group(own);
                let told = whole.err().map(|fault| fault.to_string());
                assert_eq!(told, None);
            }
        }
    }
}

#[test]
fn a_fault_says_whether_a_part_or_a_group_has_the_name() {
    let block = |name: &str| part(name, &span([0.0; 3], [1.0; 3]));
    let of = |name: &str, own: &str| RigidGroup::of(name, [&block(own)], []).unwrap();
    // the group that goes in has the name of a part, of a group and of the group itself
    let start = of("start", "first").with_group(&of("inner", "second"));
    let start = start.unwrap();
    for name in ["first", "inner", "start"] {
        let taken = start.clone().with_group(&of(name, "third"));
        fault(taken, FaultCode::NameTaken, &format!("rigid group {name}"));
    }
    let taken = start.with_group(&of("other", "second"));
    fault(taken, FaultCode::NameTaken, "part second");
    // two groups of a design with one name, and with one name inside of them
    let parts = || vec![block("first"), block("second")];
    let one = |name: &str| design(parts(), vec![]).with_rigid_group(&of(name, "first"));
    let same = one("pair").unwrap().with_rigid_group(&of("pair", "second"));
    fault(same, FaultCode::NameTaken, "rigid group pair");
    let around = RigidGroup::of("around", [], [&of("pair", "second")]).unwrap();
    let same = one("pair").unwrap().with_rigid_group(&around);
    fault(same, FaultCode::NameTaken, "rigid group pair");
    let same = one("one").unwrap().with_rigid_group(&of("other", "first"));
    fault(same, FaultCode::NameTaken, "part first");
}

#[test]
fn a_group_without_a_part_is_refused_whatever_it_is_asked() {
    let nothing = "rigid group empty";
    let made = RigidGroup::of("empty", [], []);
    fault(made, FaultCode::BadCount, nothing);
    let empty = RigidGroup::new("empty").unwrap();
    let away = at(1.0, 0.0, 0.0);
    fault(empty.moved(away), FaultCode::BadCount, nothing);
    fault(empty.place_of("empty"), FaultCode::BadCount, nothing);
    assert!(empty.member_names().is_empty());
    // it takes its place before its parts or after them, and that is the same
    let block = part("block", &span([0.0; 3], [1.0; 3]));
    let before = empty.with_place(away).and_then(|g| g.with_part(&block));
    let after = RigidGroup::of("empty", [&block], []).and_then(|g| g.with_place(away));
    let place = |made: Result<RigidGroup>| made.unwrap().place_of("block").unwrap();
    assert_eq!(place(before), place(after));
}

#[test]
fn a_torn_play_says_how_to_ask_for_the_whole_group() {
    let slider = carriage();
    let mut parts = slider.parts().unwrap();
    parts.push(housing(20.0, 12.0));
    let hint = |play: PartPlay| {
        let torn = design(parts.clone(), vec![play.into()]).with_rigid_group(&slider);
        let torn = fault(torn, FaultCode::Torn, "carriage, pin");
        torn.hints.join(" ")
    };
    let slide = |own: &Part| PartPlay::along(own, Direction::X, Reach::Free).unwrap();
    assert!(hint(slide(&parts[1])).contains("`PartPlay::group_along`"));
    let turn = PartPlay::around(&parts[0], Direction::Z, Reach::Free).unwrap();
    assert!(hint(turn).contains("`PartPlay::group_around`"));
    // the housing goes, and only the pin was taken out
    let out = slide(&parts[2]).without(&[&parts[1]]).unwrap();
    let said = hint(out);
    assert!(
        said.contains("`without_group`") && !said.contains("group_along"),
        "{said}"
    );
    // the pin goes, and the carriage was taken out
    let split = slide(&parts[1]).without(&[&parts[0]]).unwrap();
    assert!(hint(split).contains("`with_group`"));
}
