//! What may become a limit, and what stays a gap

use std::sync::Arc;

use feruscad_kernel::{BoxPosition, Direction, block, v3};
use feruscad_strength::{
    Ask, Assumption, Date, Endured, Gap, Known, Lasts, Limit, LineWay, Lines, Load, Meaning,
    Measurement, Need, Outcome, Place, Print, PrintSettings, Product, Profile, ProfileError,
    ProfileKind, Property, Pulled, Question, QuestionError, Reading, Safety, Service, Source,
    Specimen, Spread, Stacked, Supports, Temperature, Treated, Unfit, Values, Verdict, Water,
    WhoseData,
};
use feruscad_units::{Force, Length, Positive, Pressure, Time};

fn mpa(count: f64) -> Positive<Pressure> {
    Positive::new(Pressure::mpa(count)).unwrap()
}

fn hours(count: f64) -> Lasts {
    Lasts::For(Positive::new(Time::minutes(60.0 * count)).unwrap())
}

fn room(lasts: Lasts) -> Service {
    Service::new(lasts, Temperature::ROOM)
}

/// The number after `±`
fn apart(by: f64, means: Known<Meaning>) -> Known<Spread<Pressure>> {
    Known::Is(Spread::new(Pressure::mpa(by), means).unwrap())
}

/// An average of bars that all took about the same
fn average(count: f64) -> Values<Pressure> {
    Values::Average {
        of: mpa(count),
        spread: apart(0.1, Known::Is(Meaning::StandardDeviation)),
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
            read: Reading::On(Date::new(2026, 12, 24).unwrap()),
        },
        of: WhoseData::ThisLine {
            variant: Known::Is("black".into()),
            grade: Known::NotSaid,
            revision: Known::NotSaid,
        },
        specimen: Known::Is(Specimen::Printed(settings)),
        method: Known::NotSaid,
        conditioning: Known::NotSaid,
        treated: Known::Is(Treated::No),
        water: Known::NotSaid,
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
        let limit = p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
        let range = limit.unwrap().range();
        (rounded(range.careful()), rounded(range.average()))
    };
    assert_eq!(of(average(45.0)), (30.0, 45.0));
    let each = |bars: [f64; 3]| of(Values::Each(bars.map(mpa).to_vec()));
    assert_eq!(each([44.0, 45.0, 46.0]), (30.0, 45.0));
    assert_eq!(each([20.0, 45.0, 70.0]), (20.0, 45.0));
    let wide = Values::Average {
        of: mpa(45.0),
        spread: apart(8.0, Known::Is(Meaning::StandardDeviation)),
        weakest: Known::NotSaid,
    };
    assert_eq!(of(wide), (21.0, 45.0));
    let weak = Values::Average {
        of: mpa(45.0),
        spread: Known::NotSaid,
        weakest: Known::Is(mpa(12.0)),
    };
    assert_eq!(of(weak), (12.0, 45.0));
}

#[test]
fn a_measurement_that_does_not_fit_is_no_limit() {
    let good = measured(Property::Strength(CROSSED, average(45.0)));
    let why = |m: Measurement| {
        let limit = profile(vec![m]).strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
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
            revision: Known::NotSaid,
        },
        ..measured(Property::Strength(CROSSED, average(45.0)))
    };
    let limit = |asked: Known<String>, variant: Known<String>| {
        let kind = ProfileKind::Users(product(asked));
        let p = Profile::new("test", kind, vec![tested(variant)]).unwrap();
        p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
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
        profile(all).strength_in_layers(Lines::Crossed, &room(hours(long)))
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
        let limit = p.strength_in_layers(lines, &room(Lasts::Moment));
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

/// Bars that lie far apart may have carried nothing. The answer names them and does not point at another
/// place that is well inside its limit
#[test]
fn an_answer_names_bars_that_leave_nothing_sure() {
    let mut wide = measured(Property::Strength(
        Pulled::AcrossLayers,
        Values::Average {
            of: mpa(45.0),
            spread: apart(16.0, Known::Is(Meaning::StandardDeviation)),
            weakest: Known::NotSaid,
        },
    ));
    wide.source.document = "wide apart".into();
    let good = [
        measured(Property::Strength(CROSSED, average(60.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(45.0))),
        measured(Property::Stiffness(CROSSED, average(2000.0))),
    ];
    let holds = arm(profile(good.to_vec())).unwrap().answer();
    assert_eq!(holds.verdict(), Verdict::Holds);
    let all = good.into_iter().chain([wide]).collect();
    let answer = arm(profile(all)).unwrap().answer();
    assert_eq!(answer.verdict(), Verdict::NotClear);
    let [Gap::Evidence { need, unfit }] = answer.gaps() else {
        panic!("{:?}", answer.gaps());
    };
    assert_eq!(*need, Need::AcrossLayers);
    assert_eq!(unfit.len(), 1);
    assert_eq!(unfit[0].source.document, "wide apart");
    assert_eq!(unfit[0].reasons, [Unfit::NothingSure]);
    assert_eq!(answer.weakest(), None);
}

#[test]
fn another_grade_is_another_plastic() {
    let of = |grade: &str| {
        let mut m = measured(Property::Strength(CROSSED, average(45.0)));
        m.of = WhoseData::ThisLine {
            variant: Known::Is("black".into()),
            grade: Known::Is(grade.into()),
            revision: Known::NotSaid,
        };
        let kind = ProfileKind::Users(Product {
            grade: Known::Is("Pro".into()),
            ..product(Known::Is("black".into()))
        });
        let p = Profile::new("test", kind, vec![m]).unwrap();
        p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
    };
    assert!(of("pro ").is_ok());
    assert!(matches!(
        &reasons(of("Basic").unwrap_err())[..],
        [Unfit::OtherGrade { .. }]
    ));
}

/// What a second measurement does to a limit that stands without it
#[derive(Clone, Copy, Debug, PartialEq)]
enum Does {
    /// It says nothing about the part
    Nothing,
    /// A low value lowers the limit, and alone it makes none
    CountsAgainst,
    /// The part takes at least as much, so alone it makes a limit too
    Carries,
    /// The bars broke, and none that were printed and kept like them held. The part may be like them, so
    /// there is no limit at all
    LeavesAGap,
}

/// One change of a good measurement, and of what the part goes through
type Change = (fn(&mut Measurement), fn(&mut Service), Does);

fn filled(m: &mut Measurement, percent: Known<u8>) {
    m.specimen = Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: percent,
        ..PrintSettings::NOT_SAID
    }));
}

