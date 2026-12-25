//! What a model hears about inlays, and about details that a printer cannot draw

use std::f64::consts::{PI, TAU};

use feruscad::{
    Angle, Body, Budget, Color, Design, Direction, Drawing, Exceptions, Fault, FaultCode,
    FaultPlace, Filament, Font, Grip, HeightMap, Inlay, InlayLip, Length, Loop, Nozzle, Part,
    Plane, Point3, PrintedFace, Printer, Quantity, Result, Skin, Solid, Texture, TextureSpan,
    Textured, degrees, mm,
};

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

fn rod(radius: f64, height: f64) -> Solid {
    Solid::cylinder(mm(radius), mm(height), Point3::ORIGIN).unwrap()
}

/// A plate of 30 by 30 by 4 mm whose upper face lies at a height of 4 mm
fn plate() -> Solid {
    Solid::block(mm(30.0), mm(30.0), mm(4.0), at(0.0, 0.0, 2.0)).unwrap()
}

fn top(part: &Solid) -> Skin {
    part.skin_at(at(0.0, 0.0, 4.0), Direction::Y).unwrap()
}

fn ring(outer: f64, inner: f64) -> Drawing {
    let disk = |r: f64| Loop::circle(mm(r)).unwrap().drawing();
    disk(outer).cut(&disk(inner)).unwrap()
}

fn bar(width: f64, height: f64) -> Drawing {
    Loop::rectangle(mm(width), mm(height)).unwrap().into()
}

fn lip(width: f64, below: f64) -> InlayLip {
    InlayLip {
        width: mm(width),
        below: mm(below),
    }
}

#[track_caller]
fn fault<T: std::fmt::Debug>(made: Result<T>, code: FaultCode) -> Fault {
    let fault = made.unwrap_err();
    assert_eq!(fault.code, code, "{fault}");
    assert!(!fault.hints.is_empty(), "{fault}");
    fault
}

/// Asserts what a fault found, and gives what would have worked
#[track_caller]
fn what_works(fault: &Fault, asked: f64) -> Length {
    let found: Length = fault.measured.unwrap().typed().unwrap();
    assert!((found - mm(asked)).abs() < mm(1e-3), "{fault}");
    fault.required.unwrap().typed().unwrap()
}

#[test]
fn a_part_with_an_inlay_goes_to_the_printer_as_two_bodies() {
    let part = rod(15.0, 30.0);
    let on = part.skin_at(at(0.0, -15.0, 15.0), Direction::Z).unwrap();
    let inlay = Inlay::new(mm(2.0)).with_lip(lip(1.0, 0.8));
    let made = part.inlaid(&ring(6.0, 3.0), &on, inlay).unwrap();
    let both = made.body.volume() + made.inlay.volume();
    assert!((both - part.volume()).in_mm3().abs() < 1e-3);
    // the exact shape is a band between radii of 15 and 13 mm, wider below 14.2 mm
    let exact = PI * (27.0 * 23.36 + 45.0 * 32.64) / 30.0;
    let volume = made.inlay.volume().in_mm3();
    assert!((volume / exact - 1.0).abs() < 0.005, "{volume}");

    let ink = |slot, name, color| Filament::new(slot, name, color).unwrap();
    let bodies = vec![
        Body::new(
            "knob",
            &made.body,
            &ink(1, "white", Color::rgb(255, 255, 255)),
        )
        .unwrap(),
        Body::new("ring", &made.inlay, &ink(2, "red", Color::rgb(200, 0, 0))).unwrap(),
    ];
    let whole = Part::of_bodies("knob", bodies).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![whole], vec![], vec![]).unwrap();
    // two bodies that share material are refused here
    let open: Vec<String> = match design.verify(&Exceptions::none()) {
        Ok(_) => vec![],
        Err(refused) => refused.report.open().map(|a| a.text.clone()).collect(),
    };
    assert_eq!(open, [""; 0]);
}

