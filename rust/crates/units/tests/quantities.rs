//! What the types, the table of units, parsing and printing promise together

use std::cmp::Ordering;

use bloodcad_units::{
    Angle, Area, Clearance, Density, Dimension, Force, Length, Mass, Mismatch, NumberError,
    ParseError, Positive, Pressure, Quantity, QuantityError, TooManyPowers, Torque, Typed, UNITS,
    Unit, Volume, scan_number,
};

#[test]
fn derived_quantities_need_no_factor() {
    let load = Mass::kg(2.0);
    assert_eq!(load.stored(), 0.002);
    // 9806.65 mm/s2 on 2 kg
    let force = Force::from_stored(load.stored() * 9806.65);
    assert!((force.in_newtons() - 19.6133).abs() < 1e-12);

    assert_eq!(Force::newtons(50.0) / Area::mm2(10.0), Pressure::mpa(5.0));
    assert_eq!(
        Pressure::gpa(2.0) * Area::cm2(1.0),
        Force::kilonewtons(200.0)
    );
    assert_eq!(
        Force::newtons(3.0) * Length::cm(2.0),
        Torque::newton_mm(60.0)
    );
    assert_eq!(
        Length::mm(2.0) * Length::mm(3.0) * Length::mm(4.0),
        Volume::mm3(24.0)
    );
    assert_eq!(
        Volume::mm3(24.0) / Length::mm(4.0) / Length::mm(3.0),
        Length::mm(2.0)
    );
    let mass = Density::grams_per_cm3(1.24) * Volume::cm3(10.0);
    assert!((mass.in_grams() - 12.4).abs() < 1e-12);
    assert_eq!(
        [Length::mm(1.5), Length::um(500.0)]
            .into_iter()
            .sum::<Length>(),
        Length::mm(2.0)
    );
    assert_eq!(Area::mm2(49.0).sqrt(), Length::mm(7.0));
    assert_eq!(Length::inches(1.0) / Length::mm(12.7), 2.0);
}

#[test]
fn angles_are_exact_at_quarter_turns_and_apart_from_numbers() {
    let quarters = [
        (0.0, (0.0, 1.0)),
        (90.0, (1.0, 0.0)),
        (-180.0, (0.0, -1.0)),
        (630.0, (-1.0, 0.0)),
    ];
    for (degrees, expected) in quarters {
        assert_eq!(Angle::degrees(degrees).sin_cos(), expected, "{degrees}");
    }
    assert!((Angle::degrees(30.0).sin() - 0.5).abs() < 1e-15);
    assert_eq!(Angle::turns(0.5).radians(), std::f64::consts::PI);
    assert_eq!(
        Angle::atan2(Length::mm(1.0), Length::mm(0.0)),
        Angle::degrees(90.0)
    );
    let mismatch = Mismatch {
        expected: Dimension::NONE,
        found: Dimension::ANGLE,
    };
    assert_eq!(
        Quantity::from(Angle::degrees(1.0)).expect(Dimension::NONE),
        Err(mismatch)
    );
    assert_eq!(mismatch.to_string(), "expected Number, found Angle");
}

#[test]
fn angles_and_roots_have_the_same_bits_on_every_system() {
    // each of these comes out otherwise from the standard library, the root with musl and the others
    // with glibc. A decimal number with all of its digits stands for exactly one value
    let angle = Angle::degrees;
    assert_eq!(angle(19.3).sin(), 0.330514392713223);
    assert_eq!(angle(30.1).cos(), 0.8651514205697045);
    assert_eq!(
        angle(31.5).sin_cos(),
        (0.5224985647159488, 0.8526401643540923)
    );
    assert_eq!(angle(33.1).tan(), 0.6518917987382893);
    let across = |y: f64, x: f64| (Length::mm(y), Length::mm(x));
    let (y, x) = across(0.7, 2.4);
    assert_eq!(Angle::atan2(y, x).in_degrees(), 16.26020470831196);
    let (y, x) = across(0.7, 3.6);
    assert_eq!(y.hypot(x).in_mm(), 3.66742416417845);
    assert_eq!(Volume::mm3(0.1107).cbrt().in_mm(), 0.4801561991649466);
}