fn heat(m: &mut Measurement, celsius: f64) {
    m.temperature = Known::Is(Temperature::celsius(celsius).unwrap());
}

/// The table of the rules. A test that had it better than the part, or of which nobody knows, never
/// carries an answer. It still counts against the part, unless the part has it easier for sure
#[test]
fn each_way_in_which_a_test_differs_from_the_part() {
    use Does::{Carries, CountsAgainst, Nothing};
    let same = |_: &mut Service| {};
    let annealed = |s: &mut Service| s.treated = Treated::Was("annealed at 80 °C".into());
    let dry = |s: &mut Service| s.water = Known::Is(Water::Dry);
    let damp = |s: &mut Service| s.water = Known::Is(Water::Damp);
    let table: Vec<Change> = vec![
        (|_| {}, same, Carries),
        (|m| m.of = WhoseData::Another("PETG".into()), same, Nothing),
        (|m| of_variant(m, Known::Is("white")), same, CountsAgainst),
        (|m| of_variant(m, Known::NotSaid), same, CountsAgainst),
        (|m| of_line(m, None, None), same, Carries),
        (|m| of_line(m, Some("HT"), None), same, CountsAgainst),
        (|m| of_line(m, None, Some("2")), same, CountsAgainst),
        (|m| m.specimen = Known::NotSaid, same, CountsAgainst),
        (|m| not_found(m), same, CountsAgainst),
        // not even its own word sets it aside
        (
            |m| {
                not_found(m);
                heat(m, 60.0);
            },
            same,
            CountsAgainst,
        ),
        (|m| no_direction(m), same, CountsAgainst),
        // layers take no more than what lies in them
        (|m| in_layers(m), same, CountsAgainst),
        (
            |m| {
                in_layers(m);
                heat(m, 60.0);
            },
            same,
            Nothing,
        ),
        (|m| filled(m, Known::NotSaid), same, Carries),
        (|m| m.temperature = Known::NotSaid, same, CountsAgainst),
        (|m| heat(m, 22.0), same, CountsAgainst),
        (|m| heat(m, 25.0), same, Carries),
        (|m| heat(m, 23.0), |s| s.warmest = hot(), CountsAgainst),
        (|m| m.treated = Known::NotSaid, same, CountsAgainst),
        (|_| {}, annealed, CountsAgainst),
        (
            |m| m.treated = Known::Is(Treated::Was("annealed at 80 °C".into())),
            annealed,
            Carries,
        ),
        (
            |m| m.treated = Known::Is(Treated::Was("annealed at 80 °C".into())),
            same,
            CountsAgainst,
        ),
        (|_| {}, dry, Carries),
        (|_| {}, damp, CountsAgainst),
        (|m| m.water = Known::Is(Water::Dry), damp, CountsAgainst),
        (|m| m.water = Known::Is(Water::Damp), damp, Carries),
        // what may carry an answer may also count against it, whatever else is missing
        (
            |m| {
                filled(m, Known::Is(50));
                m.treated = Known::NotSaid;
            },
            same,
            CountsAgainst,
        ),
        (
            |m| {
                m.water = Known::Is(Water::Damp);
                in_layers(m);
            },
            dry,
            CountsAgainst,
        ),
        // nobody has shown that water makes this plastic any weaker
        (|m| m.water = Known::Is(Water::Damp), same, Carries),
    ];
    for (n, (change, service, does)) in table.into_iter().enumerate() {
        let mut asked = room(Lasts::Moment);
        service(&mut asked);
        // one that is like the part in every way
        let mut good = measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
        good.temperature = Known::Is(asked.warmest);
        good.treated = Known::Is(asked.treated.clone());
        good.water = asked.water.clone();
        let mut low = measured(Property::Strength(Pulled::AcrossLayers, average(9.0)));
        change(&mut low);
        let of = |all: &[&Measurement]| {
            let all = all.iter().map(|m| (*m).clone()).collect();
            let limit = profile(all).strength_across_layers(&asked);
            limit
                .ok()
                .map(|l| (l.carries(), rounded(l.range().careful())))
        };
        assert_eq!(of(&[&good]), Some((true, 30.0)), "{n}");
        let both = of(&[&good, &low]);
        assert_eq!(both, of(&[&low, &good]), "{n}: the order matters");
        let found = match (both, of(&[&low])) {
            (Some((true, 30.0)), None) => Nothing,
            (Some((true, 6.0)), None) => CountsAgainst,
            (Some((true, 6.0)), Some((true, 6.0))) => Carries,
            other => panic!("{n}: {other:?}"),
        };
        assert_eq!(found, does, "{n}: {low:?} beside {asked:?}");
        // a high value never raises what stands
        let mut high = measured(Property::Strength(Pulled::AcrossLayers, average(90.0)));
        change(&mut high);
        assert_eq!(of(&[&good, &high]), Some((true, 30.0)), "{n}");
    }
}

fn not_found(m: &mut Measurement) {
    m.source.read = Reading::NotFound(Date::new(2026, 12, 24).unwrap());
}

fn in_layers(m: &mut Measurement) {
    if let Property::Strength(pulled, _) = &mut m.property {
        *pulled = Pulled::InLayers(Known::Is(LineWay::Along));
    }
}

fn no_direction(m: &mut Measurement) {
    if let Property::Strength(pulled, _) = &mut m.property {
        *pulled = Pulled::NotSaid;
    }
}

