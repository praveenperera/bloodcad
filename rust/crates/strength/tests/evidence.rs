//! What may become a limit, and what stays a gap

use std::sync::Arc;

use bloodcad_kernel::{BoxPosition, Direction, block, v3};
use bloodcad_strength::{
    Ask, Assumption, Date, Endured, Gap, Known, Lasts, LineWay, Lines, Load, Measurement, Need,
    Outcome, Place, Print, PrintSettings, Product, Profile, ProfileError, ProfileKind, Property,
    Pulled, Question, QuestionError, Safety, Service, Source, Specimen, Stacked, Supports,
    Temperature, Unfit, Values, Verdict, WhoseData,
};
use bloodcad_units::{Force, Length, Positive, Pressure, Time};

fn mpa(count: f64) -> Positive<Pressure> {
    Positive::new(Pressure::mpa(count)).unwrap()
}

fn hours(count: f64) -> Lasts {
    Lasts::For(Positive::new(Time::minutes(60.0 * count)).unwrap())
}

fn room(lasts: Lasts) -> Service {
    Service {
        lasts,
        warmest: Temperature::ROOM,
    }
}

fn average(count: f64) -> Values<Pressure> {
    Values::Average {
        of: mpa(count),
        deviation: Known::NotSaid,
        weakest: Known::NotSaid,
    }
}

const CROSSED: Pulled = Pulled::InLayers(Known::Is(LineWay::Crossed));

/// A measurement that nothing is wrong with
fn measured(property: Property) -> Measurement {
    let settings = PrintSettings {
        filled_percent: Known::Is(100),
        ..PrintSettings::NOT_SAID
    };
    Measurement {
        property,
        source: Source {
            document: "bars of the test".into(),
            place: "this file".into(),
            revision: Known::NotSaid,
            read_on: Date::new(2026, 12, 24).unwrap(),
        },
        of: WhoseData::ThisLine {
            variant: Known::Is("black".into()),
            grade: Known::NotSaid,
        },
        specimen: Known::Is(Specimen::Printed(settings)),
        method: Known::NotSaid,
        conditioning: Known::NotSaid,
        temperature: Known::Is(Temperature::ROOM),
        bars: Known::Is(5),
    }
}

fn product(variant: Known<String>) -> Product {
    Product {
        maker: "Somebody".into(),
        line: "PLA Test".into(),
        grade: Known::NotSaid,
        variant,
        sku: Known::NotSaid,
        revision: Known::NotSaid,
    }
}

fn profile(measurements: Vec<Measurement>) -> Profile {
    let kind = ProfileKind::Users(product(Known::Is("Black".into())));
    Profile::new("test", kind, measurements).unwrap()
}

/// Without the last digits, as a careful end is rounded down
fn rounded(x: f64) -> f64 {
    (1e9 * x).round() / 1e9
}

/// Why the only measurement of a profile is no limit
fn reasons(gap: Gap) -> Vec<Unfit> {
    let Gap::Evidence { unfit, .. } = gap else {
        panic!("{gap} is about the model");
    };
    assert_eq!(unfit.len(), 1);
    unfit[0].reasons.clone()
}

#[test]
fn the_careful_end_is_the_weakest_bar_or_two_thirds_of_the_average() {
    let of = |values| {
        let p = profile(vec![measured(Property::Strength(CROSSED, values))]);
        let limit = p.strength_in_layers(Lines::Crossed, room(Lasts::Moment));
        let range = limit.unwrap().range();
        (rounded(range.careful()), range.average())
    };
    assert_eq!(of(average(45.0)), (30.0, 45.0));
    assert_eq!(of(Values::Each(vec![mpa(44.0), mpa(46.0)])), (30.0, 45.0));
    assert_eq!(of(Values::Each(vec![mpa(20.0), mpa(70.0)])), (20.0, 45.0));
    let weak = Values::Average {
        of: mpa(45.0),
        deviation: Known::NotSaid,
        weakest: Known::Is(mpa(12.0)),
    };
    assert_eq!(of(weak), (12.0, 45.0));
}

