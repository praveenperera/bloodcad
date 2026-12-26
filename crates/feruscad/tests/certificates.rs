//! A certificate is worth what somebody else can prove with it. So each one here goes into a file,
//! and `feruscad-check` proves it again with nothing but that file and an export of the design

use std::fs;
use std::time::Duration;

use feruscad::{
    Body, Budget, CertificateOutcome, Certificates, Claim, Clearance, Design, Direction,
    Exceptions, FaultCode, Move, Part, PartFit, PenetrationWitness, Plane, Point3, Printer, Solid,
    UnsupportedReason, Verified, degrees, mm,
};
use feruscad_check::{CertificateReport, Limits, check_certificate};
use tempfile::TempDir;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn block(size: [f64; 3], center: [f64; 3]) -> Solid {
    let [x, y, z] = size.map(mm);
    Solid::block(x, y, z, at(center[0], center[1], center[2])).unwrap()
}

/// A plate and a wall on its end, 4 mm thick
fn bracket() -> Solid {
    let foot = block([40.0, 20.0, 4.0], [20.0, 0.0, 2.0]);
    foot.join(&block([4.0, 20.0, 30.0], [2.0, 0.0, 15.0]))
        .unwrap()
}

/// Two parts in the finished object, both turned together so that no face lies along an axis
fn both(first: &Solid, second: &Solid, turn: Move) -> [Part; 2] {
    let part = |name, solid| Part::new(name, solid).unwrap().with_place(turn).unwrap();
    [part("first", first), part("second", second)]
}

fn askew() -> Move {
    let tilt = Move::turn(degrees(31.7), Direction::X);
    tilt.then(Move::turn(degrees(-52.3), Direction::Z))
        .then(at(13.1, -7.9, 41.3))
}

fn gap(count: f64) -> Clearance {
    Clearance::new(mm(count)).unwrap()
}

/// Goes on without all that does not hold, so that there are files also for what is refused
fn verified(design: Design) -> Verified {
    let open: Vec<String> = match design.clone().verify(&Exceptions::none()) {
        Ok(verified) => return verified,
        Err(refused) => refused.report.open().map(feruscad::Answer::id).collect(),
    };
    design.verify(&Exceptions::named(open)).unwrap()
}

fn design(parts: Vec<Part>, fits: Vec<PartFit>) -> Verified {
    verified(Design::new(&Printer::unmeasured(), parts, fits, vec![]).unwrap())
}

/// Writes the design and its certificate, and has both checked by the other program
fn checked(design: &Verified, certificates: &Certificates) -> CertificateReport {
    let folder = TempDir::new().unwrap();
    design.export(folder.path()).unwrap();
    let file = folder.path().join("certificate.json");
    fs::write(&file, certificates.text()).unwrap();
    let report = check_certificate(folder.path(), &file, &Limits::USUAL).unwrap();
    let own = certificates.tally();
    let counts = [own.certified, own.refuted, own.unsupported, 0];
    assert_eq!(report.counts(), counts, "{:#?}", report.claims);
    assert!(report.faults.is_empty(), "{:?}", report.faults);
    report
}

/// The outcomes of a design, all of which another program agrees with
fn outcomes(design: &Verified) -> Vec<CertificateOutcome> {
    let certificates = design.certificates().unwrap();
    checked(design, &certificates);
    certificates.outcomes().to_vec()
}

fn told(outcomes: &[CertificateOutcome]) -> String {
    let lines: Vec<String> = outcomes.iter().map(ToString::to_string).collect();
    lines.join("\n")
}

/// Every claim is certified, and each by more than one plane where that is said
fn assert_certified(design: &Verified, count: usize, by_pieces: bool) {
    let all = outcomes(design);
    assert_eq!(all.len(), count, "{}", told(&all));
    for one in &all {
        let CertificateOutcome::Certified(own) = one else {
            panic!("{one}");
        };
        assert_eq!(own.plane_count() > 1, by_pieces, "{one}");
    }
}

/// Two parts with a gap between them, along the axes and turned
fn assert_apart(first: &Solid, second: &Solid, wide: f64, by_pieces: bool) {
    for turn in [Move::NONE, askew()] {
        let [a, b] = both(first, second, turn);
        let fit = PartFit::clearance(&a, &b, gap(wide)).unwrap();
        assert_certified(&design(vec![a, b], vec![fit]), 2, by_pieces);
    }
}