#[test]
fn a_strength_without_a_direction_caps_every_direction_and_tells_it() {
    let crossed = measured(Property::Strength(CROSSED, average(45.0)));
    let across = measured(Property::Strength(Pulled::AcrossLayers, average(36.0)));
    let unsaid = |x| measured(Property::Strength(Pulled::NotSaid, average(x)));
    let of = |x| {
        let p = profile(vec![crossed.clone(), across.clone(), unsaid(x)]);
        let service = room(Lasts::Moment);
        [
            (p.strength_in_layers(Lines::Crossed, &service), false),
            (p.strength_across_layers(&service), true),
        ]
        .map(|(limit, is_across)| {
            let limit = limit.unwrap();
            let range = limit.range();
            // the word of the source could only settle it in the layers
            let tells = limit.assumptions().iter().any(|a| match a {
                Assumption::LoweredBy(data) => !is_across && data.reasons == [Unfit::NoDirection],
                Assumption::LoweredAcrossBy(data) => {
                    is_across && data.reasons == [Unfit::NoDirection]
                }
                _ => false,
            });
            assert_eq!(tells, limit.evidence().len() == 2);
            (rounded(range.careful()), rounded(range.average()), tells)
        })
    };
    assert_eq!(of(12.0), [(8.0, 45.0, true), (8.0, 36.0, true)]);
    assert_eq!(of(42.0), [(28.0, 45.0, true), (24.0, 36.0, false)]);
    let alone = profile(vec![unsaid(40.0)]);
    let limit = alone.strength_across_layers(&room(Lasts::Moment));
    assert_eq!(reasons(limit.unwrap_err()), [Unfit::NoDirection]);
}

fn hot() -> Temperature {
    Temperature::celsius(50.0).unwrap()
}

fn of_variant(m: &mut Measurement, name: Known<&str>) {
    m.of = WhoseData::ThisLine {
        variant: name
            .said()
            .map_or(Known::NotSaid, |n| Known::Is((*n).into())),
        grade: Known::NotSaid,
        revision: Known::NotSaid,
    };
}

fn of_line(m: &mut Measurement, grade: Option<&str>, revision: Option<&str>) {
    let known = |name: Option<&str>| name.map_or(Known::NotSaid, |n| Known::Is(n.into()));
    m.of = WhoseData::TheLine {
        grade: known(grade),
        revision: known(revision),
    };
}

#[test]
fn bars_with_hollows_tell_what_holds_and_not_what_breaks() {
    for percent in [Known::Is(40), Known::NotSaid] {
        let mut m = measured(Property::Strength(CROSSED, average(45.0)));
        filled(&mut m, percent.clone());
        let mut stiff = measured(Property::Stiffness(CROSSED, average(3000.0)));
        filled(&mut stiff, percent.clone());
        let p = profile(vec![m, stiff]);
        let limit = p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
        let limit = limit.unwrap();
        assert!(limit.carries());
        assert_eq!(rounded(limit.range().careful()), 30.0);
        assert_eq!(limit.range().average(), f64::MAX);
        assert!(
            limit
                .assumptions()
                .contains(&Assumption::BarsNotSolid(percent))
        );
        let stiff = p.stiffness(Lines::Crossed, &room(Lasts::Moment)).unwrap();
        assert_eq!((rounded(stiff.least()), stiff.most()), (2000.0, None));
    }
}

#[test]
fn a_standard_sets_the_heat_where_nobody_says_it() {
    let of = |method: &str| {
        let mut m = measured(Property::Strength(CROSSED, average(45.0)));
        m.temperature = Known::NotSaid;
        m.method = Known::Is(method.into());
        profile(vec![m]).strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
    };
    let limit = of("ISO 527-2").unwrap();
    let told = Assumption::HeatByStandard("ISO 527-2".into());
    assert!(limit.carries() && limit.assumptions().contains(&told));
    // the last ones are other standards, whose numbers begin with the same digits
    for other in ["GB/T 1040", "ISO 1789", "ISO 5270-2"] {
        let gap = of(other).unwrap_err();
        assert!(matches!(&reasons(gap)[..], [Unfit::TooCold { .. }]));
    }
}

/// How strong some bars were, how warm, and what else is to be said of them
type Bars = (f64, f64, fn(&mut Measurement));

/// Weak bars of the very heat in which others carry were once passed over if anything else was missing
#[test]
fn bars_as_warm_as_those_that_carry_count_against_a_part() {
    let of = |all: &[Bars]| {
        let all = all.iter().map(|&(stress, celsius, change)| {
            let mut m = measured(Property::Strength(Pulled::AcrossLayers, average(stress)));
            heat(&mut m, celsius);
            change(&mut m);
            m
        });
        let limit = profile(all.collect()).strength_across_layers(&room(Lasts::Moment));
        rounded(limit.unwrap().range().careful())
    };
    let plain: fn(&mut Measurement) = |_| {};
    let lacks: [fn(&mut Measurement); 4] = [
        |m| m.bars = Known::Is(2),
        |m| of_variant(m, Known::NotSaid),
        |m| m.treated = Known::NotSaid,
        |m| in_layers(m),
    ];
    for lack in lacks {
        assert_eq!(of(&[(45.0, 40.0, plain), (9.0, 40.0, lack)]), 6.0);
        // colder ones too, and warmer ones only as far as such bars carry
        assert_eq!(of(&[(45.0, 40.0, plain), (9.0, 30.0, lack)]), 6.0);
        assert_eq!(of(&[(45.0, 40.0, plain), (9.0, 50.0, lack)]), 30.0);
        assert_eq!(of(&[(45.0, 23.0, plain), (9.0, 40.0, lack)]), 30.0);
    }
    assert_eq!(of(&[(45.0, 40.0, plain), (9.0, 40.0, plain)]), 6.0);
}

/// A part with all lines one way takes far more along them than its layers do
#[test]
fn layers_do_not_tell_when_a_part_breaks_along_its_lines() {
    let across = measured(Property::Strength(Pulled::AcrossLayers, average(15.0)));
    let p = profile(vec![across]);
    let limit = p.strength_in_layers(Lines::OneWay, &room(Lasts::Moment));
    let range = limit.unwrap().range();
    assert_eq!(
        (rounded(range.careful()), range.average()),
        (10.0, f64::MAX)
    );
    let limit = p.strength_across_layers(&room(Lasts::Moment)).unwrap();
    assert_eq!(limit.range().average(), 15.0);
}

