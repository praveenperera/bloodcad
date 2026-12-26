//! Motions that a design has to hold

use feruscad::{Basis, Evidence};

use std::fs;

use feruscad::{
    Answer, Axis, Body, Color, Design, Direction, Exceptions, FaultCode, Filament, Follow, Length,
    Limits, Motion, Move, Part, Point3, Printer, Pushed, Requirement, Solid, Subject, Verdict,
    degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], middle: Point3) -> Solid {
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, middle).unwrap()
}

/// A flap of 30 mm that turns up around y
fn flap() -> Part {
    let solid = block([30.0, 20.0, 2.0], at(15.0, 0.0, 0.0));
    Part::new("flap", &solid).unwrap()
}

/// It stands 3 mm behind the axis of the flap
fn wall() -> Part {
    let solid = block([2.0, 20.0, 20.0], at(-4.0, 0.0, 10.0));
    Part::new("wall", &solid).unwrap()
}

fn hinge() -> Follow {
    Follow::around(Axis {
        through: Point3::ORIGIN,
        direction: -Direction::Y,
    })
}

fn opens(to: f64) -> Motion<feruscad::Angle> {
    Motion::new(degrees(0.0), degrees(to))
        .and_then(|m| m.with_part(&flap(), &[hinge()]))
        .and_then(|m| m.with_part(&wall(), &[]))
        .unwrap()
}

fn design(parts: Vec<Part>, rules: Vec<Requirement>) -> feruscad::Result<Design> {
    Design::new(&Printer::unmeasured(), parts, vec![], rules)
}

/// The only answer about something that a design found, whether it passed or not
fn answer(made: Design, subject: Subject) -> Answer {
    let report = match made.verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    let mut found = report.answers.into_iter().filter(|a| a.subject == subject);
    let one = found.next().expect("an answer");
    assert_eq!(found.next(), None);
    one
}

#[test]
fn a_design_says_how_near_its_parts_come_while_they_move() {
    let lid = Part::new("lid", &block([10.0, 10.0, 2.0], at(100.0, 0.0, 0.0))).unwrap();
    let hand = block([5.0, 5.0, 5.0], at(0.0, 0.0, -30.0));
    let motion = opens(90.0).with_still("hand", &hand).unwrap();
    let rule = motion.keeps_clear(mm(0.5)).unwrap();
    assert_eq!(rule.part(), None);
    let made = design(vec![flap(), wall(), lid], vec![rule]).unwrap();
    let digest = made.digest();
    let done = made.verify(&Exceptions::none()).unwrap();
    let found = done.report().answers.iter();
    let a = found
        .clone()
        .find(|a| a.subject == Subject::Motion)
        .unwrap();
    assert_eq!(
        (a.id().as_str(), a.verdict),
        ("motion:flap+wall", Verdict::Holds(Basis::Bounded))
    );
    // its lower side is 1 mm from the axis, and the wall 3 mm
    assert_eq!(a.measured, Some(mm(2.0).into()));
    assert_eq!(a.limits, Some(Limits::AtLeast(mm(0.5).into())));
    let place = a.place.unwrap();
    assert!((place.x + mm(2.0)).abs() < mm(0.01), "{place:?}");
    for part in [
        "from 0deg to 90deg",
        "flap and wall come closest at 90deg",
        "In the motion and not in the design: hand",
        "Not looked at, as the motion has none: lid",
    ] {
        assert!(a.text.contains(part), "{part}: {}", a.text);
    }

    // the files say so too
    let folder = tempfile::TempDir::new().unwrap();
    done.export(folder.path()).unwrap();
    let report = fs::read_to_string(folder.path().join("report.json")).unwrap();
    assert!(report.contains("\"motion:flap+wall\"") && report.contains("come closest at 90deg"));
    assert!(report.contains(&digest.to_string()));
}

#[test]
fn a_motion_that_does_not_hold_keeps_a_design_from_its_files() {
    let made = |gap: f64| {
        let rule = opens(90.0).keeps_clear(mm(gap)).unwrap();
        design(vec![flap(), wall()], vec![rule]).unwrap()
    };
    let near = answer(made(2.5), Subject::Motion);
    assert_eq!(near.verdict, Verdict::Fails(Basis::Bounded));
    let found = near.measured.unwrap().value;
    assert!((2.0..2.01).contains(&found), "{found}");
    // nothing but its own name lets it pass
    let refused = made(2.5).verify(&Exceptions::none()).unwrap_err();
    assert_eq!(refused.report.open().count(), 1);
    let named = Exceptions::named(["motion:flap+wall"]);
    assert!(refused.design.verify(&named).is_ok());

    let rule = opens(170.0).keeps_clear(mm(0.0)).unwrap();
    let met = answer(
        design(vec![flap(), wall()], vec![rule]).unwrap(),
        Subject::Motion,
    );
    assert_eq!(
        (met.verdict, met.measured),
        (Verdict::Fails(Basis::Bounded), Some(mm(0.0).into()))
    );
    assert!(
        met.place.is_some() && met.text.contains("flap and wall meet"),
        "{met}"
    );
}