#[test]
fn boxes_beside_each_other_have_a_plane_between_them() {
    let left = block([10.0, 20.0, 8.0], [0.0, 0.0, 4.0]);
    assert_apart(
        &left,
        &block([10.0, 20.0, 8.0], [10.3, 0.0, 4.0]),
        0.3,
        false,
    );
}

#[test]
fn a_single_named_body_matches_the_export() {
    let shell = block([10.0; 3], [0.0, 0.0, 5.0]);
    let shell = Body::new("shell", &shell, None).unwrap();
    let housing = Part::of_bodies("housing", vec![shell]).unwrap();
    let lid = block([10.0; 3], [11.0, 0.0, 5.0]);
    let lid = Part::new("lid", &lid).unwrap();
    assert_certified(&design(vec![housing, lid], vec![]), 1, false);
}

#[test]
fn boxes_that_are_close_at_a_corner_only_have_one_too() {
    let left = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let right = block([10.0, 10.0, 10.0], [10.3, 10.4, 15.5]);
    let wide = 0.5_f64.sqrt();
    assert_apart(&left, &right, wide, false);
}

#[test]
fn a_round_post_beside_a_block() {
    let post = Solid::cylinder(mm(6.0), mm(25.0), at(0.0, 0.0, 0.0)).unwrap();
    let wall = block([4.0, 30.0, 25.0], [8.4, 0.0, 12.5]);
    assert_apart(&post, &wall, 0.4, false);
}

/// Each part turned its own way, so that nothing is in line with anything
#[test]
fn boxes_and_posts_at_any_angle() {
    let cube = block([14.0, 8.0, 5.0], [0.0, 0.0, 0.0]);
    let post = Solid::cylinder(mm(4.0), mm(18.0), at(0.0, 0.0, -9.0)).unwrap();
    for step in 0..8 {
        let turned = |solid: &Solid, start: f64, x: f64| {
            let angle = |by: f64| degrees(start + by * f64::from(step));
            let turn =
                Move::turn(angle(37.0), Direction::X).then(Move::turn(angle(61.0), Direction::Y));
            solid.moved(turn.then(at(x, 0.0, 0.0))).unwrap()
        };
        let first = Part::new("first", &turned(&cube, 11.0, 0.0)).unwrap();
        let second = Part::new("second", &turned(&post, 73.0, 20.0)).unwrap();
        let fit = PartFit::clearance(&first, &second, gap(0.2)).unwrap();
        let design = design(vec![first, second], vec![fit]);
        // whether so wide a gap is the one that the fit wants is another question
        assert_certified(&design, 2, false);
    }
}

/// No plane parts them, as one goes around the other
#[test]
fn a_pin_in_a_hole_takes_many_planes() {
    let pin =
        |radius: f64, long: f64| Solid::cylinder(mm(radius), mm(long), at(0.0, 0.0, -2.0)).unwrap();
    let plate = block([30.0, 30.0, 8.0], [0.0, 0.0, 4.0])
        .cut(&pin(5.3, 20.0))
        .unwrap();
    assert_apart(&plate, &pin(5.0, 20.0), 0.3, true);
}

#[test]
fn a_bracket_in_the_corner_of_another_one() {
    let inner = bracket().moved(at(4.5, 0.0, 4.5)).unwrap();
    assert_apart(&bracket(), &inner, 0.5, true);
}

/// The lid touches the rim, and its lip has a gap to the walls
#[test]
fn a_lid_rests_on_its_box_and_keeps_clear_of_the_walls() {
    let cup = block([40.0, 30.0, 20.0], [0.0, 0.0, 10.0])
        .cut(&block([36.0, 26.0, 20.0], [0.0, 0.0, 12.0]))
        .unwrap();
    let lid = block([40.0, 30.0, 2.0], [0.0, 0.0, 21.0])
        .join(&block([35.4, 25.4, 3.0], [0.0, 0.0, 18.5]))
        .unwrap();
    for turn in [Move::NONE, askew()] {
        let [cup, lid] = both(&cup, &lid, turn);
        let up = Plane::ground().moved(turn).unwrap().normal() * mm(0.5);
        let fits = vec![
            PartFit::rests_on(&lid, &cup).unwrap(),
            PartFit::clearance(&cup, &lid, gap(0.3))
                .unwrap()
                .pulled(up)
                .unwrap(),
        ];
        let design = design(vec![cup, lid], fits);
        let all = outcomes(&design);
        assert!(
            matches!(
                &all[..],
                [
                    CertificateOutcome::Certified(_),
                    CertificateOutcome::Certified(_),
                    CertificateOutcome::Certified(_)
                ]
            ),
            "{}",
            told(&all)
        );
    }
}