/// The error or the confidence of an average is less than the bars differ, so it is no word on them
#[test]
fn a_spread_counts_by_what_the_source_calls_it() {
    let of = |means: Known<Meaning>| {
        let values = Values::Average {
            of: mpa(45.0),
            spread: apart(8.0, means),
            weakest: Known::NotSaid,
        };
        let p = profile(vec![measured(Property::Strength(CROSSED, values))]);
        p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
            .unwrap()
    };
    let is_told = |limit: &Limit| {
        let told = Assumption::SpreadNotExplained {
            bars: 5,
            is_said: true,
        };
        limit.assumptions().contains(&told)
    };
    for means in [Meaning::StandardDeviation, Meaning::HalfRange] {
        let limit = of(Known::Is(means));
        assert!(limit.carries() && !is_told(&limit), "{means}");
        assert_eq!(rounded(limit.range().careful()), 21.0);
    }
    // the error of the average of 5 bars, which lie 17.9 MPa apart then, so that nothing is left
    let limit = of(Known::NotSaid);
    assert!(!limit.carries());
    assert_eq!(reasons(limit.gaps()[0].clone()), [Unfit::NothingSure]);
    let of_five = |by, bars| {
        let values = Values::Average {
            of: mpa(45.0),
            spread: apart(by, Known::NotSaid),
            weakest: Known::NotSaid,
        };
        let p = profile(vec![Measurement {
            bars,
            ..measured(Property::Strength(CROSSED, values))
        }]);
        let limit = p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
        limit.unwrap()
    };
    let limit = of_five(3.0, Known::Is(5));
    assert!(limit.carries() && is_told(&limit));
    assert_eq!(
        rounded(limit.range().careful()),
        rounded(45.0 - 9.0 * 5f64.sqrt())
    );
    let limit = of_five(3.0, Known::Is(4));
    assert_eq!(rounded(limit.range().careful()), 27.0);
    let limit = of_five(3.0, Known::NotSaid);
    assert_eq!(
        rounded(limit.range().careful()),
        rounded(45.0 - 9.0 * 5f64.sqrt())
    );
    assert!(
        limit
            .assumptions()
            .contains(&Assumption::SpreadNotExplained {
                bars: 5,
                is_said: false
            })
    );
    for no_spread in [-1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(Spread::new(Pressure::mpa(no_spread), Known::NotSaid), None);
    }
    for means in [Meaning::StandardError, Meaning::Confidence95] {
        let limit = of(Known::Is(means));
        assert!(!limit.carries(), "{means}");
        assert_eq!(reasons(limit.gaps()[0].clone()), [Unfit::NoSpread]);
    }
}

/// One bar or two show no spread, in whatever form the source gives them
#[test]
fn a_spread_needs_three_bars() {
    let spread = apart(2.0, Known::Is(Meaning::StandardDeviation));
    let of = |spread: Known<Spread<Pressure>>, weakest, bars| {
        let values = Values::Average {
            of: mpa(45.0),
            spread,
            weakest,
        };
        let p = profile(vec![Measurement {
            bars,
            ..measured(Property::Strength(CROSSED, values))
        }]);
        p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
            .unwrap()
    };
    let is_told = |limit: &Limit| limit.assumptions().contains(&Assumption::BarsNotCounted);
    for (spread, weakest) in [
        (spread, Known::NotSaid),
        (Known::NotSaid, Known::Is(mpa(40.0))),
    ] {
        let of = |bars| of(spread.clone(), weakest.clone(), bars);
        for few in [1, 2] {
            let limit = of(Known::Is(few));
            assert!(!limit.carries(), "{few} bars");
            assert_eq!(reasons(limit.gaps()[0].clone()), [Unfit::NoSpread]);
            assert_eq!(rounded(limit.range().average()), 45.0);
        }
        let enough = of(Known::Is(3));
        assert!(enough.carries() && !is_told(&enough));
        let unknown = of(Known::NotSaid);
        assert!(unknown.carries() && is_told(&unknown));
        assert_eq!(unknown.range(), enough.range());
    }
}

/// Such numbers may say that a part breaks, and never that it holds
#[test]
fn an_average_without_a_spread_carries_nothing() {
    let bare = Values::Average {
        of: mpa(45.0),
        spread: Known::NotSaid,
        weakest: Known::NotSaid,
    };
    for values in [bare, Values::Each(vec![mpa(45.0), mpa(45.0)])] {
        let p = profile(vec![measured(Property::Strength(CROSSED, values))]);
        let limit = p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
        let limit = limit.unwrap();
        assert!(!limit.carries());
        assert_eq!(rounded(limit.range().average()), 45.0);
        assert_eq!(reasons(limit.gaps()[0].clone()), [Unfit::NoSpread]);
    }
}

#[test]
fn lines_in_an_unknown_way_count_with_the_layers() {
    let along =
        |lines, stress| measured(Property::Strength(Pulled::InLayers(lines), average(stress)));
    let across = |stress| measured(Property::Strength(Pulled::AcrossLayers, average(stress)));
    let of = |all: Vec<Measurement>| {
        profile(all).strength_in_layers(Lines::Crossed, &room(Lasts::Moment))
    };
    for lines in [Known::NotSaid, Known::Is(LineWay::Along)] {
        let gap = of(vec![along(lines.clone(), 60.0)]).unwrap_err();
        assert_eq!(reasons(gap), [Unfit::OtherLines(lines.clone())]);
        let limit = of(vec![along(lines.clone(), 60.0), across(30.0)]).unwrap();
        assert_eq!(rounded(limit.range().careful()), 20.0);
        // the bars may have been stronger than the part, so they do not say when it breaks
        assert_eq!(limit.range().average(), f64::MAX);
        let told = Assumption::LinesNotLikeThePart(lines.clone());
        assert!(limit.assumptions().contains(&told));
        // bars like the part need no such help, and a low one of the others still counts
        let crossed = Known::Is(LineWay::Crossed);
        let limit = of(vec![along(crossed.clone(), 45.0), across(30.0)]).unwrap();
        assert_eq!(rounded(limit.range().careful()), 30.0);
        let limit = of(vec![along(crossed, 45.0), along(lines, 36.0), across(30.0)]);
        assert_eq!(rounded(limit.unwrap().range().careful()), 24.0);
    }
    // bars with all lines square to the pull take no more than crossed ones
    let square = along(Known::Is(LineWay::Square), 45.0);
    let limit = of(vec![square]).unwrap();
    assert_eq!(rounded(limit.range().careful()), 30.0);
    assert_eq!(limit.range().average(), f64::MAX);
}

