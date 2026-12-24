//! What a profile of a printer may say, and which one is refused

use bloodcad::{Clearance, Fault, FaultCode, Fit, Length, Printer, mm};

const SHOP: &str = r#"{"format": "kit-printer", "version": 1, "name": "shop, PLA",
    "bed_mm": {"width": 180, "depth": 170, "height": 160},
    "fits_mm": {"press": -0.05, "snug": 0.05, "sliding": 0.15, "loose": 0.4},
    "hole_allowance_mm": 0.3, "first_layer": {"relief_mm": 0.25, "height_mm": 0.3}}"#;

/// A profile with the fields that every one has, and more behind them
fn with(more: &str) -> Result<Printer, Fault> {
    Printer::parse(&format!(
        r#"{{"format": "kit-printer", "version": 1, {more}}}"#
    ))
}

fn said(made: Result<Printer, Fault>) -> String {
    let fault = made.unwrap_err();
    assert_eq!(
        (fault.code, fault.subject.as_str()),
        (FaultCode::BadFile, "printer profile")
    );
    fault.reason.clone()
}

#[test]
fn a_profile_replaces_defaults_and_what_it_leaves_out_stays_marked() {
    let p = Printer::parse(SHOP).unwrap();
    assert_eq!(p.name(), Some("shop, PLA"));
    assert_eq!(
        Fit::ALL.map(|fit| p.gap(fit).in_mm()),
        [-0.05, 0.05, 0.15, 0.4]
    );
    assert_eq!(p.gap(Clearance::new(mm(0.7)).unwrap()), mm(0.7));
    assert_eq!(p.hole(mm(5.0)), mm(5.3));
    let bed = p.bed();
    assert_eq!(
        [bed.width, bed.depth, bed.height],
        [mm(180.0), mm(170.0), mm(160.0)]
    );
    assert_eq!(
        (p.first_layer(), p.first_layer_spread()),
        (mm(0.3), mm(0.25))
    );
    assert_eq!(p.defaults(), [""; 0]);

    let part = with(r#""hole_allowance_mm": 0.1"#).unwrap();
    let plain = Printer::unmeasured();
    assert_eq!(part.gap(Fit::Sliding), plain.gap(Fit::Sliding));
    assert_eq!((part.name(), plain.defaults().len()), (None, 10));
    let mut missing = plain.defaults();
    missing.retain(|name| name != "hole_allowance_mm");
    assert_eq!(part.defaults(), missing);
    // a press fit of zero has no sign
    let tight = with(r#""fits_mm": {"press": -0.0, "snug": 0.1}"#).unwrap();
    assert!(tight.gap(Fit::Press).in_mm().is_sign_positive());
}

#[test]
fn a_broken_profile_is_refused_with_the_place_of_the_fault() {
    let deep = format!("{}1{}", "[".repeat(5000), "]".repeat(5000));
    for (inside, wanted) in [
        (
            r#""fits_mm": {"tight": 0.1}"#,
            r#"it has "fits_mm.tight", which is no part of a printer profile"#,
        ),
        (
            r#""fits_mm": {"snug": 0.25}"#,
            "the gap for sliding, 0.2 mm, is smaller than for snug, 0.25 mm. Give all four fits",
        ),
        (
            r#""fits_mm": {"snug": 0}"#,
            r#""fits_mm.snug" is 0, outside its range from 0.03 to 2 mm"#,
        ),
        (
            r#""hole_allowance_mm": "0.2""#,
            r#""hole_allowance_mm" is not a number"#,
        ),
        (
            r#""bed_mm": {"width": 25.6, "width": 256}"#,
            r#""bed_mm" has "width" twice"#,
        ),
        (r#""bed_mm": 256"#, r#""bed_mm" is not an object in braces"#),
        (
            r#""bed_mm": {"length": 9}"#,
            r#"it has "bed_mm.length", which is no part of a printer profile"#,
        ),
        (
            r#""first_layer": {"height": 9}"#,
            r#"it has "first_layer.height", which is no part of a printer profile"#,
        ),
        (
            r#""nozzle": 0.4"#,
            r#"it has "nozzle", which is no part of a printer profile"#,
        ),
        (r#""name": 7"#, r#"its "name" is not a text"#),
        (r#""name": "  ""#, r#"its "name" has from 1 to 100 bytes"#),
        (r#""version": 1"#, r#"the file has "version" twice"#),
    ] {
        assert_eq!(said(with(inside)), wanted, "{inside}");
    }
    for (whole, wanted) in [
        (
            r#"{"format": "kit-printer", "version": 2}"#,
            "it has another version. This program reads version 1",
        ),
        (
            r#"{"format": "kit-printer", "version": 1.0}"#,
            "it has another version. This program reads version 1",
        ),
        (
            r#"{"format": "kit-printer", "name": "new"}"#,
            r#"it has no "version": 1"#,
        ),
        (r#"{"version": 1}"#, r#"it has no "format": "kit-printer""#),
        (
            r#"{"format": "other"}"#,
            r#"its "format" is not "kit-printer""#,
        ),
        ("[]", "the file is not an object in braces"),
    ] {
        assert_eq!(said(Printer::parse(whole)), wanted, "{whole}");
    }
    for no_json in ["", "{", "{} {}", r#"{"format": "kit-printer",}"#, &deep] {
        assert!(said(Printer::parse(no_json)).starts_with("it is not JSON: "));
    }
}

#[test]
fn every_value_has_its_limits_and_takes_them() {
    let field = |name: &str, x: &str| match name.split_once('.') {
        Some((group, name)) => format!(r#""{group}": {{"{name}": {x}}}"#),
        None => format!(r#""{name}": {x}"#),
    };
    // the values nearest to a limit from both sides, where the other fits leave room
    for (name, good, bad) in [
        ("bed_mm.width", ["20", "5000"], ["19.9", "5000.1"]),
        ("bed_mm.depth", ["20", "5000"], ["19.9", "5000.1"]),
        ("bed_mm.height", ["20", "5000"], ["19.9", "5000.1"]),
        ("fits_mm.press", ["-0.5", "0.1"], ["-0.51", "2.1"]),
        ("fits_mm.snug", ["0.03", "0.2"], ["0.029", "2.1"]),
        ("fits_mm.sliding", ["0.1", "0.3"], ["0.029", "2.1"]),
        ("fits_mm.loose", ["0.2", "2"], ["0.029", "2.01"]),
        ("hole_allowance_mm", ["-1", "2"], ["-1.01", "2.01"]),
        ("first_layer.relief_mm", ["0", "1"], ["-0.01", "1.01"]),
        ("first_layer.height_mm", ["0.05", "1"], ["0.049", "1.01"]),
    ] {
        for x in good {
            let p = with(&field(name, x)).unwrap();
            let values = p.values();
            let found = values.iter().find(|(n, _)| n == name).unwrap().1;
            assert_eq!(found, Length::mm(x.parse().unwrap()), "{name} {x}");
            assert!(!p.defaults().contains(&name.into()));
        }
        for x in bad {
            let wanted = format!("{name:?} is {x}, outside its range from ");
            let found = said(with(&field(name, x)));
            assert!(found.starts_with(&wanted), "{found}");
        }
        for x in ["1e999", "null", "true", "\"1\"", "[1]"] {
            said(with(&field(name, x)));
        }
    }
}

#[test]
fn names_and_files_are_only_so_long() {
    let named = |count| with(&format!(r#""name": "{}""#, "n".repeat(count)));
    assert_eq!(named(100).unwrap().name().unwrap().len(), 100);
    assert_eq!(said(named(101)), r#"its "name" has from 1 to 100 bytes"#);
    let long = |count: usize| {
        let more = count - SHOP.len();
        Printer::parse(&format!("{SHOP}{}", " ".repeat(more)))
    };
    assert_eq!(long(1_000_000).unwrap().hole(mm(1.0)), mm(1.3));
    assert_eq!(said(long(1_000_001)), "it has more than 1000000 bytes");
}
