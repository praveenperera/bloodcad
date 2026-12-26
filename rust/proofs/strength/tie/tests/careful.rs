//! The careful end of a limit, beside the exact numbers

use feruscad_strength::{
    Known, Lasts, LineWay, Lines, Meaning, Measurement, Outcome, Property, Pulled, Service, Spread,
    Values,
};
use feruscad_strength_ties::{average, black, endured, hours, measured, mpa, room, spread};
use feruscad_units::Pressure;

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

/// `3 careful <= 2 average`, without rounding: the fused step rounds once, and never across zero
fn is_two_thirds_at_most(careful: f64, average: f64) -> bool {
    3.0f64.mul_add(careful, -2.0 * average) <= 0.0
}

#[test]
fn a_bar_that_broke_in_the_asked_time_counts() {
    let careful = |asked: f64| {
        let all = vec![
            measured(Property::Strength(Pulled::AcrossLayers, average(45.0))),
            endured(9.0, 200.0, Outcome::Held),
            endured(3.0, 100.0, Outcome::Broke),
        ];
        limit(all, &room(Lasts::For(hours(asked)))).unwrap().0
    };
    // the bar broke under 3 MPa when 100 hours were over
    assert!(careful(100.0) <= 2.0, "{}", careful(100.0));
    assert!(careful(101.0) <= 2.0, "{}", careful(101.0));
}

#[test]
fn the_careful_end_is_never_rounded_up() {
    for i in 1..100_000u32 {
        let of = f64::from(i) / 1000.0;
        let one = measured(Property::Strength(Pulled::AcrossLayers, average(of)));
        let (careful, _) = limit(vec![one], &room(Lasts::Moment)).unwrap();
        assert!(is_two_thirds_at_most(careful, of), "{of}: {careful}");
        assert!(careful >= of / 1.5 * STEPS, "{of}: {careful}");
    }
}

#[test]
fn a_stiffness_has_a_finite_upper_end() {
    let pulled = || Pulled::InLayers(Known::Is(LineWay::Crossed));
    for of in [2000.0, 1.2e308, 1.7e308] {
        let one = measured(Property::Stiffness(pulled(), average(of)));
        let found = black(vec![one])
            .stiffness(Lines::Crossed, &room(Lasts::Moment))
            .unwrap();
        assert!(found.least() > 0.0 && found.least() < of, "{of}");
        let most = found.most().expect("bars like the part");
        assert!(most >= of && most < f64::INFINITY, "{of}");
    }
    // at `f64::MAX`, `(average + 3 * spread).next_up()` overflows to infinity in `stiffest_end`;
    // `limit.rs::numbers` filters non-finite results to `stiffest: None`, and `stiffness`
    // propagates that conservatively to an unbounded ceiling (`most() == None`) rather than
    // clamping or returning infinity
    let max_one = measured(Property::Stiffness(pulled(), average(f64::MAX)));
    let max_found = black(vec![max_one])
        .stiffness(Lines::Crossed, &room(Lasts::Moment))
        .unwrap();
    assert!(max_found.least() > 0.0 && max_found.least() < f64::MAX);
    assert_eq!(max_found.most(), None);

    // wide spread (`2000 + 3 * 400 = 3200`) and stiffest bar (`3500`) both raise `most()` above 1.5x
    let wide = measured(Property::Stiffness(
        pulled(),
        Values::Average {
            of: mpa(2000.0),
            spread: spread(400.0, Known::Is(Meaning::StandardDeviation)),
            weakest: Known::NotSaid,
        },
    ));
    let wide_stiff = black(vec![wide])
        .stiffness(Lines::Crossed, &room(Lasts::Moment))
        .unwrap();
    assert!(wide_stiff.most().is_some_and(|m| m >= 3200.0));

    let each = measured(Property::Stiffness(
        pulled(),
        Values::Each([1200.0, 1300.0, 3500.0].map(mpa).to_vec()),
    ));
    let each_stiff = black(vec![each])
        .stiffness(Lines::Crossed, &room(Lasts::Moment))
        .unwrap();
    assert!(each_stiff.most().is_some_and(|m| m >= 3500.0));
}