#[test]
fn nylon_counts_as_damp() {
    let named = |line: &str, water: Known<Water>, asked: Known<Water>| {
        let kind = ProfileKind::Users(Product {
            line: line.into(),
            ..product(Known::Is("black".into()))
        });
        let mut m = measured(Property::Strength(CROSSED, average(45.0)));
        m.water = water;
        let p = Profile::new("test", kind, vec![m]).unwrap();
        let service = Service {
            water: asked,
            ..room(Lasts::Moment)
        };
        p.strength_in_layers(Lines::Crossed, &service).is_ok()
    };
    let is = Known::Is::<Water>;
    assert!(named("PLA Test", Known::NotSaid, Known::NotSaid));
    for line in ["PA6-CF", "Easy Nylon", "PolyMide CoPA"] {
        assert!(!named(line, Known::NotSaid, Known::NotSaid), "{line}");
        assert!(!named(line, is(Water::Dry), Known::NotSaid), "{line}");
        assert!(named(line, is(Water::Damp), Known::NotSaid), "{line}");
        assert!(named(line, is(Water::Dry), is(Water::Dry)), "{line}");
    }
    assert!(named("Support for PA12", Known::NotSaid, Known::NotSaid));
    // a plastic with a weaker damp test is one that takes water, whatever its name
    let with = |water, stress| {
        let mut m = measured(Property::Strength(CROSSED, average(stress)));
        m.water = Known::Is(water);
        m
    };
    let p = profile(vec![with(Water::Dry, 45.0), with(Water::Damp, 30.0)]);
    assert!(p.takes_water().is_some());
    let limit = p.strength_in_layers(Lines::Crossed, &room(Lasts::Moment));
    assert_eq!(rounded(limit.unwrap().range().careful()), 20.0);
}

/// A bar under a load that stayed, printed at this speed
fn at_speed(speed: Known<&str>, stress: f64, long: f64, outcome: Outcome) -> Measurement {
    let Lasts::For(time) = hours(long) else {
        unreachable!()
    };
    let stress = mpa(stress);
    let test = Endured {
        stress,
        time,
        outcome,
    };
    let mut m = measured(Property::Endured(CROSSED, test));
    m.specimen = Known::Is(Specimen::Printed(PrintSettings {
        filled_percent: Known::Is(100),
        speed: speed
            .said()
            .map_or(Known::NotSaid, |s| Known::Is((*s).into())),
        ..PrintSettings::NOT_SAID
    }));
    m
}

#[test]
fn each_way_of_printing_needs_its_own_long_test() {
    let (slow, fast) = (Known::Is("30 mm/s"), Known::Is("200 mm/s"));
    let of = |tests: Vec<Measurement>, way: Known<&str>| {
        let mut all = vec![measured(Property::Strength(CROSSED, average(45.0)))];
        all.extend(tests);
        let mut service = room(hours(100.0));
        service.way.speed = way
            .said()
            .map_or(Known::NotSaid, |s| Known::Is((*s).into()));
        profile(all).strength_in_layers(Lines::Crossed, &service)
    };
    let careful = |tests, way| of(tests, way).ok().map(|l| rounded(l.range().careful()));
    let held = |speed: &Known<&'static str>, stress, long| {
        at_speed(speed.clone(), stress, long, Outcome::Held)
    };
    let both = vec![held(&slow, 9.0, 200.0), held(&fast, 3.0, 200.0)];
    assert_eq!(careful(both.clone(), Known::NotSaid), Some(2.0));
    let ways = of(both.clone(), Known::NotSaid).unwrap();
    let is_told = |a: &Assumption| matches!(a, Assumption::TestedWays(ways) if ways.len() == 2);
    assert!(ways.assumptions().iter().any(is_told));
    assert_eq!(careful(both.clone(), slow.clone()), Some(6.0));
    assert_eq!(careful(both, Known::Is("60 mm/s")), None);
    // within one way the best test counts
    let twice = vec![held(&slow, 9.0, 200.0), held(&slow, 6.0, 500.0)];
    assert_eq!(careful(twice, Known::NotSaid), Some(6.0));
    // a way without a test that long is a gap, unless the part prints in another one
    let short = vec![held(&slow, 9.0, 200.0), held(&fast, 12.0, 50.0)];
    assert_eq!(careful(short.clone(), Known::NotSaid), None);
    assert_eq!(careful(short, slow.clone()), Some(6.0));

    // bars that broke count in any way of printing that nobody ruled out
    let broke = |speed: Known<&'static str>| at_speed(speed, 3.0, 50.0, Outcome::Broke);
    let with = |speed| vec![held(&slow, 9.0, 200.0), broke(speed)];
    assert_eq!(careful(with(slow.clone()), slow.clone()), Some(2.0));
    assert_eq!(careful(with(Known::NotSaid), slow.clone()), Some(2.0));
    let aside = of(with(fast), slow).unwrap();
    assert_eq!(rounded(aside.range().careful()), 6.0);
    let is_told = |a: &Assumption| matches!(a, Assumption::SetAside(_));
    assert!(aside.assumptions().iter().any(is_told));
}

/// A way of printing that is known from pulls alone may be that of the part
#[test]
fn a_way_that_was_only_pulled_is_a_gap_for_a_load_that_stays() {
    let of = |pulled_at: Known<&str>, way: Known<&str>| {
        let settings = |speed: Known<&str>| PrintSettings {
            filled_percent: Known::Is(100),
            speed: match speed {
                Known::Is(speed) => Known::Is(speed.into()),
                Known::NotSaid => Known::NotSaid,
            },
            ..PrintSettings::NOT_SAID
        };
        let mut pulled = measured(Property::Strength(CROSSED, average(45.0)));
        pulled.specimen = Known::Is(Specimen::Printed(settings(pulled_at)));
        let held = at_speed(Known::Is("30 mm/s"), 9.0, 200.0, Outcome::Held);
        let mut service = room(hours(100.0));
        service.way = PrintSettings {
            filled_percent: Known::NotSaid,
            ..settings(way)
        };
        profile(vec![pulled, held]).strength_in_layers(Lines::Crossed, &service)
    };
    let (slow, fast) = (Known::Is("30 mm/s"), Known::Is("200 mm/s"));
    let careful = |limit: Result<Limit, Gap>| rounded(limit.unwrap().range().careful());
    assert_eq!(careful(of(Known::NotSaid, Known::NotSaid)), 6.0);
    assert_eq!(careful(of(slow.clone(), Known::NotSaid)), 6.0);
    let gap = of(fast.clone(), Known::NotSaid).unwrap_err();
    assert!(
        matches!(&reasons(gap)[..], [Unfit::NeverHeldSoLong(way)] if way.speed == Known::Is("200 mm/s".into()))
    );
    assert_eq!(careful(of(fast, slow)), 6.0);
}

