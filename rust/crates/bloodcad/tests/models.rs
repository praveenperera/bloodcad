//! What a model can do with the SDK, and what is refused

use bloodcad::{
    Area, Body, Clearance, Color, Density, Design, Direction, Dovetails, Drawing, Exceptions,
    FaultCode, FaultPlace, Filament, Fit, Joint, Length, Loop, Mass, Move, Part, PartFit, Path,
    Pins, Plane, Point2, Point3, Printer, Requirement, Result, Seam, Solid, Subject, Verdict,
    Volume, degrees, mm, polar,
};

fn block(x: f64, y: f64, z: f64) -> Solid {
    Solid::block(mm(x), mm(y), mm(z), Point3::ORIGIN).unwrap()
}

fn code<T: std::fmt::Debug>(made: Result<T>) -> FaultCode {
    made.unwrap_err().code
}

#[test]
fn a_ring_sector_becomes_a_solid() {
    let (inner, outer, half) = (mm(520.0), mm(580.0), degrees(32.0));
    let ring = Path::start(polar(inner, -half))
        .and_then(|p| p.line(polar(outer, -half)))
        .and_then(|p| p.arc((outer, mm(0.0)), polar(outer, half)))
        .and_then(|p| p.line(polar(inner, half)))
        .and_then(|p| p.arc((inner, mm(0.0)), polar(inner, -half)))
        .and_then(|p| p.close())
        .unwrap();
    let area = std::f64::consts::PI * (580.0 * 580.0 - 520.0 * 520.0) * 64.0 / 360.0;
    assert!((ring.area().in_mm2() - area).abs() < 1e-6);
    let s = ring
        .extrude(mm(35.0))
        .unwrap()
        .moved((mm(0.0), mm(0.0), mm(2.0)))
        .unwrap();
    assert!((s.volume().in_mm3() / (area * 35.0) - 1.0).abs() < 1e-4);
    assert_eq!(
        (s.bounds().low().z, s.bounds().high().z),
        (mm(2.0), mm(37.0))
    );
}

#[test]
fn an_outline_that_crosses_itself_never_becomes_a_loop() {
    let corners = [(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]
        .map(|(x, y)| Point2::new(mm(x), mm(y)));
    let fault = Loop::polygon(&corners).unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::CrossesItself, "polygon")
    );
    let Some(FaultPlace::Drawing(place)) = fault.place else {
        panic!("no place in {fault}")
    };
    assert!(place.distance_to(Point2::new(mm(5.0), mm(5.0))) < mm(8.0));
    assert_eq!(
        code(Path::start((mm(0.0), mm(f64::NAN)))),
        FaultCode::OutOfReach
    );
    assert_eq!(code(Loop::circle(mm(0.0))), FaultCode::Degenerate);
}

#[test]
fn drawings_with_holes_know_their_size() {
    let hole = Loop::circle(mm(2.0)).unwrap();
    let plate: Drawing = Loop::rounded_rectangle(mm(20.0), mm(10.0), mm(3.0))
        .unwrap()
        .with_holes(&[hole])
        .unwrap();
    let pi = std::f64::consts::PI;
    assert!((plate.area().in_mm2() - (200.0 - (4.0 - pi) * 9.0 - 4.0 * pi)).abs() < 1e-9);
    assert_eq!(
        (plate.bounds().width(), plate.bounds().height()),
        (mm(20.0), mm(10.0))
    );
    let moved = plate.moved((mm(30.0), mm(4.0))).unwrap();
    assert!((plate.distance_to(&moved) - mm(10.0)).abs() < mm(1e-9));
    assert_eq!(moved.centered().unwrap().bounds().center(), Point2::ORIGIN);
    let big = Loop::circle(mm(6.0)).unwrap();
    assert_eq!(
        code(
            Loop::rectangle(mm(20.0), mm(10.0))
                .unwrap()
                .with_holes(&[big])
        ),
        FaultCode::CrossesItself
    );
}

