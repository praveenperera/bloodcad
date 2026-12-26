//! Loads that stay, and bars that were printed in several ways

use feruscad_strength::{
    Date, Known, Lasts, LineWay, Lines, Measurement, Outcome, PrintSettings, Property, Pulled,
    Reading, Specimen, Treated, Water, WhoseData,
};
use feruscad_strength_ties::{average, black, endured, hours, measured, room};

fn at_speed(speed: &str, mut m: Measurement) -> Measurement {
    m.specimen = Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        speed: Known::Is(speed.into()),
        ..PrintSettings::NOT_SAID
    }));
    m
}

/// The careful end across the layers for 100 hours, beside bars that took 45 MPa for a moment
fn careful(tests: &[(&str, f64, f64)]) -> Option<f64> {
    let mut all = vec![measured(Property::Strength(
        Pulled::AcrossLayers,
        average(45.0),
    ))];
    all.extend(
        tests
            .iter()
            .map(|&(speed, stress, time)| at_speed(speed, endured(stress, time, Outcome::Held))),
    );
    let limit = black(all).strength_across_layers(&room(Lasts::For(hours(100.0))));
    let limit = limit.ok()?;
    limit.carries().then(|| limit.range().careful())
}

#[test]
fn the_lowest_of_the_ways_counts_and_the_best_within_one() {
    let slow = ("30 mm/s", 9.0, 200.0);
    let fast = ("200 mm/s", 3.0, 200.0);
    assert!(careful(&[slow]).is_some_and(|c| c > 5.9 && c <= 6.0));
    assert!(careful(&[fast]).is_some_and(|c| c > 1.9 && c <= 2.0));
    // nobody showed that a fast print takes what slow ones held
    let both = careful(&[slow, fast]).unwrap();
    assert!(both > 1.9 && both <= 2.0, "{both}");
    // within one way more is known by the better test
    let twice = careful(&[slow, ("30 mm/s", 6.0, 500.0)]).unwrap();
    assert!(twice > 5.9 && twice <= 6.0, "{twice}");
}

#[test]
fn a_way_without_a_test_that_lasted_is_a_gap() {
    assert_eq!(
        careful(&[("30 mm/s", 9.0, 200.0), ("200 mm/s", 12.0, 50.0)]),
        None
    );
    // a way that adds a setting not named by the held test (no direct clash) still needs its own test
    let pulled = measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
    let held_slow = at_speed("30 mm/s", endured(9.0, 200.0, Outcome::Held));
    let mut short_with_nozzle = at_speed("30 mm/s", endured(12.0, 50.0, Outcome::Held));
    if let Known::Is(Specimen::Printed(settings)) = &mut short_with_nozzle.specimen {
        settings.nozzle = Known::Is("230 C".into());
    }
    let limit = black(vec![pulled, held_slow, short_with_nozzle])
        .strength_across_layers(&room(Lasts::For(hours(100.0))))
        .ok();
    assert_eq!(
        limit.filter(|l| l.carries()).map(|l| l.range().careful()),
        None
    );
}

/// The careful end in the plane of the layers, for a part with crossed lines
fn in_layers(all: Vec<Measurement>) -> Option<f64> {
    let limit = black(all)
        .strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
        .ok()?;
    limit.carries().then(|| limit.range().careful())
}

#[test]
fn lines_that_nobody_names_count_as_the_layers_do() {
    let lying = |lines, mpa| measured(Property::Strength(Pulled::InLayers(lines), average(mpa)));
    let upright = |mpa| measured(Property::Strength(Pulled::AcrossLayers, average(mpa)));
    let near = |found: Option<f64>, exact: f64| {
        found.is_some_and(|f| f <= exact && f > exact * (1.0 - 1e-15))
    };
    for lines in [Known::NotSaid, Known::Is(LineWay::Along)] {
        // alone it carries nothing, and beside the layers the lower of both counts
        assert_eq!(in_layers(vec![lying(lines.clone(), 110.0)]), None);
        for (own, layers, exact) in [(110.0, 45.0, 30.0), (30.0, 45.0, 20.0)] {
            let found = in_layers(vec![lying(lines.clone(), own), upright(layers)]);
            assert!(near(found, exact), "{lines:?} {own} {layers}: {found:?}");
        }
        // bars with crossed lines carry it themselves, and it is a cap for them
        let crossed = lying(Known::Is(LineWay::Crossed), 60.0);
        let found = in_layers(vec![crossed.clone(), lying(lines.clone(), 110.0)]);
        assert!(near(found, 40.0), "{found:?}");
        let found = in_layers(vec![crossed, lying(lines, 30.0)]);
        assert!(near(found, 20.0), "{found:?}");
    }
    assert_eq!(in_layers(vec![upright(45.0)]), None);
}