/// Whatever else is wrong with a source, the way of printing that it names exists
#[test]
fn a_way_that_any_source_names_needs_a_long_test() {
    let slow = |outcome, long| at_speed(Known::Is("30 mm/s"), 9.0, long, outcome);
    let of = |other: &Measurement, way: Known<&str>| {
        let all = vec![
            measured(Property::Strength(CROSSED, average(45.0))),
            slow(Outcome::Held, 200.0),
            other.clone(),
        ];
        let mut service = room(hours(100.0));
        service.way.speed = way
            .said()
            .map_or(Known::NotSaid, |s| Known::Is((*s).into()));
        profile(all).strength_in_layers(Lines::Crossed, &service)
    };
    let faults: [fn(&mut Measurement); 6] = [
        |_| {},
        not_found,
        |m| m.treated = Known::Is(Treated::Was("annealed".into())),
        |m| m.water = Known::Is(Water::Damp),
        |m| heat(m, 60.0),
        |m| of_variant(m, Known::NotSaid),
    ];
    let mut pulled = measured(Property::Strength(CROSSED, average(45.0)));
    at_other_speed(&mut pulled);
    let mut stiff = measured(Property::Stiffness(CROSSED, average(2000.0)));
    at_other_speed(&mut stiff);
    let short = at_speed(Known::Is("200 mm/s"), 9.0, 50.0, Outcome::Held);
    for (n, other) in [pulled, stiff, short].iter().enumerate() {
        for (k, fault) in faults.iter().enumerate() {
            let mut other = other.clone();
            fault(&mut other);
            let is_named = |r: &Unfit| {
                let fast = Known::Is("200 mm/s".into());
                matches!(r, Unfit::NeverHeldSoLong(way) if way.speed == fast)
            };
            let Gap::Evidence { unfit, .. } = of(&other, Known::NotSaid).unwrap_err() else {
                panic!("{n} {k} is about the model");
            };
            let found: Vec<Unfit> = unfit.iter().flat_map(|u| u.reasons.clone()).collect();
            // a fitting test that was only too short says so itself
            let is_short = n == 2 && found.contains(&Unfit::TooShort);
            assert!(found.iter().any(is_named) || is_short, "{n} {k}: {found:?}");
            // who names the way of the part has only that one, and nothing else in it lowers a limit
            let limit = of(&other, Known::Is("30 mm/s")).unwrap();
            assert_eq!(rounded(limit.range().careful()), 6.0, "{n} {k}");
            // a source that names no speed names no other way
            settings(&mut other).speed = Known::NotSaid;
            if n < 2 {
                let limit = of(&other, Known::NotSaid).unwrap();
                assert_eq!(rounded(limit.range().careful()), 6.0, "{n} {k}");
            }
            // and one of another product names none of this one
            settings(&mut other).speed = Known::Is("200 mm/s".into());
            other.of = WhoseData::Another("Other PLA".into());
            let limit = of(&other, Known::NotSaid).unwrap();
            assert_eq!(rounded(limit.range().careful()), 6.0, "{n} {k}");
        }
    }
}

/// Layers take no more than what lies in them, and nobody confirmed a word of what was not found
#[test]
fn a_bar_that_broke_counts_for_layers_whichever_way_it_was_pulled() {
    let of = |change: fn(&mut Measurement)| {
        let across = |m: Measurement| {
            let Property::Endured(_, test) = m.property else {
                unreachable!()
            };
            let property = Property::Endured(Pulled::AcrossLayers, test);
            Measurement { property, ..m }
        };
        let mut broke = at_speed(Known::NotSaid, 3.0, 50.0, Outcome::Broke);
        change(&mut broke);
        let all = vec![
            measured(Property::Strength(Pulled::AcrossLayers, average(45.0))),
            across(at_speed(Known::NotSaid, 9.0, 200.0, Outcome::Held)),
            broke,
        ];
        let limit = profile(all).strength_across_layers(&room(hours(100.0)));
        rounded(limit.unwrap().range().careful())
    };
    assert_eq!(of(|_| {}), 2.0);
    assert_eq!(of(|m| heat(m, 60.0)), 2.0);
    let unseen = |m: &mut Measurement| {
        not_found(m);
        heat(m, 60.0);
    };
    assert_eq!(of(unseen), 2.0);
}

/// Bars that broke colder than the part gets, or in a heat that nobody named, were once overlooked
#[test]
fn bars_that_broke_colder_count_against_a_part() {
    let of = |heat: Known<Temperature>| {
        let mut broke = at_speed(Known::NotSaid, 3.0, 50.0, Outcome::Broke);
        broke.temperature = heat;
        let all = vec![
            measured(Property::Strength(CROSSED, average(45.0))),
            at_speed(Known::NotSaid, 9.0, 200.0, Outcome::Held),
            broke,
        ];
        let limit = profile(all).strength_in_layers(Lines::Crossed, &room(hours(100.0)));
        rounded(limit.unwrap().range().careful())
    };
    assert_eq!(of(Known::Is(Temperature::celsius(10.0).unwrap())), 2.0);
    assert_eq!(of(Known::NotSaid), 2.0);
    // the part has it easier than this one, but bars that held in this heat would carry it as well
    assert_eq!(of(Known::Is(hot())), 2.0);
}

/// A change to a test, and what it does then if its bars held and if they broke
type HeldAndBroke = (fn(&mut Measurement), Does, Does);