#[test]
fn many_bars_give_no_more_than_their_exact_average() {
    // quarters add up without rounding, and tenths do not
    let bars = [44.1, 45.3, 46.7, 44.9, 45.2, 45.6, 44.4, 46.1, 45.8, 45.5];
    let one = measured(Property::Strength(
        Pulled::AcrossLayers,
        Values::Each(bars.map(mpa).to_vec()),
    ));
    let (careful, _) = limit(vec![one], &room(Lasts::Moment)).unwrap();
    // each bar as a count of 2^-47, which all of these numbers are
    let scale = (1_u64 << 47) as f64;
    let units = |x: f64| (x * scale) as u128;
    let total: u128 = bars.iter().map(|&b| units(b)).sum();
    assert!(bars.iter().all(|&b| units(b) as f64 == b * scale));
    assert!(units(careful) * 3 * bars.len() as u128 <= 2 * total);
}

#[test]
fn an_odd_spread_does_not_exist() {
    for odd in [f64::NAN, f64::INFINITY, -1.0, -f64::MIN_POSITIVE] {
        assert_eq!(
            Spread::new(Pressure::mpa(odd), Known::NotSaid),
            None,
            "{odd}"
        );
    }
}

/// What 45 MPa carry with this `±` of so many bars
fn with_spread(by: f64, means: Known<Meaning>, bars: Known<u32>) -> Option<f64> {
    let values = Values::Average {
        of: mpa(45.0),
        spread: spread(by, means),
        weakest: Known::NotSaid,
    };
    let one = Measurement {
        bars,
        ..measured(Property::Strength(Pulled::AcrossLayers, values))
    };
    limit(vec![one], &room(Lasts::Moment)).map(|(careful, _)| careful)
}

/// The numbers of `readings_differ` in Lean, and more of their kind
#[test]
fn a_spread_that_nobody_explains_counts_in_the_worse_reading() {
    let of_bars = || Known::Is(Meaning::StandardDeviation);
    assert!(with_spread(4.0, of_bars(), Known::NotSaid).is_some_and(|c| c > 29.9 && c <= 30.0));
    for (said, bars) in [
        (Known::NotSaid, 5.0),
        (Known::Is(4), 4.0),
        (Known::Is(10), 10.0),
    ] {
        // squared, as the root of a number is none that a machine has
        let found = with_spread(4.0, Known::NotSaid, said).expect("a limit");
        let spread = (45.0 - found) / 3.0;
        assert!(
            spread * spread >= 16.0 * bars && spread * spread < 16.0 * bars + 1e-9,
            "{bars}"
        );
    }
    for means in [Meaning::StandardError, Meaning::Confidence95] {
        assert_eq!(with_spread(4.0, Known::Is(means), Known::Is(5)), None);
    }
    for few in [1, 2] {
        assert_eq!(with_spread(0.0, of_bars(), Known::Is(few)), None);
        assert_eq!(with_spread(0.0, Known::NotSaid, Known::Is(few)), None);
    }
}

/// A spread so wide that `careful_end <= 0` carries nothing, alone or beside a good measurement
#[test]
fn a_wide_spread_that_reaches_zero_carries_nothing() {
    let wide = Measurement {
        bars: Known::Is(5),
        ..measured(Property::Strength(
            Pulled::AcrossLayers,
            Values::Average {
                of: mpa(45.0),
                spread: spread(16.0, Known::Is(Meaning::StandardDeviation)),
                weakest: Known::NotSaid,
            },
        ))
    };
    let good = measured(Property::Strength(Pulled::AcrossLayers, average(45.0)));
    assert_eq!(limit(vec![wide.clone()], &room(Lasts::Moment)), None);
    assert_eq!(limit(vec![good, wide], &room(Lasts::Moment)), None);
}
