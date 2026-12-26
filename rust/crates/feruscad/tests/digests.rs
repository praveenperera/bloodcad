//! What the digest of a design covers, and that it stays the same while the design does

use feruscad::{
    Area, Body, Brim, Clearance, Color, Contributor, Density, Design, Direction, Dovetails,
    FaceName, Filament, Fit, GeometricStack, Input, InputFile, InputValue, Joint, Length,
    ManufacturingTolerance, Mass, Move, Painted, Part, PartFit, PartItem, PartTolerance, Pins,
    Plane, Point2, Point3, PrintEffect, Printer, Relief, Requirement, RestOptions, Result, Seam,
    Sides, Solid, StackLimits, Supports, ToleranceChain, ToleranceStack, Volume, degrees, mm,
};

/// An input as a text that somebody typed
fn typed(name: &str, text: &str) -> Input {
    Input::new(name, InputValue::Text(text.into()))
}

fn block(x: f64) -> Solid {
    Solid::block(mm(x), mm(20.0), mm(10.0), Point3::ORIGIN).unwrap()
}

fn base() -> Part {
    Part::new("base", &block(30.0)).unwrap()
}

fn lid() -> Part {
    Part::new("lid", &block(25.0)).unwrap()
}

fn up(far: f64) -> Point3 {
    Point3::new(mm(0.0), mm(0.0), mm(far))
}

fn spot(x: f64, y: f64) -> Point2 {
    Point2::new(mm(x), mm(y))
}

/// A design of two parts, where the first one is given
fn with_base(base: Part) -> Design {
    Design::new(&Printer::unmeasured(), vec![base, lid()], vec![], vec![]).unwrap()
}

/// The same with another lid
fn with_lid(lid: Part) -> Design {
    Design::new(&Printer::unmeasured(), vec![base(), lid], vec![], vec![]).unwrap()
}

fn bought(color: Color) -> Part {
    let lid = lid().as_reference().unwrap();
    lid.with_color(color).unwrap()
}

fn with_fit(fit: PartFit) -> Design {
    let parts = vec![base(), lid()];
    Design::new(&Printer::unmeasured(), parts, vec![fit], vec![]).unwrap()
}

fn with_rule(rule: Requirement) -> Design {
    let parts = vec![base(), lid()];
    Design::new(&Printer::unmeasured(), parts, vec![], vec![rule]).unwrap()
}

fn with_stack(
    name: &str,
    fit: Fit,
    change: impl Fn(GeometricStack) -> Result<GeometricStack>,
) -> Design {
    let stack = GeometricStack::clearance(name, &base(), &lid(), fit).unwrap();
    with_rule(change(stack).unwrap().into())
}

fn with_printer(printer: &Printer) -> Design {
    Design::new(printer, vec![base(), lid()], vec![], vec![]).unwrap()
}

fn with_joint(joint: Joint, at: f64) -> Design {
    let cut = Plane::facing(Point3::new(mm(at), mm(0.0), mm(0.0)), Direction::X).unwrap();
    let seams = vec![Seam::new(cut, joint).unwrap()];
    with_base(Part::split("base", &block(30.0), seams).unwrap())
}

fn with_ink(slot: u32, name: &str, blue: u8) -> Design {
    let ink = Filament::new(slot, name, Color::rgb(1, 2, blue)).unwrap();
    with_base(base().with_filament(&ink).unwrap())
}

/// A base in two pieces, with a lid on something of it
fn with_cut(item: impl Fn(&Part) -> PartItem) -> Design {
    let cut = Plane::facing(up(0.0), Direction::X).unwrap();
    let seams = vec![Seam::new(cut, Joint::Flat).unwrap()];
    let base = Part::split("base", &block(30.0), seams).unwrap();
    let fit = PartFit::rests_on(&lid(), item(&base)).unwrap();
    Design::new(&Printer::unmeasured(), vec![base, lid()], vec![fit], vec![]).unwrap()
}