#[test]
fn quantities_check_their_dimension() {
    let (wall, load) = (
        Quantity::from(Length::mm(2.0)),
        Quantity::from(Mass::kg(1.0)),
    );
    let unlike = Mismatch {
        expected: Dimension::LENGTH,
        found: Dimension::MASS,
    };
    assert_eq!(wall.plus(load), Err(QuantityError::Mismatch(unlike)));
    assert_eq!(wall.compare(load), Err(unlike));
    assert_eq!(
        wall.typed::<Mass>(),
        Err(Mismatch {
            expected: Dimension::MASS,
            found: Dimension::LENGTH
        })
    );
    assert_eq!(
        wall.times(wall).and_then(|area| Ok(area.typed::<Area>()?)),
        Ok(Area::mm2(4.0))
    );
    assert_eq!(
        wall.minus(Length::mm(3.0).into()),
        Ok(Length::mm(-1.0).into())
    );
    assert_eq!(
        wall.compare(Length::cm(1.0).into()),
        Ok(Some(Ordering::Less))
    );
    assert_eq!(
        wall.over(Quantity::number(0.0)),
        Err(QuantityError::NotFinite)
    );

    let mut power = wall;
    let too_many = (0..20).find_map(|_| match power.times(wall) {
        Ok(more) => {
            power = more;
            None
        }
        Err(error) => Some(error),
    });
    assert_eq!(
        (too_many, power.dimension.to_string().as_str()),
        (Some(QuantityError::TooManyPowers), "Length^12")
    );
}

#[test]
fn a_power_at_the_end_of_its_bits_is_refused() {
    let powers = [
        (Dimension::LENGTH, -128),
        (Dimension::AREA, -64),
        (Dimension::LENGTH, 13),
    ];
    for (dimension, exponent) in powers {
        assert_eq!(dimension.power(exponent), Err(TooManyPowers), "{dimension}");
    }
    let most = Dimension::LENGTH
        .power(-12)
        .expect("it is within the limit");
    assert_eq!(most.to_string(), "Number / Length^12");
}

#[test]
fn dimensions_have_names_or_products() {
    let stiffness = Dimension::PRESSURE
        .times(Dimension::LENGTH.power(4).unwrap())
        .unwrap();
    assert_eq!(stiffness.to_string(), "Length^3 * Mass / Time^2");
    assert_eq!(stiffness.stored_unit(), "mm^3 * t / s^2");
    assert_eq!(
        Dimension::NONE.over(Dimension::ANGLE).unwrap().to_string(),
        "Number / Angle"
    );
    let rate = Dimension::LENGTH
        .over(Dimension::TIME.times(Dimension::ANGLE).unwrap())
        .unwrap();
    assert_eq!(rate.to_string(), "Length / (Time * Angle)");
    assert_eq!(
        (Dimension::AREA.root(), Dimension::VOLUME.root()),
        (Some(Dimension::LENGTH), None)
    );
    for name in Dimension::names() {
        assert_eq!(Dimension::named(name).unwrap().to_string(), name);
    }
}

#[test]
fn every_unit_reads_back_and_is_unique() {
    for (at, unit) in UNITS.iter().enumerate() {
        assert_eq!(
            Unit::find(unit.symbol).map(|found| found.name),
            Some(unit.name),
            "row {at}"
        );
        assert_eq!(
            Unit::at_start(&format!("{} + 1", unit.symbol)).map(|(own, _)| own.symbol),
            Some(unit.symbol)
        );
        let one = Quantity::parse(&format!("1{}", unit.symbol)).unwrap();
        assert_eq!(
            (one.dimension, one.value),
            (unit.dimension, unit.store(1.0))
        );
    }
    assert_eq!(
        Unit::at_start("mm2 ").map(|(own, len)| (own.symbol, len)),
        Some(("mm2", 3))
    );
    assert!(Unit::at_start("mmx").is_none() && Unit::at_start("mm_").is_none());
}