#[test]
fn a_model_goes_all_the_way_to_a_report() {
    let printer = Printer::unmeasured();
    let base = Part::new("base", &block(60.0, 40.0, 25.0)).unwrap();
    let lid = Part::new("lid", &block(56.0, 36.0, 4.0)).unwrap();
    let lid = lid
        .with_print(Move::turn(degrees(180.0), Direction::X))
        .unwrap();
    let beside = PartFit::clearance(&base, &lid, Fit::Sliding)
        .unwrap()
        .pulled((mm(0.0), mm(0.0), mm(2.0)))
        .unwrap();
    let light = Requirement::mass_at_most(&lid, Mass::grams(10.5), Density::grams_per_cm3(1.24));
    let small = Requirement::fits_in(&base, (mm(60.0), mm(39.0), mm(25.0)));
    let design = Design::new(&printer, vec![base, lid], vec![beside], vec![light, small]).unwrap();

    let refused = design.clone().verify(&Exceptions::none()).unwrap_err();
    let found = |subject, part: &str| {
        let is_it = |a: &&bloodcad::Answer| a.subject == subject && a.parts[0].as_str() == part;
        refused.report.answers.iter().find(is_it).unwrap().verdict
    };
    assert_eq!(
        (found(Subject::Sound, "lid"), found(Subject::Bed, "base")),
        (Verdict::Holds, Verdict::Holds)
    );
    // 8064 mm³ at 1.24 g/cm³ are 9.999 g
    assert_eq!(
        (found(Subject::Mass, "lid"), found(Subject::Size, "base")),
        (Verdict::Holds, Verdict::Fails)
    );
    assert_eq!(found(Subject::Fit, "base"), Verdict::NotSupported);

    let open = ["printing:base", "printing:lid", "fit:base+lid", "size:base"];
    let verified = design.clone().verify(&Exceptions::named(open)).unwrap();
    assert_eq!(verified.report().exceptions, open);
    assert_eq!(verified.report().digest, design.digest());
    assert!(
        design
            .clone()
            .verify(&Exceptions::named(open[1..].to_vec()))
            .is_err()
    );
}

#[test]
fn any_change_gives_another_digest() {
    let printer = Printer::unmeasured();
    let design = |x: f64, printer: &Printer| {
        let part = Part::new("base", &block(x, 40.0, 25.0)).unwrap();
        Design::new(printer, vec![part], vec![], vec![]).unwrap()
    };
    let first = design(60.0, &printer).digest();
    assert_eq!(first, design(60.0, &printer).digest());
    assert_eq!(first.to_string().len(), 64);
    let measured = printer.clone().with_gap(Fit::Loose, mm(0.35)).unwrap();
    let inputs = vec![("width".into(), "60mm".into())];
    let others = [
        design(60.000_001, &printer),
        design(60.0, &measured),
        design(60.0, &printer).with_inputs(inputs),
    ];
    assert!(others.iter().all(|d| d.digest() != first));
}

#[test]
fn a_design_refuses_what_does_not_go_together() {
    let printer = Printer::unmeasured();
    let a = Part::new("a", &block(10.0, 10.0, 10.0)).unwrap();
    let b = Part::new("b", &block(5.0, 5.0, 5.0)).unwrap();
    let design = |parts, fits| Design::new(&printer, parts, fits, vec![]);
    assert_eq!(code(design(vec![], vec![])), FaultCode::BadCount);
    assert_eq!(
        code(design(vec![a.clone(), a.clone()], vec![])),
        FaultCode::NameTaken
    );
    let fit = PartFit::rests_on(&b, &a).unwrap();
    assert_eq!(
        code(design(vec![a.clone()], vec![fit])),
        FaultCode::UnknownPart
    );
    assert_eq!(
        code(PartFit::clearance(&a, &a, Fit::Loose)),
        FaultCode::BadOptions
    );
    assert_eq!(
        code(PartFit::clearance(&a, &b, Fit::Press)),
        FaultCode::NoGap
    );
    assert!(Clearance::new(mm(0.2) - mm(0.2)).is_err());
    assert_eq!(
        code(Part::new("Left Door", &block(1.0, 1.0, 1.0))),
        FaultCode::BadName
    );
    assert_eq!(
        code(a.with_print(Move::stretch(2.0, 1.0, 1.0, Point3::ORIGIN))),
        FaultCode::BadOptions
    );

    let ink = |slot, name| Filament::new(slot, name, Color::rgb(1, 2, 3));
    assert_eq!(code(ink(33, "white")), FaultCode::BadSlot);
    let bodies = [("one", "white"), ("two", "black")];
    let bodies = bodies.map(|(name, color)| {
        Body::new(name, &block(1.0, 1.0, 1.0), &ink(1, color).unwrap()).unwrap()
    });
    assert_eq!(
        code(design(
            vec![Part::of_bodies("sign", bodies.to_vec()).unwrap()],
            vec![]
        )),
        FaultCode::BadSlot
    );
}

#[test]
fn a_length_needs_so_many_pieces() {
    let printer = Printer::unmeasured();
    let pins = Joint::Pins(Pins {
        diameter: mm(5.0),
        depth: mm(12.0),
        ..Pins::default()
    });
    let tails = Joint::Dovetails(Dovetails {
        depth: mm(4.0),
        count: 2,
        ..Dovetails::along(-Direction::Z)
    });
    // 246 mm of the bed are free, and tails take 4 mm off them
    let pieces = [246.0, 246.1, 484.5, 492.0].map(|x| {
        (
            printer.pieces_for(mm(x), &pins),
            printer.pieces_for(mm(x), &tails),
        )
    });
    assert_eq!(pieces, [(1, 1), (2, 2), (2, 3), (2, 3)]);
    let cut = Plane::facing(Point3::ORIGIN, Direction::Y).unwrap();
    assert_eq!(
        code(Seam::new(
            cut,
            Joint::Pins(Pins {
                depth: Length::ZERO,
                ..Pins::default()
            })
        )),
        FaultCode::NotPositive
    );
    let whole = Part::split("channel", &block(9.0, 9.0, 9.0), vec![]).unwrap();
    assert!(whole.seams().is_empty());
    let split = Part::split(
        "channel",
        &block(9.0, 9.0, 9.0),
        vec![Seam::new(cut, tails).unwrap()],
    )
    .unwrap();
    assert_eq!(split.with_most_reach(mm(2.5)).unwrap().seams().len(), 1);
}