#[test]
fn a_measurement_that_does_not_fit_is_no_limit() {
    let good = measured(Property::Strength(CROSSED, average(45.0)));
    let why = |m: Measurement| {
        let limit = profile(vec![m]).strength_in_layers(Lines::Crossed, room(Lasts::Moment));
        reasons(limit.unwrap_err())
    };
    let molded = Measurement {
        specimen: Known::Is(Specimen::Molded),
        ..good.clone()
    };
    assert_eq!(why(molded), [Unfit::NotPrinted]);
    let unsaid = Measurement {
        specimen: Known::NotSaid,
        ..good.clone()
    };
    assert_eq!(why(unsaid), [Unfit::NotPrinted]);
    let hollow = Measurement {
        specimen: Known::Is(Specimen::Printed(PrintSettings::NOT_SAID)),
        ..good.clone()
    };
    assert_eq!(why(hollow), [Unfit::NotSolid(Known::NotSaid)]);
    let other = Measurement {
        of: WhoseData::Another("Somebody PLA".into()),
        ..good.clone()
    };
    assert_eq!(why(other), [Unfit::OtherProduct("Somebody PLA".into())]);
    let along = measured(Property::Strength(
        Pulled::InLayers(Known::Is(LineWay::Along)),
        average(45.0),
    ));
    let lines = Known::Is(LineWay::Along);
    assert_eq!(why(along), [Unfit::OtherLines(lines)]);
    let unnamed = measured(Property::Strength(CROSSED, Values::Unnamed(mpa(45.0))));
    assert_eq!(why(unnamed), [Unfit::NoStatistic]);
    let unknown = Measurement {
        temperature: Known::NotSaid,
        ..good
    };
    let tested = Known::NotSaid;
    let asked = Temperature::ROOM;
    assert_eq!(why(unknown), [Unfit::TooCold { asked, tested }]);
}

#[test]
fn another_variant_or_an_unnamed_one_is_a_gap() {
    let tested = |variant| Measurement {
        of: WhoseData::ThisLine {
            variant,
            grade: Known::NotSaid,
        },
        ..measured(Property::Strength(CROSSED, average(45.0)))
    };
    let limit = |asked: Known<String>, variant: Known<String>| {
        let kind = ProfileKind::Users(product(asked));
        let p = Profile::new("test", kind, vec![tested(variant)]).unwrap();
        p.strength_in_layers(Lines::Crossed, room(Lasts::Moment))
    };
    let is = |name: &str| Known::Is(name.to_string());
    assert!(limit(is("Black"), is("black")).is_ok());
    for (asked, tested) in [
        (is("Black"), is("white")),
        (is("Black"), Known::NotSaid),
        (Known::NotSaid, is("white")),
        (Known::NotSaid, Known::NotSaid),
    ] {
        let gap = limit(asked.clone(), tested.clone()).unwrap_err();
        assert_eq!(reasons(gap), [Unfit::OtherVariant { asked, tested }]);
    }
}

#[test]
fn a_load_that_stays_needs_a_test_as_long_as_that() {
    let test = |stress, long: f64, outcome| {
        let Lasts::For(time) = hours(long) else {
            unreachable!()
        };
        measured(Property::Endured(
            CROSSED,
            Endured {
                stress: mpa(stress),
                time,
                outcome,
            },
        ))
    };
    let limit = |tests: Vec<Measurement>, long| {
        let mut all = vec![measured(Property::Strength(CROSSED, average(45.0)))];
        all.extend(tests);
        profile(all).strength_in_layers(Lines::Crossed, room(hours(long)))
    };
    let careful = |tests, long| rounded(limit(tests, long).unwrap().range().careful());
    let held = |stress, long| test(stress, long, Outcome::Held);
    let broke = |stress, long| test(stress, long, Outcome::Broke);
    assert_eq!(careful(vec![held(15.0, 100.0)], 100.0), 10.0);
    // no more than bars take at once
    assert_eq!(careful(vec![held(60.0, 100.0)], 100.0), 30.0);
    // the longest test that covers it counts, and one where bars broke under less
    let mixed = vec![held(15.0, 100.0), held(12.0, 200.0), broke(9.0, 50.0)];
    assert_eq!(careful(mixed[..2].to_vec(), 100.0), 10.0);
    assert_eq!(careful(mixed[..2].to_vec(), 101.0), 8.0);
    assert_eq!(careful(mixed, 101.0), 6.0);
    // bars that broke just when the time was over did not last that long
    let just = vec![held(15.0, 100.0), broke(9.0, 100.0)];
    assert_eq!(careful(just.clone(), 100.0), 6.0);
    assert_eq!(careful(just, 99.0), 10.0);

    let gap = limit(vec![held(15.0, 100.0)], 100.5).unwrap_err();
    assert_eq!(reasons(gap.clone()), [Unfit::TooShort]);
    let Gap::Evidence { need, .. } = gap else {
        panic!("{gap} is about the model");
    };
    assert_eq!(need, Need::InLayersFor(LineWay::Crossed, hours(100.5)));
    let gap = limit(vec![broke(9.0, 50.0)], 100.0).unwrap_err();
    assert_eq!(reasons(gap), [Unfit::Broke]);
}

