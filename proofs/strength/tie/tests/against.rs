//! Evidence against a part, in every company: it never raises the careful end, and it caps it
//!
//! The first alone would also be true of a program that overlooks such evidence

use feruscad_strength::{
    Assumption, Date, Known, Lasts, Measurement, Outcome, Property, Pulled, Reading, Service,
    Temperature,
};
use feruscad_strength_ties::{average, black, endured, hours, measured};

/// Asked times, with one that a bar broke at exactly
const TIMES: [Option<f64>; 5] = [None, Some(50.0), Some(100.0), Some(100.5), Some(200.0)];
const WARMEST: [f64; 2] = [23.0, 40.0];

fn celsius(count: f64) -> Temperature {
    Temperature::celsius(count).expect("a temperature")
}

fn pulled(strength: f64) -> Measurement {
    measured(Property::Strength(Pulled::AcrossLayers, average(strength)))
}

fn at(warmth: Known<f64>, mut m: Measurement) -> Measurement {
    m.temperature = match warmth {
        Known::Is(count) => Known::Is(celsius(count)),
        Known::NotSaid => Known::NotSaid,
    };
    m
}

/// What may be known already. All subsets of it are tried
fn pool() -> Vec<Measurement> {
    let warm = |m| at(Known::Is(40.0), m);
    vec![
        warm(pulled(45.0)),
        warm(pulled(30.0)),
        pulled(48.0),
        warm(endured(9.0, 200.0, Outcome::Held)),
        warm(endured(15.0, 100.0, Outcome::Held)),
        endured(12.0, 500.0, Outcome::Held),
        warm(endured(8.0, 60.0, Outcome::Broke)),
    ]
}

/// A measurement with its stress, its time if it is a bar that broke under a load, and its warmth
struct Added {
    measurement: Measurement,
    stress: f64,
    broke_after: Option<f64>,
    warmth: Known<f64>,
    doubt: Doubt,
}

/// What else keeps a part from holding by it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doubt {
    None,
    DirectionNotSaid,
    /// Somebody looked for the value in its source and did not find it
    NotFound,
}

impl Doubt {
    fn puts_on(self, m: &mut Measurement) {
        match self {
            Self::None => {}
            Self::DirectionNotSaid => match &mut m.property {
                Property::Strength(pulled, _) | Property::Endured(pulled, _) => {
                    *pulled = Pulled::NotSaid
                }
                _ => unreachable!("only these are added"),
            },
            Self::NotFound => m.source.read = Reading::NotFound(Date::new(2026, 12, 24).unwrap()),
        }
    }
}

impl Added {
    /// Unless it is known that the part has it easier
    fn is_against(&self, asked: Option<f64>, warmest: f64) -> bool {
        let is_in_time = match (self.broke_after, asked) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some(broke), Some(asked)) => broke <= asked,
        };
        // one that broke counts in any warmth, as one that held in a warmer test carries the answer
        let is_unconfirmed = self.doubt == Doubt::NotFound;
        let is_milder = self.warmth.said().is_none_or(|&w| w <= warmest);
        is_in_time && (is_milder || is_unconfirmed || self.broke_after.is_some())
    }
}

fn added() -> Vec<Added> {
    let mut all = Vec::new();
    for warmth in [
        Known::Is(10.0),
        Known::Is(23.0),
        Known::Is(40.0),
        Known::Is(60.0),
        Known::NotSaid,
    ] {
        for stress in [1.0, 3.0, 20.0, 60.0] {
            for broke_after in [None, Some(1.0), Some(50.0), Some(100.0), Some(200.0)] {
                for doubt in [Doubt::None, Doubt::DirectionNotSaid, Doubt::NotFound] {
                    let bare = match broke_after {
                        None => pulled(stress),
                        Some(time) => endured(stress, time, Outcome::Broke),
                    };
                    let mut measurement = at(warmth.clone(), bare);
                    doubt.puts_on(&mut measurement);
                    all.push(Added {
                        measurement,
                        stress,
                        broke_after,
                        warmth: warmth.clone(),
                        doubt,
                    });
                }
            }
        }
    }
    all
}

fn careful(measurements: Vec<Measurement>, asked: Option<f64>, warmest: f64) -> Option<f64> {
    let lasts = asked.map_or(Lasts::Moment, |h| Lasts::For(hours(h)));
    let service = Service::new(lasts, celsius(warmest));
    let limit = black(measurements).strength_across_layers(&service).ok()?;
    if !limit.carries() {
        return None;
    }
    // nobody names the way of the part here, so a load that stays has to say what was tested
    let says_ways = limit
        .assumptions()
        .iter()
        .any(|a| matches!(a, Assumption::TestedWays(ways) if !ways.is_empty()));
    assert!(says_ways || asked.is_none(), "no word about the ways");
    Some(limit.range().careful())
}

/// Goes through every subset of the pool, every measurement beside it, every time and warmth. The
/// new one comes first and last, as the order must not matter
fn each(mut check: impl FnMut(&Added, Option<f64>, Option<f64>, &str)) {
    let (pool, added) = (pool(), added());
    let (mut compared, mut limits) = (0, 0);
    for subset in 0u32..1 << pool.len() {
        let known: Vec<Measurement> = (pool.iter().enumerate())
            .filter(|(i, _)| subset >> i & 1 == 1)
            .map(|(_, m)| m.clone())
            .collect();
        for asked in TIMES {
            for warmest in WARMEST {
                let before = careful(known.clone(), asked, warmest);
                limits += usize::from(before.is_some());
                for one in added.iter().filter(|a| a.is_against(asked, warmest)) {
                    let mut last = known.clone();
                    last.push(one.measurement.clone());
                    let mut first = last.clone();
                    first.rotate_right(1);
                    let after = careful(last, asked, warmest);
                    assert_eq!(after, careful(first, asked, warmest), "the order matters");
                    let what = format!(
                        "{} MPa after {:?} h at {:?}, doubt {:?}, asked {asked:?} h at {warmest}, beside {subset:07b}: {before:?} to {after:?}",
                        one.stress, one.broke_after, one.warmth, one.doubt
                    );
                    check(one, before, after, &what);
                    compared += 1;
                }
            }
        }
    }
    // otherwise all of it could be about profiles without a limit
    assert!(limits > 200 && compared > 120_000, "{limits} {compared}");
}

#[test]
fn evidence_against_never_raises_the_careful_end() {
    each(|one, before, after, what| match (before, after) {
        (Some(before), Some(after)) => assert!(after <= before, "{what}"),
        // only a bar that was pulled and fits may be the first evidence
        (None, Some(_)) => assert!(
            one.broke_after.is_none() && one.warmth.said().is_some() && one.doubt == Doubt::None,
            "{what}"
        ),
        (_, None) => {}
    });
}

/// A few steps of rounding. That none of them goes up is for the test of the careful end
const STEPS: f64 = 1.0 + 8.0 * f64::EPSILON;

#[test]
fn evidence_against_caps_the_careful_end() {
    each(|one, _, after, what| {
        if let Some(after) = after {
            assert!(after <= one.stress / 1.5 * STEPS, "{what}");
        }
    });
}