#[test]
fn texts_become_quantities_or_say_why_not() {
    let good = [
        ("2.5mm", Length::mm(2.5).into()),
        (" -30 deg ", Angle::degrees(-30.0).into()),
        ("1_000um", Length::mm(1.0).into()),
        ("1.24g/cm3", Density::grams_per_cm3(1.24).into()),
        ("2e-1cm", Length::mm(2.0).into()),
        ("0.5", Quantity::number(0.5)),
        ("3µm", Length::um(3.0).into()),
        ("3μm", Length::um(3.0).into()),
        ("250g", Mass::kg(0.25).into()),
    ];
    for (text, expected) in good {
        assert_eq!(Quantity::parse(text), Ok(expected), "{text}");
    }
    for text in ["", "mm", "+3mm", "nan", "inf", "--1mm", ".5mm", "- 3mm"] {
        assert_eq!(Quantity::parse(text), Err(ParseError::NotANumber), "{text}");
    }
    assert_eq!(
        Quantity::parse("3 mm mm"),
        Err(ParseError::NoSuchUnit("mm mm".into()))
    );
    assert_eq!(
        Quantity::parse("3Mm"),
        Err(ParseError::NoSuchUnit("Mm".into()))
    );
    assert_eq!(Quantity::parse("1e999mm"), Err(ParseError::TooLarge));
    assert_eq!(Quantity::parse("1e307m"), Err(ParseError::TooLarge));

    let lengths = [
        ("1..5", 1),
        ("1.5.2", 3),
        ("2e", 1),
        ("2e+", 1),
        ("2e+5", 4),
        ("1_", 1),
        ("7_0x", 3),
    ];
    for (text, len) in lengths {
        assert_eq!(scan_number(text).map(|n| n.len), Ok(len), "{text}");
    }
    assert_eq!(scan_number("1e400 "), Err(NumberError::TooLarge(5)));
}

#[test]
fn printing_gives_a_literal_that_reads_back() {
    let printed = [
        (
            Quantity::from(Length::mm(0.1 + 0.2)),
            "0.30000000000000004mm",
        ),
        (Mass::grams(12.4).into(), "12.4g"),
        (Mass::kg(2.0).into(), "2kg"),
        // it has no finite count of kilograms
        (Quantity::new(1e306, Dimension::MASS), "1e306 t"),
        (Density::grams_per_cm3(1.24).into(), "1.24g/cm3"),
        (Angle::degrees(-0.5).into(), "-0.5deg"),
        (Quantity::number(3.0), "3"),
        (
            Quantity::new(2.0, Dimension::LENGTH.power(4).unwrap()),
            "2 mm^4",
        ),
    ];
    for (quantity, text) in printed {
        assert_eq!(quantity.to_string(), text);
    }
    assert_eq!(
        format!(
            "{:.2} {:.1} {:.1}",
            Length::mm(2.504),
            Length::mm(-0.01),
            Length::mm(10.0)
        ),
        "2.5mm 0mm 10mm"
    );

    // a fixed sequence of hard bit patterns, so a failure comes back each time
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut read_back = 0;
    for _ in 0..20_000 {
        state = state
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        let value = f64::from_bits(state ^ (state >> 29));
        if !value.is_finite() || !(1e-250..1e250).contains(&value.abs()) {
            continue;
        }
        for unit in UNITS {
            let quantity = Quantity::new(value, unit.dimension);
            let back = Quantity::parse(&quantity.to_string()).unwrap();
            assert_eq!(back.dimension, unit.dimension);
            // a scale of its own skips some values, and what comes back in their place stays the same
            let scaled = [Dimension::MASS, Dimension::DENSITY].contains(&unit.dimension);
            let off = (back.value - value).abs();
            assert!(
                off == 0.0 || scaled && off <= value.abs() * f64::EPSILON,
                "{quantity}"
            );
            assert_eq!(Quantity::parse(&back.to_string()), Ok(back), "{quantity}");
            read_back += 1;
        }
    }
    assert!(read_back > 500_000, "{read_back}");
}

#[test]
fn sizes_and_clearances_are_above_zero() {
    let (a, b) = (Length::mm(3.2), Length::mm(3.2));
    let none = Clearance::new(a - b).unwrap_err();
    assert_eq!(
        none.to_string(),
        "expected a finite value above zero, found 0mm"
    );
    for bad in [-0.1, f64::NAN, f64::INFINITY, -0.0] {
        assert!(Positive::new(Length::mm(bad)).is_err(), "{bad}");
    }
    assert_eq!(
        Clearance::new(Length::mm(0.2)).unwrap().gap(),
        Length::mm(0.2)
    );
    assert_eq!(
        Positive::new(Angle::degrees(5.0)).unwrap().get(),
        Angle::degrees(5.0)
    );
}