/// The outcome of the only claim about two parts that no fit is for
fn only(first: &Solid, second: &Solid) -> CertificateOutcome {
    let [a, b] = both(first, second, askew());
    let mut all = outcomes(&design(vec![a, b], vec![]));
    assert_eq!(all.len(), 1, "{}", told(&all));
    all.remove(0)
}

#[test]
fn a_block_that_stands_on_another_one_touches_it_and_no_more() {
    let (low, high) = (
        block([20.0, 20.0, 10.0], [0.0, 0.0, 5.0]),
        block([10.0, 10.0, 10.0], [3.0, 2.0, 15.0]),
    );
    for turn in [Move::NONE, askew()] {
        let [low, high] = both(&low, &high, turn);
        let fit = PartFit::rests_on(&high, &low).unwrap();
        assert_certified(&design(vec![low, high], vec![fit]), 2, false);
    }
}

/// A part that hangs over the one it should rest on has a proof against its contact
#[test]
fn a_block_above_another_one_does_not_touch_it() {
    let low = block([20.0, 20.0, 10.0], [0.0, 0.0, 5.0]);
    let [low, high] = both(&low, &low.moved(at(0.0, 0.0, 10.5)).unwrap(), askew());
    let fit = PartFit::rests_on(&high, &low).unwrap();
    let all = outcomes(&design(vec![low, high], vec![fit]));
    let [
        CertificateOutcome::Certified(_),
        CertificateOutcome::Refuted(contact),
    ] = &all[..]
    else {
        panic!("{}", told(&all));
    };
    assert!(matches!(contact.claim(), Claim::Contact { .. }));
    assert_eq!(contact.witness(), PenetrationWitness::Apart);
}

#[test]
fn a_ball_is_inside_of_both_parts_that_overlap() {
    let cube = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let moved = cube.moved(at(9.0, 3.0, 0.0)).unwrap();
    let CertificateOutcome::Refuted(own) = only(&cube, &moved) else {
        panic!("they share a slab 1 mm wide");
    };
    let PenetrationWitness::SharedBall { center, radius } = own.witness() else {
        panic!("{:?}", own.witness());
    };
    assert!((0.4..0.5001).contains(&radius.in_mm()), "{radius}");
    let ball = Solid::sphere(radius * 0.99, center).unwrap();
    for part in [&cube, &moved] {
        let outside = ball.cut(&part.moved(askew()).unwrap());
        assert_eq!(outside.unwrap_err().code, FaultCode::NothingLeft);
    }
}

#[test]
fn a_part_all_inside_of_another_one_is_refuted_too() {
    let cube = block([20.0, 20.0, 20.0], [0.0, 0.0, 10.0]);
    let small = block([4.0, 4.0, 4.0], [0.0, 0.0, 10.0]);
    let found = only(&cube, &small);
    assert!(matches!(found, CertificateOutcome::Refuted(_)), "{found}");
}

#[test]
fn a_gap_that_is_too_small_has_two_places_against_it() {
    let left = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let [a, b] = both(&left, &left.moved(at(10.2, 0.0, 0.0)).unwrap(), askew());
    let fit = PartFit::clearance(&a, &b, gap(0.4)).unwrap();
    let all = outcomes(&design(vec![a, b], vec![fit]));
    let [
        CertificateOutcome::Certified(_),
        CertificateOutcome::Refuted(own),
    ] = &all[..]
    else {
        panic!("{}", told(&all));
    };
    let PenetrationWitness::TooClose { first, second } = own.witness() else {
        panic!("{:?}", own.witness());
    };
    assert!((first.distance_to(second).in_mm() - 0.2).abs() < 1e-3);
}

/// What holds each other without a touch is beyond what a witness can say, and says so
fn assert_caught(first: &Solid, second: &Solid) {
    let found = only(first, second);
    let CertificateOutcome::Unsupported(own) = &found else {
        panic!("{found}");
    };
    assert_eq!(own.reason, UnsupportedReason::NoStraightWay);
}