#[test]
fn an_inlay_that_does_not_fit_hears_what_does() {
    let part = plate();
    let on = top(&part);
    let made = |d: &Drawing, inlay: Inlay| part.inlaid(d, &on, inlay);
    let held = Inlay::new(mm(2.0)).with_lip(lip(1.0, 1.0));
    assert!(made(&ring(5.0, 1.5), held).is_ok());

    // the plate has 4 mm, and what works is found although a lip needs more than 1 mm
    let deep = Inlay {
        depth: mm(6.0),
        ..held
    };
    let through = fault(made(&ring(5.0, 1.5), deep), FaultCode::ThroughWall);
    let works = what_works(&through, 6.0);
    assert!(works > mm(3.9) && works < mm(4.0), "{works}");
    let deepest = Inlay {
        depth: works,
        ..held
    };
    assert!(made(&ring(5.0, 1.5), deepest).is_ok());

    // the lip closes the hole of the ring, so the middle hangs on nothing
    let closed = Inlay::new(mm(2.0)).with_lip(lip(1.6, 1.0));
    let loose = fault(made(&ring(5.0, 1.5), closed), FaultCode::LoosePiece);
    assert!(matches!(loose.place, Some(FaultPlace::Space(p)) if p.z > mm(2.9)));
    // the bar fits, but its lip does not
    let wide = Inlay::new(mm(2.0)).with_lip(lip(1.5, 1.0));
    assert!(made(&bar(28.0, 6.0), Inlay::new(mm(2.0))).is_ok());
    fault(made(&bar(28.0, 6.0), wide), FaultCode::OffFace);

    let low = Inlay::new(mm(2.0)).with_lip(lip(1.0, 2.0));
    let low = fault(made(&ring(5.0, 1.5), low), FaultCode::OutOfRange);
    assert_eq!(what_works(&low, 2.0), mm(1.99));
    for none in [lip(0.0, 1.0), lip(1.0, 0.0), lip(f64::NAN, 1.0)] {
        let none = Inlay::new(mm(2.0)).with_lip(none);
        fault(made(&ring(5.0, 1.5), none), FaultCode::NotPositive);
    }
    fault(
        made(&ring(5.0, 1.5), Inlay::new(mm(0.0))),
        FaultCode::BadSize,
    );
}

#[test]
fn an_inlay_falls_onto_a_part_of_any_shape() {
    let egg = Solid::sphere(mm(20.0), Point3::ORIGIN).unwrap();
    let above = Plane::facing(at(0.0, 0.0, 30.0), Direction::Z).unwrap();
    let made = egg
        .inlaid_along(&bar(10.0, 6.0), above, Inlay::new(mm(2.0)))
        .unwrap();
    let both = made.body.volume() + made.inlay.volume();
    assert!((both - egg.volume()).in_mm3().abs() < 1e-3);
    // straight sides keep the outline, and the floor is a ball of 18 mm
    let bounds = made.inlay.bounds();
    assert!((bounds.high().x - mm(5.0)).abs() < mm(1e-6), "{bounds:?}");
    let corner = (18.0_f64 * 18.0 - 34.0).sqrt();
    assert!((bounds.low().z - mm(corner)).abs() < mm(0.03), "{bounds:?}");
    let lean = egg.inlaid_along(&bar(30.0, 6.0), above, Inlay::new(mm(2.0)));
    let lean = fault(lean, FaultCode::TooSteep);
    assert_eq!(lean.required, Some(Quantity::number(1.25)));
}

fn font() -> Font {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fonts/inter/Inter-Bold-subset.ttf"
    );
    Font::parse(&std::fs::read(path).unwrap()).unwrap()
}

#[test]
fn a_text_that_is_too_small_for_the_printer_is_reported_with_the_stroke() {
    let usual = Nozzle::STANDARD;
    let large = font().draw("MAX", mm(9.0)).unwrap();
    assert_eq!(usual.check_drawing(&large), Ok(()));
    let small = font().draw("FerusCAD", mm(8.0)).unwrap();
    let thin = fault(usual.check_drawing(&small), FaultCode::Unprintable);
    let found = usual.legibility(&small).unwrap().thinnest_stroke;
    assert!(found.width > mm(0.38) && found.width < mm(0.40));
    assert_eq!(what_works(&thin, found.width.in_mm()), mm(0.5));
    assert_eq!(thin.place, Some(FaultPlace::Drawing(found.at)));
    // a finer nozzle draws it
    let fine = Nozzle::new(mm(0.2), mm(0.1)).unwrap();
    assert_eq!(fine.check_drawing(&small), Ok(()));

    // two blocks with 0.3 mm between them
    let pair = bar(5.0, 5.0)
        .join(&bar(5.0, 5.0).moved((mm(5.3), mm(0.0))).unwrap())
        .unwrap();
    let closed = fault(usual.check_drawing(&pair), FaultCode::Unprintable);
    assert_eq!(what_works(&closed, 0.3), mm(0.5));
    assert!(
        matches!(closed.place, Some(FaultPlace::Drawing(p)) if (p.x - mm(2.65)).abs() < mm(0.01))
    );

    let none = Nozzle::new(mm(0.4), mm(0.5)).unwrap_err();
    assert_eq!(none.code, FaultCode::OutOfRange);
}