/// `ways_of_pulls` in Lean: a way that only pulled bars name is a gap if it is known to differ from
/// every way that held
#[test]
fn a_way_that_is_known_from_pulls_needs_a_test_too() {
    let pulled = || measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
    let held = |speed| at_speed(speed, endured(9.0, 200.0, Outcome::Held));
    let careful = |all: Vec<Measurement>| {
        let limit = black(all).strength_across_layers(&room(Lasts::For(hours(100.0))));
        let limit = limit.ok()?;
        limit.carries().then(|| limit.range().careful())
    };
    let slow = "30 mm/s";
    assert_eq!(
        careful(vec![at_speed("200 mm/s", pulled()), held(slow)]),
        None
    );
    assert!(careful(vec![at_speed(slow, pulled()), held(slow)]).is_some());
    // it does not say its speed, so nobody knows that it differs
    assert!(careful(vec![pulled(), held(slow)]).is_some());
    let more = vec![at_speed("200 mm/s", pulled()), held(slow), held("200 mm/s")];
    assert!(careful(more).is_some());
}

/// `any_source_way_is_a_gap` and `ways_of_weak_sources` in Lean: a way of
/// printing named by ANY source of the product (unconfirmed, treated, damp, dry, or pulled-only) is
/// a gap when it clashes with every way that held long enough, unless the user names the part's way.
/// Sources of another product and silent settings cause no gap
#[test]
fn a_way_named_by_any_weak_source_is_a_gap() {
    let pulled = || measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
    let held_slow = || at_speed("30 mm/s", endured(9.0, 200.0, Outcome::Held));
    let mut named_slow = room(Lasts::For(hours(100.0)));
    named_slow.way = PrintSettings {
        speed: Known::Is("30 mm/s".into()),
        ..PrintSettings::NOT_SAID
    };
    let check = |all: Vec<Measurement>, service| {
        let limit = black(all).strength_across_layers(&service).ok()?;
        limit.carries().then(|| limit.range().careful())
    };
    let day = Date::new(2026, 12, 24).expect("a day");
    let weak_fast = [
        ("not found", {
            let mut m = at_speed("200 mm/s", pulled());
            m.source.read = Reading::NotFound(day);
            m
        }),
        ("not compared", {
            let mut m = at_speed("200 mm/s", pulled());
            m.source.read = Reading::NotCompared;
            m
        }),
        ("annealed", {
            let mut m = at_speed("200 mm/s", pulled());
            m.treated = Known::Is(Treated::Was("annealed".into()));
            m
        }),
        ("damp", {
            let mut m = at_speed("200 mm/s", pulled());
            m.water = Known::Is(Water::Damp);
            m
        }),
        ("dry", {
            let mut m = at_speed("200 mm/s", pulled());
            m.water = Known::Is(Water::Dry);
            m
        }),
    ];
    for (name, extra) in weak_fast {
        let all = vec![pulled(), held_slow(), extra];
        assert_eq!(
            check(all.clone(), room(Lasts::For(hours(100.0)))),
            None,
            "{name} must block unnamed creep"
        );
        assert!(
            check(all, named_slow.clone()).is_some(),
            "{name} should allow explicitly named tested way"
        );
    }
    // another product does not block
    let mut other = at_speed("200 mm/s", pulled());
    other.of = WhoseData::Another("Other PLA".into());
    assert!(
        check(
            vec![pulled(), held_slow(), other],
            room(Lasts::For(hours(100.0)))
        )
        .is_some()
    );
    // a silent setting (only nozzle named, no speed clash) does not block
    let mut nozzle_only = pulled();
    nozzle_only.specimen = Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        nozzle: Known::Is("230 C".into()),
        ..PrintSettings::NOT_SAID
    }));
    nozzle_only.source.read = Reading::NotFound(day);
    assert!(
        check(
            vec![pulled(), held_slow(), nozzle_only],
            room(Lasts::For(hours(100.0)))
        )
        .is_some()
    );
}
