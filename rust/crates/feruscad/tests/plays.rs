//! How far the parts of a design should go, and what holds them

use feruscad::Basis;

use feruscad::{
    Answer, Axis, Design, Direction, Exceptions, FaultCode, Follow, Length, Limits, Motion, Move,
    Part, PartFit, PartPlay, Point3, Pressure, Printer, Pushed, Reach, Requirement,
    SnapLatchOptions, SnapLatchSizes, Solid, SpringMaterial, Subject, Verdict, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A box between two places along each axis
fn span(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Solid {
    let size = |(low, high): (f64, f64)| mm(high - low);
    let middle = |(low, high): (f64, f64)| (low + high) / 2.0;
    Solid::block(
        size(x),
        size(y),
        size(z),
        at(middle(x), middle(y), middle(z)),
    )
    .unwrap()
}

fn round(radius: f64, height: f64, low: Point3) -> Solid {
    Solid::cylinder(mm(radius), mm(height), low).unwrap()
}

/// A box of 40 x 30 x 20 mm without a front, its drawer with 0.3 mm to the sides, and a pin through
/// the top into the drawer
fn chest() -> [Part; 3] {
    let room = span((-5.0, 38.0), (2.0, 28.0), (2.0, 18.0));
    let case = span((0.0, 40.0), (0.0, 30.0), (0.0, 20.0))
        .cut(&room)
        .and_then(|c| c.cut(&round(2.2, 10.0, at(10.0, 15.0, 15.0))))
        .unwrap();
    let drawer = span((0.0, 37.0), (2.3, 27.7), (2.3, 17.7))
        .cut(&round(2.2, 10.0, at(10.0, 15.0, 10.0)))
        .unwrap();
    let pin = round(2.0, 14.0, at(10.0, 15.0, 10.5));
    [("case", case), ("drawer", drawer), ("pin", pin)].map(|(name, s)| Part::new(name, &s).unwrap())
}

fn answers(
    parts: &[Part],
    fits: Vec<PartFit>,
    rules: Vec<Requirement>,
    of: Subject,
) -> Vec<Answer> {
    let made = Design::new(&Printer::unmeasured(), parts.to_vec(), fits, rules).unwrap();
    let report = match made.verify(&Exceptions::none()) {
        Ok(v) => v.report().clone(),
        Err(r) => r.report,
    };
    report
        .answers
        .into_iter()
        .filter(|a| a.subject == of)
        .collect()
}

fn plays(parts: &[Part], rules: Vec<PartPlay>) -> Vec<Answer> {
    let rules = rules.into_iter().map(Requirement::from).collect();
    answers(parts, vec![], rules, Subject::Play)
}

#[track_caller]
fn assert_text(a: &Answer, verdict: Verdict, travel: Option<Length>, text: &str) {
    let found = (a.verdict, a.measured, a.text.as_str());
    assert_eq!(found, (verdict, travel.map(Into::into), text));
}

#[test]
fn a_drawer_is_locked_by_its_pin_and_comes_out_without_it() {
    let parts = chest();
    let [_, drawer, pin] = &parts;
    let found = plays(
        &parts,
        vec![
            PartPlay::along(drawer, -Direction::X, Reach::AtMost(mm(0.5))).unwrap(),
            PartPlay::along(drawer, -Direction::X, Reach::Free)
                .and_then(|p| p.without(&[pin]))
                .unwrap(),
            PartPlay::along(drawer, Direction::Y, Reach::AtLeast(mm(0.3)))
                .and_then(|p| p.without(&[pin]))
                .unwrap(),
            PartPlay::along(pin, Direction::Z, Reach::Free).unwrap(),
            PartPlay::along(drawer, Direction::X, Reach::Locked(mm(0.2)))
                .and_then(|p| p.with(&[pin]))
                .unwrap(),
        ],
    );
    assert_eq!(found.len(), 6);
    let holds = Verdict::Holds(Basis::Bounded);
    assert_text(
        &found[0],
        holds,
        Some(mm(0.2)),
        "toward -x, until it meets pin",
    );
    assert_eq!(found[0].id(), "play:drawer/-x/at-most");
    assert_eq!(found[0].limits, Some(Limits::AtMost(mm(0.5).into())));
    // the front of the pin is at 12 mm
    let place = found[0].place.unwrap();
    assert!((place.x - mm(12.0)).abs() < mm(0.2), "{place}");
    assert_text(
        &found[1],
        holds,
        Some(mm(37.0)),
        "toward -x, and then it is free",
    );
    assert_text(
        &found[2],
        holds,
        Some(mm(0.3)),
        "toward +y, until it meets case",
    );
    assert_text(
        &found[3],
        holds,
        Some(mm(9.5)),
        "toward +z, and then it is free",
    );
    assert_text(
        &found[4],
        holds,
        Some(mm(0.2)),
        "toward +x, until pin meets case",
    );
    assert_text(
        &found[5],
        holds,
        Some(mm(0.2)),
        "toward -x, until pin meets case",
    );
    assert_eq!(found[5].id(), "play:drawer+pin/-x/at-most");
}

#[test]
fn a_part_that_goes_too_far_or_does_not_come_out_fails_with_what_stops_it() {
    let parts = chest();
    let [case, drawer, pin] = &parts;
    let slide = |way, reach, without: &[&Part]| {
        PartPlay::along(drawer, way, reach)
            .and_then(|p| p.without(without))
            .unwrap()
    };
    let found = plays(
        &parts,
        vec![
            slide(-Direction::X, Reach::Free, &[]),
            slide(-Direction::X, Reach::AtMost(mm(20.0)), &[pin]),
            slide(Direction::X, Reach::AtLeast(mm(5.0)), &[pin]),
            slide(-Direction::X, Reach::AtLeast(mm(100.0)), &[pin]),
            slide(Direction::X, Reach::Locked(mm(1.0)), &[case, pin]),
            slide(Direction::X, Reach::Free, &[case, pin]),
        ],
    );
    let (holds, fails) = (
        Verdict::Holds(Basis::Bounded),
        Verdict::Fails(Basis::Bounded),
    );
    let come_free = "toward -x, until it meets pin. It should come free";
    assert_text(&found[0], fails, Some(mm(0.2)), come_free);
    assert_text(
        &found[1],
        fails,
        Some(mm(37.0)),
        "toward -x, and then it is free",
    );
    assert_text(
        &found[2],
        fails,
        Some(mm(1.0)),
        "toward +x, until it meets case",
    );
    // it is out long before that, and so nothing stops it
    assert_text(
        &found[3],
        holds,
        Some(mm(37.0)),
        "toward -x, and then it is free",
    );
    let nothing = "where no other part could stop it";
    assert_text(
        &found[4],
        Verdict::Fails(Basis::Proof),
        None,
        &format!("toward +x, {nothing}"),
    );
    assert_text(
        &found[5],
        Verdict::Fails(Basis::Proof),
        None,
        &format!("toward -x, {nothing}"),
    );
    assert_text(
        &found[6],
        Verdict::Holds(Basis::Proof),
        None,
        &format!("toward +x, {nothing}"),
    );
    assert_eq!(found.len(), 7);
}

#[test]
fn a_leaf_turns_until_it_meets_the_other_one() {
    let left = span((-30.0, -0.5), (0.0, 20.0), (0.0, 2.0));
    let right = span((0.5, 30.0), (0.0, 20.0), (0.0, 2.0));
    let parts = [("left", left), ("right", right)].map(|(n, s)| Part::new(n, &s).unwrap());
    // around the line between them, on their lower side
    let up = Axis {
        through: Point3::ORIGIN,
        direction: -Direction::Y,
    };
    let turn = |axis, reach| PartPlay::around(&parts[1], axis, reach).unwrap();
    let found = plays(
        &parts,
        vec![
            turn(up, Reach::AtLeast(degrees(90.0))),
            turn(up, Reach::Free),
            turn(up, Reach::Locked(degrees(180.0))),
        ],
    );
    assert_eq!(found.len(), 4);
    // its upper corner starts atan(2 / 0.5) over its lower face, and the other leaf has the same
    let met = 180.0 - 2.0 * feruscad_kernel::trig::atan2(2.0, 0.5).to_degrees();
    let went = found[0].measured.unwrap().value;
    assert!((went - met).abs() < 0.2, "{went} and not {met}");
    assert_eq!(found[0].verdict, Verdict::Fails(Basis::Bounded));
    assert!(
        found[0]
            .text
            .starts_with("counterclockwise around -y through (0mm, 0mm, 0mm), until it meets left"),
        "{}",
        found[0].text
    );
    assert!(found[1].text.ends_with("It should come free"));
    assert_eq!(found[2].verdict, Verdict::Holds(Basis::Bounded));
    assert!(found[3].text.starts_with("clockwise around -y"));
}

#[test]
fn a_play_with_wrong_parts_or_numbers_is_refused() {
    let parts = chest();
    let [case, drawer, pin] = &parts;
    let code = |p: feruscad::Result<PartPlay>| p.unwrap_err().code;
    let along = |reach| PartPlay::along(drawer, Direction::Z, reach);
    for x in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(code(along(Reach::AtMost(mm(x)))), FaultCode::OutOfRange);
    }
    let whole = PartPlay::around(
        drawer,
        Axis::from(Direction::Z),
        Reach::AtMost(degrees(360.0)),
    );
    assert_eq!(code(whole), FaultCode::OutOfRange);
    let far = Axis {
        through: at(1e9, 0.0, 0.0),
        direction: Direction::Z,
    };
    assert_eq!(
        code(PartPlay::around(drawer, far, Reach::Free)),
        FaultCode::OutOfRange
    );
    let twice = along(Reach::Free)
        .and_then(|p| p.with(&[pin]))
        .and_then(|p| p.without(&[case, pin]));
    assert_eq!(code(twice), FaultCode::NameTaken);

    // every part that it names has to be there
    let lid = Part::new("lid", &span((0.0, 1.0), (0.0, 1.0), (50.0, 51.0))).unwrap();
    for asked in [
        PartPlay::along(&lid, Direction::Z, Reach::Free),
        along(Reach::Free).and_then(|p| p.with(&[&lid])),
        along(Reach::Free).and_then(|p| p.without(&[&lid])),
    ] {
        let rules = vec![asked.unwrap().into()];
        let made = Design::new(&Printer::unmeasured(), parts.to_vec(), vec![], rules);
        let fault = made.unwrap_err();
        assert_eq!(
            (fault.code, &*fault.subject),
            (FaultCode::UnknownPart, "part lid")
        );
    }
}

/// A block with a pin in it that is this much too wide
fn pressed(deep: f64) -> [Part; 2] {
    let block = span((-10.0, 10.0), (-10.0, 10.0), (0.0, 10.0))
        .cut(&round(3.0, 20.0, at(0.0, 0.0, 2.0)))
        .unwrap();
    let pin = round(3.0 + deep, 20.0, at(0.0, 0.0, 2.0));
    [("block", block), ("pin", pin)].map(|(name, s)| Part::new(name, &s).unwrap())
}

#[test]
fn a_pressed_pin_holds_its_block_and_moves_with_it() {
    // also when the two overlap by less than what counts as contact
    for deep in [0.05, 0.005] {
        let parts = pressed(deep);
        let [block, pin] = &parts;
        let press = || vec![PartFit::press(block, pin).unwrap()];
        let up = |reach| PartPlay::along(block, Direction::Z, reach).unwrap();
        let rules = vec![up(Reach::Free).into(), up(Reach::Locked(mm(0.0))).into()];
        let found = answers(&parts, press(), rules, Subject::Play);
        assert_text(
            &found[0],
            Verdict::Fails(Basis::Proof),
            Some(mm(0.0)),
            "toward +z, until it meets pin. It should come free. The two are pressed together, so name the other one too if it goes along",
        );
        assert!(found.len() == 3 && found[1..].iter().all(|a| a.verdict.is_holds()));

        // in a motion they are one, so the overlap is in nobody's way, and they cannot part
        let moves = |other: &[Pushed]| {
            let m = Motion::new(mm(0.0), mm(30.0))
                .and_then(|m| m.with_part(block, &[Pushed::along(Direction::X)]))
                .and_then(|m| m.with_part(pin, other))
                .and_then(|m| m.with_still("wall", &span((50.0, 52.0), (-9.0, 9.0), (0.0, 9.0))))
                .unwrap();
            let rules = vec![m.keeps_clear(mm(1.0)).unwrap()];
            answers(&parts, press(), rules, Subject::Motion).remove(0)
        };
        let alike = moves(&[Pushed::along(Direction::X)]);
        assert_eq!(alike.verdict, Verdict::Holds(Basis::Bounded), "{alike}");
        assert_eq!(alike.measured, Some(mm(10.0).into()));
        assert!(
            alike
                .assumptions
                .iter()
                .any(|a| a == "block and pin hold together, and are not compared")
        );
        let torn = moves(&[]);
        assert_eq!(torn.verdict, Verdict::Fails(Basis::Bounded));
        assert!(
            torn.text
                .contains("the parts are joined, and yet they move against each other")
        );
    }
}

#[test]
fn a_pressed_pin_torn_by_a_custom_path_gives_a_sampled_failure() {
    let parts = pressed(0.05);
    let [block, pin] = &parts;
    let motion = Motion::new(mm(0.0), mm(30.0))
        .and_then(|m| m.with_part(block, &[]))
        .and_then(|m| {
            m.with_path("pin", pin.bodies()[0].solid(), |x| {
                Move::shift(at(x.in_mm(), 0.0, 0.0))
            })
        })
        .unwrap();
    let found = answers(
        &parts,
        vec![PartFit::press(block, pin).unwrap()],
        vec![motion.keeps_clear(mm(1.0)).unwrap()],
        Subject::Motion,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].verdict, Verdict::Fails(Basis::Sampled));
    assert!(
        found[0]
            .text
            .contains("the parts are joined, and yet they move against each other")
    );
}