#[test]
fn a_printer_keeps_its_gaps_in_order() {
    let printer = Printer::unmeasured();
    assert_eq!(
        Fit::ALL.map(|f| printer.gap(f).in_mm()),
        [0.0, 0.1, 0.2, 0.3]
    );
    assert_eq!(printer.gap(Clearance::new(mm(0.45)).unwrap()), mm(0.45));
    let fault = printer.clone().with_gap(Fit::Snug, mm(0.25)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert_eq!(
        code(printer.clone().with_gap(Fit::Snug, mm(0.01))),
        FaultCode::OutOfRange
    );
    let measured = printer.with_gap(Fit::Press, mm(-0.05)).unwrap();
    assert_eq!(
        (measured.gap(Fit::Press), measured.defaults().len()),
        (mm(-0.05), 9)
    );
}

#[test]
fn solids_join_cut_and_share() {
    let (a, b) = (block(20.0, 10.0, 6.0), block(4.0, 30.0, 6.0));
    let overlap = 4.0 * shared_width(&a, &b) * 6.0;
    let volume = |made: Result<Solid>| made.unwrap().volume().in_mm3();
    let near = |found: f64, wanted: f64| assert!((found - wanted).abs() < 1e-9, "{found}");
    near(volume(a.join(&b)), 1200.0 + 720.0 - overlap);
    near(volume(a.cut(&b)), 1200.0 - overlap);
    near(volume(a.common(&b)), overlap);
    let away = b.moved((mm(100.0), mm(0.0), mm(0.0))).unwrap();
    let fault = a.common(&away).unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::NothingLeft, "common part")
    );
    assert_eq!(code(a.cut(&a)), FaultCode::NothingLeft);
}

/// How far two blocks overlap along y
fn shared_width(a: &Solid, b: &Solid) -> f64 {
    let (a, b) = (a.bounds(), b.bounds());
    (a.high().y.in_mm().min(b.high().y.in_mm())) - a.low().y.in_mm().max(b.low().y.in_mm())
}

#[test]
fn drawings_join_cut_share_and_grow() {
    let pi = std::f64::consts::PI;
    let disc = Loop::circle(mm(3.0)).unwrap().drawing();
    let bar = Loop::rectangle(mm(20.0), mm(2.0)).unwrap().drawing();
    let area = |made: Result<Drawing>| made.unwrap().area().in_mm2();
    let shared = area(disc.common(&bar));
    assert!((area(disc.join(&bar)) - (9.0 * pi + 40.0 - shared)).abs() < 1e-9);
    let caps = disc.cut(&bar).unwrap();
    assert_eq!(caps.area_count(), 2);
    assert!((caps.area().in_mm2() - (9.0 * pi - shared)).abs() < 1e-9);
    // round corners, and holes that close
    assert!((area(bar.offset(mm(1.0))) - (40.0 + 44.0 + pi)).abs() < 1e-9);
    assert!((area(disc.offset(mm(-1.0))) - 4.0 * pi).abs() < 1e-9);
    assert_eq!(disc.offset(mm(0.0)).unwrap(), disc);
    assert_eq!(code(bar.offset(mm(-1.0))), FaultCode::NothingLeft);
    let beside = Loop::circle(mm(2.0)).unwrap().moved((mm(5.0), mm(0.0)));
    let fault = disc.join(&beside.unwrap().drawing()).unwrap_err();
    assert_eq!(fault.code, FaultCode::Touching);
    let Some(FaultPlace::Drawing(place)) = fault.place else {
        panic!("no place in {fault}")
    };
    assert!(place.distance_to(Point2::new(mm(3.0), mm(0.0))) < mm(0.01));
}

#[test]
fn a_solid_measures_itself() {
    let s = block(20.0, 10.0, 5.0);
    assert_eq!(
        (s.volume(), s.area()),
        (Volume::mm3(1000.0), Area::mm2(700.0))
    );
    assert!((s.mass(Density::grams_per_cm3(1.24)).in_grams() - 1.24).abs() < 1e-12);
    let turned = s
        .moved(Move::turn(degrees(90.0), Direction::Z).then((mm(1.0), mm(0.0), mm(0.0))))
        .unwrap();
    assert_eq!(
        turned.bounds().size(),
        Point3::new(mm(10.0), mm(20.0), mm(5.0))
    );
    assert_eq!(turned.centroid(), Point3::new(mm(1.0), mm(0.0), mm(0.0)));
}