#[test]
fn a_height_that_does_not_show_or_hangs_in_the_air_is_reported() {
    let usual = Nozzle::STANDARD;
    let (up, upright) = (PrintedFace::Up, PrintedFace::Upright);
    for (height, face, works) in [
        (0.4, up, None),
        (0.3, up, Some(0.4)),
        (3.0, up, None),
        (0.2, upright, Some(0.225)),
        (0.8, upright, None),
        (1.5, upright, Some(0.9)),
    ] {
        let found = usual.check_relief(mm(height), face);
        match works {
            None => assert_eq!(found, Ok(()), "{height} {face:?}"),
            Some(works) => {
                let fault = fault(found, FaultCode::Unprintable);
                let size = what_works(&fault, height);
                assert!((size - mm(works)).abs() < mm(1e-9), "{fault}");
                assert_eq!(usual.check_relief(size, face), Ok(()));
            }
        }
    }
}

#[test]
fn a_grip_that_a_line_fills_is_reported() {
    let part = rod(18.0, 30.0);
    let on = part.skin_at(at(0.0, -18.0, 15.0), Direction::Z).unwrap();
    let check = |pitch: f64, depth: f64, pattern| {
        let grip = Grip {
            pattern,
            pitch: mm(pitch),
            depth: mm(depth),
            ..Grip::new(mm(20.0))
        };
        Nozzle::STANDARD.check_grip(&part.gripped(&on, grip).unwrap())
    };
    use feruscad::GripPattern::{Diamond, Straight};
    assert_eq!(check(2.0, 0.6, Diamond(degrees(30.0))), Ok(()));
    let fine = fault(check(0.7, 0.3, Straight), FaultCode::Unprintable);
    assert!((what_works(&fine, TAU * 18.0 / 162.0) - mm(0.9)).abs() < mm(1e-9));
    let steep = fault(
        check(2.0, 0.8, Diamond(degrees(60.0))),
        FaultCode::Unprintable,
    );
    let found: Angle = steep.measured.unwrap().typed().unwrap();
    assert!(found > degrees(45.0), "{steep}");
    assert_eq!(steep.required, Some(degrees(45.0).into()));
    let full = fault(check(1.0, 1.2, Straight), FaultCode::Unprintable);
    let left: Length = full.measured.unwrap().typed().unwrap();
    assert!(left < mm(0.55), "{full}");
}

#[test]
fn a_texture_that_a_line_smooths_is_reported() {
    let part = rod(6.0, 20.0);
    let on = part.skin_at(at(0.0, -6.0, 10.0), Direction::Z).unwrap();
    let wave = |x: f64| 1.0 - 2.0 * (x - 0.5).abs();
    let map = HeightMap::from_formula(24, 4, |x, _| wave(x)).unwrap();
    let print = |copies: usize, relief: f64| {
        let texture = Texture {
            cell: mm(0.1),
            relief: mm(relief),
            ..Texture::new(TextureSpan::Around(copies), mm(3.0))
        };
        part.raised_texture(&map, &on, texture).unwrap()
    };
    let check = |t: &Textured| Nozzle::STANDARD.check_texture(t, PrintedFace::Upright);
    assert_eq!(check(&print(6, 0.6)), Ok(()));
    // waves of 0.8 mm for a line of 0.45 mm
    let smooth = print(47, 0.6);
    let lost = fault(check(&smooth), FaultCode::Unprintable);
    let left = Nozzle::STANDARD
        .texture(&smooth, PrintedFace::Upright)
        .detail_left;
    assert!(left < 0.3);
    assert_eq!(lost.measured, Some(Quantity::number(left)));
    let flat = fault(check(&print(6, 0.15)), FaultCode::Unprintable);
    assert_eq!(flat.required, Some(mm(0.225).into()));
}

/// The shortest way from the corners of a piece to a body
fn gap(piece: &Solid, body: &Solid) -> Length {
    let topology = piece.topology().unwrap();
    let to = |p: Point3| body.nearest_to(p).unwrap().distance_to(p);
    let corners = topology.corners().into_iter().map(|c| to(c.at()));
    corners.fold(mm(f64::INFINITY), Length::min)
}

#[test]
fn a_piece_that_goes_in_later_has_the_same_gap_all_around() {
    let part = plate();
    let on = top(&part);
    let inlay = Inlay::new(mm(2.0)).with_gap(mm(0.15));
    let made = part.inlaid(&bar(12.0, 8.0), &on, inlay).unwrap();
    // the room keeps the size of the drawing, and the piece is flush with the face
    let taken = (part.volume() - made.body.volume()).in_mm3();
    assert!((taken - 12.0 * 8.0 * 2.0).abs() < 1e-6, "{taken}");
    let volume = made.inlay.volume().in_mm3();
    assert!((volume - 11.7 * 7.7 * 1.85).abs() < 1e-6, "{volume}");
    assert_eq!(made.inlay.bounds().high().z, mm(4.0));
    assert!((gap(&made.inlay, &made.body) - mm(0.15)).abs() < mm(1e-9));

    // on a ball both sides fall straight down, and the floors are balls of 18 and 18.2 mm
    let egg = Solid::sphere(mm(20.0), Point3::ORIGIN).unwrap();
    let above = Plane::facing(at(0.0, 0.0, 30.0), Direction::Z).unwrap();
    let inlay = Inlay::new(mm(2.0)).with_gap(mm(0.2));
    let made = egg.inlaid_along(&bar(10.0, 6.0), above, inlay).unwrap();
    let least = gap(&made.inlay, &made.body);
    assert!((least - mm(0.2)).abs() < mm(0.02), "{least}");
}

