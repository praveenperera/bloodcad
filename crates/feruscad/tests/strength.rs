//! A load that a part has to hold, from the design to `report.json`

use std::sync::Arc;

use feruscad::strength::{
    Date, Known, Lasts, LineWay, Lines, Measurement, PrintSettings, Product, Profile, ProfileKind,
    Property, Pulled, Reading, Service, Source, Specimen, Temperature, Treated, Values, Warning,
    WhoseData,
};
use feruscad::{
    Answer, Basis, Body, Color, Design, Direction, Exceptions, FaultCode, Filament, Force, Holding,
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
    Part::new("arm", &long)
        .unwrap()
        .with_filament(filament)
        .unwrap()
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
    let lying = Part::new("beam", &long)
        .unwrap()
        .with_filament(&known)
        .unwrap();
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
    assert_eq!(answer.verdict, Verdict::Holds(Basis::Sampled), "{answer}");
    let turn = Move::turn(degrees(90.0), Direction::Y);
    let answer = asked(lying.with_print(turn).unwrap(), pressed(30.0));
    assert!(!answer.verdict.is_holds(), "{answer}");
    assert!(answer.text.contains("between the layers"), "{answer}");
    let answer = asked(lying, pressed(200.0));
    assert_eq!(answer.verdict, Verdict::Fails(Basis::Sampled), "{answer}");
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
        answer.strength.as_ref().unwrap().gaps[0].contains("strength between layers"),
        "{answer}"
    );

    let whole = white().with_profile(&profile(Some(24.0)));
    let day = Lasts::For(Positive::new(Time::minutes(1440.0)).unwrap());
    let answer = asked(arm(&whole), holding(1.0, day));
    assert_eq!(answer.verdict, Verdict::NotSupported);
    assert!(
        answer
            .strength
            .as_ref()
            .unwrap()
            .gaps
            .iter()
            .any(|g| g.contains("creep test")),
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
    assert_eq!(plain.verdict, Verdict::Holds(Basis::Sampled), "{plain}");
    assert!(plain.strength.as_ref().unwrap().warnings.is_empty());
    let warned = of(vec![Warning::Replaced {
        name: "PLA Test".into(),
        by: "PLA Test 2".into(),
        place: "the page of the maker".into(),
        strengths: Vec::new(),
    }]);
    assert_eq!(warned.verdict, plain.verdict);
    let says = "only for spools with the name PLA Test. Its maker replaces it by PLA Test 2, which is another recipe \
                (the page of the maker)";
    assert_eq!(warned.strength.as_ref().unwrap().warnings, [says]);
    let shown = warned.to_string();
    assert!(
        shown.ends_with(&format!(
            ". Warning about the filament: {says} [evidence: sampled]"
        )),
        "{shown}"
    );
}

#[test]
fn a_slot_has_one_profile() {
    let part = |name: &str, mpa| {
        let small = Solid::block(mm(9.0), mm(9.0), mm(9.0), Point3::ORIGIN).unwrap();
        let filament = white().with_profile(&profile(Some(mpa)));
        Part::new(name, &small)
            .unwrap()
            .with_filament(&filament)
            .unwrap()
    };
    let of = |other| {
        let parts = vec![part("one", 24.0), part("two", other)];
        Design::new(&Printer::unmeasured(), parts, vec![], vec![])
    };
    assert!(of(24.0).is_ok());
    assert_eq!(of(25.0).unwrap_err().code, FaultCode::BadSlot);
}

#[test]
fn two_pla_pro_profiles_are_told_apart_and_bulk_data_never_hold() {
    let pla_pro = |id: &str, maker: &str, along: f64, across: f64, specimen: Specimen| {
        let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
        let bar = |property: fn(Pulled, Values<Pressure>) -> Property, way, mpa| {
            let mut m = measured(property, way, mpa);
            m.specimen = Known::Is(specimen.clone());
            m
        };
        let all = vec![
            bar(Property::Strength, crossed.clone(), along),
            bar(Property::Strength, Pulled::AcrossLayers, across),
            bar(Property::Stiffness, crossed, 3000.0),
        ];
        let product = Product {
            maker: maker.into(),
            line: "PLA Pro".into(),
            grade: Known::NotSaid,
            variant: Known::Is("black".into()),
            sku: Known::NotSaid,
            revision: Known::NotSaid,
        };
        Arc::new(Profile::new(id, ProfileKind::Published(product), all).unwrap())
    };
    let printed = Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        ..PrintSettings::NOT_SAID
    });
    let strong = pla_pro("maker-a-pla-pro", "Maker A", 60.0, 45.0, printed.clone());
    let weak = pla_pro("maker-b-pla-pro", "Maker B", 21.0, 15.0, printed);
    let bulk = pla_pro("maker-c-pla-pro", "Maker C", 60.0, 45.0, Specimen::Bulk);

    let judge = |p: &Arc<Profile>| {
        let slot = Filament::new(1, "Black PLA", Color::rgb(20, 20, 20))
            .unwrap()
            .with_profile(p);
        asked(arm(&slot), holding(25.0, Lasts::Moment))
    };
    let a = judge(&strong);
    assert_eq!(a.verdict, Verdict::Holds(Basis::Sampled), "{a}");
    assert!(
        a.strength
            .as_ref()
            .map(|s| &s.filament)
            .is_some_and(|f| f.contains("Maker A") && f.contains("PLA Pro")),
        "{:?}",
        a.strength
    );

    let b = judge(&weak);
    assert!(!b.verdict.is_holds(), "{b}");
    assert!(
        b.strength
            .as_ref()
            .map(|s| &s.filament)
            .is_some_and(|f| f.contains("Maker B") && f.contains("PLA Pro")),
        "{:?}",
        b.strength
    );

    let c = judge(&bulk);
    assert_eq!(c.verdict, Verdict::NotSupported, "{c}");
    assert!(
        c.strength
            .as_ref()
            .map(|s| &s.filament)
            .is_some_and(|f| f.contains("Maker C") && f.contains("PLA Pro")),
        "{:?}",
        c.strength
    );
    assert!(
        c.strength
            .as_ref()
            .unwrap()
            .gaps
            .iter()
            .any(|g| g.contains("nothing says that the bars were printed")),
        "{:?}",
        c.strength.as_ref().unwrap().gaps
    );
}

