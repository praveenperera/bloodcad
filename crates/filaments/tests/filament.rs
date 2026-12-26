//! One chosen filament on its way to the strength solver: what it takes along, and what it never may

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::thread;

use feruscad_filaments::{
    Bars, Catalog, Confirmed, Conflict, Contents, Direction, Fact, Filament, FilamentError, Kind,
    Lacks, Of, Process, Question, Supplement, Tested, Totals, UsersFile, Way, What, layers,
    outlook, today,
};
use feruscad_kernel::{BoxPosition, Direction as Up, block, v3};
use feruscad_strength::{
    Ask, Assumption, Date, Endured, Gap, Known, Lasts, LineWay, Lines, Load, Measurement, Need,
    Outcome, Place, Print, PrintSettings, Profile, ProfileKind, Property, Pulled,
    Question as Asked, Reading, Service, Specimen, Stacked, Supports, Temperature, Treated, Unfit,
    Values, Verdict, Warning, Water, WhoseData,
};
use feruscad_units::{Force, Length, Positive, Pressure, Time};

fn catalog() -> &'static Catalog {
    Catalog::bundled().expect("the snapshot is whole")
}

fn filament(path: &str, variant: Option<&str>) -> Filament {
    Filament::choose(path, variant, &[]).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// A load of a moment in a room
const MOMENT: Service = Service::new(Lasts::Moment, Temperature::ROOM);

/// A load that stays for a day in a room
fn a_day() -> Service {
    stays(24.0)
}

fn stays(hours: f64) -> Service {
    let time = Positive::new(Time::minutes(60.0 * hours)).unwrap();
    Service::new(Lasts::For(time), Temperature::ROOM)
}

/// The averages of the strength that the solver gets, by how the bars were pulled
fn strengths(filament: &Filament) -> Vec<(Pulled, f64)> {
    let all = filament.profile().measurements().iter();
    all.filter_map(|m| match &m.property {
        Property::Strength(pulled, Values::Average { of, .. } | Values::Unnamed(of)) => {
            Some((pulled.clone(), of.get().in_mpa()))
        }
        _ => None,
    })
    .collect()
}

#[test]
fn along_and_across_never_change_places() {
    let near = |found: Vec<(Pulled, f64)>, along: f64, across: f64| {
        let [
            (Pulled::InLayers(Known::NotSaid), a),
            (Pulled::AcrossLayers, b),
        ] = found[..]
        else {
            panic!("{found:?}")
        };
        assert!(
            (a - along).abs() < 1e-9 && (b - across).abs() < 1e-9,
            "{a} {b}"
        );
    };
    near(
        strengths(&filament("polylite/PLA/pla_pro", Some("black"))),
        49.8,
        36.5,
    );
    near(strengths(&filament("overture/PLA/easy", None)), 44.3, 39.4);

    // and so for every value of the catalog
    let mut seen = 0;
    for product in catalog().products() {
        let filament = filament(&product.path, None);
        for (value, fact) in product.mechanical.iter().zip(filament.facts()) {
            let is_right = match value.direction {
                Direction::Flat | Direction::OnEdge => {
                    matches!(fact.pulled, Pulled::InLayers(_))
                }
                Direction::Upright => fact.pulled == Pulled::AcrossLayers,
                Direction::NotSaid => fact.pulled == Pulled::NotSaid,
            };
            assert!(is_right, "{}: {:?}", fact.id, fact.pulled);
            assert_eq!(fact.printed, value.as_printed());
            if let Some(m) = &fact.measurement {
                assert_eq!(m.property.pulled(), &fact.pulled);
                seen += 1;
            }
        }
    }
    assert!(seen > 250, "{seen}");
}

#[test]
fn a_value_of_the_line_never_becomes_a_test_of_a_color() {
    for product in catalog()
        .products()
        .iter()
        .filter(|p| !p.mechanical.is_empty())
    {
        for variant in &product.variants {
            let filament = filament(&product.path, Some(&variant.id));
            let sheet = filament.facts().iter().take(product.mechanical.len());
            for fact in sheet {
                assert!(
                    matches!(fact.of, Of::TheLine | Of::WithoutThese(_)),
                    "{} {}: {}",
                    fact.id,
                    variant.id,
                    fact.of
                );
                let of = fact.measurement.as_ref().map(|m| &m.of);
                let names_a_color = matches!(of, Some(WhoseData::ThisLine { .. }));
                assert!(!names_a_color, "{} {}", fact.id, variant.id);
            }
        }
    }
    let shown = filament("polylite/PLA/pla_pro", Some("black"))
        .report()
        .to_string();
    assert!(
        shown.contains("49.8 ± 0.4 MPa (the source does not say what ± means), printed bars, before the test at room temperature for 24 h, measured on the line, not on one color"),
        "{shown}"
    );
}

#[test]
fn a_variant_with_something_else_in_it_gets_nothing_from_the_line() {
    let product = catalog().product("3d_fuel/PLA/tough_pro_pla").unwrap();
    let glows = product
        .variants
        .iter()
        .find(|v| v.traits.contains(&"glow".into()))
        .unwrap();
    let filament = filament(&product.path, Some(&glows.id));
    assert!(!filament.profile().measurements().is_empty());
    for m in filament.profile().measurements() {
        assert!(
            matches!(&m.of, WhoseData::Another(name) if name.contains("without") && name.contains("glow")),
            "{:?}",
            m.of
        );
    }
    let Err(Gap::Evidence { unfit, .. }) = filament.profile().strength_across_layers(&MOMENT)
    else {
        panic!("a glowing plastic got the strength of its line")
    };
    assert!(
        unfit[0]
            .reasons
            .iter()
            .any(|r| matches!(r, Unfit::OtherProduct(_)))
    );
    assert!(
        filament
            .report()
            .to_string()
            .contains("no value of the line is one of it")
    );
}

#[test]
fn fibers_in_one_variant_have_their_own_values() {
    let of = |variant: &str| {
        let filament = filament("overture/PLA/matte_pla", Some(variant));
        let own = |f: &&Fact| f.what == What::Strength && f.of == Of::ThisColor;
        filament
            .facts()
            .iter()
            .filter(own)
            .map(|f| f.printed.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(of("carbon_fiber_black"), ["28.8 ± 0.7 MPa"]);
    let plain = catalog()
        .product("overture/PLA/matte_pla")
        .unwrap()
        .variants
        .iter();
    let plain = plain
        .map(|v| v.id.as_str())
        .find(|id| *id != "carbon_fiber_black");
    assert!(of(plain.unwrap()).is_empty());
}

#[test]
fn one_color_does_not_speak_for_another() {
    let says = |color: &str| {
        let filament = filament("formfutura/PLA/easyfil_e_pla", Some(color));
        let measurements = filament.profile().measurements().iter();
        let mut of: Vec<_> = measurements.map(|m| m.of.clone()).collect();
        of.dedup();
        let own = filament
            .facts()
            .iter()
            .filter(|f| f.of == Of::ThisColor)
            .count();
        (of, own)
    };
    let tested = |id: &str| WhoseData::ThisLine {
        variant: Known::Is(id.into()),
        grade: Known::NotSaid,
        revision: Known::NotSaid,
    };
    let both = vec![tested("natural"), tested("traffic_black")];
    assert_eq!(says("natural"), (both.clone(), 2));
    assert_eq!(says("traffic_black"), (both, 3));

    // a paper that does not say the color is no word of the maker about the line
    let creep = filament("devil_design/PETG/petg", None);
    assert!(!creep.facts().is_empty());
    for fact in creep.facts() {
        assert_eq!(fact.of, Of::SomeColor(Known::NotSaid), "{}", fact.id);
        let of = fact.measurement.as_ref().map(|m| &m.of);
        let is_of_one = of.is_none_or(|of| {
            matches!(
                of,
                WhoseData::ThisLine {
                    variant: Known::NotSaid,
                    ..
                }
            )
        });
        assert!(is_of_one, "{}", fact.id);
    }
}

#[test]
fn no_part_holds_by_molded_bars_or_values_without_direction() {
    let (mut without, mut strengths) = (0, 0);
    for product in catalog().products() {
        let filament = filament(&product.path, None);
        for (value, fact) in product.mechanical.iter().zip(filament.facts()) {
            if value.direction == Direction::NotSaid {
                without += 1;
                strengths += usize::from(fact.what == What::Strength);
                let pulled = fact.measurement.as_ref().map(|m| m.property.pulled());
                assert!(pulled.is_none_or(|p| *p == Pulled::NotSaid), "{}", fact.id);
                if fact.what != What::Strength {
                    continue;
                }
                let profile = filament.profile();
                let limits = [
                    profile.strength_in_layers(Lines::Crossed, &MOMENT),
                    profile.strength_across_layers(&MOMENT),
                ];
                for limit in limits {
                    assert!(!limit.is_ok_and(|l| l.carries()), "{}", fact.id);
                }
            }
            let specimen = fact.measurement.as_ref().map(|m| &m.specimen);
            let is_printed = matches!(specimen, Some(Known::Is(Specimen::Printed(_))));
            assert!(
                !(is_printed && value.process() == Process::Moulded),
                "{}",
                fact.id
            );
        }
    }
    // one of the strengths is on a page that did not open
    assert_eq!((without, strengths), (335, 30));
    let molded = filament("arianeplast/PLA/cf_pla", None);
    assert!(molded.facts().iter().any(|f| f.what == What::Strength));
    let found = molded.profile().strength_in_layers(Lines::Crossed, &MOMENT);
    let Err(Gap::Evidence { unfit, .. }) = found else {
        panic!("{found:?}")
    };
    assert!(
        unfit[0].reasons.contains(&Unfit::NotPrinted)
            && unfit[0].reasons.contains(&Unfit::NoDirection)
    );
}

#[test]
fn a_product_that_a_source_does_not_name_reaches_no_product() {
    let supplement = Supplement::bundled().unwrap();
    let records = || supplement.sources().iter().flat_map(|s| &s.records);
    let nameless: BTreeSet<&str> = records()
        .filter(|r| !matches!(r.tested, Tested::Catalog { .. }))
        .map(|r| r.id.as_str())
        .collect();
    assert!(nameless.len() > 50, "{}", nameless.len());
    let mut reached = BTreeSet::new();
    let of_records: BTreeSet<&str> = records().map(|r| r.id.as_str()).collect();
    for product in catalog().products() {
        let filament = filament(&product.path, None);
        let facts = filament.facts().iter().skip(product.mechanical.len());
        // a result of another edition is told of every product whose sheet it is, such as a plastic and its refill
        let (own, of_editions): (Vec<&Fact>, Vec<&Fact>) =
            facts.partition(|f| of_records.contains(f.id.as_str()));
        let has_two = OF_TWO_EDITIONS.contains(&product.path.as_str());
        assert_eq!(has_two, !of_editions.is_empty(), "{}", product.path);
        for fact in own {
            assert!(
                !nameless.contains(fact.id.as_str()),
                "{}: {}",
                product.path,
                fact.id
            );
            assert!(
                reached.insert(fact.id.clone()),
                "{} is of two products",
                fact.id
            );
        }
    }
    assert_eq!(reached.len() + nameless.len(), records().count());
}

#[test]
fn what_a_sheet_says_about_its_bars_goes_along() {
    let fiberthree = filament("fiberthree/PA6/f3_pa_cf", None);
    let pulls: Vec<_> = strengths(&fiberthree);
    let way = |lines| Pulled::InLayers(Known::Is(lines));
    assert_eq!(
        pulls,
        [
            (way(LineWay::Along), 110.0),
            (way(LineWay::Crossed), 85.0),
            (way(LineWay::Square), 70.0)
        ]
    );
    // the catalog has no word on the bars, and the sheet of the maker says it below the table
    let nylon = filament("polymide/PA6/copa", None);
    let dry = &nylon
        .facts()
        .iter()
        .find(|f| f.printed == "78 ± 0.7 MPa")
        .unwrap();
    assert_eq!(
        dry.conditioning,
        Known::Is("annealed at 80 °C for 6 h and dried for 48 h".into())
    );
    let Some(Known::Is(Specimen::Printed(settings))) =
        dry.measurement.as_ref().map(|m| &m.specimen)
    else {
        panic!("{dry:?}")
    };
    assert_eq!(settings.filled_percent, Known::Is(100));
    let hollow = filament("voxel_pla/PETG/high_speed_petg", None);
    let kept = |m: &Measurement| matches!(&m.specimen, Known::Is(Specimen::Printed(s)) if s.filled_percent == Known::Is(20));
    assert!(hollow.profile().measurements().iter().all(kept));
}

#[test]
fn values_that_do_not_go_together_are_both_told() {
    let conflicts = |path: &str| filament(path, None).report().conflicts;
    let nylon = conflicts("overture/PA6/easy_nylon");
    let across = nylon.iter().find_map(|c| match c {
        Conflict::Values {
            what: What::Strength,
            two: [(_, a), (_, b)],
            differs,
            ..
        } if a == "50.3 ± 1.4 MPa" => Some((b.clone(), differs.clone())),
        _ => None,
    });
    assert_eq!(
        across,
        Some(("14.4 ± 1.8 MPa".into(), vec!["treatment before the test"]))
    );

    let fuel = conflicts("3d_fuel/PLA/tough_pro_pla");
    let unexplained =
        |c: &&Conflict| matches!(c, Conflict::Values { differs, .. } if differs.is_empty());
    assert_eq!(fuel.iter().filter(unexplained).count(), 4);

    let [Conflict::YieldAboveStrength { yields, breaks }] =
        &conflicts("nebula/PLA/pla_colorfil")[..]
    else {
        panic!("a yield strength above the strength was not noticed")
    };
    assert_eq!(
        (yields.1.as_str(), breaks.1.as_str()),
        ("8700 psi", "7700 psi")
    );
    // dots and lines of one sheet that agree are no conflict
    assert_eq!(conflicts("polylite/PLA/pla_pro"), []);
}

/// Bars of a user, five along and five across, that were pulled until they broke
fn own_bars(product: &str) -> String {
    let bars = |id: &str, direction: &str, each: &str| {
        format!(
            r#"{{"id": "{id}", "direction": "{direction}", "measured": {{"kind": "strength", "unit": "MPa", "each": {each}}}}}"#
        )
    };
    format!(
        r#"{{"source": {{"kind": "own test", "title": "Bars made for this test", "by": "a test", "address": "tests/filament.rs",
          "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"}},
        "shared": {{"product": {product}, "made": "printed", "bars": 5, "standard": "not said", "conditioning": "not said", "treated": "not said", "water": "not said",
          "test_celsius": 25, "humidity_percent": "not said", "found": "here", "reading": "printed", "note": "not said",
          "print": {{"printer": "not said", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 2, "infill_percent": 100,
            "pattern": "not said", "raster": "±45°", "nozzle_celsius": "not said", "bed_celsius": "not said", "speed_mm_s": "not said"}}}},
        "records": [{}, {}], "catalog_bars": []}}"#,
        bars("along", "crossed lines", "[45, 47, 44, 46, 48]"),
        bars("across", "across the layers", "[30, 33, 24, 31, 32]"),
    )
}