#[test]
fn each_way_up_gets_an_answer_and_skipping_them_a_warning() {
    // a slider in a frame, with 0.3 mm to each side
    let frame = span((0.0, 40.0), (0.0, 20.0), (0.0, 20.0))
        .cut(&span((-1.0, 41.0), (5.0, 15.0), (5.0, 15.0)))
        .unwrap();
    let slider = span((0.0, 10.0), (5.3, 14.7), (5.3, 14.7));
    let parts = [("frame", frame), ("slider", slider)].map(|(n, s)| Part::new(n, &s).unwrap());
    let [frame, slider] = &parts;
    let m = Motion::new(mm(0.0), mm(30.0))
        .and_then(|m| m.with_part(frame, &[]))
        .and_then(|m| m.with_part(slider, &[Pushed::along(Direction::X)]))
        .unwrap();
    let ways = [
        ("standing", Direction::Z),
        ("on its side", Direction::Y),
        ("on end", Direction::X),
    ];
    let rule = m.stays_down(&["frame"], &ways, mm(0.05)).unwrap();
    let found = answers(&parts, vec![], vec![rule], Subject::Rest);
    assert_eq!(found.len(), 3);
    for (a, name) in found.iter().zip(["standing", "on its side"]) {
        assert_eq!(a.verdict, Verdict::Holds(Basis::Bounded), "{a}");
        assert!(
            a.text
                .starts_with(&format!("from 0mm to 30mm, {name}, slider climbs"))
        );
        assert!(
            a.text.contains("slider sinks by up to 0.3mm onto frame"),
            "{a}"
        );
    }
    // the frame is open there
    assert_eq!(found[2].verdict, Verdict::Fails(Basis::Sampled));
    assert!(
        found[2].text.contains("on end, nothing is under slider"),
        "{}",
        found[2]
    );

    let code = |r: feruscad::Result<Requirement>| r.unwrap_err().code;
    let twice = [("a", Direction::Z), ("a", Direction::Y)];
    assert_eq!(
        code(m.stays_down(&["frame"], &[], mm(0.05))),
        FaultCode::BadCount
    );
    assert_eq!(
        code(m.stays_down(&["frame"], &twice, mm(0.05))),
        FaultCode::NameTaken
    );
    let blank = [(" ", Direction::Z)];
    assert_eq!(
        code(m.stays_down(&["frame"], &blank, mm(0.05))),
        FaultCode::BadName
    );

    let rule = m.skips_rest("a spring holds the slider").unwrap();
    let found = answers(&parts, vec![], vec![rule], Subject::Rest);
    assert!(found.len() == 1 && found[0].is_warning && found[0].verdict == Verdict::Skipped);
    assert!(
        found[0]
            .text
            .contains("nobody looks at how the parts rest: a spring holds the slider")
    );
    assert_eq!(code(m.skips_rest(" ")), FaultCode::BadOptions);
}

