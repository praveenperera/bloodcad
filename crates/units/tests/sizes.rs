//! Every unit with its exact size, and literals beside whole numbers of our own that say what they are

use feruscad_units::{Dimension, ParseError, Quantity, UNITS, Unit};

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
/// which is 1. A radian of `180 / pi` and the pounds per square inch have no exact decimal, and stand here with 33 digits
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
    // 4.4482216152605 / 645.16
    size(
        "psi",
        689_475_729_316_836_133_672_267_344_534_689,
        -35,
        PRESSURE,
    ),
    size(
        "ksi",
        689_475_729_316_836_133_672_267_344_534_689,
        -32,
        PRESSURE,
    ),
    size("g/cm3", 1, -9, DENSITY),
    size("kg/m3", 1, -12, DENSITY),
    size("Nmm", 1, 0, TORQUE),
    size("Nm", 1, 3, TORQUE),
];

/// How far a value is from `exact / 10^places` in halves of its own last bit, or nothing where the numbers here are too short for it
///
/// Both are whole numbers after a multiplication, so nothing is rounded. A half is allowed, and then only for an even value. Below a
/// power of two the steps are half as long
fn is_nearest(value: f64, exact: u128, places: u32) -> Option<bool> {
    let bits = value.to_bits();
    let power = i32::try_from(bits >> 52).ok()? - 1075;
    let whole = u128::from(bits & ((1 << 52) - 1) | 1 << 52);
    let ten = 10_u128.checked_pow(places)?;
    // both sides times `2^-power` and `10^places`
    let (own, exact, bit) = if power <= 0 {
        let shift = power.unsigned_abs();
        let exact = exact.checked_mul(1_u128.checked_shl(shift)?)?;
        (whole.checked_mul(ten)?, exact, ten)
    } else {
        let bit = ten.checked_mul(1_u128.checked_shl(power.unsigned_abs())?)?;
        (whole.checked_mul(bit)?, exact, bit)
    };
    let short = whole == 1 << 52 && exact < own;
    let twice = own.abs_diff(exact).checked_mul(if short { 4 } else { 2 })?;
    Some(twice < bit || (twice == bit && whole % 2 == 0))
}

/// A fixed sequence of hard numbers, so a failure comes back each time
struct Numbers(u64);

impl Numbers {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        self.0 ^ (self.0 >> 29)
    }
}

#[test]
fn every_unit_has_the_size_of_its_definition() {
    assert_eq!(UNITS.len(), SIZES.len());
    for size in SIZES {
        let unit = Unit::find(size.symbol).unwrap();
        let base = [
            Dimension::LENGTH,
            Dimension::MASS,
            Dimension::TIME,
            Dimension::TEMPERATURE,
            Dimension::ANGLE,
        ];
        let powers = base.iter().zip(size.powers);
        let wanted = powers.fold(Dimension::NONE, |all, (own, power)| {
            all.times(own.power(power).unwrap()).unwrap()
        });
        assert_eq!(unit.dimension, wanted, "{}", size.symbol);
        let exact: f64 = format!("{}e{}", size.digits, size.tens).parse().unwrap();
        assert_eq!(unit.store(1.0), exact, "{}", size.symbol);
    }
}

/// Whole numbers of up to 30 bits with up to 6 places, in every unit whose size is a decimal
#[test]
fn a_literal_is_the_nearest_number_to_what_it_says() {
    let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
    let endless = ["rad", "psi", "ksi"];
    for size in SIZES.iter().filter(|size| !endless.contains(&size.symbol)) {
        let mut looked = 0;
        for at in 0..20_000 {
            // first those that people write, and then any
            let count = if at < 4_000 {
                at + 1
            } else {
                numbers.next() >> 34
            };
            let places = (numbers.next() % 7) as u32;
            let text = written(count, places) + size.symbol;
            let value = Quantity::parse(&text).unwrap().value;
            let digits =
                u128::from(count) * size.digits * 10_u128.pow(size.tens.max(0).unsigned_abs());
            let places = places + size.tens.min(0).unsigned_abs();
            if let Some(is_nearest) = (count > 0)
                .then(|| is_nearest(value, digits, places))
                .flatten()
            {
                assert!(is_nearest, "{text} is {value}");
                looked += 1;
            }
        }
        assert!(looked > 15_000, "{}: {looked}", size.symbol);
    }
}