#[test]
fn a_proof_is_never_about_another_solid_than_the_part() {
    let rule = opens(90.0).keeps_clear(mm(0.2)).unwrap();
    let bent = Part::new("flap", &block([30.0, 20.0, 2.0001], at(15.0, 0.0, 0.0))).unwrap();
    let fault = design(vec![bent, wall()], vec![rule.clone()]).unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::WrongSolid, "part flap")
    );
    // a design that has none of them
    let other = Part::new("other", &block([1.0, 1.0, 1.0], at(0.0, 0.0, 0.0))).unwrap();
    let fault = design(vec![other], vec![rule.clone()]).unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::UnknownPart, "flap, wall")
    );
    // the solid alone is enough, when it is the same one at the same place
    let by_name = Motion::new(degrees(0.0), degrees(90.0))
        .and_then(|m| m.with_moving("flap", flap().bodies()[0].solid(), &[hinge()]))
        .and_then(|m| m.with_part(&wall(), &[]))
        .and_then(|m| m.keeps_clear(mm(0.2)))
        .unwrap();
    assert!(design(vec![flap(), wall()], vec![by_name]).is_ok());

    // an unplaced solid, or a part moved with `with_place` after `with_part`, is refused
    let placed_flap = flap().with_place(Move::shift(at(0.0, 0.0, 5.0))).unwrap();
    let fault = design(vec![placed_flap.clone(), wall()], vec![rule]).unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::WrongSolid, "part flap")
    );
    let unplaced = Motion::new(degrees(0.0), degrees(90.0))
        .and_then(|m| m.with_moving("flap", placed_flap.bodies()[0].solid(), &[hinge()]))
        .and_then(|m| m.with_part(&wall(), &[]))
        .and_then(|m| m.keeps_clear(mm(0.2)))
        .unwrap();
    let fault = design(vec![placed_flap, wall()], vec![unplaced]).unwrap_err();
    assert_eq!(
        (fault.code, &*fault.subject),
        (FaultCode::WrongSolid, "part flap")
    );
}

#[test]
fn the_digest_covers_every_part_of_a_motion() {
    let digest = |rules: Vec<Requirement>| {
        let made = design(vec![flap(), wall()], rules).unwrap();
        made.digest().to_string()
    };
    let clear = |m: Motion<feruscad::Angle>, gap: f64| m.keeps_clear(mm(gap)).unwrap();
    let hand = |x: f64| block([5.0, 5.0, 5.0], at(x, 0.0, -30.0));
    let all = [
        digest(vec![]),
        digest(vec![clear(opens(90.0), 0.2)]),
        digest(vec![clear(opens(90.0), 0.3)]),
        digest(vec![clear(opens(89.0), 0.2)]),
        digest(vec![clear(
            opens(90.0).with_still("hand", &hand(0.0)).unwrap(),
            0.2,
        )]),
        digest(vec![clear(
            opens(90.0).with_still("hand", &hand(0.1)).unwrap(),
            0.2,
        )]),
        digest(vec![clear(
            opens(90.0).with_touching("flap", "wall", mm(0.1)).unwrap(),
            0.2,
        )]),
        digest(vec![
            opens(90.0)
                .stays_down(&["wall"], &[("lying", Direction::Z)], mm(0.2))
                .unwrap(),
        ]),
    ];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{i}");
    }
    assert_eq!(digest(vec![clear(opens(90.0), 0.2)]), all[1]);
    assert_eq!(clear(opens(90.0), 0.2), clear(opens(90.0), 0.2));
    assert_ne!(clear(opens(90.0), 0.2), clear(opens(90.0), 0.3));
}

/// A sled of two bodies that is modeled upright and lies on its table in the finished object
fn sled() -> Part {
    let filament = |slot| Filament::new(slot, "PLA", Color::rgb(200, 0, 0)).unwrap();
    let low = block([10.0, 10.0, 4.0], at(0.0, 0.0, 2.0));
    let high = block([10.0, 10.0, 1.0], at(0.0, 0.0, 4.5));
    let bodies = vec![
        Body::new("low", &low, &filament(1)).unwrap(),
        Body::new("high", &high, &filament(2)).unwrap(),
    ];
    let sled = Part::of_bodies("sled", bodies).unwrap();
    sled.with_place(Move::shift(at(-40.0, 0.0, 0.3))).unwrap()
}

/// A table with a rib of this height across it
fn table(rib: f64) -> Part {
    let top = block([120.0, 30.0, 4.0], at(0.0, 0.0, -2.0));
    let rib = block([1.0, 30.0, 1.0 + rib], at(20.0, 0.0, (rib - 1.0) / 2.0));
    Part::new("table", &top.join(&rib).unwrap()).unwrap()
}