#[test]
fn a_part_may_bend_for_one_motion_and_nothing_else_may_change() {
    // a post with an arm that reaches over the way of a slider, and the same arm bent up
    let post = span((0.0, 30.0), (0.0, 30.0), (0.0, 5.0));
    let arm = |z: f64| span((20.0, 60.0), (10.0, 12.0), (z, z + 2.0));
    let shape = |z: f64| {
        let neck = span((20.0, 22.0), (10.0, 12.0), (4.0, 30.0));
        post.join(&neck).and_then(|s| s.join(&arm(z))).unwrap()
    };
    let part = Part::new("post", &shape(10.0)).unwrap();
    let slider = Part::new("slider", &span((50.0, 55.0), (-40.0, -30.0), (9.0, 13.0))).unwrap();
    let parts = [part.clone(), slider.clone()];
    let judged = |m: Motion<Length>| {
        let rules = vec![m.keeps_clear(mm(1.0)).unwrap()];
        answers(&parts, vec![], rules, Subject::Motion).remove(0)
    };
    let slides = || {
        Motion::new(mm(0.0), mm(80.0))
            .and_then(|m| m.with_part(&slider, &[Pushed::along(Direction::Y)]))
            .unwrap()
    };
    let at_rest = judged(slides().with_part(&part, &[]).unwrap());
    assert_eq!(at_rest.verdict, Verdict::Fails(Basis::Bounded));
    let bent = judged(slides().with_bent(&part, &shape(20.0), &[]).unwrap());
    assert_eq!(
        (bent.verdict, bent.measured),
        (Verdict::Holds(Basis::Bounded), Some(mm(7.0).into()))
    );
    assert!(
        bent.assumptions
            .iter()
            .any(|a| a.starts_with("post has another shape in this motion"))
    );

    let refused = |other: &Solid| slides().with_bent(&part, other, &[]).unwrap_err();
    let thicker = shape(10.0)
        .join(&span((0.0, 30.0), (0.0, 30.0), (4.0, 7.0)))
        .unwrap();
    assert_eq!(refused(&thicker).code, FaultCode::WrongSolid);
    assert!(
        refused(&thicker)
            .reason
            .contains("What bends keeps its volume")
    );
    let away = span((100.0, 130.0), (0.0, 30.0), (0.0, 5.0));
    assert!(refused(&away).reason.contains("shares only 0"));

    // the design still compares the shape that it was bent from, and its placement too
    let other = Part::new("post", &shape(11.0)).unwrap();
    let m = slides().with_bent(&part, &shape(20.0), &[]).unwrap();
    let rules = vec![m.keeps_clear(mm(1.0)).unwrap()];
    let fault = Design::new(
        &Printer::unmeasured(),
        vec![other, slider.clone()],
        vec![],
        rules.clone(),
    );
    assert_eq!(fault.unwrap_err().code, FaultCode::WrongSolid);

    // moving the part after `with_bent` is refused, because the motion holds the old place
    let shifted = part.with_place(Move::shift(at(0.0, 20.0, 0.0))).unwrap();
    let fault = Design::new(
        &Printer::unmeasured(),
        vec![shifted.clone(), slider.clone()],
        vec![],
        rules,
    );
    assert_eq!(fault.unwrap_err().code, FaultCode::WrongSolid);

    // placing the part before `with_bent` matches and verifies
    let m_shifted = slides().with_bent(&shifted, &shape(20.0), &[]).unwrap();
    let rules_shifted = vec![m_shifted.keeps_clear(mm(1.0)).unwrap()];
    let placed_bent = answers(&[shifted, slider], vec![], rules_shifted, Subject::Motion).remove(0);
    assert_eq!(
        placed_bent.verdict,
        Verdict::Holds(Basis::Bounded),
        "{placed_bent}"
    );
}