#[test]
fn a_multi_body_part_with_touch_on_second_body_is_not_supported() {
    let whole = white().with_profile(&profile(Some(24.0)));
    let body = |x: f64, name: &str| {
        let solid = Solid::block(mm(10.0), mm(10.0), mm(8.0), (mm(x), mm(0.0), mm(0.0))).unwrap();
        Body::new(name, &solid, &whole).unwrap()
    };
    let two = Part::of_bodies("pair", vec![body(-20.0, "a"), body(20.0, "b")]).unwrap();
    let service = Service::new(Lasts::Moment, Temperature::ROOM);
    let on = Touch::face((mm(25.0), mm(0.0), mm(0.0)));
    let held = Touch::face((mm(15.0), mm(0.0), mm(0.0)));
    let what = Holding::load(
        Force::newtons(5.0),
        -Direction::Z,
        vec![on],
        service,
        inside(),
    )
    .unwrap()
    .held(held);
    let answer = asked(two, what);
    assert_eq!(answer.verdict, Verdict::NotSupported, "{answer}");
    assert!(
        answer
            .text
            .contains("nobody knows how well its bodies hold on to each other"),
        "{answer}"
    );
}

#[test]
fn warnings_with_nan_keep_filament_equality_sound() {
    let make_profile = || {
        let base = Profile::clone(&profile(Some(24.0)));
        Arc::new(base.with_warnings(vec![
            Warning::OtherMeltIndex {
                now: f64::NAN,
                other: f64::NAN,
                edition: "v1".into(),
                place: "p1".into(),
            },
            Warning::Replaced {
                name: "Old".into(),
                by: "New".into(),
                place: "p2".into(),
                strengths: vec![feruscad::strength::OldAndNew {
                    pulled: Pulled::AcrossLayers,
                    old: vec![Pressure::mpa(f64::NAN)],
                    new: vec![Pressure::mpa(f64::NAN)],
                }],
            },
        ]))
    };
    let f1 = white().with_profile(&make_profile());
    let f2 = white().with_profile(&make_profile());
    assert_eq!(f1, f2);
    let small = Solid::block(mm(9.0), mm(9.0), mm(9.0), Point3::ORIGIN).unwrap();
    let p1 = Part::new("one", &small)
        .unwrap()
        .with_filament(&f1)
        .unwrap();
    let p2 = Part::new("two", &small)
        .unwrap()
        .with_filament(&f2)
        .unwrap();
    assert!(Design::new(&Printer::unmeasured(), vec![p1, p2], vec![], vec![]).is_ok());
}

#[test]
fn an_export_keeps_material_sources_separate_from_the_verdict_basis() {
    let part = arm(&white().with_profile(&profile(Some(45.0))));
    // an axial pull on the long bar gives 96 N over 96 mm² away from the clamp
    let face = |x| Touch::face((mm(x), mm(0.0), mm(0.0)));
    let pull = Holding::load(
        Force::newtons(96.0),
        Direction::X,
        vec![face(20.0)],
        Service::new(Lasts::Moment, Temperature::ROOM),
        inside(),
    )
    .unwrap()
    .held(face(-20.0));
    let verified = design(part, pull).verify(&Exceptions::none()).unwrap();
    let out = tempfile::tempdir().unwrap();
    verified.export(out.path()).unwrap();
    let bytes = std::fs::read(out.path().join("report.json")).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let answers = report["answers"].as_array().unwrap();
    let answer = answers.iter().find(|a| a["id"] == "strength:arm").unwrap();
    assert_eq!(answer["evidence"], "sampled");
    assert!(answer.get("play_evidence").is_none());
    let strength = &answer["strength"];
    assert!(
        strength["evidence"][0]
            .as_str()
            .unwrap()
            .contains("bars of this test")
    );
    let stress = &strength["stress_mpa"];
    assert!(stress[0].as_f64().unwrap() > 0.0);
    assert!(stress[1].as_f64().unwrap() >= stress[0].as_f64().unwrap());
    let expected = self::strength(verified.report())
        .strength
        .unwrap()
        .stress_mpa
        .unwrap();
    assert_eq!(*stress, serde_json::json!(expected));
    assert!(expected[0] <= 1.0 && expected[1] >= 1.0, "{expected:?}");
    assert_eq!(
        answers
            .iter()
            .filter(|a| a.get("strength").is_some())
            .count(),
        1
    );
}

#[test]
fn a_reference_part_cannot_have_a_print_strength_requirement() {
    let part = Part::reference("pin", arm(&white()).bodies()[0].solid()).unwrap();
    let fault = Requirement::holds(&part, holding(1.0, Lasts::Moment)).unwrap_err();
    assert_eq!(fault.code, FaultCode::BadOptions);
    assert!(fault.to_string().contains("reference part"));
}
