//! Which measurements the program takes as evidence, beside `Bars.Carries`, `Bars.against` and
//! `carriedFor` in Lean

use feruscad_strength::{
    Date, Known, Lasts, LineWay, Measurement, Outcome, PrintSettings, Property, Pulled, Reading,
    Service, Specimen, Temperature, Treated, Unfit, Values, WhoseData,
};
use feruscad_strength_ties::{
    average, black, endured, hours, measured, mpa, number, profile, room, rows,
};
use feruscad_units::{Pressure, Typed};

/// The careful end and the average for a pull across the layers
fn limit(measurements: Vec<Measurement>, service: &Service) -> Option<(f64, f64)> {
    let limit = black(measurements).strength_across_layers(service).ok()?;
    if !limit.carries() {
        return None;
    }
    Some((limit.range().careful(), limit.range().average()))
}

/// How far the careful end may lie below its exact value: a few steps of rounding
const STEPS: f64 = 1.0 - 8.0 * f64::EPSILON;

#[test]
fn a_load_that_stays_gets_what_the_best_test_carried() {
    let mut without = 0;
    for row in rows("creeps.txt") {
        let mut all = vec![measured(Property::Strength(
            Pulled::AcrossLayers,
            average(1000.0),
        ))];
        for test in row[0].split(',').filter(|test| *test != "-") {
            let (time, stress) = test.split_once(':').unwrap();
            all.push(endured(number(stress), number(time), Outcome::Held));
        }
        let service = room(Lasts::For(hours(number(&row[1]))));
        let found = limit(all, &service).map(|(careful, _)| careful);
        if row[2] == "none" {
            assert_eq!(found, None, "{row:?}");
            without += 1;
        } else {
            let exact = number(&row[2]) / 1.5;
            let found = found.unwrap();
            assert!(found <= exact && found >= exact * STEPS, "{row:?}: {found}");
        }
    }
    assert!(without >= 5);
}

/// What one measurement says about a part that is asked about across the layers at 40 °C
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Says {
    /// A part may hold by it, and it is a cap
    Carries,
    /// It is only a cap
    Against,
    /// Its bars were warmer than the part gets. It is a cap where another carries from there
    Warmer,
    Nothing,
}

/// One value of a property of a measurement
struct Choice<T> {
    is: T,
    /// Nothing about it keeps a part from holding by it
    fits: bool,
}

fn options<T: Clone, const N: usize>(all: [(T, bool); N]) -> Vec<Choice<T>> {
    all.map(|(is, fits)| Choice { is, fits }).into()
}

fn of_line(variant: Known<String>, grade: Known<String>) -> WhoseData {
    WhoseData::ThisLine {
        variant,
        grade,
        revision: Known::NotSaid,
    }
}

/// The careful end of every measurement below, 24 / 1.5, and that of the good one beside it
const LOW: f64 = 16.0;
const GOOD: f64 = 20.0;
const WARM: f64 = 40.0;

/// Every way in which one measurement can fit or not, with what it says by the rules
fn every_measurement() -> Vec<(Measurement, Says)> {
    let solid = |filled_percent| {
        Specimen::Printed(PrintSettings {
            filled_percent,
            ..PrintSettings::NOT_SAID
        })
    };
    let black = || Known::Is("black".to_owned());
    let whose = options([
        (of_line(black(), Known::NotSaid), true),
        (
            WhoseData::TheLine {
                grade: Known::NotSaid,
                revision: Known::NotSaid,
            },
            true,
        ),
        (of_line(Known::Is("white".into()), Known::NotSaid), false),
        (of_line(Known::NotSaid, Known::NotSaid), false),
        (of_line(black(), Known::Is("HF".into())), false),
        (WhoseData::Another("Somebody PLA Test Pro".into()), false),
    ]);
    let day = Date::new(2026, 12, 24).unwrap();
    let readings = options([
        (Reading::On(day), true),
        (Reading::NotFound(day), false),
        (Reading::NotCompared, false),
    ]);
    let specimens = options([
        (Known::Is(solid(Known::Is(100))), true),
        (Known::Is(solid(Known::Is(99))), true),
        (Known::Is(solid(Known::NotSaid)), true),
        (Known::Is(Specimen::Molded), false),
        (Known::NotSaid, false),
    ]);
    let warmth = |c| Known::Is(Temperature::celsius(c).unwrap());
    let temperatures = options([
        (warmth(23.0), false),
        (warmth(39.9), false),
        (warmth(WARM), true),
        (warmth(60.0), true),
        (Known::NotSaid, false),
    ]);
    let pulls = options([
        (Pulled::AcrossLayers, true),
        (Pulled::InLayers(Known::Is(LineWay::Along)), false),
        (Pulled::InLayers(Known::Is(LineWay::Crossed)), false),
        (Pulled::InLayers(Known::NotSaid), false),
        (Pulled::NotSaid, false),
    ]);
    let treatments = options([
        (Known::Is(Treated::No), true),
        (Known::Is(Treated::Was("annealed".into())), false),
        (Known::NotSaid, false),
    ]);
    let alone = Values::Average {
        of: mpa(24.0),
        spread: Known::NotSaid,
        weakest: Known::NotSaid,
    };
    let values = options([
        (average(24.0), true),
        (Values::Each([22.0, 24.0, 26.0].map(mpa).to_vec()), true),
        (Values::Each([22.0, 26.0].map(mpa).to_vec()), false),
        (alone, false),
        (Values::Unnamed(mpa(24.0)), false),
    ]);
    let mut all = Vec::new();
    for of in &whose {
        for read in &readings {
            for specimen in &specimens {
                for temperature in &temperatures {
                    for pulled in &pulls {
                        for treated in &treatments {
                            for value in &values {
                                let mut one = Measurement {
                                    of: of.is.clone(),
                                    specimen: specimen.is.clone(),
                                    temperature: temperature.is.clone(),
                                    treated: treated.is.clone(),
                                    ..measured(Property::Strength(
                                        pulled.is.clone(),
                                        value.is.clone(),
                                    ))
                                };
                                one.source.read = read.is;
                                let fits = of.fits
                                    && read.fits
                                    && specimen.fits
                                    && temperature.fits
                                    && pulled.fits
                                    && treated.fits
                                    && value.fits;
                                let is_other = matches!(of.is, WhoseData::Another(_));
                                // what nobody confirmed does not confirm that its bars had it worse
                                let is_warmer = read.fits && temperature.is == warmth(60.0);
                                let says = match () {
                                    () if fits => Says::Carries,
                                    () if is_other => Says::Nothing,
                                    () if is_warmer => Says::Warmer,
                                    () => Says::Against,
                                };
                                all.push((one, says));
                            }
                        }
                    }
                }
            }
        }
    }
    all
}

