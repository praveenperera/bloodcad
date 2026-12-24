//! Every unit with its exact size, and how far a literal lies from the number that it says
//!
//! `cargo test -p bloodcad-units --test sizes -- --ignored --nocapture` prints the whole table

use bloodcad_units::{Dimension, UNITS, Unit};

/// The exact size of a unit: a whole number times a power of ten, in stored units
struct Size {
    symbol: &'static str,
    digits: u128,
    tens: i32,
    powers: [i8; 5],
}

const fn size(symbol: &'static str, digits: u128, tens: i32, powers: [i8; 5]) -> Size {
    Size {
        symbol,
        digits,
        tens,
        powers,
    }
}

const LENGTH: [i8; 5] = [1, 0, 0, 0, 0];
const AREA: [i8; 5] = [2, 0, 0, 0, 0];
const VOLUME: [i8; 5] = [3, 0, 0, 0, 0];
const MASS: [i8; 5] = [0, 1, 0, 0, 0];
const TIME: [i8; 5] = [0, 0, 1, 0, 0];
const TEMPERATURE: [i8; 5] = [0, 0, 0, 1, 0];
const ANGLE: [i8; 5] = [0, 0, 0, 0, 1];
const FORCE: [i8; 5] = [1, 1, -2, 0, 0];
const PRESSURE: [i8; 5] = [-1, 1, -2, 0, 0];
const DENSITY: [i8; 5] = [-3, 1, 0, 0, 0];
const TORQUE: [i8; 5] = [2, 1, -2, 0, 0];

/// From the definitions of the units, with mm, t, s, K and deg as the base. So a newton is `kg m / s^2 = 0.001 t * 1000 mm / s^2`,
/// which is 1. Only a radian has no exact decimal, and stands here with 33 digits of `180 / pi`
const SIZES: &[Size] = &[
    size("mm", 1, 0, LENGTH),
    size("um", 1, -3, LENGTH),
    size("cm", 1, 1, LENGTH),
    size("m", 1, 3, LENGTH),
    size("in", 254, -1, LENGTH),
    size("ft", 3048, -1, LENGTH),
    size("mm2", 1, 0, AREA),
    size("cm2", 1, 2, AREA),
    size("m2", 1, 6, AREA),
    size("mm3", 1, 0, VOLUME),
    size("cm3", 1, 3, VOLUME),
    size("ml", 1, 3, VOLUME),
    size("l", 1, 6, VOLUME),
    size("deg", 1, 0, ANGLE),
    size(
        "rad",
        572_957_795_130_823_208_767_981_548_141_052,
        -31,
        ANGLE,
    ),
    size("turn", 360, 0, ANGLE),
    size("g", 1, -6, MASS),
    size("kg", 1, -3, MASS),
    size("t", 1, 0, MASS),
    size("s", 1, 0, TIME),
    size("ms", 1, -3, TIME),
    size("min", 60, 0, TIME),
    size("h", 3600, 0, TIME),
    size("K", 1, 0, TEMPERATURE),
    size("N", 1, 0, FORCE),
    size("kN", 1, 3, FORCE),
    size("MPa", 1, 0, PRESSURE),
    size("kPa", 1, -3, PRESSURE),
    size("GPa", 1, 3, PRESSURE),
    size("g/cm3", 1, -9, DENSITY),
    size("kg/m3", 1, -12, DENSITY),
    size("Nmm", 1, 0, TORQUE),
    size("Nm", 1, 3, TORQUE),
];

/// Decimals that people write, for each count of places behind the point
const COUNTS: u128 = 20_000;
const PLACES: std::ops::RangeInclusive<i32> = 0..=3;

/// How many decimals that is
const TRIED: usize = 80_000;

/// What was measured for one unit
struct Row {
    /// As it is written
    symbol: &'static str,
    /// The exact size as text
    exact: String,
    /// The stored value of one of it
    one: f64,
    /// How many literals of all are not the nearest `f64`
    off: usize,
    /// The most steps of `f64` between a literal and the nearest one
    steps: u64,
    /// The first literal that is off
    first: Option<String>,
}

/// Measures one unit
///
/// The nearest `f64` comes from the parser of decimals in the standard library, which rounds once, on the exact product as a text
fn row(size: &Size) -> Row {
    let unit = Unit::find(size.symbol).unwrap();
    let base = [
        Dimension::LENGTH,
        Dimension::MASS,
        Dimension::TIME,
        Dimension::TEMPERATURE,
        Dimension::ANGLE,
    ];
    let wanted = base
        .iter()
        .zip(size.powers)
        .fold(Dimension::NONE, |all, (own, power)| {
            all.times(own.power(power).unwrap()).unwrap()
        });
    assert_eq!(unit.dimension, wanted, "{}", size.symbol);

    let mut row = Row {
        symbol: size.symbol,
        exact: format!("{}e{}", size.digits, size.tens),
        one: unit.store(1.0),
        off: 0,
        steps: 0,
        first: None,
    };
    for places in PLACES {
        for count in 1..=COUNTS {
            let written: f64 = format!("{count}e-{places}").parse().unwrap();
            let nearest: f64 = format!("{}e{}", count * size.digits, size.tens - places)
                .parse()
                .unwrap();
            let stored = unit.store(written);
            if stored != nearest {
                row.off += 1;
                row.steps = row.steps.max(stored.to_bits().abs_diff(nearest.to_bits()));
                row.first.get_or_insert_with(|| {
                    format!("{written}{} is {stored}, not {nearest}", size.symbol)
                });
            }
        }
    }
    row
}

#[test]
fn every_unit_has_its_size_and_a_literal_is_two_steps_off_at_most() {
    assert_eq!(UNITS.len(), SIZES.len());
    for row in SIZES.iter().map(row) {
        let exact: f64 = row.exact.parse().unwrap();
        assert_eq!(row.one, exact, "{}", row.symbol);
        // a count is rounded once as it is read, once by its product or quotient, and once with a size that is no `f64`
        let most = match row.symbol {
            "in" | "rad" => 2,
            _ => 1,
        };
        assert!(row.steps <= most, "{}: {:?}", row.symbol, row.first);
        // where the size is 1, there is nothing to round
        if exact == 1.0 {
            assert_eq!(row.off, 0, "{:?}", row.first);
        }
    }
}

#[test]
#[ignore = "an open fault: a literal is rounded twice, so `3in` is not `76.2mm` and `1.005m` not `1005mm`"]
fn a_literal_is_the_nearest_number_to_what_it_says() {
    let rows: Vec<Row> = SIZES.iter().map(row).collect();
    println!("unit, exact size, literals of {TRIED} that are off, by steps of f64, first of them");
    for row in &rows {
        let first = row.first.as_deref().unwrap_or("-");
        println!(
            "{:6} {:>38} {:>6} {} {first}",
            row.symbol, row.exact, row.off, row.steps
        );
    }
    let off = rows.iter().filter(|row| row.off > 0).count();
    assert_eq!(off, 0, "units with such literals");
}
