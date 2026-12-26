//! What the ties share: reading the examples that Lean works out, and making measurements

pub mod stamps;

use std::path::Path;

use feruscad_strength::{
    Date, Endured, Known, Lasts, Meaning, Measurement, Outcome, PrintSettings, Product, Profile,
    ProfileKind, Property, Pulled, Reading, Service, Source, Specimen, Spread, Temperature,
    Treated, Values, WhoseData,
};
use feruscad_units::{Positive, Pressure, Time};

/// The rows of an example file, each cut into its words
///
/// # Panics
///
/// When the file is not there or has no rows, as a tie without examples would prove nothing
pub fn rows(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../examples")
        .join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let rows: Vec<Vec<String>> = text
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| line.split(' ').map(str::to_owned).collect())
        .collect();
    assert!(!rows.is_empty(), "{name} has no examples");
    rows
}

/// A number of an example: `nan`, `inf`, `-inf`, a whole one, or a fraction that an `f64` holds exactly
///
/// # Panics
///
/// When it is none of these
pub fn number(text: &str) -> f64 {
    let (top, bottom) = text.split_once('/').unwrap_or((text, "1"));
    let parse = |part: &str| -> f64 { part.parse().unwrap_or_else(|e| panic!("{text}: {e}")) };
    let bottom = parse(bottom);
    assert!(
        bottom.to_bits().trailing_zeros() >= 52,
        "{text} is not a fraction with a power of two below"
    );
    parse(top) / bottom
}

/// A pressure
///
/// # Panics
///
/// When it is not above zero
pub fn mpa(count: f64) -> Positive<Pressure> {
    Positive::new(Pressure::mpa(count)).expect("a pressure above zero")
}

/// A load that stays for so many hours
///
/// # Panics
///
/// When it is not above zero
pub fn hours(count: f64) -> Positive<Time> {
    Positive::new(Time::minutes(60.0 * count)).expect("a time above zero")
}

/// Use at room temperature
pub fn room(lasts: Lasts) -> Service {
    Service::new(lasts, Temperature::ROOM)
}

/// A number behind `±`
///
/// # Panics
///
/// When it is below zero or no number
pub fn spread(count: f64, means: Known<Meaning>) -> Known<Spread<Pressure>> {
    Known::Is(Spread::new(Pressure::mpa(count), means).expect("a spread"))
}

/// An average of bars that were all alike, so that two thirds of it are the careful end
pub fn average(count: f64) -> Values<Pressure> {
    Values::Average {
        of: mpa(count),
        spread: spread(0.0, Known::Is(Meaning::StandardDeviation)),
        weakest: Known::NotSaid,
    }
}

/// A measurement that nothing is wrong with
pub fn measured(property: Property) -> Measurement {
    let settings = PrintSettings {
        filled_percent: Known::Is(100),
        ..PrintSettings::NOT_SAID
    };
    Measurement {
        property,
        source: Source {
            document: "bars of the ties".into(),
            place: "this folder".into(),
            revision: Known::NotSaid,
            read: Reading::On(Date::new(2026, 12, 24).expect("a day")),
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

/// A test with a load that stayed on the layers
pub fn endured(stress: f64, time: f64, outcome: Outcome) -> Measurement {
    let test = Endured {
        stress: mpa(stress),
        time: hours(time),
        outcome,
    };
    measured(Property::Endured(Pulled::AcrossLayers, test))
}

/// A product that nobody sells, with these measurements
///
/// # Panics
///
/// When the measurements make no profile
pub fn profile(variant: Known<String>, measurements: Vec<Measurement>) -> Profile {
    let product = Product {
        maker: "Somebody".into(),
        line: "PLA Test".into(),
        grade: Known::NotSaid,
        variant,
        sku: Known::NotSaid,
        revision: Known::NotSaid,
    };
    Profile::new("test", ProfileKind::Users(product), measurements).expect("a profile")
}

/// The black one
pub fn black(measurements: Vec<Measurement>) -> Profile {
    profile(Known::Is("black".into()), measurements)
}
