//! What a model can do with the SDK, and what is refused

use feruscad::{Basis, Evidence};

use feruscad::{
    Area, Body, Clearance, Color, Density, Design, Direction, Dovetails, Drawing, Exceptions,
    FaultCode, FaultPlace, Filament, Fit, Font, Input, InputValue, Joint, Length, Loop, Mass, Move,
    Part, PartFit, Path, Pins, Plane, Point2, Point3, Printer, Requirement, Result, RoundLetters,
    Seam, Solid, Subject, TextAlign, TextOptions, Verdict, Volume, degrees, mm, polar,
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
    assert!((plate.distance_to(&moved).unwrap() - mm(10.0)).abs() < mm(1e-9));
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
    let light =
        Requirement::mass_at_most(&lid, Mass::grams(10.5), Density::grams_per_cm3(1.24)).unwrap();
    let small = Requirement::fits_in(&base, (mm(60.0), mm(39.0), mm(25.0))).unwrap();
    let design = Design::new(&printer, vec![base, lid], vec![beside], vec![light, small]).unwrap();

    let refused = design.clone().verify(&Exceptions::none()).unwrap_err();
    let found = |subject, part: &str| {
        let is_it = |a: &&feruscad::Answer| a.subject == subject && a.parts[0].as_str() == part;
        refused.report.answers.iter().find(is_it).unwrap().verdict
    };
    assert_eq!(
        (found(Subject::Closed, "lid"), found(Subject::Bed, "base")),
        (
            Verdict::Holds(Basis::Exhaustive),
            Verdict::Holds(Basis::Bounded)
        )
    );
    // 8064 mm³ at 1.24 g/cm³ are 9.999 g
    assert_eq!(
        (
            found(Subject::MassAtMost, "lid"),
            found(Subject::Size, "base")
        ),
        (
            Verdict::Holds(Basis::Bounded),
            Verdict::Fails(Basis::Bounded)
        )
    );
    // the lid is in the middle of the base
    assert_eq!(
        (
            found(Subject::Overlap, "base"),
            found(Subject::Clearance, "base")
        ),
        (
            Verdict::Fails(Basis::Bounded),
            Verdict::Fails(Basis::Bounded)
        )
    );

    let open = ["overlap:base+lid", "clearance:base+lid/0,0,2", "size:base"];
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
    let inputs = vec![Input::new("width", InputValue::Text("60mm".into()))];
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
fn a_part_has_bodies_with_names_of_their_own() {
    let white = Filament::new(1, "PLA white", Color::rgb(255, 255, 255)).unwrap();
    let body = |name| Body::new(name, &block(40.0, 20.0, 3.0), &white);
    let sign = |bodies| Part::of_bodies("sign", bodies).unwrap_err();
    let none = sign(vec![]);
    assert_eq!(
        (none.code, none.to_string().as_str()),
        (
            FaultCode::BadCount,
            "sign: a part has at least one body [bad_count]"
        )
    );
    let same = sign(vec![body("a").unwrap(), body("a").unwrap()]);
    assert_eq!(
        (same.code, same.to_string().as_str()),
        (
            FaultCode::NameTaken,
            "sign: two of its bodies are called \"a\" [name_taken]"
        )
    );
    let strange = body("The plate").unwrap_err();
    assert_eq!(strange.code, FaultCode::BadName);
    assert!(strange.to_string().contains("The plate"), "{strange}");
}

/// Why there is no design of a sign in white and red with a blue stand in the slot of the red
fn taken_slot() -> feruscad::Fault {
    let ink = |slot, name, [r, g, b]: [u8; 3]| Filament::new(slot, name, Color::rgb(r, g, b));
    let white = ink(1, "PLA white", [255, 255, 255]).unwrap();
    let red = ink(2, "PLA red", [200, 20, 20]).unwrap();
    let blue = ink(2, "PETG blue", [0, 0, 255]).unwrap();
    let body = |name, ink| Body::new(name, &block(4.0, 10.0, 0.4), ink).unwrap();
    let sign = Part::of_bodies("sign", vec![body("plate", &white), body("letters", &red)]);
    let stand = Part::new("stand", &block(20.0, 20.0, 5.0)).unwrap();
    let parts = vec![sign.unwrap(), stand.with_filament(&blue).unwrap()];
    Design::new(&Printer::unmeasured(), parts, vec![], vec![]).unwrap_err()
}

#[test]
fn a_slot_stands_for_one_filament_in_all_of_a_design() {
    let refused = taken_slot();
    assert_eq!(
        (refused.code, refused.subject.as_str()),
        (FaultCode::BadSlot, "part stand")
    );
    assert!(refused.reason.starts_with("slot 2 has another name"));
}

#[test]
fn a_slot_that_is_taken_is_refused_with_both_parts_and_their_filaments() {
    let told = taken_slot();
    assert_eq!(
        told.reason,
        "slot 2 has another name or color in part sign: it is \"PLA red\" in #C81414 there, and \"PETG blue\" in #0000FF here"
    );
    let told = told.to_string();
    for words in [
        "stand",
        "sign",
        "PETG blue",
        "#0000FF",
        "PLA red",
        "#C81414",
    ] {
        assert!(told.contains(words), "no {words} in {told}");
    }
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
            printer.pieces_for(mm(x), &pins).unwrap(),
            printer.pieces_for(mm(x), &tails).unwrap(),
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
fn many_drawings_join_and_cut_in_one_step() {
    let hole = Loop::circle(mm(1.0)).unwrap().drawing();
    let holes: Vec<Drawing> = (0..8)
        .map(|i| {
            hole.moved((mm(4.5 * f64::from(i) - 15.75), mm(0.0)))
                .unwrap()
        })
        .collect();
    let plate = Loop::rectangle(mm(40.0), mm(10.0)).unwrap().drawing();
    let pi = std::f64::consts::PI;
    let left = plate.cut_all(&holes).unwrap();
    assert!((left.area().in_mm2() - (400.0 - 8.0 * pi)).abs() < 1e-9);
    let all = Drawing::join_all(&holes).unwrap();
    assert_eq!(all.area_count(), 8);
    assert!((all.area().in_mm2() - 8.0 * pi).abs() < 1e-9);
    // as for solids, one stays as it is, and none leave nothing to join and nothing to cut
    assert_eq!(Drawing::join_all(&holes[..1]).unwrap(), holes[0]);
    assert_eq!(plate.cut_all(&[]).unwrap(), plate);
    assert_eq!(code(Drawing::join_all(&[])), FaultCode::NothingLeft);
}

#[test]
fn a_solid_measures_itself() {
    let s = block(20.0, 10.0, 5.0);
    assert_eq!(
        (s.volume(), s.area()),
        (Volume::mm3(1000.0), Area::mm2(700.0))
    );
    let mass = s.mass(Density::grams_per_cm3(1.24)).unwrap();
    assert!((mass.in_grams() - 1.24).abs() < 1e-12);
    let turned = s
        .moved(Move::turn(degrees(90.0), Direction::Z).then((mm(1.0), mm(0.0), mm(0.0))))
        .unwrap();
    assert_eq!(
        turned.bounds().size(),
        Point3::new(mm(10.0), mm(20.0), mm(5.0))
    );
    assert_eq!(turned.centroid(), Point3::new(mm(1.0), mm(0.0), mm(0.0)));
}

fn inter() -> Font {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fonts/inter");
    let bytes = std::fs::read(format!("{folder}/Inter-Bold-subset.ttf")).unwrap();
    Font::parse(&bytes).unwrap()
}

#[test]
fn a_nameplate_gets_letters_of_an_exact_height() {
    let font = inter();
    let near = |a: Length, b: Length| assert!((a - b).abs() < mm(0.001), "{a} and not {b}");
    let size = font.size_for_capitals(mm(7.0)).unwrap();
    near(font.capital_height(size).unwrap(), mm(7.0));
    let words = font.draw("Hi", size).unwrap();
    near(words.bounds().low().y, mm(0.0));
    near(font.draw("H", size).unwrap().bounds().high().y, mm(7.0));
    // H, i and its dot
    assert_eq!(words.area_count(), 3);

    let room = font.measure("Hi", size, &TextOptions::default()).unwrap();
    assert!(room.width > words.bounds().width() && room.above > mm(7.0) && room.below > mm(0.0));
    near(room.height, room.above + room.below);

    let plate = block(40.0, 12.0, 2.0);
    let letters = words.centered().unwrap().extrude(mm(3.0)).unwrap();
    let raised = plate.join(&letters).unwrap();
    let above = raised.bounds().high().z - plate.bounds().high().z;
    let added = (raised.volume() - plate.volume()).in_mm3();
    assert!(above > mm(0.5));
    assert!((added / (words.area() * above).in_mm3() - 1.0).abs() < 1e-4);
}

#[test]
fn the_options_of_a_text_reach_its_letters() {
    let font = inter();
    let size = mm(10.0);
    let plain = TextOptions::default();
    let bounds = |text, options| font.draw_with(text, size, &options).unwrap().bounds();
    let near = |a: Length, b: Length| assert!((a - b).abs() < mm(0.001), "{a} and not {b}");
    let straight = bounds("HH\nH", plain);
    assert_eq!(font.draw("HH\nH", size).unwrap().bounds(), straight);

    let align = TextAlign::Center;
    let middle = bounds("H", TextOptions { align, ..plain });
    near(middle.low().x, -middle.high().x);
    let line_spacing = 2.0;
    let step = font.measure("H", size, &plain).unwrap().height;
    let wide = bounds(
        "HH\nH",
        TextOptions {
            line_spacing,
            ..plain
        },
    );
    near(straight.low().y - wide.low().y, step);
    let letter_spacing = mm(1.5);
    let loose = bounds(
        "HH\nH",
        TextOptions {
            letter_spacing,
            ..plain
        },
    );
    near(loose.high().x - straight.high().x, mm(1.5));
    let round_letters = RoundLetters::Level;
    let level = bounds(
        "O",
        TextOptions {
            round_letters,
            ..plain
        },
    );
    near(level.high().y, font.capital_height(size).unwrap());
    // both ends of the line turn down, or up inside of the circle
    let bent = |radius| {
        bounds(
            "HHHHH",
            TextOptions {
                align,
                bend: Some(radius),
                ..plain
            },
        )
    };
    assert!(bent(mm(30.0)).low().y < mm(-5.0) && bent(mm(-30.0)).high().y > mm(10.0));
}

#[test]
fn a_text_that_cannot_be_drawn_says_what_helps() {
    let font = inter();
    assert_eq!(
        (font.has('A').unwrap(), font.has('漢').unwrap()),
        (true, false)
    );
    let refused = |text: &str, size: f64| font.draw(text, mm(size)).unwrap_err();
    for (text, size, wanted) in [
        ("A漢", 10.0, FaultCode::MissingGlyph),
        ("A\tB", 10.0, FaultCode::BadText),
        ("e\u{301}", 10.0, FaultCode::BadText),
        (" ", 10.0, FaultCode::BadText),
        ("A", 0.4, FaultCode::BadSize),
        ("A", f64::NAN, FaultCode::BadSize),
        ("WWWWWWWW", 2000.0, FaultCode::OutOfReach),
        (&"A".repeat(10_001), 1.0, FaultCode::TooFine),
    ] {
        let fault = refused(text, size);
        assert_eq!((fault.code, fault.subject.as_str()), (wanted, "text"));
        assert_eq!(fault.hints.len(), 1);
    }
    assert!(refused("A漢", 10.0).reason.contains("U+6F22"));
    let bend = Some(mm(3.0));
    let bent = TextOptions {
        bend,
        ..TextOptions::default()
    };
    assert_eq!(
        code(font.draw_with("AB", mm(10.0), &bent)),
        FaultCode::BadSize
    );

    // a font that is none, a web font, and one that ends too early
    let half = &font.bytes()[..font.bytes().len() / 2];
    for bytes in [b"plain text".as_slice(), b"wOF2 and so on", half] {
        assert_eq!(code(Font::parse(bytes)), FaultCode::BadFont);
    }
}

#[test]
fn many_tools_cut_in_one_step() {
    let plate = block(40.0, 10.0, 2.0);
    let holes: Vec<Solid> = (0..8)
        .map(|i| {
            let at = Point3::new(mm(4.5 * f64::from(i) - 15.75), mm(0.0), mm(-5.0));
            Solid::cylinder(mm(1.0), mm(10.0), at).unwrap()
        })
        .collect();
    let at_once = plate.cut_all(&holes).unwrap();
    let mut one_by_one = plate;
    for hole in &holes {
        one_by_one = one_by_one.cut(hole).unwrap();
    }
    let (a, b) = (at_once.volume().in_mm3(), one_by_one.volume().in_mm3());
    assert!((a - b).abs() < 1e-9, "{a} and {b}");
    // 8 circles of 1 mm in 800 mm3, within what facets leave out
    assert!(
        (a - (800.0 - 16.0 * std::f64::consts::PI)).abs() < 0.2,
        "{a}"
    );
    assert_eq!(code(Solid::join_all(&[])), FaultCode::NothingLeft);
}

#[test]
fn limits_that_are_no_numbers_above_zero_are_refused_where_they_come_in() {
    let part = Part::new("block", &block(9.0, 9.0, 9.0)).unwrap();
    let plastic = Density::grams_per_cm3(1.24);
    let sides = |x| (mm(x), mm(20.0), mm(20.0));
    let wrong = [
        f64::NAN,
        -f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        0.0,
        -1.0,
    ];
    for x in wrong {
        let all = [
            Requirement::volume_at_most(&part, Volume::mm3(x)),
            Requirement::volume_at_least(&part, Volume::mm3(x)),
            Requirement::mass_at_most(&part, Mass::grams(x), plastic),
            Requirement::fits_in(&part, sides(x)),
            Requirement::fits_in(&part, (mm(20.0), mm(20.0), mm(x))),
        ];
        let subjects = [
            "most volume",
            "least volume",
            "most mass",
            "room along x",
            "room along z",
        ];
        for (made, what) in all.into_iter().zip(subjects) {
            let refused = made.unwrap_err();
            assert_eq!(refused.code, FaultCode::NotPositive, "{what} of {x}");
            assert_eq!(refused.subject, format!("part block, {what}"));
        }
        let pieces = Printer::unmeasured().pieces_for(mm(x), &Joint::Flat);
        assert_eq!(code(pieces), FaultCode::NotPositive, "pieces of {x}");
    }
    assert!(Requirement::fits_in(&part, sides(20.0)).is_ok());
}

#[test]
fn a_joint_as_long_as_the_bed_leaves_no_room_for_pieces() {
    let printer = Printer::unmeasured();
    let pins = |depth: f64| {
        let form = Pins {
            depth: mm(depth),
            fixed: true,
            ..Pins::default()
        };
        printer.pieces_for(mm(1000.0), &Joint::Pins(form))
    };
    // 246 mm of the bed are free
    assert_eq!(pins(46.0).unwrap(), 5);
    assert_eq!(pins(245.0).unwrap(), 1000);
    for depth in [245.5, 246.0, 300.0] {
        let refused = pins(depth).unwrap_err();
        assert_eq!(refused.code, FaultCode::OutOfRange, "{depth}");
        assert_eq!(refused.subject, "pieces, joint");
    }
}

#[test]
fn a_named_exception_has_to_be_about_something_and_one_for_many_sizes_may_be_about_nothing() {
    let part = Part::new("base", &block(10.0, 10.0, 10.0)).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let ids = ["bed:base", "bed:bace"];
    let said = "the exception \"bed:bace\" is about no requirement of this design";

    let refused = design.clone().verify(&Exceptions::named(ids)).unwrap_err();
    // all that is wrong is the name
    assert_eq!(refused.report.open().count(), 0);
    assert_eq!(refused.unknown, ["bed:bace"]);
    assert_eq!(
        refused.to_string(),
        format!("the design is not verified\n{said}")
    );
    let noted = |report: &feruscad::Report| report.notes.iter().any(|n| n.text == said);
    assert!(!noted(&refused.report));
    let fault = feruscad::Fault::from(refused);
    assert_eq!(
        (fault.code, fault.reason.as_str()),
        (FaultCode::NotVerified, said)
    );

    let verified = design.clone().verify(&Exceptions::if_there(ids)).unwrap();
    assert!(noted(verified.report()));
    assert!(design.verify(&Exceptions::named(["bed:base"])).is_ok());

    // the mild form still refuses what fails
    let wide = Part::new("base", &block(900.0, 10.0, 10.0)).unwrap();
    let wide = Design::new(&Printer::unmeasured(), vec![wide], vec![], vec![]).unwrap();
    let refused = wide
        .verify(&Exceptions::if_there(["bed:bace"]))
        .unwrap_err();
    assert!(refused.unknown.is_empty() && refused.report.open().count() > 0);
    assert!(noted(&refused.report));
}

#[test]
fn a_report_distinguishes_mesh_checks_bounds_and_probes() {
    let lower = Part::new("lower", &block(20.0, 20.0, 4.0))
        .unwrap()
        .with_most_reach(mm(3.0))
        .unwrap();
    let upper = Part::new("upper", &block(10.0, 10.0, 4.0))
        .unwrap()
        .with_place(Move::shift((mm(0.0), mm(0.0), mm(4.3))))
        .unwrap();
    let fit = PartFit::clearance(&lower, &upper, Clearance::new(mm(0.3)).unwrap()).unwrap();
    let verified = Design::new(
        &Printer::unmeasured(),
        vec![lower, upper],
        vec![fit],
        vec![],
    )
    .unwrap()
    .verify(&Exceptions::none())
    .unwrap();
    let report = verified.report();
    for (subject, wanted) in [
        (Subject::Closed, Evidence::Exhaustive),
        (Subject::Crossing, Evidence::Exhaustive),
        (Subject::Hollows, Evidence::Exhaustive),
        (Subject::Bodies, Evidence::Exhaustive),
        (Subject::Contact, Evidence::Exhaustive),
        (Subject::Foot, Evidence::Exhaustive),
        (Subject::Plates, Evidence::Exhaustive),
        (Subject::Bed, Evidence::Bounded),
        (Subject::Overlap, Evidence::Bounded),
        (Subject::Clearance, Evidence::Bounded),
        (Subject::Overhang, Evidence::Exhaustive),
        (Subject::Reach, Evidence::Exhaustive),
        (Subject::MidAir, Evidence::Sampled),
        (Subject::BodyWidth, Evidence::Sampled),
    ] {
        let answer = report
            .answers
            .iter()
            .find(|a| a.subject == subject)
            .unwrap_or_else(|| panic!("missing {} in {report}", subject.as_str()));
        assert_eq!(answer.evidence(), wanted, "{answer}");
        assert!(!answer.is_proven(), "{answer}");
        assert_eq!(
            answer.holds_with(Evidence::Bounded),
            wanted != Evidence::Sampled,
            "{answer}"
        );
    }
    let default = report
        .notes
        .iter()
        .find(|note| note.text.contains("nobody has measured"))
        .unwrap();
    assert_eq!(default.evidence(), Evidence::None);
}