#[test]
fn stays_down_refuses_when_joins_or_press_fits_hold_every_part() {
    let parts = pressed(0.05);
    let [block, pin] = &parts;
    let ways = [("standing", Direction::Z)];
    let along = &[Pushed::along(Direction::X)];

    // explicit with_joined holding the only other part
    let joined = Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| m.with_part(block, along))
        .and_then(|m| m.with_part(pin, along))
        .and_then(|m| m.with_joined("block", "pin"))
        .unwrap();
    assert_eq!(
        joined
            .stays_down(&["block"], &ways, mm(0.1))
            .unwrap_err()
            .code,
        FaultCode::BadCount
    );

    // transitive with_joined chain: block -- pin -- cap
    let cap = Part::new("cap", &span((-5.0, 5.0), (-5.0, 5.0), (22.0, 24.0))).unwrap();
    let chain = joined
        .with_part(&cap, along)
        .and_then(|m| m.with_joined("pin", "cap"))
        .unwrap();
    assert_eq!(
        chain
            .stays_down(&["block"], &ways, mm(0.1))
            .unwrap_err()
            .code,
        FaultCode::BadCount
    );

    // PartFit::press joining the only other part to held is refused cleanly instead of panicking
    let unjoined = Motion::new(mm(0.0), mm(20.0))
        .and_then(|m| m.with_part(block, along))
        .and_then(|m| m.with_part(pin, along))
        .unwrap();
    let rule = unjoined.stays_down(&["block"], &ways, mm(0.1)).unwrap();
    let press = vec![PartFit::press(block, pin).unwrap()];
    let fault = Design::new(
        &Printer::unmeasured(),
        parts.to_vec(),
        press.clone(),
        vec![rule],
    )
    .unwrap_err();
    assert_eq!(fault.code, FaultCode::BadCount);

    // with a third loose part resting on the pressed pair, the design still verifies
    let loose = Part::new("loose", &span((5.0, 9.0), (-8.0, 8.0), (10.2, 12.0))).unwrap();
    let with_loose = unjoined.with_part(&loose, along).unwrap();
    let rule = with_loose.stays_down(&["block"], &ways, mm(0.1)).unwrap();
    let found = answers(
        &[block.clone(), pin.clone(), loose],
        press,
        vec![rule],
        Subject::Rest,
    );
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].verdict,
        Verdict::Holds(Basis::Bounded),
        "{}",
        found[0]
    );
}