/// What a test under a load that stays does beside a good one, by how it differs from the part
#[test]
fn what_may_carry_a_load_that_stays_may_also_count_against_it() {
    use Does::{Carries, CountsAgainst, LeavesAGap, Nothing};
    let table: Vec<HeldAndBroke> = vec![
        (|_| {}, Carries, CountsAgainst),
        (|m| heat(m, 60.0), Carries, CountsAgainst),
        (|m| heat(m, 10.0), Nothing, CountsAgainst),
        (|m| m.temperature = Known::NotSaid, Nothing, CountsAgainst),
        (|m| m.water = Known::Is(Water::Damp), Carries, LeavesAGap),
        (|m| half_full(m), Carries, LeavesAGap),
        (|m| square(m), Carries, LeavesAGap),
        // two at once, of which one had it worse and nobody knows the other
        (
            |m| {
                heat(m, 60.0);
                of_variant(m, Known::NotSaid);
            },
            Nothing,
            CountsAgainst,
        ),
        (
            |m| {
                square(m);
                m.treated = Known::NotSaid;
            },
            Nothing,
            LeavesAGap,
        ),
        (|m| not_found(m), Nothing, CountsAgainst),
        // these alone say nothing about the part
        (
            |m| m.of = WhoseData::Another("PETG".into()),
            Nothing,
            Nothing,
        ),
        (|m| at_other_speed(m), Nothing, Nothing),
        (|m| lasts(m, 150.0), Carries, Nothing),
    ];
    let mut service = room(hours(100.0));
    service.way.speed = Known::Is("30 mm/s".into());
    service.water = Known::Is(Water::Dry);
    let slow = Known::Is("30 mm/s");
    let dry = |mut m: Measurement| {
        m.water = Known::Is(Water::Dry);
        m
    };
    let of = |all: &[&Measurement]| {
        let pulled = dry(measured(Property::Strength(CROSSED, average(45.0))));
        let all = all.iter().map(|m| (*m).clone());
        let all = std::iter::once(pulled).chain(all).collect();
        profile(all).strength_in_layers(Lines::Crossed, &service)
    };
    let end = |limit: Result<Limit, Gap>| limit.ok().map(|l| rounded(l.range().careful()));
    for (n, (change, if_held, if_broke)) in table.into_iter().enumerate() {
        let good = dry(at_speed(slow.clone(), 9.0, 200.0, Outcome::Held));
        assert_eq!(end(of(&[&good])), Some(6.0));
        let with = |stress, long, outcome| {
            let mut m = dry(at_speed(slow.clone(), stress, long, outcome));
            change(&mut m);
            m
        };
        // more than the good one, so that it shows whether it carries
        let held = with(12.0, 200.0, Outcome::Held);
        let does = match end(of(&[&held])) {
            Some(8.0) => Carries,
            None => Nothing,
            other => panic!("{n}: {other:?}"),
        };
        assert_eq!(does, if_held, "{n}: {held:?}");
        let broke = with(3.0, 50.0, Outcome::Broke);
        assert_eq!(end(of(&[&broke])), None, "{n}");
        let limit = match of(&[&good, &broke]) {
            Ok(limit) => limit,
            Err(gap) => {
                assert_eq!(if_broke, LeavesAGap, "{n}: {broke:?}");
                assert!(reasons(gap).contains(&Unfit::Broke), "{n}");
                continue;
            }
        };
        let shows = |a: &Assumption| matches!(a, Assumption::BrokeUnlikeThePart(_));
        let is_shown = limit.assumptions().iter().any(shows);
        // it never lowers what would have to be passed for a part to fail
        assert_eq!(limit.range().average(), 45.0, "{n}");
        let does = match end(Ok(limit)) {
            Some(2.0) => CountsAgainst,
            Some(6.0) => Nothing,
            other => panic!("{n}: {other:?}"),
        };
        assert_eq!(does, if_broke, "{n}: {broke:?}");
        assert_eq!(is_shown, n > 0 && does == CountsAgainst, "{n}: {broke:?}");
    }
}

fn square(m: &mut Measurement) {
    let Property::Endured(_, test) = m.property else {
        unreachable!()
    };
    m.property = Property::Endured(Pulled::InLayers(Known::Is(LineWay::Square)), test);
}

fn settings(m: &mut Measurement) -> &mut PrintSettings {
    let Known::Is(Specimen::Printed(settings)) = &mut m.specimen else {
        unreachable!()
    };
    settings
}

fn at_other_speed(m: &mut Measurement) {
    settings(m).speed = Known::Is("200 mm/s".into());
}

fn half_full(m: &mut Measurement) {
    settings(m).filled_percent = Known::Is(50);
}

fn lasts(m: &mut Measurement, long: f64) {
    let (Property::Endured(pulled, test), Lasts::For(time)) = (&m.property, hours(long)) else {
        unreachable!()
    };
    m.property = Property::Endured(pulled.clone(), Endured { time, ..*test });
}

/// A condition of a test that is harsher than what the part gets, so a result from it may carry
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Harsher {
    Warm,
    Damp,
    Hollow,
    /// The lines ran straight across the pull
    Square,
}

impl Harsher {
    const ALL: [Self; 4] = [Self::Warm, Self::Damp, Self::Hollow, Self::Square];

    fn pulled(self) -> Pulled {
        match self {
            Self::Square => Pulled::InLayers(Known::Is(LineWay::Square)),
            _ => Pulled::AcrossLayers,
        }
    }

    fn put_on(self, mut m: Measurement) -> Measurement {
        match self {
            Self::Warm => heat(&mut m, 60.0),
            Self::Damp => m.water = Known::Is(Water::Damp),
            Self::Hollow => half_full(&mut m),
            Self::Square => {}
        }
        m
    }

    fn bars(self, stress: f64) -> Measurement {
        self.put_on(measured(Property::Strength(self.pulled(), average(stress))))
    }

    fn endured(self, stress: f64, long: f64, outcome: Outcome) -> Measurement {
        let Lasts::For(time) = hours(long) else {
            unreachable!()
        };
        let stress = mpa(stress);
        let test = Endured {
            stress,
            time,
            outcome,
        };
        self.put_on(measured(Property::Endured(self.pulled(), test)))
    }

    /// The careful end of a limit by which a part may hold
    fn careful(self, all: Vec<Measurement>, lasts: Lasts) -> Option<f64> {
        let mut service = room(lasts);
        if self == Self::Damp {
            service.water = Known::Is(Water::Dry);
        }
        let limit = match self {
            Self::Square => profile(all).strength_in_layers(Lines::Crossed, &service),
            _ => profile(all).strength_across_layers(&service),
        };
        limit
            .ok()
            .filter(Limit::carries)
            .map(|limit| rounded(limit.range().careful()))
    }
}

