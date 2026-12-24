//! A load that a part has to hold, from the design to `report.json`

use std::sync::Arc;

use bloodcad::strength::{
    Date, Known, Lasts, LineWay, Lines, Measurement, PrintSettings, Product, Profile, ProfileKind,
    Property, Pulled, Reading, Service, Source, Specimen, Temperature, Treated, Values, Warning,
    WhoseData,
};
use bloodcad::{
    Answer, Body, Color, Design, Direction, Exceptions, FaultCode, Filament, Force, Holding,
    Inside, Move, Part, Point3, Positive, Pressure, Printer, Report, Requirement, Solid, Subject,
    Time, Touch, Verdict, degrees, mm,
};

/// Three bars that all took the same
fn measured(
    property: fn(Pulled, Values<Pressure>) -> Property,
    way: Pulled,
    mpa: f64,
) -> Measurement {
    let bar = Positive::new(Pressure::mpa(mpa)).unwrap();
    Measurement {
        property: property(way, Values::Each(vec![bar; 3])),
        source: Source {
            document: "bars of this test".into(),
            place: "nowhere".into(),
            revision: Known::NotSaid,
            read: Reading::On(Date::new(2026, 12, 24).unwrap()),
        },
        of: WhoseData::TheLine {
            grade: Known::NotSaid,
            revision: Known::NotSaid,
        },
        specimen: Known::Is(Specimen::Printed(PrintSettings {
            filled_percent: Known::Is(100),
            ..PrintSettings::NOT_SAID
        })),
        method: Known::NotSaid,
        conditioning: Known::NotSaid,
        treated: Known::Is(Treated::No),
        water: Known::NotSaid,
        temperature: Known::Is(Temperature::ROOM),
        bars: Known::Is(3),
    }
}

/// With 45 MPa in the layers, and this much across them if anybody measured it
fn profile(across: Option<f64>) -> Arc<Profile> {
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    let mut all = vec![
        measured(Property::Strength, crossed.clone(), 45.0),
        measured(Property::Stiffness, crossed, 2500.0),
    ];
    all.extend(across.map(|mpa| measured(Property::Strength, Pulled::AcrossLayers, mpa)));
    let product = Product {
        maker: "Somebody".into(),
        line: "PLA Test".into(),
        grade: Known::NotSaid,
        variant: Known::NotSaid,
        sku: Known::NotSaid,
        revision: Known::NotSaid,
    };
    Arc::new(Profile::new("pla-test", ProfileKind::Users(product), all).unwrap())
}

fn white() -> Filament {
    Filament::new(1, "White PLA", Color::rgb(255, 255, 255)).unwrap()
}

/// 40 mm long along x, 12 wide and 8 high
fn arm(filament: &Filament) -> Part {
    let long = Solid::block(mm(40.0), mm(12.0), mm(8.0), Point3::ORIGIN).unwrap();
    Part::new("arm", &long).unwrap().with_filament(filament)
}

/// Three walls, and full
fn inside() -> Inside {
    Inside {
        walls: 3,
        line_width: Positive::new(mm(0.45)).unwrap(),
        lids: Positive::new(mm(1.0)).unwrap(),
        filled: 1.0,
        lines: Lines::Crossed,
    }
}

fn holding(newtons: f64, lasts: Lasts) -> Holding {
    let end = Touch::face((mm(20.0), mm(0.0), mm(0.0)));
    let service = Service::new(lasts, Temperature::ROOM);
    let force = Force::newtons(newtons);
    let holding = Holding::load(force, -Direction::Z, vec![end], service, inside()).unwrap();
    holding.held(Touch::face((mm(-20.0), mm(0.0), mm(0.0))))
}

fn design(part: Part, what: Holding) -> Design {
    let wanted = Requirement::holds(&part, what).unwrap();
    Design::new(&Printer::unmeasured(), vec![part], vec![], vec![wanted]).unwrap()
}

fn strength(report: &Report) -> Answer {
    let mut own = report
        .answers
        .iter()
        .filter(|a| a.subject == Subject::Strength);
    let first = own.next().unwrap().clone();
    assert_eq!(own.next(), None);
    first
}

fn asked(part: Part, what: Holding) -> Answer {
    match design(part, what).verify(&Exceptions::none()) {
        Ok(verified) => strength(verified.report()),
        Err(refused) => strength(&refused.report),
    }
}

/// A beam on two supports, 50 mm apart, that is pressed in the middle. Its lowest lines are pulled
/// along, and in a beam that stands it is the layers
#[test]
fn a_load_is_judged_by_the_way_that_the_part_prints() {
    let known = white().with_profile(&profile(Some(12.0)));
    let long = Solid::block(mm(60.0), mm(12.0), mm(5.0), Point3::ORIGIN).unwrap();
    let lying = Part::new("beam", &long).unwrap().with_filament(&known);
    let place = |x, z, wide| Touch::around((mm(x), mm(0.0), mm(z)), mm(wide)).unwrap();
    let pressed = |newtons| {
        let middle = vec![place(0.0, 2.5, 8.0)];
        let service = Service::new(Lasts::Moment, Temperature::ROOM);
        let force = Force::newtons(newtons);
        Holding::load(force, -Direction::Z, middle, service, inside())
            .unwrap()
            .held(place(-25.0, -2.5, 8.0))
            .against(place(25.0, -2.5, 8.0))
    };
    let answer = asked(lying.clone(), pressed(30.0));
    assert_eq!(answer.verdict, Verdict::Holds, "{answer}");
    let turn = Move::turn(degrees(90.0), Direction::Y);
    let answer = asked(lying.with_print(turn).unwrap(), pressed(30.0));
    assert_ne!(answer.verdict, Verdict::Holds, "{answer}");
    assert!(answer.text.contains("between the layers"), "{answer}");
    let answer = asked(lying, pressed(300.0));
    assert_eq!(answer.verdict, Verdict::Fails, "{answer}");
}