#[test]
fn a_design_tells_what_it_takes_to_open_its_latch() {
    let sizes = SnapLatchSizes {
        length: mm(26.0),
        thickness: mm(1.6),
        height: mm(12.4),
        lid: mm(2.0),
        grip: mm(0.9),
    };
    let material = SpringMaterial {
        allowed_strain: 0.02,
        modulus: Pressure::mpa(2400.0),
    };
    let latch = SnapLatchOptions::new(sizes, material).make().unwrap();
    let front = latch
        .arm
        .join(&span((-10.0, 50.0), (0.0, 10.0), (0.0, 10.0)));
    let front = Part::new("front", &front.unwrap()).unwrap();
    let found = answers(
        std::slice::from_ref(&front),
        vec![],
        vec![latch.in_part(&front)],
        Subject::Latch,
    );
    let [a] = &found[..] else { panic!("{found:?}") };
    assert_eq!(
        (a.id().as_str(), a.verdict),
        ("latch:front", Verdict::Holds(Basis::Proof))
    );
    // the beam takes 1.21674 N at the end of its tab, 2.19949 N at its nose, and 25.4615 N from below
    assert!((latch.tab_force.in_newtons() - 1.21674).abs() < 1e-4);
    assert_eq!(
        a.text,
        "at the end of its tab opens it, and 2.2N at its nose. The lid may push up with 25.5N"
    );
    let other = Part::new("other", &span((0.0, 1.0), (0.0, 1.0), (0.0, 1.0))).unwrap();
    let made = Design::new(
        &Printer::unmeasured(),
        vec![other],
        vec![],
        vec![latch.in_part(&front)],
    );
    assert_eq!(made.unwrap_err().code, FaultCode::UnknownPart);
}