#[test]
fn links_of_a_chain_are_unsupported() {
    let link = Solid::torus(mm(10.0), mm(2.0), at(0.0, 0.0, 0.0)).unwrap();
    let upright = link.moved(Move::turn(degrees(90.0), Direction::X)).unwrap();
    assert_caught(&link, &upright.moved(at(10.0, 0.0, 0.0)).unwrap());
}

/// Two rings, each with a slot that is too narrow for the other one
#[test]
fn hooks_in_each_other_are_unsupported() {
    let ring = Solid::cylinder(mm(12.0), mm(4.0), at(0.0, 0.0, -2.0)).unwrap();
    let hole = Solid::cylinder(mm(8.0), mm(6.0), at(0.0, 0.0, -3.0)).unwrap();
    let slot = block([6.0, 2.0, 6.0], [-10.0, 0.0, 0.0]);
    let hook = ring.cut(&hole).unwrap().cut(&slot).unwrap();
    let across = hook
        .moved(Move::turn(degrees(180.0), Direction::Z))
        .unwrap();
    let across = across
        .moved(Move::turn(degrees(90.0), Direction::X))
        .unwrap();
    assert_caught(&hook, &across.moved(at(12.0, 0.0, 0.0)).unwrap());
}

#[test]
fn a_ball_in_a_closed_hollow_is_unsupported() {
    let hollow = Solid::sphere(mm(8.0), at(0.0, 0.0, 10.0)).unwrap();
    let shell = block([20.0, 20.0, 20.0], [0.0, 0.0, 10.0])
        .cut(&hollow)
        .unwrap();
    assert_caught(&shell, &Solid::sphere(mm(5.0), at(0.0, 0.0, 10.0)).unwrap());
}

#[test]
fn parts_that_press_on_each_other_have_no_claim() {
    let shaft = Solid::cylinder(mm(5.05), mm(20.0), at(0.0, 0.0, 0.0)).unwrap();
    let hole = Solid::cylinder(mm(5.0), mm(20.0), at(0.0, 0.0, 0.0)).unwrap();
    let hub = block([20.0, 20.0, 10.0], [0.0, 0.0, 5.0])
        .cut(&hole)
        .unwrap();
    let [hub, shaft] = both(&hub, &shaft, Move::NONE);
    let fit = PartFit::press(&hub, &shaft).unwrap();
    let all = outcomes(&design(vec![hub, shaft], vec![fit]));
    let [CertificateOutcome::Unsupported(own)] = &all[..] else {
        panic!("{}", told(&all));
    };
    assert_eq!(own.reason, UnsupportedReason::Pressed);
}

/// A design that the checks refuse still has its witnesses
#[test]
fn a_refused_design_can_be_asked_too() {
    let cube = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let [a, b] = both(&cube, &cube.moved(at(9.0, 0.0, 0.0)).unwrap(), Move::NONE);
    let design = Design::new(&Printer::unmeasured(), vec![a, b], vec![], vec![]).unwrap();
    let refused = design.verify(&Exceptions::none()).unwrap_err();
    let tally = refused.certificates().unwrap().tally();
    assert_eq!(
        [tally.certified, tally.refuted, tally.unsupported],
        [0, 1, 0]
    );
}

#[test]
fn a_search_ends_with_the_budget() {
    let cube = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let [a, b] = both(&cube, &cube.moved(at(20.0, 0.0, 0.0)).unwrap(), Move::NONE);
    let design = design(vec![a, b], vec![]);
    let budget = Budget::new().time(Duration::ZERO);
    let ended = budget.run(|| design.certificates()).unwrap_err();
    assert_eq!(ended.code.as_str(), "budget");
}

/// Another export of the same design with other numbers is not the one that was certified
#[test]
fn a_certificate_does_not_fit_another_design() {
    let cube = block([10.0, 10.0, 10.0], [0.0, 0.0, 5.0]);
    let of = |x: f64| {
        let [a, b] = both(&cube, &cube.moved(at(x, 0.0, 0.0)).unwrap(), Move::NONE);
        design(vec![a, b], vec![])
    };
    let folder = TempDir::new().unwrap();
    of(10.01).export(folder.path()).unwrap();
    let file = folder.path().join("certificate.json");
    fs::write(&file, of(10.5).certificates().unwrap().text()).unwrap();
    let report = check_certificate(folder.path(), &file, &Limits::USUAL);
    assert!(!report.is_ok_and(|own| own.is_certified()));
}