#[test]
fn own_bars_count_for_their_color_and_are_marked() {
    let black = r#"{"catalog": "elegoo/PLA/pla_pro", "variant": "black"}"#;
    let text = own_bars(black).replacen(r#""treated": "not said""#, r#""treated": "no""#, 1);
    let file = UsersFile::read("bars.json", &text).unwrap();
    let choose = |variant| {
        Filament::choose(
            "elegoo/PLA/pla_pro",
            Some(variant),
            std::slice::from_ref(&file),
        )
        .unwrap()
    };
    let own = choose("black");
    assert!(matches!(own.profile().kind(), ProfileKind::Users(_)));
    assert!(
        own.report()
            .to_string()
            .contains("in the file bars.json of the user")
    );
    let limit = own.profile().strength_across_layers(&MOMENT).unwrap();
    // the average is 30, so the careful end is 30 / 1.5 and not the weakest bar with 24
    assert!(
        (limit.range().careful() - 20.0).abs() < 1e-9
            && (limit.range().average() - 30.0).abs() < 1e-9
    );
    assert!(
        own.profile()
            .strength_in_layers(Lines::Crossed, &MOMENT)
            .is_ok()
    );

    // no creep test, so nothing holds a load that stays, however strong the bars were in a short pull
    let stays = own.profile().strength_across_layers(&a_day());
    assert!(
        matches!(
            stays,
            Err(Gap::Evidence {
                need: Need::AcrossLayersFor(_),
                ..
            })
        ),
        "{stays:?}"
    );
    let stays = own.profile().strength_in_layers(Lines::Crossed, &a_day());
    assert!(
        matches!(
            stays,
            Err(Gap::Evidence {
                need: Need::InLayersFor(..),
                ..
            })
        ),
        "{stays:?}"
    );

    // they are of the black one
    assert!(
        choose("white")
            .profile()
            .strength_across_layers(&MOMENT)
            .is_err()
    );
    // without the file there is nothing of a user
    assert!(matches!(
        filament("elegoo/PLA/pla_pro", Some("black"))
            .profile()
            .kind(),
        ProfileKind::Published(_)
    ));
}

#[test]
fn no_product_has_an_answer_for_a_load_that_stays() {
    for product in catalog().products() {
        let filament = filament(&product.path, None);
        let across = filament.profile().strength_across_layers(&a_day());
        let along = filament
            .profile()
            .strength_in_layers(Lines::Crossed, &a_day());
        assert!(across.is_err() && along.is_err(), "{}", product.path);
    }
}

#[test]
fn bars_in_another_state_carry_no_answer() {
    let choose = |change: &[(&str, &str)]| {
        let nylon = r#"{"catalog": "polymide/PA6/copa", "variant": "black"}"#;
        let mut text = own_bars(nylon);
        for (from, to) in change {
            assert!(text.contains(from), "{from}");
            text = text.replacen(from, to, 1);
        }
        let file = [UsersFile::read("bars.json", &text).unwrap()];
        Filament::choose("polymide/PA6/copa", Some("black"), &file).unwrap()
    };
    let untreated = (r#""treated": "not said""#, r#""treated": "no""#);
    let damp = (r#""water": "not said""#, r#""water": "damp""#);
    let good = choose(&[untreated, damp]);
    assert_eq!(good.lacks(Question::Across), Lacks::Nothing);

    let dry = (damp.0, r#""water": "dry""#);
    let annealed = (untreated.0, r#""treated": "annealed at 110 °C""#);
    let lacks = |filament: &Filament| filament.lacks(Question::Across);
    // the damp bars of its sheet are enough for a part that is annealed as they were
    assert_eq!(lacks(&choose(&[untreated, dry])), Lacks::UntreatedBars);
    assert_eq!(lacks(&choose(&[damp])), Lacks::AWordOnTreatment);
    let both = choose(&[annealed, dry]);
    assert_eq!(lacks(&both), Lacks::UntreatedBars);
    let shown = both.report().to_string();
    assert!(
        shown.contains("For an answer it lacks a pull of bars that were not treated"),
        "{shown}"
    );
    // two bars have no spread that anybody knows
    let two = [
        untreated,
        damp,
        (r#""bars": 5"#, r#""bars": 2"#),
        ("[45, 47, 44, 46, 48]", "[45, 47]"),
        ("[30, 33, 24, 31, 32]", "[30, 33]"),
    ];
    assert_eq!(lacks(&choose(&two)), Lacks::UntreatedBars);

    // a filament without a sheet has only the bars of the user, and two of them are too few in any state
    let mine = r#"{"maker": "Workshop", "line": "Own Blend", "variant": "grey"}"#;
    let own = own_bars(mine).replacen(annealed.0, annealed.1, 1);
    let few = own.replacen(two[2].0, two[2].1, 1);
    let few = few
        .replacen(two[3].0, two[3].1, 1)
        .replacen(two[4].0, two[4].1, 1);
    for (text, lack) in [(own, Lacks::UntreatedBars), (few, Lacks::PullAcross)] {
        let file = [UsersFile::read("mine.json", &text).unwrap()];
        let own = Filament::from_files("Workshop", "Own Blend", Some("grey"), &file).unwrap();
        assert_eq!(lacks(&own), lack);
    }

    let own = both.facts().iter().find(|f| f.id == "bars.json/across");
    let own = own.unwrap().measurement.as_ref().unwrap();
    assert_eq!(
        own.treated,
        Known::Is(Treated::Was("annealed at 110 °C".into()))
    );
    assert_eq!(own.water, Known::Is(Water::Dry));
}

#[test]
fn a_filament_of_a_user_needs_its_exact_name() {
    let mine = r#"{"maker": "Workshop", "line": "Own Blend", "variant": "grey"}"#;
    let file = [UsersFile::read("mine.json", &own_bars(mine)).unwrap()];
    let own = Filament::from_files("Workshop", "Own Blend", Some("grey"), &file).unwrap();
    assert_eq!(own.profile().measurements().len(), 2);
    assert!(matches!(own.profile().kind(), ProfileKind::Users(_)));
    for (line, color) in [
        ("Own blend", Some("grey")),
        ("Own Blend", Some("black")),
        ("Own Blend", None),
    ] {
        let found = Filament::from_files("Workshop", line, color, &file);
        assert!(
            matches!(found, Err(FilamentError::NotInFiles(_))),
            "{line} {color:?}"
        );
    }
}

#[test]
fn other_data_are_another_selection() {
    let black = r#"{"catalog": "polylite/PLA/pla_pro", "variant": "black"}"#;
    let text = own_bars(black);
    let with = |text: &str| {
        let file = UsersFile::read("bars.json", text).unwrap();
        Filament::choose("polylite/PLA/pla_pro", Some("black"), &[file])
            .unwrap()
            .selection()
            .clone()
    };
    let plain = filament("polylite/PLA/pla_pro", Some("black"))
        .selection()
        .clone();
    let shown = plain.to_string();
    assert!(
        shown.starts_with("polylite/PLA/pla_pro, variant black\nOpen Filament Database c2834d9b"),
        "{shown}"
    );
    assert!(shown.contains(&catalog().version().sha256));
    assert!(shown.contains(&Supplement::bundled().unwrap().version().sha256));
    let one = with(&text);
    let other = with(
        &text
            .replacen("24", "25", 1)
            .replacen("[30, 33, 24", "[30, 33, 25", 1),
    );
    let digests = [&plain, &one, &other].map(|s| s.sha256());
    assert_eq!(digests.iter().collect::<BTreeSet<_>>().len(), 3);
    assert_eq!(one, with(&text));
    // a file about something else changes nothing
    let far = UsersFile::read(
        "far.json",
        &own_bars(r#"{"catalog": "polysonic/PLA/pla_pro", "variant": "not said"}"#),
    )
    .unwrap();
    let same = Filament::choose("polylite/PLA/pla_pro", Some("black"), &[far]).unwrap();
    assert_eq!(same.selection(), &plain);
}

#[test]
fn every_choice_has_its_own_id() {
    let mut ids = BTreeSet::new();
    let mut choices = 0;
    for product in catalog().products() {
        let mut variants = vec![None];
        variants.extend(product.variants.iter().map(|v| Some(v.id.as_str())));
        for variant in variants {
            choices += 1;
            assert!(
                ids.insert(filament(&product.path, variant).profile().id().to_string()),
                "{} {variant:?}",
                product.path
            );
        }
    }
    assert_eq!(choices, 2324 + 16675);
}

/// The numbers of `docs/filaments.md`
#[test]
fn the_totals_are_those_of_the_guide() {
    let totals = Totals::count().unwrap();
    assert_eq!((totals.products, totals.with_a_value), (2324, 132));
    assert_eq!(
        (
            totals.in_layers.enough.len(),
            totals.across_layers.enough.len()
        ),
        (12, 12)
    );
    // 42 have a value across the layers, 30 others a strength without a direction, and 19 only bars pulled in the
    // layers, which are no weaker and so lower what is left across them
    assert_eq!(
        totals.across_layers.short_of.values().sum::<usize>(),
        42 - 12 + 30 + 19
    );
    assert_eq!(totals.conflicts.len(), 37);
    let yields = catalog().products().iter().flat_map(|p| &p.mechanical);
    assert_eq!(
        yields.filter(|v| v.property == Kind::YieldStrength).count(),
        1
    );
}

#[test]
fn a_treatment_and_water_are_told_apart() {
    let state = |path: &str, id: &str| {
        let filament = filament(path, None);
        let fact = filament.facts().iter().find(|f| f.id == id).unwrap();
        (fact.treated.clone(), fact.water.clone())
    };
    let was = |how: &str| Known::Is(Treated::Was(how.into()));
    let nylon = "overture/PA6/easy_nylon";
    assert_eq!(
        state(nylon, "overture/PA6/easy_nylon#4"),
        (was("annealed at 80 °C for 7 h"), Known::Is(Water::Dry))
    );
    assert_eq!(
        state(nylon, "overture-easy-nylon/wet-upright-strength"),
        (was("annealed at 80 °C for 30 min"), Known::Is(Water::Damp))
    );
    // a day in the air of a laboratory is no treatment
    let rested = state("overture/PLA/pla", "overture/PLA/pla#4");
    assert_eq!(rested, (Known::Is(Treated::No), Known::NotSaid));
    let (treated, water) = state("bambu_lab/ABS/abs", "bambu_lab/ABS/abs#7");
    assert_eq!(treated, was("annealed and dried at 80 °C for 12 h"));
    assert_eq!(water, Known::Is(Water::Dry));
    let not_annealed = state("bambu_lab/PPA/ppa_cf", "bambu_lab/PPA/ppa_cf#7");
    assert_eq!(not_annealed, (Known::Is(Treated::No), Known::NotSaid));
}

/// Other editions of the sheets say that the bars only rested. All of them are named, with what they contradict
#[test]
fn other_editions_of_a_sheet_tell_the_treatment() {
    let limits = |path: &str| {
        let filament = filament(path, None);
        let profile = filament.profile();
        let along = profile.strength_in_layers(Lines::Crossed, &MOMENT).unwrap();
        (along.carries(), ends(&filament, &MOMENT).0)
    };
    assert_eq!(limits("polylite/PLA/pla_pro"), (true, 24.3));
    assert_eq!(limits("polylite/PLA/cospla_version_a"), (true, 11.1));
    assert_eq!(limits("polylite/PLA/cospla_version_b"), (true, 24.3));
    assert_eq!(limits("polysonic/PLA/pla_pro"), (true, 21.3));
    assert_eq!(limits("polysonic/PLA/pla"), (true, 21.6));
    let pc = filament("polylite/PC/pc", None);
    assert_eq!(pc.lacks(Question::Along), Lacks::AWordOnTreatment);

    let b = filament("polylite/PLA/cospla_version_b", None);
    let strength = b.facts().iter().find(|f| f.printed == "49.8 ± 0.4 MPa");
    let Some(Values::Average {
        spread: Known::Is(spread),
        ..
    }) = &strength.unwrap().stress
    else {
        panic!("{strength:?}")
    };
    assert_eq!(spread.by().in_mpa(), 0.9);
    let source = &b.profile().measurements()[0].source;
    assert_eq!(
        source.document,
        "Polymaker, PolyLite CosPLA A and B Technical Data Sheet, with its older edition V5.3 and its newer edition V5.5"
    );
    let shown = b.report().to_string();
    for says in [
        "49.8 ± 0.4 MPa (the source does not say what ± means), and 49.8 ± 0.9 MPa in its newer edition V5.5, of which the larger ± counts",
        "heat of the nozzle 230 °C now, 210 °C in V5.3, 230 °C in V5.5; heat of the bed 50 °C now, 25 °C in V5.3",
    ] {
        assert!(shown.contains(says), "{shown}");
    }
    let shown = filament("polylite/PETG/petg", None).report().to_string();
    let kept = "which the maker does not serve any more, in the copy of 2025-07-28 at https://web.archive.org/web/20250728121415/https://polymaker.com/";
    assert!(shown.contains(kept), "{shown}");
}

/// Nobody knows which of the settings are right, so every decision shows all of them. It changes no limit
#[test]
fn what_editions_contradict_is_shown_with_every_answer() {
    let shown = |path: &str| {
        let filament = filament(path, None);
        let mut warnings = filament.profile().warnings().iter();
        let found = warnings.find_map(|w| match w {
            Warning::EditionsDiffer(differ) => {
                Some(differ.iter().map(ToString::to_string).collect::<Vec<_>>())
            }
            _ => None,
        });
        let report = filament.report().to_string();
        assert!(
            report.contains("\nWarning: editions of the data sheet give the same results and contradict each other"),
            "{report}"
        );
        found.unwrap()
    };
    let top = "layers at the top and the bottom 3 now, 4 in V5.3";
    assert_eq!(
        shown("polylite/PLA/pla"),
        [
            "heat of the nozzle 230 °C now, 205 °C in V5.3",
            "heat of the bed 50 °C now, 40 °C in V5.3",
            top
        ]
    );
    assert_eq!(shown("polylite/PETG/petg"), [top]);
    assert_eq!(
        shown("polylite/PC/pc"),
        [
            "heat of the nozzle 260 °C now, 255 °C in V5.3",
            top,
            "heat of the air 90 °C now, 80 °C in V5.3"
        ]
    );
    // the slow and the fast bars have the same bed, which is told once
    assert_eq!(
        shown("polysonic/PLA/pla"),
        ["heat of the bed 50 °C now, 25 °C in V5.3"]
    );

    let pla = filament("polylite/PLA/pla", None);
    let bars = &pla.profile().measurements()[0].specimen;
    let Known::Is(Specimen::Printed(settings)) = bars else {
        panic!("{bars:?}")
    };
    assert_eq!(settings.nozzle, Known::NotSaid);
    let with_one = catalog().products().iter().filter(|p| {
        let filament = filament(&p.path, None);
        let mut warnings = filament.profile().warnings().iter();
        warnings.any(|w| matches!(w, Warning::EditionsDiffer(_)))
    });
    assert_eq!(with_one.count(), 9);
}

/// Whoever names the heat of the nozzle gets no answer from bars whose editions contradict each other on it, whichever
/// of the two it is. What all editions say still fits
#[test]
fn a_setting_that_editions_contradict_fits_no_named_one() {
    let own = filament("polylite/PLA/pla_pro", None);
    let own = own.profile();
    let mut all = own.measurements().to_vec();
    let of_series = all
        .iter()
        .find(|m| matches!(m.property, Property::Strength(Pulled::AcrossLayers, _)));
    let of_series = of_series.unwrap().clone();
    // nobody made this test, and only one of a load that stays asks for the way of printing
    let test = Endured {
        stress: Positive::new(Pressure::mpa(10.0)).unwrap(),
        time: Positive::new(Time::minutes(120.0)).unwrap(),
        outcome: Outcome::Held,
    };
    all.push(Measurement {
        property: Property::Endured(Pulled::AcrossLayers, test),
        bars: Known::Is(3),
        temperature: Known::Is(Temperature::ROOM),
        ..of_series
    });
    let profile = Profile::new(own.id(), own.kind().clone(), all).unwrap();
    let carries = |way: PrintSettings| {
        let service = Service { way, ..stays(1.0) };
        let limit = profile.strength_across_layers(&service);
        limit.is_ok_and(|limit| limit.carries())
    };
    let named = |what: &str| Known::Is(what.to_string());
    let none = PrintSettings::NOT_SAID;
    assert!(carries(none.clone()));
    assert!(carries(PrintSettings {
        walls: named("2"),
        ..none.clone()
    }));
    for heat in ["230 °C", "210 °C"] {
        assert!(
            !carries(PrintSettings {
                nozzle: named(heat),
                ..none.clone()
            }),
            "{heat}"
        );
    }
    for heat in ["50 °C", "25 °C"] {
        assert!(
            !carries(PrintSettings {
                bed: named(heat),
                ..none.clone()
            }),
            "{heat}"
        );
    }
}

/// Two products whose maker sells a weaker recipe under nearly the same name. Whoever chooses them has to see it, and it
/// is no reason against an answer
#[test]
fn a_product_that_was_replaced_carries_a_warning() {
    let warnings = |path: &str, variant: Option<&str>| {
        let filament = filament(path, variant);
        let shown = filament.report().to_string();
        let all = filament.profile().warnings().iter();
        let all: Vec<String> = all.map(ToString::to_string).collect();
        for warning in &all {
            assert!(shown.contains(&format!("Warning: {warning}\n")), "{shown}");
        }
        all
    };
    let wiki = "https://wiki.polymaker.com/polymaker-products/polymaker-filaments/prime-materials/functional-pla";
    let [replaced, melt, _] = &warnings("polylite/PLA/pla_pro", Some("black"))[..] else {
        panic!("three warnings")
    };
    assert_eq!(
        replaced,
        &format!(
            "only for spools with the name Polymaker PolyLite PLA Pro. Its maker replaces it by Polymaker™ PLA Pro, which is \
             another recipe and weaker: along the layers 39.9 MPa in place of 49.8, across the layers 25.4 MPa in place of 36.5 \
             ({wiki}/polymaker-tm-pla-pro-new)"
        )
    );
    assert!(
        melt.starts_with("the melt index is 15.5 g/10 min now and 6 in the older edition V5.3, with the same strengths"),
        "{melt}"
    );
    assert_eq!(
        warnings("polysonic/PLA/pla_pro", None)[..1],
        [format!(
            "only for spools with the name Polymaker PolySonic PLA Pro. Its maker replaces it by Polymaker™ PLA Pro, which is \
             another recipe and weaker: along the layers 39.9 MPa in place of 41.2 or 39.3, across the layers 25.4 MPa in \
             place of 33.6 or 31.9 ({wiki}/polysonic-tm-pla-pro)"
        )]
    );

    // the new one has its own values and no answer, since its sheet does not say what was done to the bars
    let new = filament("polymaker/PLA/polymaker_pla_pro", None);
    assert!(new.profile().warnings().is_empty());
    assert_eq!(
        strengths(&new)
            .iter()
            .map(|(_, mpa)| *mpa)
            .collect::<Vec<_>>(),
        [39.93, 25.39]
    );
    for question in [Question::Along, Question::Across, Question::Bends] {
        assert_eq!(new.lacks(question), Lacks::AWordOnTreatment);
    }
    let with_a_warning = catalog().products().iter().filter(|p| {
        let filament = filament(&p.path, None);
        let mut warnings = filament.profile().warnings().iter();
        warnings.any(|w| matches!(w, Warning::Replaced { .. }))
    });
    assert_eq!(with_a_warning.count(), 2);
}

#[test]
fn polyamides_count_as_damp() {
    let takes = |path: &str| filament(path, None).takes_water().map(str::to_string);
    let polyamide = |name: &str| Some(format!("{name} is a polyamide or has one in it"));
    assert_eq!(takes("overture/PA6/easy_nylon"), polyamide("PA6"));
    assert_eq!(takes("fiberthree/PA12/f3_pa_cf_lite"), polyamide("PA12"));
    assert_eq!(takes("bambu_lab/PPA/ppa_cf"), polyamide("PPA"));
    // these only support a polyamide, and are none
    assert_eq!(takes("polymaker/PVA/polysupport_for_pa12"), None);
    assert_eq!(takes("polylite/PLA/pla_pro"), None);

    // another plastic does, once damp bars of it were weaker
    let test = |id: &str, water: &str, each: &str| {
        own_bars(r#"{"catalog": "polylite/PLA/pla_pro", "variant": "black"}"#)
            .replacen(
                r#""water": "not said""#,
                &format!(r#""water": "{water}""#),
                1,
            )
            .replacen("[45, 47, 44, 46, 48]", each, 1)
            .replacen(r#""id": "along""#, &format!(r#""id": "{id}""#), 1)
    };
    let dry = UsersFile::read("dry.json", &test("dry", "dry", "[45, 47, 44, 46, 48]")).unwrap();
    let damp = UsersFile::read("damp.json", &test("damp", "damp", "[35, 37, 34, 36, 38]")).unwrap();
    let files = [dry, damp];
    let both = Filament::choose("polylite/PLA/pla_pro", Some("black"), &files).unwrap();
    let why = both.takes_water().unwrap();
    assert!(
        why.starts_with("damp bars were weaker than dry ones") && why.contains("damp.json"),
        "{why}"
    );
    // if they were annealed too, nobody knows which of the two made them stronger
    let annealed = test("dry", "dry", "[45, 47, 44, 46, 48]");
    let annealed = annealed.replacen(
        r#""treated": "not said""#,
        r#""treated": "annealed at 80 °C""#,
        1,
    );
    let files = [
        UsersFile::read("dry.json", &annealed).unwrap(),
        files[1].clone(),
    ];
    let both = Filament::choose("polylite/PLA/pla_pro", Some("black"), &files).unwrap();
    assert_eq!(both.takes_water(), None);
}

#[test]
fn a_standard_for_both_directions_reaches_both() {
    let method = |path: &str, id: &str| {
        let filament = filament(path, None);
        let fact = filament.facts().iter().find(|f| f.id == id).unwrap();
        fact.measurement.clone().unwrap().method
    };
    let iso = Known::Is("ISO 527, GB/T 1040".to_string());
    // the catalog names it for the flat bars only
    let pro = catalog().product("polylite/PLA/pla_pro").unwrap();
    assert_eq!(pro.mechanical[6].standard, None);
    assert_eq!(
        method("polylite/PLA/pla_pro", "polylite/PLA/pla_pro#7"),
        iso
    );
    assert_eq!(
        method("polylite/PLA/pla_pro", "polylite/PLA/pla_pro#6"),
        iso
    );
}

#[test]
fn no_part_holds_by_a_value_that_nobody_found_in_its_source() {
    let filament = filament("arianeplast/PLA/cf_pla", None);
    let notch = |f: &&Fact| f.what == What::Sheet(Kind::ImpactStrengthNotched);
    let notch = filament.facts().iter().find(notch).unwrap();
    assert!(
        matches!(&notch.confirmed, Confirmed::NotFound(_, why) if why.contains("cannot be read"))
    );
    let others = filament.facts().iter().filter(|f| f.id != notch.id);
    assert!(others.clone().count() == 7);
    assert!(others.into_iter().all(|f| f.confirmed.is_found()));

    let inland = Filament::choose("inland/PETG/petg_regular", None, &[]).unwrap();
    assert_eq!(inland.facts().len(), 2);
    assert!(
        inland
            .facts()
            .iter()
            .all(|f| f.confirmed == Confirmed::NotCompared)
    );
    let [strength] = inland.profile().measurements() else {
        panic!("{:?}", inland.profile())
    };
    assert_eq!(strength.source.read, Reading::NotCompared);
    let found = inland.profile().strength_across_layers(&MOMENT);
    assert!(
        matches!(&found, Err(Gap::Evidence { unfit, .. }) if unfit[0].reasons.contains(&Unfit::NotFound)),
        "{found:?}"
    );
    let shown = inland.report().to_string();
    assert!(
        shown.contains("NOT CONFIRMED: nobody has compared it with its source"),
        "{shown}"
    );
}

#[test]
fn a_color_named_after_a_metal_gets_nothing_from_the_line() {
    let gold = catalog()
        .products()
        .iter()
        .flat_map(|p| p.variants.iter().map(move |v| (p, v)))
        .find(|(p, v)| {
            p.path.starts_with("overture/PLA") && v.name.to_lowercase().contains("gold")
        });
    let (product, variant) = gold.unwrap();
    let filament = filament(&product.path, Some(&variant.id));
    assert!(
        matches!(filament.contents(), Contents::More(more) if more.contains(&"perhaps_metal".to_string())),
        "{:?}",
        filament.contents()
    );
    assert!(!filament.facts().is_empty());
    let is_another = |m: &Measurement| matches!(m.of, WhoseData::Another(_));
    assert!(filament.profile().measurements().iter().all(is_another));
}

#[test]
fn prints_are_the_weakest_across_their_layers_wherever_somebody_tested_both() {
    let all = layers().unwrap();
    let pulls = all.iter().filter(|l| l.what == What::Strength).count();
    let bends = all.iter().filter(|l| l.what == What::BendingStrength);
    assert_eq!((pulls, bends.count(), all.len()), (56, 22, 78));
    let stronger: Vec<String> = all
        .iter()
        .filter(|l| !l.is_weakest_across())
        .map(ToString::to_string)
        .collect();
    assert_eq!(stronger, [""; 0]);
    // the closest one
    let petg = all
        .iter()
        .find(|l| l.product == "overture/PETG/petg" && l.what == What::Strength)
        .unwrap();
    assert_eq!((petg.along.1.round(), petg.across.1.round()), (48.0, 46.0));
    // only one source has crossed lines beside bars across the layers
    let crossed = all.iter().filter(|l| l.way == Way::CrossedLines);
    assert!(
        crossed.clone().count() == 3
            && crossed
                .into_iter()
                .all(|l| l.product == "primacreator/PETG/primaselect_petg")
    );
}

/// The table of the guide on what one more test would bring
#[test]
fn the_guide_says_which_single_test_helps() {
    let all = outlook().unwrap();
    let of = |question: Question| {
        let one = &all[&question];
        assert_eq!(one.products.values().map(Vec::len).sum::<usize>(), 2324);
        let others = one.products.iter().filter(|(l, _)| **l != Lacks::Nothing);
        let others: Vec<_> = others.map(|(l, products)| (*l, products.len())).collect();
        (one.lacking(Lacks::Nothing).len(), others)
    };
    let word = (Lacks::AWordOnTreatment, 2);
    let edition = (Lacks::AWordOnTheEdition, 7);
    let treated = (Lacks::UntreatedBars, 11);
    let spread = |count| (Lacks::AWordOnTheSpread, count);
    let along = vec![word, edition, treated, (Lacks::PullAlong, 2291), spread(1)];
    assert_eq!(of(Question::Along), (12, along));
    // of the sheets of Overture only those of PETG have a stiffness across the layers, and none says how the lines ran
    let petg = (Lacks::AWordOnTheEdition, 2);
    let treated_bends = (Lacks::UntreatedBars, 10);
    let bends = vec![
        word,
        petg,
        treated_bends,
        (Lacks::PullAlong, 2300),
        spread(1),
    ];
    assert_eq!(of(Question::Bends), (9, bends));
    let across = vec![word, edition, treated, (Lacks::PullAcross, 2288), spread(4)];
    assert_eq!(of(Question::Across), (12, across));
    let stays = |test, count| vec![(test, 10), (Lacks::TwoTests, 2314 - count), spread(count)];
    let along = (0, stays(Lacks::StayAlong, 1));
    assert_eq!(of(Question::AlongForAnHour), along);
    let across = (0, stays(Lacks::StayAcross, 4));
    assert_eq!(of(Question::AcrossForAnHour), across);
    // the sheets for PolySonic PLA and PLA Pro name both 46.7 mm/s and 300 mm/s, so no single creep test settles either
    for path in ["polysonic/PLA/pla", "polysonic/PLA/pla_pro"] {
        let fast = filament(path, None);
        assert_eq!(
            fast.lacks(Question::AlongForAnHour),
            Lacks::TwoTests,
            "{path}"
        );
        assert_eq!(
            fast.lacks(Question::AcrossForAnHour),
            Lacks::TwoTests,
            "{path}"
        );
    }

    // one question to Polymaker is worth a product each, so they are named
    let ask = all[&Question::Across].lacking(Lacks::AWordOnTreatment);
    assert_eq!(ask, all[&Question::Along].lacking(Lacks::AWordOnTreatment));
    assert_eq!(ask, ["polylite/PC/pc", "polymaker/PLA/polymaker_pla_pro"]);
    let named = all[&Question::Across].lacking(Lacks::AWordOnTheEdition);
    assert_eq!(
        named,
        all[&Question::Along].lacking(Lacks::AWordOnTheEdition)
    );
    assert_eq!(named, OF_TWO_EDITIONS);
    // no test of others outweighs bars that may have carried nothing
    let of_wide = |question| all[&question].lacking(Lacks::AWordOnTheSpread);
    assert_eq!(
        of_wide(Question::Across),
        [
            "bambu_lab/ASA/aero",
            "bambu_lab/PA6/pa6_gf",
            "devil_design/PETG/petg",
            "overture/PLA/silk_pla",
        ]
    );
    assert_eq!(of_wide(Question::Along), ["devil_design/PETG/petg"]);
    assert_eq!(of_wide(Question::Bends), ["overture/PA6/easy_nylon"]);
    let shown = Totals::count().unwrap().to_string();
    assert!(
        shown.contains("one question to the maker would settle\n    polylite/"),
        "{shown}"
    );
}

/// The products of the guide whose sheet has another edition with other averages
const OF_TWO_EDITIONS: [&str; 7] = [
    "overture/PETG/petg",
    "overture/PETG/petg_refill",
    "overture/PLA/matte_pla",
    "overture/PLA/pla",
    "overture/PLA/pla_refill",
    "overture/PLA/professional",
    "overture/PLA/super",
];

/// What the solver says about a peg of this filament that is pulled up by its end
fn pulled_peg(filament: &Filament, newtons: f64) -> Verdict {
    let peg = block(v3(10.0, 10.0, 10.0), BoxPosition::Center(v3(0.0, 0.0, 5.0))).unwrap();
    let size = |mm: f64| Positive::new(Length::mm(mm)).unwrap();
    let load = Load {
        force: Positive::new(Force::newtons(newtons)).unwrap(),
        toward: Up::Z,
        on: vec![Place::Face {
            at: v3(0.0, 0.0, 10.0),
        }],
    };
    let supports = Supports {
        held: vec![Place::Face {
            at: v3(0.0, 0.0, 0.0),
        }],
        against: Vec::new(),
    };
    let print = Print {
        stacked: Stacked::Along(Up::Z),
        lines: Lines::Crossed,
        walls: 3,
        line_width: size(0.4),
        lids: size(0.8),
        filled: 1.0,
    };
    let asked = Asked::new(
        &Arc::new(peg),
        Ask::Carries(vec![load]),
        supports,
        MOMENT,
        print,
        &Arc::new(filament.profile().clone()),
    );
    asked.unwrap().answer().verdict()
}

/// The products of the guide that somebody can use today, asked with a peg that is pulled up by its end. The solver
/// needs a stiffness for every part, so strengths in both directions are not enough
#[test]
fn a_question_is_answered_for_the_products_of_the_guide_and_no_others() {
    let today = today().unwrap();
    assert_eq!(
        today.answered,
        [
            "bambu_lab/PPS/pps_cf",
            "polylite/PETG/petg",
            "polylite/PLA/cospla_version_a",
            "polylite/PLA/cospla_version_b",
            "polylite/PLA/pla",
            "polylite/PLA/pla_cf",
            "polylite/PLA/pla_pro",
            "polysonic/PLA/pla",
            "polysonic/PLA/pla_pro",
        ]
    );
    let is_answered = |path: &String| today.answered.contains(path);
    let only_strong: Vec<_> = (today.strong_both_ways.iter())
        .filter(|path| !is_answered(path))
        .collect();
    assert_eq!(
        only_strong,
        [
            "overture/ASA/asa",
            "overture/PLA/easy",
            "overture/PLA/pla_rock",
        ]
    );

    let verdict = |path: &str| pulled_peg(&filament(path, None), 1.0);
    // the solver works for seconds on what it cannot support, so some are asked side by side
    let check = |path: &String| {
        let expected = match is_answered(path) {
            true => Verdict::Holds,
            false => Verdict::NotSupported,
        };
        assert_eq!(verdict(path), expected, "{path}");
    };
    let paths = &today.strong_both_ways;
    thread::scope(|scope| {
        for first in 0..4 {
            scope.spawn(move || paths.iter().skip(first).step_by(4).for_each(check));
        }
    });
}

/// Two editions of a sheet with other averages may be two recipes of the same name. So both speak against a part, and
/// none for it, until somebody names the one of the spool
#[test]
fn no_part_holds_by_a_sheet_whose_editions_give_other_averages() {
    let petg = filament("overture/PETG/petg", None);
    assert_eq!(petg.editions(), ["Version 5.2", "Version 1.1"]);
    for question in [Question::Along, Question::Across, Question::Bends] {
        assert_eq!(petg.lacks(question), Lacks::AWordOnTheEdition);
    }
    // the gap has both editions with their numbers
    let along = petg.profile().strength_in_layers(Lines::Crossed, &MOMENT);
    let across = petg.profile().strength_across_layers(&MOMENT);
    let mut unfit = Vec::new();
    for gap in [along, across] {
        let Err(Gap::Evidence { unfit: own, .. }) = gap else {
            panic!("{gap:?}")
        };
        unfit.extend(own);
    }
    let of_two = |r: &Unfit| {
        matches!(
            r,
            Unfit::OtherRevision {
                asked: Known::NotSaid,
                tested: Known::Is(_)
            }
        )
    };
    assert!(unfit.iter().all(|data| data.reasons.iter().any(of_two)));
    let documents: Vec<&str> = unfit.iter().map(|d| d.source.document.as_str()).collect();
    for says in [
        "with 47.9 ± 4.8 MPa, where its older edition Version 1.1 has 31.9 ± 1.1 MPa",
        "with 31.9 ± 1.1 MPa, where its present edition Version 5.2 has 47.9 ± 4.8 MPa",
        "with 45.7 ± 1.7 MPa, where its older edition Version 1.1 has no such value",
    ] {
        assert!(documents.iter().any(|d| d.contains(says)), "{documents:#?}");
    }
    let shown = petg.report().to_string();
    for says in [
        "Editions of its data sheet give other averages, so a part of it only holds once somebody says which one belongs to the spool: Version 5.2, Version 1.1",
        "another edition of the sheet gives other averages, and nobody named the one of the spool",
        "2311.1 ± 92.4 MPa",
        "1472 ± 270 MPa",
    ] {
        assert!(shown.contains(says), "{says} is not in {shown}");
    }
    assert_eq!(pulled_peg(&petg, 1.0), Verdict::NotSupported);
    // the same for one color, as the sheets are of the line
    let black = filament("overture/PETG/petg", Some("black"));
    assert_eq!(black.lacks(Question::Across), Lacks::AWordOnTheEdition);

    let two = catalog().products().iter().filter(|p| {
        let editions = filament(&p.path, None).editions().len();
        assert!(editions == 0 || editions == 2, "{}", p.path);
        editions == 2
    });
    let two: Vec<&str> = two.map(|p| p.path.as_str()).collect();
    assert_eq!(two, OF_TWO_EDITIONS);
}

/// Only who has the spool knows its edition. Then no other one says anything
#[test]
fn naming_the_edition_of_the_spool_lets_only_that_one_speak() {
    let of = |path: &str, edition: &str| {
        Filament::choose_edition(path, Some("black"), edition, &[]).unwrap()
    };
    let new = of("overture/PETG/petg", "version 5.2");
    assert_eq!(new.selection().edition, Known::Is("Version 5.2".into()));
    assert_eq!(ends(&new, &MOMENT), (15.7, 45.7));
    assert_eq!(new.lacks(Question::Bends), Lacks::Nothing);
    assert_eq!(pulled_peg(&new, 1.0), Verdict::Holds);
    let old = of("overture/PETG/petg", "Version 1.1");
    assert_eq!(old.lacks(Question::Across), Lacks::PullAcross);
    assert_eq!(old.lacks(Question::Along), Lacks::PullAlong);
    assert_eq!(old.lacks(Question::Bends), Lacks::AWordOnTheSpread);
    assert_eq!(new.lacks(Question::AcrossForAnHour), Lacks::StayAcross);
    assert_eq!(pulled_peg(&old, 1.0), Verdict::NotSupported);
    let old_report = old.report();
    assert!(
        old_report
            .missing
            .contains(&feruscad_filaments::Missing::AcrossLayers(What::Strength))
            && old_report
                .missing
                .contains(&feruscad_filaments::Missing::AcrossLayers(What::Stiffness)),
        "{:?}",
        old_report.missing
    );
    let new_report = new.report();
    assert!(
        new_report.conflicts.is_empty(),
        "{:?}",
        new_report.conflicts
    );
    assert!(
        new_report.to_string().contains("not of the chosen edition"),
        "{new_report}"
    );
    // supplement records not in catalog.ndjson are still tagged with V5.2 without falsely claiming V1.1 lacked them
    let upright_stiff = new
        .facts()
        .iter()
        .find(|f| f.id == "overture-petg/upright-stiffness")
        .unwrap();
    assert_eq!(upright_stiff.edition, Known::Is("Version 5.2".into()));
    let doc = &upright_stiff.measurement.as_ref().unwrap().source.document;
    assert!(!doc.contains("has no such value"), "{doc}");
    assert!(
        old.facts()
            .iter()
            .find(|f| f.id == "overture-petg/upright-stiffness")
            .unwrap()
            .measurement
            .is_none()
    );
    for (filament, own, other) in [(&new, "47.9", "31.9"), (&old, "31.9", "47.9")] {
        let measurements = filament.profile().measurements().iter();
        let averages: Vec<String> = measurements
            .filter_map(|m| match &m.property {
                Property::Strength(_, Values::Average { of, .. }) => {
                    Some(format!("{:.1}", of.get().in_mpa()))
                }
                _ => None,
            })
            .collect();
        assert!(averages.contains(&own.to_string()), "{averages:?}");
        assert!(!averages.contains(&other.to_string()), "{averages:?}");
        // the other one stays in the report
        assert!(filament.report().to_string().contains(other));
    }
    // three answers of one product, and none of them passes for another
    let plain = filament("overture/PETG/petg", Some("black"));
    assert!(plain.report().conflicts.iter().any(|c| matches!(
        c,
        Conflict::Values { differs, .. } if differs.contains(&"edition of the data sheet")
    )));
    let digests = [&plain, &new, &old].map(|f| f.selection().sha256());
    assert_eq!(digests.iter().collect::<BTreeSet<_>>().len(), 3);
    let ids = [&plain, &new, &old].map(|f| f.profile().id().to_string());
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 3);

    // the older sheet of the PLA has bars across the layers too
    assert_eq!(
        ends(&of("overture/PLA/pla", "Version 5.1"), &MOMENT),
        (25.9, 38.9)
    );
    assert_eq!(
        ends(&of("overture/PLA/pla", "Version 2.1"), &MOMENT),
        (22.7, 43.5)
    );

    let refused = |path: &str, edition: &str| {
        let refused = Filament::choose_edition(path, None, edition, &[]);
        refused.unwrap_err().to_string()
    };
    assert_eq!(
        refused("overture/PETG/petg", "Version 5.1"),
        "overture/PETG/petg has no edition \"Version 5.1\" to choose. These give other averages: Version 5.2, Version 1.1"
    );
    // its editions agree, so there is nothing to choose
    assert_eq!(
        refused("polylite/PLA/pla", "V5.3"),
        "polylite/PLA/pla has no edition \"V5.3\" to choose. No edition of its sheet is known to give other averages"
    );
}

/// Own bars carry a part, and the lower end of any edition still caps them
#[test]
fn every_edition_lowers_what_own_bars_carry() {
    let own = |revision: &str, across: &str| {
        let black = r#"{"catalog": "overture/PLA/pla", "variant": "black"}"#;
        let text = own_bars(black)
            .replacen(r#""treated": "not said""#, r#""treated": "no""#, 1)
            .replacen("[30, 33, 24, 31, 32]", across, 1)
            .replacen("[45, 47, 44, 46, 48]", "[60, 62, 64, 61, 63]", 1)
            .replacen(
                r#""revision": "not said""#,
                &format!(r#""revision": "{revision}""#),
                1,
            );
        [UsersFile::read("bars.json", &text).unwrap()]
    };
    let strong = "[60, 62, 64, 61, 63]";
    let choose = |edition: Option<&str>, file: &[UsersFile]| {
        let (path, black) = ("overture/PLA/pla", Some("black"));
        match edition {
            Some(edition) => Filament::choose_edition(path, black, edition, file),
            None => Filament::choose(path, black, file),
        }
        .unwrap()
    };
    let careful = |filament: &Filament| ends(filament, &MOMENT).0;
    // 62 / 1.5 is 41.3, the present sheet gives 25.9 and the older one 22.7
    let unnamed = choose(None, &own("not said", strong));
    assert_eq!(careful(&unnamed), 22.7);
    let limit = unnamed.profile().strength_across_layers(&MOMENT).unwrap();
    let is_lowered = |a: &Assumption| matches!(a, Assumption::LoweredBy(data) if data.source.document.contains("43.5 ± 3.1 MPa"));
    assert!(limit.assumptions().iter().any(is_lowered));
    // the older sheet is of another recipe, so it says nothing about this spool
    assert_eq!(
        careful(&choose(Some("Version 5.1"), &own("not said", strong))),
        25.9
    );

    // for a spool of a named edition, bars carry only if their file names it too
    let weak = "[30, 33, 24, 31, 32]";
    let hours = |revision: &str| {
        let file = own(revision, weak);
        let filament = choose(Some("Version 5.1"), &file);
        let mut facts = filament.facts().iter();
        let own = facts.find(|f| f.id.ends_with("/across"));
        own.unwrap().edition.clone()
    };
    assert_eq!(hours("version 5.1"), Known::Is("Version 5.1".into()));
    assert_eq!(hours("not said"), Known::NotSaid);
    // an unrecognized revision stays named instead of silently falling back to NotSaid
    let unknown_rev = own("Version 6.0", strong);
    let with_unknown = choose(None, &unknown_rev);
    assert_eq!(with_unknown.editions(), ["Version 5.1", "Version 2.1"]);
    let own_fact = with_unknown
        .facts()
        .iter()
        .find(|f| f.id.ends_with("/across"))
        .unwrap();
    assert_eq!(own_fact.edition, Known::Is("Version 6.0".into()));
    let Gap::Evidence { unfit, .. } = with_unknown
        .profile()
        .strength_across_layers(&MOMENT)
        .unwrap_err()
    else {
        panic!("expected evidence gap for unrecognized revision");
    };
    assert!(
        unfit.iter().flat_map(|u| &u.reasons).any(|r| {
            matches!(
                r,
                Unfit::OtherRevision {
                    asked: Known::NotSaid,
                    tested: Known::Is(rev),
                } if rev == "Version 6.0"
            )
        }),
        "{unfit:?}"
    );
    let with_v51 = choose(Some("Version 5.1"), &unknown_rev);
    let shown = with_v51.report().to_string();
    assert!(
        shown.contains("data sheet Version 6.0, not of the chosen edition"),
        "{shown}"
    );
    let of_the_old = own("Version 2.1", "[3, 4, 5, 4, 3]");
    assert_eq!(careful(&choose(Some("Version 5.1"), &of_the_old)), 25.9);
    assert!(careful(&choose(Some("Version 2.1"), &of_the_old)) < 3.0);
}

/// The older sheet of the line does not know the variant with fibers, so it is compared with nothing of it
#[test]
fn editions_of_a_line_say_nothing_about_a_variant_with_fibers() {
    let fibers = filament("overture/PLA/matte_pla", Some("carbon_fiber_black"));
    assert!(fibers.editions().is_empty(), "{:?}", fibers.editions());
    assert!(
        !fibers
            .report()
            .to_string()
            .contains("Editions of its data sheet give other averages")
    );
    assert!(
        Filament::choose_edition(
            "overture/PLA/matte_pla",
            Some("carbon_fiber_black"),
            "Version 5.1",
            &[],
        )
        .is_err()
    );
    let own: Vec<_> = (fibers.facts().iter())
        .filter(|f| f.of == Of::ThisColor)
        .map(|f| (f.printed.as_str(), &f.edition))
        .collect();
    assert_eq!(own.len(), 4);
    assert!(own.contains(&("28.8 ± 0.7 MPa", &Known::NotSaid)));
    assert!(own.iter().all(|(_, edition)| **edition == Known::NotSaid));
}

/// What the data hold for a load of a moment across the layers, judged here by hand after the rules in the guide. The
/// solver has to come to the same for every product
#[test]
fn the_guide_counts_what_the_data_hold() {
    let is_across = |f: &&Fact| {
        let is_strength = f.what == What::Strength && f.bars == Bars::Printed;
        is_strength && f.pulled == Pulled::AcrossLayers
    };
    let mut counts = BTreeMap::new();
    for product in catalog().products() {
        let filament = filament(&product.path, None);
        let own: Vec<&Fact> = filament.facts().iter().filter(is_across).collect();
        if own.is_empty() {
            let lacks = filament.lacks(Question::Across);
            assert!(
                matches!(lacks, Lacks::PullAcross | Lacks::AWordOnTheSpread),
                "{}: {lacks}",
                product.path
            );
            continue;
        }
        // the heat of the test is said, or set by a standard that is named
        let has_heat = |m: &Measurement| {
            let sets_heat = |method: &String| {
                let standards = ["ISO 527", "ISO 178", "D638", "D790"];
                standards.iter().any(|name| method.contains(name))
            };
            m.temperature != Known::NotSaid || m.method.said().is_some_and(sets_heat)
        };
        let is_enough = |f: &&&Fact| {
            // no source says what its ± is, and as the error of five bars it has to leave something too
            let spread = |v: &Values<Pressure>| match v {
                Values::Average {
                    of,
                    spread: Known::Is(spread),
                    ..
                } => of.get().in_mpa() > 3.0 * 5_f64.sqrt() * spread.by().in_mpa(),
                _ => false,
            };
            f.of == Of::TheLine
                && f.confirmed.is_found()
                && f.stress.as_ref().is_some_and(spread)
                && f.measurement.as_ref().is_some_and(has_heat)
                && (filament.takes_water().is_none() || f.water == Known::Is(Water::Damp))
        };
        let is_treated = |f: &&Fact| matches!(f.treated, Known::Is(Treated::Was(_)));
        let enough: Vec<&&Fact> = own.iter().filter(is_enough).collect();
        let is_untreated = |f: &&Fact| f.treated == Known::Is(Treated::No);
        // two editions with other averages, and nobody knows which of them the spool is
        let is_open = |f: &&&Fact| f.edition != Known::NotSaid;
        let name = if enough.is_empty() {
            "too little"
        } else if enough.iter().all(is_open) {
            "edition not said"
        } else if enough.iter().any(|f| is_untreated(f)) {
            "enough"
        } else if enough.iter().all(|f| is_treated(f)) {
            "for treated parts"
        } else {
            "treatment not said"
        };
        let judged = match filament.lacks(Question::Across) {
            Lacks::Nothing => "enough",
            Lacks::AWordOnTreatment => "treatment not said",
            Lacks::AWordOnTheEdition => "edition not said",
            Lacks::UntreatedBars => "for treated parts",
            _ => "too little",
        };
        assert_eq!(name, judged, "{}", product.path);
        *counts.entry(name).or_insert(0) += 1;
    }
    let expected = [
        ("enough", 12),
        ("treatment not said", 2),
        ("edition not said", 7),
        ("for treated parts", 11),
        ("too little", 10),
    ];
    assert_eq!(counts, BTreeMap::from(expected));
}

/// The careful end and the average of a limit across the layers that a part may hold by, to a tenth of a MPa
fn ends(filament: &Filament, service: &Service) -> (f64, f64) {
    let limit = filament.profile().strength_across_layers(service).unwrap();
    assert!(limit.carries(), "{limit:?}");
    let tenth = |mpa: f64| (10.0 * mpa).round() / 10.0;
    (
        tenth(limit.range().careful()),
        tenth(limit.range().average()),
    )
}

/// One record of a file of a paper about the Own Blend of a workshop, with its state, its speed and what was measured
fn a_record(
    id: &str,
    direction: &str,
    treated: &str,
    speed: &str,
    bars: u8,
    measured: &str,
) -> String {
    format!(
        r#"{{"id": "{id}", "direction": "{direction}", "treated": "{treated}", "bars": {bars}, "measured": {measured},
          "print": {{"printer": "not said", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 2, "infill_percent": 100, "pattern": "not said",
            "raster": "±45°", "nozzle_celsius": "not said", "bed_celsius": "not said", "speed_mm_s": {speed}}}}}"#
    )
}

fn a_blend(records: &[String]) -> Filament {
    let text = format!(
        r#"{{"source": {{"kind": "paper", "title": "Bars made for this test", "by": "a test", "address": "tests/filament.rs",
          "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"}},
        "shared": {{"product": {{"maker": "Workshop", "line": "Own Blend", "variant": "grey"}}, "made": "printed",
          "standard": "not said", "conditioning": "not said", "water": "not said", "test_celsius": 23,
          "humidity_percent": "not said", "found": "here", "reading": "printed", "note": "not said"}},
        "records": [{}], "catalog_bars": []}}"#,
        records.join(", ")
    );
    let file = [UsersFile::read("blend.json", &text).unwrap()];
    Filament::from_files("Workshop", "Own Blend", Some("grey"), &file).unwrap()
}

const EACH: &str = r#"{"kind": "strength", "unit": "MPa", "each": [30, 33, 24, 31, 32]}"#;

#[test]
fn a_limit_rests_only_on_bars_that_fit() {
    let up = |id: &str, treated: &str, bars: u8, each: &str| {
        let measured = format!(r#"{{"kind": "strength", "unit": "MPa", "each": {each}}}"#);
        a_record(id, "across the layers", treated, "40", bars, &measured)
    };
    let good = up("good", "no", 5, "[30, 33, 24, 31, 32]");
    let ends = |others: &[String]| {
        let records = [std::slice::from_ref(&good), others].concat();
        ends(&a_blend(&records), &MOMENT)
    };
    assert_eq!(ends(&[]), (20.0, 30.0));
    // no other bars raise what the good ones give, however strong they are
    let annealed = "annealed at 100 °C for 2 h";
    for other in [
        up("annealed", annealed, 3, "[60, 62, 64]"),
        up("unknown", "not said", 3, "[60, 62, 64]"),
    ] {
        assert_eq!(ends(&[other]), (20.0, 30.0));
    }
    // but what took less counts against a part
    assert_eq!(ends(&[up("annealed", annealed, 3, "[10, 11, 12]")]).0, 7.3);
    assert_eq!(ends(&[up("two", "no", 2, "[18, 40]")]).0, 18.0);
    assert_eq!(
        ends(&[up("unknown", "not said", 3, "[18, 19, 40]")]).0,
        17.1
    );

    // the sheet of the line is enough, which must not open the door for the annealed bars of a user
    let black = r#"{"catalog": "overture/PLA/easy", "variant": "black"}"#;
    let line = filament("overture/PLA/easy", Some("black"));
    let text = own_bars(black)
        .replacen(
            r#""treated": "not said""#,
            r#""treated": "annealed at 100 °C""#,
            1,
        )
        .replacen("[30, 33, 24, 31, 32]", "[60, 62, 64, 61, 63]", 1);
    let file = [UsersFile::read("bars.json", &text).unwrap()];
    let own = Filament::choose("overture/PLA/easy", Some("black"), &file).unwrap();
    assert_eq!(self::ends(&own, &MOMENT), self::ends(&line, &MOMENT));
    assert_eq!(self::ends(&line, &MOMENT), (26.3, 39.4));
}

/// A strength without a direction may be of the weakest one
#[test]
fn a_strength_without_a_direction_lowers_a_limit_and_makes_none() {
    let with = |stress: u8| {
        let unnamed = format!(r#"{{"kind": "strength", "unit": "MPa", "unnamed": {stress}}}"#);
        a_blend(&[
            a_record("up", "across the layers", "no", "40", 5, EACH),
            a_record("flat", "crossed lines", "no", "40", 5, EACH),
            a_record("unclear", "not said", "no", "40", 5, &unnamed),
        ])
    };
    // 36 / 1.5 is above the 20 MPa of the good bars, and 27 / 1.5 is below
    assert_eq!(ends(&with(36), &MOMENT), (20.0, 30.0));
    let low = with(27);
    assert_eq!(ends(&low, &MOMENT), (18.0, 30.0));
    let flat = low
        .profile()
        .strength_in_layers(Lines::Crossed, &MOMENT)
        .unwrap();
    assert!((flat.range().careful() - 18.0).abs() < 1e-9);
    let told = |a: &Assumption| matches!(a, Assumption::LoweredBy(data) if data.reasons.contains(&Unfit::NoDirection));
    assert!(flat.assumptions().iter().any(told));

    let alone = a_blend(&[a_record("unclear", "not said", "no", "40", 5, EACH)]);
    assert_eq!(alone.lacks(Question::Across), Lacks::PullAcross);
}

/// Every product that the guide counts for its line has a variant that gets the same, if the catalog has any of it
#[test]
fn what_a_line_is_enough_for_reaches_a_variant_of_it() {
    let filled = filament("bambu_lab/PPS/pps_cf", Some("black"));
    assert_eq!(filled.contents(), &Contents::AsLine);
    assert_eq!(filled.lacks(Question::Across), Lacks::Nothing);

    let all = outlook().unwrap();
    let mut without = Vec::new();
    for lacks in [
        Lacks::Nothing,
        Lacks::AWordOnTreatment,
        Lacks::AWordOnTheEdition,
        Lacks::UntreatedBars,
    ] {
        let products = all[&Question::Across].lacking(lacks);
        assert!(!products.is_empty());
        for path in products {
            let variants = &catalog().product(path).unwrap().variants;
            if variants.is_empty() {
                without.push(path.as_str());
                continue;
            }
            let mut own = variants.iter().map(|v| filament(path, Some(&v.id)));
            assert!(own.any(|f| f.lacks(Question::Across) == lacks), "{path}");
        }
    }
    assert_eq!(
        without,
        ["overture/PETG/petg_refill", "overture/PA6/easy_nylon"]
    );
    // without fibers in the line, a color that wears out a nozzle has something in it
    let glow = catalog().products().iter().find_map(|p| {
        let is_it = |tags: &[String]| {
            tags.iter().any(|t| t == "abrasive") && tags.iter().any(|t| t == "glow")
        };
        let variant = p.variants.iter().find(|v| is_it(&v.traits))?;
        p.variants
            .iter()
            .any(|v| v.traits.is_empty())
            .then_some((p, variant))
    });
    let (product, variant) = glow.unwrap();
    assert!(
        matches!(filament(&product.path, Some(&variant.id)).contents(), Contents::More(m) if m.contains(&"abrasive".into()))
    );
}

#[test]
fn the_weakest_bar_is_a_careful_end_from_three_bars_on() {
    let up = |bars: u8, weakest: &str| {
        let measured = format!(
            r#"{{"kind": "strength", "unit": "MPa", "average": 36, "plus_minus": "not said", "weakest": {weakest}}}"#
        );
        a_blend(&[a_record(
            "up",
            "across the layers",
            "no",
            "40",
            bars,
            &measured,
        )])
    };
    assert_eq!(ends(&up(5, "30"), &MOMENT), (24.0, 36.0));
    for few in [up(2, "30"), up(5, r#""not said""#)] {
        assert_eq!(few.lacks(Question::Across), Lacks::PullAcross);
    }
}

#[test]
fn what_a_spread_means_stays_with_its_value() {
    let with = |id: &str, average: f64, means: &str| {
        let measured = format!(
            r#"{{"kind": "strength", "unit": "MPa", "average": {average}, "plus_minus": 1.0, "means": "{means}", "weakest": "not said"}}"#
        );
        a_record(id, "across the layers", "no", "40", 5, &measured)
    };
    for (means, shown) in [
        ("half of the range", "(± is the half of the range)"),
        ("standard error", "(± is the standard error)"),
        ("not said", "(the source does not say what ± means)"),
    ] {
        let two = a_blend(&[with("a", 40.0, means), with("b", 40.8, means)]);
        let report = two.report();
        assert_eq!(report.conflicts, [], "{means}");
        assert!(report.to_string().contains(shown), "{report}");
        let apart = a_blend(&[with("a", 40.0, means), with("b", 43.0, means)]);
        assert_eq!(apart.report().conflicts.len(), 1, "{means}");
    }
}

/// The error or the confidence of an average is less than the bars differ
#[test]
fn only_a_spread_of_the_bars_makes_a_careful_end() {
    for (means, lack) in [
        ("standard deviation", Lacks::Nothing),
        ("half of the range", Lacks::Nothing),
        ("not said", Lacks::Nothing),
        ("standard error", Lacks::PullAcross),
        ("95 % confidence", Lacks::PullAcross),
    ] {
        let measured = format!(
            r#"{{"kind": "strength", "unit": "MPa", "average": 36, "plus_minus": 1, "means": "{means}", "weakest": "not said"}}"#
        );
        let up = a_blend(&[a_record(
            "up",
            "across the layers",
            "no",
            "40",
            5,
            &measured,
        )]);
        assert_eq!(up.lacks(Question::Across), lack, "{means}");
    }
}

#[test]
fn a_load_that_stays_needs_a_test_in_every_way_of_printing() {
    let pull = |id: &str, treated: &str, speed: &str| {
        a_record(id, "across the layers", treated, speed, 5, EACH)
    };
    let stay = |id: &str, treated: &str, speed: &str, stress: u8, minutes: u16, outcome: &str| {
        let measured = format!(
            r#"{{"kind": "endured", "stress": {stress}, "unit": "MPa", "time": {minutes}, "time_unit": "min", "outcome": "{outcome}"}}"#
        );
        a_record(id, "across the layers", treated, speed, 3, &measured)
    };
    let lacks = |records: &[String]| a_blend(records).lacks(Question::AcrossForAnHour);
    let slow = pull("slow", "no", "40");
    let held = stay("held", "no", "40", 20, 120, "held");
    assert_eq!(lacks(&[slow.clone(), held.clone()]), Lacks::Nothing);
    assert_eq!(lacks(std::slice::from_ref(&held)), Lacks::PullAcross);
    assert_eq!(lacks(std::slice::from_ref(&slow)), Lacks::StayAcross);
    assert_eq!(
        lacks(&[slow.clone(), stay("short", "no", "40", 20, 50, "held")]),
        Lacks::StayAcross
    );

    // every way of printing that somebody tested under a load has to hold it for so long
    let short = stay("fast-held", "no", "200", 5, 50, "held");
    assert_eq!(
        lacks(&[slow.clone(), held.clone(), short]),
        Lacks::StayAcross
    );
    let long = stay("fast-held", "no", "200", 5, 120, "held");
    let both = a_blend(&[slow.clone(), held.clone(), long]);
    assert_eq!(ends(&both, &stays(1.0)).0, 3.3);

    // bars that broke in the hour lower what is left, and never raise it
    for (stress, minutes, careful) in [
        (20, 10, 13.3),
        (15, 10, 10.0),
        (25, 10, 13.3),
        (15, 90, 13.3),
    ] {
        let broke = stay("broke", "no", "40", stress, minutes, "broke");
        let found = ends(&a_blend(&[slow.clone(), held.clone(), broke]), &stays(1.0));
        assert_eq!(found.0, careful, "{stress} MPa, {minutes} min");
    }

    // bars with all lines along the pull hold the longest, so they show nothing by holding and much by breaking
    let flat = |id: &str, lines: &str, stress: u8, outcome: &str| {
        stay(id, "no", "40", stress, 60, outcome).replacen("across the layers", lines, 1)
    };
    let pulled = pull("flat", "no", "40").replacen("across the layers", "crossed lines", 1);
    let along = |records: &[String]| a_blend(records).lacks(Question::AlongForAnHour);
    let crossed = flat("crossed", "crossed lines", 20, "held");
    let lines = flat("lines", "along the lines", 20, "held");
    let broke = flat("broke", "along the lines", 9, "broke");
    assert_eq!(along(&[pulled.clone(), crossed.clone()]), Lacks::Nothing);
    assert_eq!(along(&[pulled.clone(), lines]), Lacks::StayAlong);
    let broke = a_blend(&[pulled, crossed, broke]);
    let limit = broke
        .profile()
        .strength_in_layers(Lines::Crossed, &stays(1.0))
        .unwrap();
    assert!(
        limit.carries() && (limit.range().careful() - 6.0).abs() < 1e-9,
        "{limit:?}"
    );

    // one word on treatment is all that these lack
    let unknown = stay("held", "not said", "40", 20, 120, "held");
    assert_eq!(
        lacks(&[slow.clone(), unknown.clone()]),
        Lacks::AWordOnTreatment
    );
    assert_eq!(
        lacks(&[pull("slow", "not said", "40"), unknown]),
        Lacks::AWordOnTreatment
    );
    let annealed = stay("held", "annealed at 100 °C", "40", 20, 120, "held");
    assert_eq!(lacks(&[slow, annealed]), Lacks::StayAcross);
}

/// Any source of the product that names another way of printing makes a gap for a load that stays,
/// whatever else keeps that source from carrying an answer, unless the part names its own way
#[test]
fn any_source_that_names_another_way_needs_a_long_test() {
    let stay = |id: &str, speed: &str, stress: u8, minutes: u16| {
        let measured = format!(
            r#"{{"kind": "endured", "stress": {stress}, "unit": "MPa", "time": {minutes}, "time_unit": "min", "outcome": "held"}}"#
        );
        a_record(id, "across the layers", "no", speed, 3, &measured)
    };
    let paper = |name: &str, water: &str, celsius: u8, records: &[String]| {
        let text = format!(
            r#"{{"source": {{"kind": "paper", "title": "{name}", "by": "a test", "address": "tests/filament.rs",
              "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"}},
            "shared": {{"product": {{"maker": "Workshop", "line": "Own Blend", "variant": "grey"}}, "made": "printed",
              "standard": "not said", "conditioning": "not said", "water": "{water}", "test_celsius": {celsius},
              "humidity_percent": "not said", "found": "here", "reading": "printed", "note": "not said"}},
            "records": [{}], "catalog_bars": []}}"#,
            records.join(", ")
        );
        UsersFile::read(name, &text).unwrap()
    };
    let base = paper(
        "slow.json",
        "not said",
        23,
        &[
            a_record("slow", "across the layers", "no", "40", 5, EACH),
            stay("held", "40", 20, 120),
        ],
    );
    let stiffness = r#"{"kind": "stiffness", "unit": "MPa", "each": [2400, 2500, 2600]}"#;
    let fast_pull = a_record("fast-pull", "across the layers", "no", "200", 5, EACH);
    let fast_stiff = a_record("fast-stiff", "across the layers", "no", "200", 3, stiffness);
    let fast_annealed = a_record(
        "fast-annealed",
        "across the layers",
        "annealed at 100 °C",
        "200",
        5,
        EACH,
    );
    let named_slow = Service {
        way: PrintSettings {
            speed: Known::Is("40 mm/s".into()),
            ..PrintSettings::NOT_SAID
        },
        ..stays(1.0)
    };
    for (label, water, celsius, record) in [
        ("pull", "not said", 23, fast_pull.clone()),
        ("stiffness", "not said", 23, fast_stiff),
        ("annealed", "not said", 23, fast_annealed),
        ("damp", "damp", 23, fast_pull.clone()),
        ("warm", "not said", 60, fast_pull),
    ] {
        let other = paper(&format!("{label}.json"), water, celsius, &[record]);
        let blend = Filament::from_files(
            "Workshop",
            "Own Blend",
            Some("grey"),
            &[base.clone(), other],
        )
        .unwrap();
        let gap = blend
            .profile()
            .strength_across_layers(&stays(1.0))
            .unwrap_err();
        let Gap::Evidence { unfit, .. } = gap else {
            panic!("{label}: expected evidence gap");
        };
        let has_fast = unfit.iter().flat_map(|u| &u.reasons).any(|r| {
            matches!(r, Unfit::NeverHeldSoLong(way) if way.speed == Known::Is("200 mm/s".into()))
        });
        assert!(has_fast, "{label}: {unfit:?}");
        assert_eq!(ends(&blend, &named_slow).0, 13.3, "{label}");
    }

    // bundled catalog + supplement: PolySonic PLA has 46.7 mm/s in the catalog and 300 mm/s in the supplement
    let own_stay = |records: &str| {
        let text = format!(
            r#"{{"source": {{"kind": "own test", "title": "Creep bars", "by": "a test", "address": "tests/filament.rs",
              "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"}},
            "shared": {{"product": {{"catalog": "polysonic/PLA/pla", "variant": "black"}}, "made": "printed",
              "bars": 3, "standard": "not said", "conditioning": "not said", "treated": "no", "water": "not said",
              "test_celsius": 23, "humidity_percent": "not said", "found": "here", "reading": "printed", "note": "not said"}},
            "records": [{records}], "catalog_bars": []}}"#
        );
        UsersFile::read("polysonic-creep.json", &text).unwrap()
    };
    let one_way = |id: &str, nozzle: u16, speed: &str, stress: u8| {
        format!(
            r#"{{"id": "{id}", "direction": "across the layers",
              "measured": {{"kind": "endured", "stress": {stress}, "unit": "MPa", "time": 120, "time_unit": "min", "outcome": "held"}},
              "print": {{"printer": "not said", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 2, "infill_percent": 100,
                "pattern": "not said", "raster": "not said", "nozzle_celsius": {nozzle}, "bed_celsius": "not said", "speed_mm_s": {speed}}}}}"#
        )
    };
    let slow_bars = one_way("slow-stay", 210, "46.7", 15);
    let fast_bars = one_way("fast-stay", 230, "300", 12);

    let only_slow =
        Filament::choose("polysonic/PLA/pla", Some("black"), &[own_stay(&slow_bars)]).unwrap();
    assert_eq!(
        only_slow.lacks(Question::AcrossForAnHour),
        Lacks::StayAcross
    );
    let gap = only_slow
        .profile()
        .strength_across_layers(&stays(1.0))
        .unwrap_err();
    let Gap::Evidence { unfit, .. } = gap else {
        panic!("expected evidence gap for untested 300 mm/s way");
    };
    assert!(
        unfit.iter().flat_map(|u| &u.reasons).any(|r| {
            matches!(r, Unfit::NeverHeldSoLong(way) if way.speed == Known::Is("300 mm/s".into()))
        }),
        "{unfit:?}"
    );
    let slow_service = Service {
        way: PrintSettings {
            nozzle: Known::Is("210 °C".into()),
            speed: Known::Is("46.7 mm/s".into()),
            ..PrintSettings::NOT_SAID
        },
        ..stays(1.0)
    };
    assert_eq!(ends(&only_slow, &slow_service).0, 10.0);

    let both_ways = Filament::choose(
        "polysonic/PLA/pla",
        Some("black"),
        &[own_stay(&format!("{slow_bars}, {fast_bars}"))],
    )
    .unwrap();
    assert_eq!(ends(&both_ways, &stays(1.0)).0, 8.0);

    // an unconfirmed source naming another way of printing also triggers NeverHeldSoLong
    let mut measurements = only_slow.profile().measurements().to_vec();
    measurements.retain(|m| {
        !matches!(
            &m.specimen,
            Known::Is(Specimen::Printed(w)) if w.speed == Known::Is("300 mm/s".into())
        )
    });
    let mut unconfirmed = measurements
        .iter()
        .find(|m| matches!(m.property, Property::Strength(..)))
        .unwrap()
        .clone();
    unconfirmed.source.read = Reading::NotFound(Date::new(2026, 12, 24).unwrap());
    unconfirmed.specimen = Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        speed: Known::Is("250 mm/s".into()),
        ..PrintSettings::NOT_SAID
    }));
    measurements.push(unconfirmed);
    let with_unconfirmed = Profile::new(
        only_slow.profile().id(),
        only_slow.profile().kind().clone(),
        measurements,
    )
    .unwrap();
    let Gap::Evidence { unfit, .. } = with_unconfirmed
        .strength_across_layers(&stays(1.0))
        .unwrap_err()
    else {
        panic!("expected evidence gap for unconfirmed 250 mm/s way");
    };
    assert!(
        unfit.iter().flat_map(|u| &u.reasons).any(|r| {
            matches!(r, Unfit::NeverHeldSoLong(way) if way.speed == Known::Is("250 mm/s".into()))
        }),
        "{unfit:?}"
    );

    // a polyamide with a short dry creep test must not be misclassified as Lacks::AWordOnTheSpread
    let dry_short = r#"{"source": {"kind": "own test", "title": "Dry creep", "by": "a test", "address": "tests/filament.rs",
          "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"},
        "shared": {"product": {"catalog": "polymide/PA6/copa", "variant": "black"}, "made": "printed",
          "bars": 3, "standard": "not said", "conditioning": "not said", "treated": "no", "water": "dry",
          "test_celsius": 23, "humidity_percent": "not said", "found": "here", "reading": "printed", "note": "not said",
          "print": {"printer": "not said", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 2, "infill_percent": 100,
            "pattern": "not said", "raster": "±45°", "nozzle_celsius": 260, "bed_celsius": 50, "speed_mm_s": 40}},
        "records": [{"id": "short-dry", "direction": "across the layers",
          "measured": {"kind": "endured", "stress": 10, "unit": "MPa", "time": 30, "time_unit": "min", "outcome": "held"}}],
        "catalog_bars": []}"#;
    let dry_file = UsersFile::read("dry-creep.json", dry_short).unwrap();
    let copa = Filament::choose("polymide/PA6/copa", Some("black"), &[dry_file]).unwrap();
    assert_eq!(copa.lacks(Question::AcrossForAnHour), Lacks::TwoTests);
}