/// Designs that differ from each other in one thing each
fn different() -> Vec<Design> {
    let plain = || with_base(base());
    let turn = |angle| Move::turn(degrees(angle), Direction::X);
    let face = FaceName::feature("block");
    let named = || Part::new("base", &block(30.0).named("block").unwrap()).unwrap();
    let clearance = |gap| PartFit::clearance(&base(), &lid(), gap).unwrap();
    let exact = |gap| PartFit::clearance(&base(), &lid(), Clearance::new(mm(gap)).unwrap());
    let on_sides = |sides| clearance(Fit::Sliding).on_sides(sides).unwrap();
    let rest = |down, within| {
        let within = mm(within);
        PartFit::rests_on_with(&base(), &lid(), RestOptions { down, within }).unwrap()
    };
    let on_body = |z| {
        let body = base().body_at(up(z)).unwrap();
        PartFit::clearance(body, &lid(), Fit::Sliding).unwrap()
    };
    let within = |most| Clearance::new(mm(most)).unwrap();
    let density = Density::grams_per_cm3;
    let sizes = |x: f64, y: f64, z: f64| {
        with_rule(Requirement::fits_in(&base(), (mm(x), mm(y), mm(z))).unwrap())
    };
    let pins = |change: fn(&mut Pins)| {
        let mut pins = Pins::default();
        change(&mut pins);
        with_joint(Joint::Pins(pins), 15.0)
    };
    let tails = |change: fn(&mut Dovetails)| {
        let mut tails = Dovetails::along(Direction::Y);
        change(&mut tails);
        with_joint(Joint::Dovetails(tails), 15.0)
    };
    let printer = Printer::unmeasured();
    let bodies = |names: [&str; 2]| {
        let ink = Filament::new(1, "White PETG", Color::rgb(255, 255, 255)).unwrap();
        let far = block(5.0).moved(Move::shift(up(10.0))).unwrap();
        let bodies = [block(30.0), far].into_iter().zip(names);
        let bodies = bodies.map(|(solid, name)| Body::new(name, &solid, &ink).unwrap());
        with_base(Part::of_bodies("base", bodies.collect()).unwrap())
    };
    let prints = |turns: Vec<Move>| {
        let cut = Plane::facing(Point3::new(mm(15.0), mm(0.0), mm(0.0)), Direction::X).unwrap();
        let seams = vec![Seam::new(cut, Joint::Flat).unwrap()];
        let part = Part::split("base", &block(30.0), seams).unwrap();
        with_base(part.with_prints(turns).unwrap())
    };
    let (top, bottom) = (&face.end(), &face.start());
    let ink = |slot: u32| Filament::new(slot, "PETG", Color::rgb(1, 2, slot as u8)).unwrap();
    let painted = |faces: &[&FaceName], inks: &[Filament]| {
        let solid = block(30.0).named("block").unwrap();
        let paint = |shape: Painted, face: &&FaceName| {
            let faces = solid.named_faces(face).unwrap();
            shape.with_face_color(faces, inks[1].color()).unwrap()
        };
        let whole = solid.painted().with_color(inks[0].color());
        let shape = faces.iter().fold(whole, paint);
        let body = Body::painted("base", &shape, inks).unwrap();
        with_base(Part::of_bodies("base", vec![body]).unwrap())
    };
    let sized = |by| PartTolerance::bilateral(mm(by)).unwrap();
    let stacked = |by| {
        with_stack("gap", Fit::Loose, |own| {
            own.tolerance("size", &base(), sized(by))
        })
    };
    let chained = |times: f64, least: f64| {
        let own = Contributor::new("wide", mm(3.0), sized(0.1)).unwrap();
        let chain = ToleranceChain::new("sum", vec![own.times(times).unwrap()]).unwrap();
        let limits = StackLimits::at_least(mm(least)).unwrap();
        with_rule(ToleranceStack::of_chain(chain, limits).into())
    };
    let printed = |printer: &Printer| {
        let hole = ManufacturingTolerance::of(PrintEffect::Hole, printer);
        with_stack("gap", Fit::Loose, |own| {
            own.tolerance("size", &base(), hole)
        })
    };
    vec![
        plain(),
        chained(1.0, 0.0),
        chained(-1.0, 0.0),
        chained(1.0, 0.1),
        stacked(0.1),
        stacked(0.2),
        with_stack("room", Fit::Loose, |own| {
            own.tolerance("size", &base(), sized(0.1))
        }),
        with_stack("gap", Fit::Snug, |own| {
            own.tolerance("size", &base(), sized(0.1))
        }),
        with_stack("gap", Fit::Loose, |own| {
            own.tolerance("size", &lid(), sized(0.1))
        }),
        with_stack("gap", Fit::Loose, |own| {
            own.tolerance("size", &base(), sized(0.1))?.samples(9, 0)
        }),
        with_stack("gap", Fit::Loose, |own| {
            own.tolerance("size", &base(), sized(0.1))?.samples(64, 1)
        }),
        printed(&printer),
        // the same number, which somebody measured
        printed(&printer.clone().with_hole_allowance(mm(0.2)).unwrap()),
        plain().with_name("shelf").unwrap(),
        plain().with_inputs(vec![typed("wide", "30mm")]),
        plain().with_inputs(vec![typed("wide", "31mm")]),
        plain().with_inputs(vec![typed("wide3", "0mm")]),
        with_base(Part::new("base", &block(30.000_001)).unwrap()),
        with_base(Part::new("foot", &block(30.0)).unwrap()),
        bodies(["one", "two"]),
        bodies(["one", "too"]),
        // the filaments of faces
        painted(&[top], &[ink(1), ink(2)]),
        painted(&[top], &[ink(1), ink(3)]),
        painted(&[top, bottom], &[ink(1), ink(2)]),
        painted(&[bottom], &[ink(1), ink(2)]),
        // each option of a part
        with_base(base().with_print(turn(90.0)).unwrap()),
        with_base(base().with_print(turn(180.0)).unwrap()),
        with_base(named().with_bed(&face.side(0, 4)).unwrap()),
        // this is the turn from above, and it follows the shape
        with_base(named().with_bed(&face.end()).unwrap()),
        with_base(base().with_place(turn(90.0)).unwrap()),
        with_base(base().with_plate(1).unwrap()),
        with_base(base().with_plate(2).unwrap()),
        with_base(base().with_spot(1, spot(0.0, 0.0)).unwrap()),
        with_base(base().with_spot(2, spot(0.0, 0.0)).unwrap()),
        with_base(base().with_spot(2, spot(1.0, 0.0)).unwrap()),
        with_base(base().with_spot(2, spot(0.0, 1.0)).unwrap()),
        with_base(base().with_pieces(2).unwrap()),
        with_base(base().with_least_contact(Area::mm2(2.0)).unwrap()),
        with_base(base().with_most_overhang(Area::mm2(2.0)).unwrap()),
        with_base(base().with_most_reach(mm(2.0)).unwrap()),
        with_base(base().with_most_mid_air(2).unwrap()),
        with_base(base().with_least_width(mm(2.0)).unwrap()),
        with_base(base().with_supports(Supports::Everywhere).unwrap()),
        with_base(base().with_supports(Supports::FromBed).unwrap()),
        with_base(base().with_supports(Supports::Off).unwrap()),
        with_base(base().with_brim(Brim::Auto).unwrap()),
        with_base(base().with_brim(Brim::Width(mm(2.0))).unwrap()),
        with_base(base().with_brim(Brim::Width(mm(3.0))).unwrap()),
        with_base(base().with_brim(Brim::Off).unwrap()),
        with_base(base().with_body_gap(Fit::Loose).unwrap()),
        with_base(base().with_body_gap(within(0.2)).unwrap()),
        with_base(base().with_body_gap(within(0.3)).unwrap()),
        with_base(base().with_relief(Relief::ByPrinter).unwrap()),
        with_base(base().with_relief(Relief::By(mm(0.2))).unwrap()),
        with_base(base().with_relief(Relief::By(mm(0.3))).unwrap()),
        // a part that nobody prints, and what it looks like
        with_lid(lid().as_reference().unwrap()),
        with_lid(bought(Color::rgb(0, 0, 0))),
        with_lid(bought(Color::rgb(0, 0, 1))),
        // filaments
        with_ink(1, "Red", 3),
        with_ink(2, "Red", 3),
        with_ink(1, "Rust", 3),
        with_ink(1, "Red", 4),
        // turns of single pieces
        prints(vec![Move::NONE]),
        prints(vec![turn(90.0)]),
        prints(vec![Move::NONE, turn(90.0)]),
        // seams
        with_joint(Joint::Flat, 15.0),
        with_joint(Joint::Flat, 14.0),
        pins(|_| ()),
        pins(|p| p.diameter = mm(5.0)),
        pins(|p| p.depth = mm(5.0)),
        pins(|p| p.count = 1),
        pins(|p| p.wall = mm(2.0)),
        pins(|p| p.gap = Fit::Loose.into()),
        pins(|p| p.gap = Clearance::new(mm(0.2)).unwrap().into()),
        pins(|p| p.upright_holes = true),
        pins(|p| p.fixed = true),
        tails(|_| ()),
        tails(|t| t.slide = Direction::Z),
        tails(|t| t.width = mm(5.0)),
        tails(|t| t.depth = mm(5.0)),
        tails(|t| t.count = 2),
        tails(|t| t.wall = mm(3.0)),
        tails(|t| t.gap = Fit::Loose.into()),
        // fits
        with_fit(PartFit::press(&base(), &lid()).unwrap()),
        with_fit(PartFit::press(&lid(), &base()).unwrap()),
        with_fit(PartFit::rests_on(&base(), &lid()).unwrap()),
        with_fit(clearance(Fit::Sliding)),
        with_fit(clearance(Fit::Loose)),
        with_fit(exact(0.2).unwrap()),
        with_fit(exact(0.3).unwrap()),
        with_fit(clearance(Fit::Sliding).within(within(0.03)).unwrap()),
        with_fit(clearance(Fit::Sliding).pulled(up(2.0)).unwrap()),
        with_fit(clearance(Fit::Sliding).in_round_hole().unwrap()),
        with_fit(on_sides(Sides::Along(Direction::X))),
        with_fit(on_sides(Sides::Along(Direction::Z))),
        with_fit(on_sides(Sides::Around(Direction::Z))),
        with_fit(rest(Direction::X, 0.05)),
        with_fit(rest(Direction::Y, 0.05)),
        with_fit(rest(-Direction::Z, 0.1)),
        with_fit(on_body(0.0)),
        with_cut(|base| base.into()),
        with_cut(|base| base.piece(1).unwrap()),
        with_cut(|base| base.piece(2).unwrap()),
        with_cut(|base| base.pin(1).unwrap()),
        with_fit(PartFit::press_by(&base(), &lid(), mm(0.05)).unwrap()),
        with_fit(PartFit::press_by(&base(), &lid(), mm(0.06)).unwrap()),
        with_fit(
            PartFit::press_by(&base(), &lid(), mm(0.05))
                .unwrap()
                .in_round_hole()
                .unwrap(),
        ),
        with_fit(
            PartFit::press(&base(), &lid())
                .unwrap()
                .in_round_hole()
                .unwrap(),
        ),
        with_fit(on_body(1.0)),
        // requirements
        with_rule(Requirement::volume_at_most(&base(), Volume::mm3(7e3)).unwrap()),
        with_rule(Requirement::volume_at_most(&lid(), Volume::mm3(7e3)).unwrap()),
        with_rule(Requirement::volume_at_most(&base(), Volume::mm3(8e3)).unwrap()),
        with_rule(Requirement::volume_at_least(&base(), Volume::mm3(7e3)).unwrap()),
        with_rule(Requirement::mass_at_most(&base(), Mass::grams(9.0), density(1.2)).unwrap()),
        with_rule(Requirement::mass_at_most(&base(), Mass::grams(8.0), density(1.2)).unwrap()),
        with_rule(Requirement::mass_at_most(&base(), Mass::grams(9.0), density(1.3)).unwrap()),
        sizes(31.0, 32.0, 33.0),
        sizes(32.0, 31.0, 33.0),
        sizes(31.0, 33.0, 32.0),
        // a value of the printer that somebody measured, also when it is the one that was assumed
        with_printer(&printer.clone().with_gap(Fit::Loose, mm(0.35)).unwrap()),
        with_printer(
            &printer
                .clone()
                .with_gap(Fit::Loose, loose(&printer))
                .unwrap(),
        ),
    ]
}