#[test]
fn loose_parts_that_climb_too_much_are_told() {
    let rests = |rib: f64, held: &[&str], most: f64| {
        let m = Motion::new(mm(0.0), mm(80.0))
            .and_then(|m| m.with_part(&sled(), &[Pushed::along(Direction::X)]))
            .and_then(|m| m.with_part(&table(rib), &[]))
            .unwrap();
        m.stays_down(held, &[("lying", Direction::Z)], mm(most))
    };
    let told = |rib: f64, most: f64| {
        let rule = rests(rib, &["table"], most).unwrap();
        answer(
            design(vec![sled(), table(rib)], vec![rule]).unwrap(),
            Subject::Rest,
        )
    };
    let low = told(0.1, 0.2);
    assert_eq!(
        (low.id().as_str(), low.verdict),
        ("rest:sled+table/lying", Verdict::Holds(Basis::Bounded))
    );
    assert_eq!(low.measured, Some(mm(0.1).into()));
    assert_eq!(low.limits, Some(Limits::AtMost(mm(0.2).into())));
    assert!(
        low.text.contains("sled sinks by up to 0.3mm onto table"),
        "{}",
        low.text
    );
    assert_eq!(told(0.1, 0.05).verdict, Verdict::Fails(Basis::Sampled));

    let code = |rule: feruscad::Result<Requirement>| rule.unwrap_err().code;
    assert_eq!(code(rests(0.1, &["floor"], 0.2)), FaultCode::UnknownPart);
    assert_eq!(
        code(rests(0.1, &["sled", "table"], 0.2)),
        FaultCode::BadCount
    );
    assert_eq!(code(rests(0.1, &["table"], 11.0)), FaultCode::OutOfRange);
}

#[test]
fn a_part_that_falls_or_that_nobody_can_tell_about_fails() {
    // the table ends before the way does
    let m = Motion::new(mm(0.0), mm(200.0))
        .and_then(|m| m.with_part(&sled(), &[Pushed::along(Direction::X)]))
        .and_then(|m| m.with_part(&table(0.1), &[]))
        .unwrap();
    let rule = m
        .stays_down(&["table"], &[("lying", Direction::Z)], mm(0.2))
        .unwrap();
    let a = answer(
        design(vec![sled(), table(0.1)], vec![rule]).unwrap(),
        Subject::Rest,
    );
    assert_eq!(
        (a.verdict, a.measured),
        (Verdict::Fails(Basis::Sampled), None)
    );
    assert!(a.text.contains("nothing is under sled"), "{}", a.text);

    // the rib is as high as the climb that is allowed, but for a digit far behind the point
    let nearly = |rib: f64, most: f64| {
        let m = Motion::new(mm(0.0), mm(80.0))
            .and_then(|m| m.with_part(&sled(), &[Pushed::along(Direction::X)]))
            .and_then(|m| m.with_part(&table(rib), &[]))
            .unwrap();
        let rule = m
            .stays_down(&["table"], &[("lying", Direction::Z)], mm(most))
            .unwrap();
        answer(
            design(vec![sled(), table(rib)], vec![rule]).unwrap(),
            Subject::Rest,
        )
    };
    let a = nearly(0.1, 0.1 + 1e-9);
    assert_eq!((a.verdict, a.measured), (Verdict::NotClear, None));
    assert!(
        a.text.contains("sled climbs by about as much as it may"),
        "{}",
        a.text
    );

    let alone = Motion::new(mm(0.0), mm(1.0)).and_then(|m| m.with_part(&sled(), &[]));
    assert_eq!(
        alone.unwrap().keeps_clear(mm(0.1)).unwrap_err().code,
        FaultCode::BadCount
    );
    let bad = opens(9.0).keeps_clear(Length::mm(f64::NAN)).unwrap_err();
    assert_eq!(bad.code, FaultCode::OutOfRange);
}

#[test]
fn a_custom_motion_path_gives_sampled_clearance() {
    let moving = block([4.0, 4.0, 4.0], at(0.0, 0.0, 2.0));
    let part = Part::new("moving", &moving).unwrap();
    let motion = Motion::new(mm(0.0), mm(10.0))
        .and_then(|m| m.with_path("moving", &moving, |x| Move::shift(at(x.in_mm(), 0.0, 0.0))))
        .and_then(|m| m.with_still("stop", &block([4.0, 4.0, 4.0], at(20.0, 0.0, 2.0))))
        .unwrap();
    let told = answer(
        design(vec![part], vec![motion.keeps_clear(mm(0.5)).unwrap()]).unwrap(),
        Subject::Motion,
    );
    assert!(told.holds_with(Evidence::Sampled));
    assert_eq!(told.evidence(), Evidence::Sampled);
    assert!(!told.holds_with(Evidence::Bounded));
    assert!(!told.is_proven());
}