fn warm(lasts: Lasts) -> Service {
    Service::new(lasts, Temperature::celsius(WARM).unwrap())
}

#[test]
fn only_what_fits_in_every_respect_is_a_limit() {
    let all = every_measurement();
    for (one, says) in &all {
        let found = limit(vec![one.clone()], &warm(Lasts::Moment));
        assert_eq!(found.is_some(), *says == Says::Carries, "{one:?}");
    }
    let carried = all.iter().filter(|(_, says)| *says == Says::Carries);
    // two names of the product, three fillings, two temperatures and two kinds of values
    assert_eq!((all.len(), carried.count()), (33_750, 24));
}

#[test]
fn what_does_not_fit_still_counts_against_a_part() {
    let near = |a: f64, b: f64| a <= b && a >= b * STEPS;
    let good = |warmth: f64| Measurement {
        temperature: Known::Is(Temperature::celsius(warmth).unwrap()),
        ..measured(Property::Strength(
            Pulled::AcrossLayers,
            average(1.5 * GOOD),
        ))
    };
    let (mut lowered, mut wrong) = (0, Vec::new());
    let all = every_measurement();
    // the good one as warm as the part gets, and as warm as the warmest of the others
    let beside = [WARM, 60.0].map(|warmth| (warmth, good(warmth)));
    for ((one, says), (warmth, good)) in
        (all.iter()).flat_map(|one| beside.iter().map(move |good| (one, good)))
    {
        let both = limit(vec![one.clone(), good.clone()], &warm(Lasts::Moment));
        let (end, _) = both.expect("the good one carries");
        let is_right = match says {
            Says::Carries | Says::Against => near(end, LOW),
            Says::Warmer if *warmth > WARM => near(end, LOW),
            Says::Warmer | Says::Nothing => near(end, GOOD),
        };
        lowered += usize::from(near(end, LOW));
        if !is_right {
            wrong.push(format!("{says:?} beside {warmth} {end}: {one:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} are wrong, such as\n{}\n{}",
        wrong.len(),
        wrong[0],
        wrong[wrong.len() / 2]
    );
    assert!(lowered > 45_000, "{lowered}");
}

#[test]
fn a_moment_says_nothing_about_a_load_that_stays() {
    let moment = measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
    let stayed = endured(9.0, 100.0, Outcome::Held);
    let asked = room(Lasts::For(hours(0.001)));
    assert_eq!(limit(vec![moment.clone()], &asked), None);
    assert_eq!(limit(vec![stayed.clone()], &asked), None);
    assert_eq!(limit(vec![stayed.clone()], &room(Lasts::Moment)), None);
    assert!(limit(vec![moment, stayed], &asked).is_some());
}

#[test]
fn a_variant_that_nobody_names_fits_none() {
    let unnamed = Measurement {
        of: WhoseData::ThisLine {
            variant: Known::NotSaid,
            grade: Known::NotSaid,
            revision: Known::NotSaid,
        },
        ..measured(Property::Strength(Pulled::AcrossLayers, average(45.0)))
    };
    let gap = profile(Known::NotSaid, vec![unnamed]).strength_across_layers(&room(Lasts::Moment));
    let feruscad_strength::Gap::Evidence { unfit, .. } = gap.unwrap_err() else {
        panic!("a gap in the evidence");
    };
    assert!(matches!(unfit[0].reasons[..], [Unfit::OtherVariant { .. }]));
}

#[test]
fn the_unit_of_a_limit_is_the_megapascal() {
    let one = Property::Strength(Pulled::AcrossLayers, average(45.0));
    let (_, found) = limit(vec![measured(one)], &room(Lasts::Moment)).unwrap();
    assert_eq!(found, Pressure::mpa(45.0).stored());
    // newtons over square millimeters
    assert_eq!(found, 45.0);
}