/// `count / 10^places` as people write it
fn written(count: u64, places: u32) -> String {
    let ten = 10_u64.pow(places);
    match places {
        0 => count.to_string(),
        _ => format!(
            "{}.{:0width$}",
            count / ten,
            count % ten,
            width = places as usize
        ),
    }
}

/// A count that is an `f64` itself, as `Length::inches` takes it, times 25.4 or 304.8 or divided by it
#[test]
fn a_count_is_scaled_with_one_rounding() {
    let mut numbers = Numbers(7);
    for (symbol, digits) in [("in", 254_u128), ("ft", 3048)] {
        let unit = Unit::find(symbol).unwrap();
        for _ in 0..50_000 {
            // from 2^-7 to 2^9 with all of its 53 bits
            let bits = numbers.next();
            let count = f64::from_bits(((1016 + bits % 16) << 52) | bits >> 12);
            let power = (bits % 16) as i32 + 1016 - 1075;
            let whole = u128::from(bits >> 12 | 1 << 52);
            // `whole * digits / 10` in units of `2^power`, so the power moves into the value
            let value = unit.store(count) * (1_u64 << -power) as f64;
            assert_eq!(
                is_nearest(value, whole * digits, 1),
                Some(true),
                "{count}{symbol}"
            );
            // the other way round there is no decimal, so it is `value * digits` that has to be near `whole * 10`
            let back = unit.count(count) * (1_u64 << -power) as f64;
            assert!(
                is_quotient(back, whole * 10, digits),
                "{count}mm in {symbol}"
            );
        }
    }
    let inch = Unit::find("in").unwrap();
    assert_eq!(inch.store(f64::MAX), f64::INFINITY);
    // ten times it has no size, and a tenth of 254 of it does
    assert!((7.077e306..7.078e306).contains(&inch.count(f64::MAX)));
    assert_eq!(inch.store(f64::from_bits(1)), f64::from_bits(25));
    assert_eq!(inch.store(f64::from_bits(5)), f64::from_bits(127));
    assert_eq!(inch.count(f64::from_bits(12)), 0.0);
    assert_eq!(inch.count(f64::from_bits(13)), f64::from_bits(1));
    assert_eq!(inch.store(-3.0), -inch.store(3.0));
    assert!(inch.store(-0.0).is_sign_negative() && inch.store(f64::NAN).is_nan());
    assert_eq!(inch.store(-f64::INFINITY), -f64::INFINITY);
    // the largest count that still has a size, whose product with 254 has none
    assert!(inch.store(7e306).is_finite());
}

/// Whether a value from 1 up is the nearest one to `above / below`
fn is_quotient(value: f64, above: u128, below: u128) -> bool {
    let bits = value.to_bits();
    let power = (bits >> 52) as i32 - 1075;
    let whole = u128::from(bits & ((1 << 52) - 1) | 1 << 52);
    let (own, above, bit) = if power <= 0 {
        (whole * below, above << power.unsigned_abs(), below)
    } else {
        ((whole * below) << power, above, below << power)
    };
    let short = whole == 1 << 52 && above < own;
    let twice = own.abs_diff(above) * if short { 4 } else { 2 };
    twice < bit || twice == bit && whole % 2 == 0
}

#[test]
fn the_same_size_in_two_units_is_the_same_number() {
    let alike = [
        ("1.005m", "1005mm"),
        ("3in", "76.2mm"),
        ("12in", "1ft"),
        ("3ft", "0.9144m"),
        ("-0.3in", "-7.62mm"),
        ("0.1turn", "36deg"),
        ("2.1kg", "0.0021t"),
        ("1.1h", "66min"),
        ("16.1kN", "16100N"),
        ("0.7kg/m3", "0.0007g/cm3"),
    ];
    for (one, other) in alike {
        assert_eq!(Quantity::parse(one), Quantity::parse(other), "{one}");
    }
}