fn loose(printer: &Printer) -> Length {
    printer.gap(Fit::Loose)
}

#[test]
fn everything_that_makes_a_design_another_one_is_in_its_digest() {
    let digests: Vec<String> = different().iter().map(|d| d.digest().to_string()).collect();
    for (i, own) in digests.iter().enumerate() {
        let same = digests[..i].iter().position(|other| other == own);
        assert_eq!(same, None, "design {i} has the digest of that one");
    }
    let again: Vec<String> = different().iter().map(|d| d.digest().to_string()).collect();
    assert_eq!(digests, again);
}

#[test]
fn a_choice_that_is_the_usual_one_changes_no_digest() {
    let asked = base().with_body_gap(Fit::Sliding).unwrap();
    assert_eq!(with_base(asked).digest(), with_base(base()).digest());
}

/// Exports are known by their digest, so it may not change with the code
///
/// Another value here makes every folder that is there already look out of date. If that has to be,
/// change the mark in `digest.rs` too
#[test]
fn the_digest_of_a_design_stays_the_same_in_later_versions() {
    let ink = Filament::new(3, "White PETG", Color::rgb(250, 240, 230)).unwrap();
    let cut = |x: f64, joint| {
        let at = Point3::new(mm(x), mm(0.0), mm(0.0));
        Seam::new(Plane::facing(at, Direction::X).unwrap(), joint).unwrap()
    };
    let seams = vec![
        cut(-40.0, Joint::Pins(Pins::default())),
        cut(0.0, Joint::Flat),
        cut(40.0, Joint::Dovetails(Dovetails::along(Direction::Y))),
    ];
    let bar = Part::split("bar", &block(160.0), seams).unwrap();
    let bar = bar
        .with_filament(&ink)
        .unwrap()
        .with_supports(Supports::FromBed)
        .unwrap();
    let bar = bar.with_brim(Brim::Width(mm(4.0))).unwrap();
    let foot = Part::of_bodies("foot", vec![Body::new("sole", &block(30.0), &ink).unwrap()]);
    let foot = foot.unwrap().with_place(Move::shift(up(-10.2))).unwrap();
    let foot = foot.with_plate(2).unwrap().with_most_mid_air(1).unwrap();
    let sliding = PartFit::clearance(&bar, &foot, Fit::Sliding).unwrap();
    let fits = vec![
        sliding.pulled(up(-1.0)).unwrap(),
        PartFit::rests_on(&bar, &foot).unwrap(),
        PartFit::press(&foot, &bar).unwrap(),
    ];
    let rules = vec![
        Requirement::volume_at_least(&bar, Volume::mm3(1000.0)).unwrap(),
        Requirement::volume_at_most(&bar, Volume::mm3(40_000.0)).unwrap(),
        Requirement::fits_in(&foot, (mm(31.0), mm(21.0), mm(11.0))).unwrap(),
        Requirement::mass_at_most(&foot, Mass::grams(9.0), Density::grams_per_cm3(1.25)).unwrap(),
    ];
    let design = Design::new(&Printer::unmeasured(), vec![bar, foot], fits, rules).unwrap();
    let design = design.with_name("shelf").unwrap();
    let design = design.with_inputs(vec![typed("wide", "160mm")]);
    assert_eq!(
        design.digest().to_string(),
        "6d519aa800c2aaf14ca041589044263f318a0a8cb1ed63a03d5e51229425fae8"
    );
}
#[test]
fn an_input_of_any_kind_has_the_digest_of_its_text() {
    let digest = |input: Input| with_base(base()).with_inputs(vec![input]).digest();
    let scan = |held: &[u8]| InputValue::File(InputFile::new("scan.stl", held));
    let hash = "scan.stl sha256:911169ddaaf146aff539f58c26c489af3b892dff0fe283c1c264c65ae5aa59a2";
    for (value, text) in [
        (InputValue::Quantity(mm(80.0).into()), "80mm"),
        (InputValue::Quantity(degrees(12.5).into()), "12.5deg"),
        (InputValue::Count(12), "12"),
        (InputValue::Switch(true), "true"),
        (InputValue::Choice("loose".into()), "loose"),
        (scan(b"a\nb\n"), hash),
    ] {
        let own = Input::new("one", value);
        assert_eq!(digest(own.clone()), digest(typed("one", text)), "{text}");
        assert_eq!(digest(own.clone().as_default()), digest(own));
    }
    let other = Input::new("one", scan(b"a\nc\n"));
    assert_ne!(digest(other), digest(typed("one", hash)));
}

#[test]
fn what_a_fit_asks_for_when_nothing_is_said_does_not_change_its_digest() {
    let clearance = PartFit::clearance(&base(), &lid(), Fit::Sliding).unwrap();
    let same = clearance.clone().on_sides(Sides::Closest).unwrap();
    assert_eq!(with_fit(clearance).digest(), with_fit(same).digest());
    let rests = PartFit::rests_on(&base(), &lid()).unwrap();
    let options = RestOptions {
        down: Direction::toward((mm(0.0), mm(0.0), mm(-3.0))).unwrap(),
        within: mm(0.05),
    };
    let same = PartFit::rests_on_with(&base(), &lid(), options).unwrap();
    assert_eq!(with_fit(rests).digest(), with_fit(same).digest());
}