/// Beside a result that carries, a worse one of the same condition lowers the limit or leaves none,
/// whatever keeps it from carrying anything itself
#[test]
fn a_condition_that_may_carry_may_also_count_against() {
    let doubts: [fn(&mut Measurement); 5] = [
        |_| {},
        |m| {
            if let Property::Strength(_, Values::Average { spread, .. }) = &mut m.property {
                *spread = Known::NotSaid;
            }
        },
        |m| m.treated = Known::Is(Treated::Was("annealed".into())),
        |m| of_variant(m, Known::NotSaid),
        not_found,
    ];
    for harsher in Harsher::ALL {
        for lasts in [Lasts::Moment, hours(100.0)] {
            let mut known = vec![harsher.bars(45.0)];
            let (worse, before) = if lasts == Lasts::Moment {
                (harsher.bars(3.0), 30.0)
            } else {
                known.push(harsher.endured(9.0, 200.0, Outcome::Held));
                (harsher.endured(3.0, 50.0, Outcome::Broke), 6.0)
            };
            assert_eq!(harsher.careful(known.clone(), lasts), Some(before));
            for (n, doubt) in doubts.iter().enumerate() {
                let mut worse = worse.clone();
                doubt(&mut worse);
                let mut all = known.clone();
                all.push(worse);
                let after = harsher.careful(all, lasts);
                assert_eq!(after, Some(2.0), "{harsher:?} {lasts:?} {n}");
            }
        }
    }
}

#[test]
fn stiffness_most_counts_scatter_stiffest_bar_and_records_evidence() {
    let room_now = room(Lasts::Moment);
    // Values::Each with a stiff bar above 1.5x the average
    let each = measured(Property::Stiffness(
        CROSSED,
        Values::Each([1200.0, 1300.0, 3500.0].map(mpa).to_vec()),
    ));
    let stiff = profile(vec![each])
        .stiffness(Lines::Crossed, &room_now)
        .unwrap();
    assert!(
        stiff.most().is_some_and(|m| m >= 3500.0),
        "{:?}",
        stiff.most()
    );

    // Values::Average with wide standard deviation: average + 3*SD = 3200 > 1.5*2000 = 3000
    let wide_sd = measured(Property::Stiffness(
        CROSSED,
        Values::Average {
            of: mpa(2000.0),
            spread: apart(400.0, Known::Is(Meaning::StandardDeviation)),
            weakest: Known::NotSaid,
        },
    ));
    let stiff = profile(vec![wide_sd])
        .stiffness(Lines::Crossed, &room_now)
        .unwrap();
    assert!(
        stiff.most().is_some_and(|m| m >= 3200.0),
        "{:?}",
        stiff.most()
    );

    // Unexplained ± with 5 bars inflates by sqrt(5): 2000 + 3*400*sqrt(5) > 4683
    let unexplained = measured(Property::Stiffness(
        CROSSED,
        Values::Average {
            of: mpa(2000.0),
            spread: apart(400.0, Known::NotSaid),
            weakest: Known::NotSaid,
        },
    ));
    let stiff = profile(vec![unexplained])
        .stiffness(Lines::Crossed, &room_now)
        .unwrap();
    let expected = 2000.0 + 3.0 * 400.0 * 5f64.sqrt();
    assert!(
        stiff.most().is_some_and(|m| m >= expected),
        "{:?} < {expected}",
        stiff.most()
    );
    assert!(
        stiff.assumptions().iter().any(|a| matches!(
            a,
            Assumption::SpreadNotExplained {
                bars: 5,
                is_said: true
            }
        )),
        "{:?}",
        stiff.assumptions()
    );

    // Only weakest bar known without spread gives no upper bound on stiffness
    let only_weakest = measured(Property::Stiffness(
        CROSSED,
        Values::Average {
            of: mpa(2000.0),
            spread: Known::NotSaid,
            weakest: Known::Is(mpa(1500.0)),
        },
    ));
    let stiff = profile(vec![only_weakest])
        .stiffness(Lines::Crossed, &room_now)
        .unwrap();
    assert_eq!(stiff.most(), None);

    // Winning AnyLines measurement must be recorded in evidence and assumptions
    let mut crossed_m = measured(Property::Stiffness(CROSSED, average(2000.0)));
    crossed_m.source.document = "crossed sheet".into();
    let mut along_m = measured(Property::Stiffness(
        Pulled::InLayers(Known::Is(LineWay::Along)),
        Values::Average {
            of: mpa(3000.0),
            spread: apart(100.0, Known::NotSaid),
            weakest: Known::NotSaid,
        },
    ));
    along_m.source.document = "along sheet".into();
    let stiff = profile(vec![crossed_m, along_m])
        .stiffness(Lines::Crossed, &room_now)
        .unwrap();
    assert!(
        stiff.most().is_some_and(|m| m >= 4500.0),
        "{:?}",
        stiff.most()
    );
    assert!(
        stiff
            .evidence()
            .iter()
            .any(|m| m.source.document == "along sheet"),
        "{:?}",
        stiff.evidence()
    );
    assert!(
        stiff
            .assumptions()
            .iter()
            .any(|a| matches!(a, Assumption::SpreadNotExplained { .. })),
        "{:?}",
        stiff.assumptions()
    );
}

#[test]
fn opening_a_part_without_stiffest_possible_is_not_supported() {
    let mut hollow_stiff = measured(Property::Stiffness(CROSSED, average(2500.0)));
    filled(&mut hollow_stiff, Known::Is(40));
    let p = profile(vec![
        measured(Property::Strength(CROSSED, average(45.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(30.0))),
        hollow_stiff,
    ]);
    let part = block(v3(50.0, 10.0, 5.0), BoxPosition::Center(v3(25.0, 0.0, 0.0))).unwrap();
    let face = |x| Place::Face {
        at: v3(x, 0.0, 0.0),
    };
    let ask = Ask::Opens {
        by: Positive::new(Length::mm(0.5)).unwrap(),
        toward: Direction::Z,
        at: face(50.0),
        against: None,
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
    let answer = Question::new(
        &Arc::new(part),
        ask,
        supports,
        room(Lasts::Moment),
        print,
        &Arc::new(p),
    )
    .unwrap()
    .answer();
    assert_eq!(answer.verdict(), Verdict::NotSupported);
    assert!(
        answer.gaps().iter().any(|g| matches!(
            g,
            Gap::Evidence {
                need: Need::StiffestPossible,
                ..
            }
        )),
        "{:?}",
        answer.gaps()
    );
}