#[test]
fn lines_that_run_one_way_have_the_limit_of_layers() {
    let p = profile(vec![
        measured(Property::Strength(CROSSED, average(45.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(15.0))),
    ]);
    let careful = |lines| {
        let limit = p.strength_in_layers(lines, room(Lasts::Moment));
        rounded(limit.unwrap().range().careful())
    };
    assert_eq!(careful(Lines::Crossed), 30.0);
    assert_eq!(careful(Lines::OneWay), 10.0);
}

#[test]
fn a_mixture_says_so_in_its_name() {
    let made = |name: &str| Profile::new("mix", ProfileKind::Generic(name.into()), Vec::new());
    assert!(made("generic PLA").is_ok());
    let error = ProfileError::GenericName("PLA".into());
    assert_eq!(made("PLA"), Err(error));
}

fn arm(profile: Profile) -> Result<Question, QuestionError> {
    let part = block(v3(50.0, 10.0, 5.0), BoxPosition::Center(v3(25.0, 0.0, 0.0))).unwrap();
    let face = |x| Place::Face {
        at: v3(x, 0.0, 0.0),
    };
    let load = Load {
        force: Positive::new(Force::newtons(1.0)).unwrap(),
        toward: Direction::Z,
        on: vec![face(50.0)],
    };
    let supports = Supports {
        held: vec![face(0.0)],
        against: Vec::new(),
    };
    let print = Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 3,
        line_width: Positive::new(Length::mm(0.42)).unwrap(),
        lids: Positive::new(Length::mm(0.8)).unwrap(),
        filled: 1.0,
    };
    Question::new(
        &Arc::new(part),
        Ask::Carries(vec![load]),
        supports,
        room(Lasts::Moment),
        print,
        &Arc::new(profile),
    )
}

#[test]
fn an_answer_names_the_missing_layers() {
    let p = profile(vec![measured(Property::Strength(CROSSED, average(45.0)))]);
    let answer = arm(p).unwrap().answer();
    assert_eq!(answer.verdict(), Verdict::NotSupported);
    let is_layers = |gap: &Gap| {
        matches!(
            gap,
            Gap::Evidence {
                need: Need::AcrossLayers,
                ..
            }
        )
    };
    assert_eq!(answer.gaps().iter().filter(|g| is_layers(g)).count(), 1);
    assert_eq!(answer.assumptions()[0], Assumption::UsersNumbers);
    assert_eq!(
        answer.assumptions()[1],
        Assumption::Safety {
            times: Safety::USUAL,
            is_usual: true
        }
    );
}

#[test]
fn another_grade_is_another_plastic() {
    let of = |grade: &str| {
        let mut m = measured(Property::Strength(CROSSED, average(45.0)));
        m.of = WhoseData::ThisLine {
            variant: Known::Is("black".into()),
            grade: Known::Is(grade.into()),
        };
        let kind = ProfileKind::Users(Product {
            grade: Known::Is("Pro".into()),
            ..product(Known::Is("black".into()))
        });
        let p = Profile::new("test", kind, vec![m]).unwrap();
        p.strength_in_layers(Lines::Crossed, room(Lasts::Moment))
    };
    assert!(of("pro ").is_ok());
    assert!(matches!(
        &reasons(of("Basic").unwrap_err())[..],
        [Unfit::OtherGrade { .. }]
    ));
}