#[test]
fn what_nobody_knows_is_named_and_never_holds() {
    let load = || holding(1.0, Lasts::Moment);
    let answer = asked(arm(&white()), load());
    assert_eq!(answer.verdict, Verdict::NotSupported);
    assert!(
        answer
            .text
            .contains("nothing says what \"White PLA\" takes"),
        "{answer}"
    );

    let half = white().with_profile(&profile(None));
    let answer = asked(arm(&half), load());
    assert_eq!(answer.verdict, Verdict::NotSupported);
    assert!(
        answer.gaps[0].contains("strength between layers"),
        "{answer}"
    );

    let whole = white().with_profile(&profile(Some(24.0)));
    let day = Lasts::For(Positive::new(Time::minutes(1440.0)).unwrap());
    let answer = asked(arm(&whole), holding(1.0, day));
    assert_eq!(answer.verdict, Verdict::NotSupported);
    assert!(
        answer.gaps.iter().any(|g| g.contains("creep test")),
        "{answer}"
    );

    let half = |x: f64, name: &str| {
        let at = (mm(x), mm(0.0), mm(0.0));
        let solid = Solid::block(mm(20.0), mm(12.0), mm(8.0), at).unwrap();
        Body::new(name, &solid, &whole).unwrap()
    };
    let two = Part::of_bodies("arm", vec![half(-10.0, "a"), half(10.0, "b")]).unwrap();
    assert_eq!(asked(two, load()).verdict, Verdict::NotSupported);
}

#[test]
fn a_question_without_a_support_is_refused_at_once() {
    let service = Service::new(Lasts::Moment, Temperature::ROOM);
    let end = Touch::face((mm(20.0), mm(0.0), mm(0.0)));
    let force = Force::newtons(1.0);
    let loose = Holding::load(force, Direction::Z, vec![end], service, inside()).unwrap();
    let fault = Requirement::holds(&arm(&white()), loose).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert!(
        fault.to_string().contains("nothing holds the part"),
        "{fault}"
    );
}

#[test]
fn the_digest_covers_the_load_and_the_profile() {
    let of = |mpa, newtons| {
        let filament = white().with_profile(&profile(Some(mpa)));
        design(arm(&filament), holding(newtons, Lasts::Moment)).digest()
    };
    assert_eq!(of(24.0, 5.0), of(24.0, 5.0));
    assert_ne!(of(24.0, 5.0), of(24.0, 6.0));
    assert_ne!(of(24.0, 5.0), of(25.0, 5.0));

    // each piece of what is asked, and of what is known about the filament
    let plain = || holding(5.0, Lasts::Moment);
    let known = || Profile::clone(&profile(Some(24.0)));
    let digest = |asks: Holding, known: Profile| {
        design(arm(&white().with_profile(&Arc::new(known))), asks).digest()
    };
    let replaced = Warning::Replaced {
        name: "PLA Test".into(),
        by: "PLA Test 2".into(),
        place: "the page of the maker".into(),
        strengths: Vec::new(),
    };
    let long = Lasts::For(Positive::new(Time::minutes(60.0)).unwrap());
    let all = [
        digest(plain(), known()),
        digest(holding(5.0, long), known()),
        digest(plain().with_safety(3.0).unwrap(), known()),
        digest(plain(), known().with_warnings(vec![replaced])),
        design(arm(&white()), plain()).digest(),
    ];
    for (n, a) in all.iter().enumerate() {
        assert!(all[..n].iter().all(|b| a != b), "{n}");
    }
    assert_eq!(all[0], of(24.0, 5.0));
}

/// Another recipe may be on the spool, which no number shows. So the text says it, and the verdict stays
#[test]
fn a_warning_about_the_filament_comes_with_the_answer() {
    let of = |warnings: Vec<Warning>| {
        let known = Profile::clone(&profile(Some(24.0))).with_warnings(warnings);
        asked(
            arm(&white().with_profile(&Arc::new(known))),
            holding(1.0, Lasts::Moment),
        )
    };
    let plain = of(Vec::new());
    assert_eq!(plain.verdict, Verdict::Holds, "{plain}");
    assert!(plain.filament_warnings.is_empty());
    let warned = of(vec![Warning::Replaced {
        name: "PLA Test".into(),
        by: "PLA Test 2".into(),
        place: "the page of the maker".into(),
        strengths: Vec::new(),
    }]);
    assert_eq!(warned.verdict, plain.verdict);
    let says = "only for spools with the name PLA Test. Its maker replaces it by PLA Test 2, which is another recipe \
                (the page of the maker)";
    assert_eq!(warned.filament_warnings, [says]);
    let shown = warned.to_string();
    assert!(
        shown.ends_with(&format!(". Warning about the filament: {says}")),
        "{shown}"
    );
}

#[test]
fn a_slot_has_one_profile() {
    let part = |name: &str, mpa| {
        let small = Solid::block(mm(9.0), mm(9.0), mm(9.0), Point3::ORIGIN).unwrap();
        let filament = white().with_profile(&profile(Some(mpa)));
        Part::new(name, &small).unwrap().with_filament(&filament)
    };
    let of = |other| {
        let parts = vec![part("one", 24.0), part("two", other)];
        Design::new(&Printer::unmeasured(), parts, vec![], vec![])
    };
    assert!(of(24.0).is_ok());
    assert_eq!(of(25.0).unwrap_err().code, FaultCode::BadSlot);
}