#[test]
fn the_digest_covers_a_play_and_a_latch() {
    let parts = chest();
    let [_, drawer, pin] = &parts;
    let digest = |rules: Vec<PartPlay>| {
        let rules = rules.into_iter().map(Requirement::from).collect();
        let made = Design::new(&Printer::unmeasured(), parts.to_vec(), vec![], rules).unwrap();
        made.digest().to_string()
    };
    let play = |way, reach| PartPlay::along(drawer, way, reach).unwrap();
    let all = [
        digest(vec![]),
        digest(vec![play(Direction::X, Reach::Free)]),
        digest(vec![play(Direction::Y, Reach::Free)]),
        digest(vec![play(Direction::X, Reach::AtMost(mm(1.0)))]),
        digest(vec![play(Direction::X, Reach::AtMost(mm(1.5)))]),
        digest(vec![play(Direction::X, Reach::Free).with(&[pin]).unwrap()]),
        digest(vec![
            play(Direction::X, Reach::Free).without(&[pin]).unwrap(),
        ]),
        digest(vec![
            PartPlay::around(drawer, Axis::from(Direction::X), Reach::Free).unwrap(),
        ]),
    ];
    for (i, one) in all.iter().enumerate() {
        assert!(!all[..i].contains(one), "{i}");
    }
}

/// Kept from a follow of a gear, which counts in degrees
#[test]
fn a_turning_part_takes_its_pressed_pin_along() {
    let parts = pressed(0.05);
    let [block, pin] = &parts;
    let around = Follow::around(Axis::from(Direction::Z));
    let m = Motion::new(degrees(0.0), degrees(360.0))
        .and_then(|m| m.with_part(block, &[around]))
        .and_then(|m| m.with_part(pin, &[around]))
        .and_then(|m| m.with_still("post", &round(2.0, 9.0, at(20.0, 0.0, 0.0))))
        .unwrap();
    let rules = vec![m.keeps_clear(mm(1.0)).unwrap()];
    let fits = vec![PartFit::press(block, pin).unwrap()];
    let a = answers(&parts, fits, rules, Subject::Motion).remove(0);
    // the corner of the block goes out by 14.142 mm, and the post begins at 18
    assert_eq!(a.verdict, Verdict::Holds(Basis::Bounded), "{a}");
    assert!((a.measured.unwrap().value - 3.858).abs() < 0.02, "{a}");
}