#[test]
fn a_gap_that_swallows_a_stroke_or_the_inlay_is_refused() {
    let part = plate();
    let on = top(&part);
    let made = |d: &Drawing, gap: f64| {
        let inlay = Inlay::new(mm(1.0)).with_gap(mm(gap));
        part.inlaid(d, &on, inlay)
    };
    let cross = bar(12.0, 4.0).join(&bar(0.5, 12.0)).unwrap();
    assert!(made(&cross, 0.2).is_ok());
    let lost = fault(made(&cross, 0.3), FaultCode::InsetTooLarge);
    assert!(
        (what_works(&lost, 0.3) - mm(0.24)).abs() < mm(1e-3),
        "{lost}"
    );
    assert!(matches!(lost.place, Some(FaultPlace::Drawing(p)) if p.x.abs() < mm(0.01)));
    // two triangles that overlap at their tips part there, and no two edges face each other
    let tip = |way: f64| {
        let corner = |x: f64, y: f64| feruscad::Point2::new(mm(way * x), mm(y));
        let corners = [corner(-0.2, 0.0), corner(6.0, -6.0), corner(6.0, 6.0)];
        Drawing::from(Loop::polygon(&corners).unwrap())
    };
    let bow = tip(1.0).join(&tip(-1.0)).unwrap();
    assert!(made(&bow, 0.1).is_ok());
    fault(made(&bow, 0.3), FaultCode::InsetTooLarge);
    let deep = fault(made(&bar(8.0, 8.0), 1.0), FaultCode::OutOfRange);
    assert_eq!(what_works(&deep, 1.0), mm(0.99));
    fault(made(&bar(8.0, 8.0), 0.0), FaultCode::NotPositive);
}

#[test]
fn a_size_that_does_not_fit_names_one_that_does() {
    let part = plate();
    let on = top(&part);
    let made = |depth: f64, gap: f64| {
        let inlay = Inlay::new(mm(depth)).with_gap(mm(gap));
        part.inlaid(&bar(8.0, 8.0), &on, inlay)
    };
    // no depth at all, whatever the gap
    for depth in [0.0, -1.0, f64::NAN, f64::NEG_INFINITY] {
        for gap in [0.2, 2.0] {
            let bad = fault(made(depth, gap), FaultCode::BadSize);
            assert!(bad.subject.contains("depth"), "{bad}");
        }
        let kept = Inlay::new(mm(depth)).with_lip(lip(0.5, 0.3));
        fault(part.inlaid(&bar(8.0, 8.0), &on, kept), FaultCode::BadSize);
    }
    // the gap can shrink
    let deep = fault(made(1.0, 1.0), FaultCode::OutOfRange);
    assert_eq!(what_works(&deep, 1.0), mm(0.99));
    assert!(made(1.0, 0.99).is_ok());
    // nothing is left of a depth of one step, so the inlay has to be deeper
    let thin = fault(made(0.01, 0.2), FaultCode::OutOfRange);
    assert!(thin.subject.contains("depth"), "{thin}");
    assert_eq!(what_works(&thin, 0.01), mm(0.21));
    assert!(!thin.to_string().contains("0000"), "{thin}");
    assert!(made(0.21, 0.2).is_ok());
    let low = Inlay::new(mm(0.01)).with_lip(lip(0.5, 0.3));
    let low = fault(part.inlaid(&bar(8.0, 8.0), &on, low), FaultCode::OutOfRange);
    assert_eq!(what_works(&low, 0.01), mm(0.31));
    // a stroke that no gap leaves anything of names no gap
    let hair = part.inlaid(&bar(8.0, 0.015), &on, Inlay::new(mm(1.0)).with_gap(mm(0.2)));
    let hair = fault(hair, FaultCode::InsetTooLarge);
    assert!(hair.required.is_none(), "{hair}");
}

#[test]
fn a_used_up_budget_says_so_wherever_it_ends() {
    let spent = Budget::new().time(std::time::Duration::ZERO).run(|| {
        let inner = Nozzle::STANDARD.legibility(&bar(100.0, 80.0));
        assert_eq!(inner.unwrap_err().code, FaultCode::OverBudget);
        Ok(())
    });
    assert_eq!(spent.unwrap_err().code, FaultCode::OverBudget);
}