/// Nothing overflows before the one rounding, and exponents of any length are read
#[test]
fn the_ends_of_the_numbers_are_read_as_they_stand() {
    let zeros = "0".repeat(400);
    let sound = [
        ("1e310um", 1e307),
        ("1.7976931348623157e311um", f64::MAX),
        ("5e-327m", 5e-324),
        ("2e-324mm", 0.0),
        ("1e-99999999999999999999999mm", 0.0),
        ("0e99999999999999999999999in", 0.0),
        ("1_0.0_1e+0_1cm", 1001.0),
    ];
    for (text, value) in sound {
        assert_eq!(Quantity::parse(text).map(|q| q.value), Ok(value), "{text}");
    }
    for text in [format!("0.{zeros}1e401m"), format!("1{zeros}e-400m")] {
        assert_eq!(
            Quantity::parse(&text).map(|q| q.value),
            Ok(1000.0),
            "{text}"
        );
    }
    // more places than the standard library reads in an exponent
    let zeros = "0".repeat(700_000);
    let long = [
        (format!("2.{zeros}mm"), 2.0),
        (format!("2.{zeros}in"), 50.8),
        (format!("0.{zeros}1{zeros}mm"), 0.0),
        (format!("0.{zeros}25e700001in"), 63.5),
        (format!("{zeros}3e-0_3m"), 3.0),
        (format!("1{zeros}e-700000mm"), 1.0),
        (format!("1{zeros}.5e-700_003m"), 1.0),
    ];
    for (text, value) in &long {
        let read = Quantity::parse(text).map(|q| q.value);
        assert_eq!(read, Ok(*value), "{} places", text.len());
    }
    assert_eq!(
        Quantity::parse(&format!("1{zeros}mm")),
        Err(ParseError::TooLarge)
    );
    // a tie goes to the even one, and one digit far behind decides otherwise
    let tie = "9007199254740993";
    assert_eq!(
        Quantity::parse(&format!("{tie}mm")).unwrap().value,
        9_007_199_254_740_992.0
    );
    assert_eq!(
        Quantity::parse(&format!("{tie}.{zeros}1mm")).unwrap().value,
        9_007_199_254_740_994.0
    );
    assert_eq!(
        Quantity::parse("9007199254740.993m").unwrap().value,
        9_007_199_254_740_992.0
    );
    for text in [
        "1e309mm",
        "1e306m",
        "1e99999999999999999999999mm",
        "1.7976931348623159e311um",
        "1e400foo",
    ] {
        assert_eq!(Quantity::parse(text), Err(ParseError::TooLarge), "{text}");
    }
}

/// A whole number of them is rounded once, and one with a fraction twice
#[test]
fn a_pound_per_square_inch_is_a_step_off_at_most() {
    for size in SIZES.iter().filter(|size| size.symbol.ends_with("si")) {
        let steps = |count: u128, tens: i32| {
            let text = format!("{count}e{tens}{}", size.symbol);
            let value = Quantity::parse(&text).unwrap().value;
            let exact = format!("{}e{}", count * size.digits, size.tens + tens);
            value
                .to_bits()
                .abs_diff(exact.parse::<f64>().unwrap().to_bits())
        };
        assert_eq!((1..=80_000).map(|count| steps(count, 0)).max(), Some(0));
        assert_eq!((1..=80_000).map(|count| steps(count, -3)).max(), Some(1));
        let unit = Unit::find(size.symbol).unwrap();
        let is_same = |count: f64| unit.count(unit.store(count)).round() == count;
        assert!((1..=80_000).map(f64::from).all(is_same));
    }
    let [one, thousand] = ["12_000psi", "12ksi"].map(|text| Quantity::parse(text).unwrap());
    assert_eq!(one, thousand);
}

/// The bound that `Scanned::of` names for the only unit whose size is no fraction
#[test]
fn a_radian_is_a_few_steps_off_at_most() {
    let size = SIZES.iter().find(|size| size.symbol == "rad").unwrap();
    let mut most = 0;
    for count in 1..=80_000_u128 {
        let value = Quantity::parse(&format!("{count}e-3rad")).unwrap().value;
        let exact: f64 = format!("{}e{}", count * size.digits, size.tens - 3)
            .parse()
            .unwrap();
        most = most.max(value.to_bits().abs_diff(exact.to_bits()));
    }
    assert_eq!(most, 2);
    // the largest count that has a size, and the first that has none
    let far = Quantity::parse("3.13e306rad").unwrap();
    assert!((1.793e308..1.794e308).contains(&far.value));
    assert_eq!(Quantity::parse("3.14e306rad"), Err(ParseError::TooLarge));
    assert!((3.13e306..3.14e306).contains(&Unit::find("rad").unwrap().count(f64::MAX)));
}
