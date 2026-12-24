//! The snapshot, and how a product is chosen from it

use bloodcad_filaments::{
    ATTRIBUTION, Catalog, Contents, DataError, Direction, Kind, LICENCE, NoProduct, Pin, Process,
    Product, Unit, sha256,
};

const SNAPSHOT: &str = include_str!("../data/ofd/catalog.ndjson");

fn catalog() -> &'static Catalog {
    Catalog::bundled().expect("the snapshot is whole")
}

fn product(path: &str) -> &'static Product {
    catalog().product(path).expect("it is in the snapshot")
}

#[test]
fn the_snapshot_is_the_pinned_one() {
    let pin = Pin::bundled().unwrap();
    assert_eq!(sha256(SNAPSHOT.as_bytes()), pin.snapshot_sha256);
    assert_eq!(
        pin.snapshot_sha256,
        "f2e6b7bca4094354fa36b7772b1d5e4a9629eef1748a9137cd77819662a85fd4"
    );
    assert_eq!(pin.commit, "c2834d9bba51533b8867ad4dbd04632bae28161c");
    let version = catalog().version();
    assert_eq!(
        (version.version, version.sha256),
        (pin.commit, pin.snapshot_sha256)
    );
    let header = catalog().header();
    assert_eq!(
        (header.products, header.variants, header.values),
        (2324, 16675, 748)
    );
}

#[test]
fn what_is_read_is_written_with_the_same_bytes() {
    let (header, mut products) = (catalog().header(), catalog().products().to_vec());
    products.reverse();
    let again = Catalog::write(&header.commit, &header.archive_sha256, products);
    assert!(
        again == SNAPSHOT,
        "the snapshot changed on its way through the reader"
    );
}

#[test]
fn a_changed_byte_gives_another_version() {
    let changed = SNAPSHOT.replacen("\"value\":49.8,", "\"value\":59.8,", 1);
    assert_eq!(changed.len(), SNAPSHOT.len());
    let read = Catalog::read(&changed).unwrap();
    assert_ne!(read.version().sha256, catalog().version().sha256);
}

/// The snapshot with one text put in place of another, which has to be there
fn refused(from: &str, to: &str) -> String {
    assert!(SNAPSHOT.contains(from), "{from}");
    match Catalog::read(&SNAPSHOT.replacen(from, to, 1)) {
        Err(DataError::Bad { place, what }) => format!("{place}: {what}"),
        other => panic!("{to}: {:?}", other.map(|c| c.version())),
    }
}

#[test]
fn a_bad_line_refuses_all_and_says_where() {
    let modulus = "\"property\":\"tensile_modulus\",\"direction\":\"XY\",\"value\":2932.2";
    let line = SNAPSHOT.lines().position(|l| l.contains(modulus)).unwrap() + 1;
    let place = format!("snapshot, line {line}");

    let minus = refused(modulus, &modulus.replace("2932.2", "-2932.2"));
    assert!(
        minus.starts_with(&place) && minus.contains("not above zero"),
        "{minus}"
    );
    for (bad, says) in [
        ("NaN", "expected value"),
        ("1e999", "out of range"),
        ("null", "invalid type"),
    ] {
        let found = refused(modulus, &modulus.replace("2932.2", bad));
        assert!(found.starts_with(&place) && found.contains(says), "{found}");
    }
    let unit = "\"value\":2932.2,\"plus_minus\":55.3,\"unit\":\"MPa\"";
    let heat = refused(unit, &unit.replace("MPa", "°C"));
    assert!(heat.contains("cannot be in °C"), "{heat}");
    let none = refused(unit, &unit.replace(",\"unit\":\"MPa\"", ""));
    assert!(none.contains("missing field `unit`"), "{none}");
    let new = refused(unit, &format!("\"variant\":\"black\",{unit}"));
    assert!(new.contains("unknown field `variant`"), "{new}");
    let day = refused(
        "\"retrieved\":\"2026-12-18\"",
        "\"retrieved\":\"2026-13-18\"",
    );
    assert!(day.contains("is no day"), "{day}");
    let bars = "\"infill_percent\":100.0,\"print_temperature\":260.0,\"bed_temperature\":80.0,\"print_speed\":200.0";
    for (from, to, says) in [
        ("100.0", "150.0", "infill_percent: 150 cannot be"),
        ("260.0", "-300.0", "print_temperature: -300 cannot be"),
        ("200.0", "0.0", "print_speed: 0 cannot be"),
        (
            "\"infill",
            "\"layer_height\":-0.2,\"infill",
            "layer_height: -0.2 cannot be",
        ),
    ] {
        let found = refused(bars, &bars.replacen(from, to, 1));
        assert!(found.contains(says), "{found}");
    }
}

#[test]
fn a_lost_or_doubled_line_is_noticed() {
    let mut lines: Vec<&str> = SNAPSHOT.lines().collect();
    let gone = lines.remove(7);
    let short = Catalog::read(&(lines.join("\n") + "\n"))
        .unwrap_err()
        .to_string();
    assert!(
        short.contains("it says 2324 products") && short.contains("has 2323"),
        "{short}"
    );
    lines.insert(7, gone);
    lines.insert(7, gone);
    let twice = Catalog::read(&(lines.join("\n") + "\n"))
        .unwrap_err()
        .to_string();
    assert!(
        twice.contains("line 9") && twice.contains("there twice"),
        "{twice}"
    );
}

#[test]
fn a_name_is_never_enough_to_choose() {
    let Err(NoProduct::NotAnId { candidates, .. }) = catalog().choose("PLA Pro", None) else {
        panic!("a name chose a product")
    };
    for path in ["polylite/PLA/pla_pro", "polysonic/PLA/pla_pro"] {
        let is_there = |c: &String| c.contains(path);
        assert!(
            candidates[..12.min(candidates.len())].iter().any(is_there),
            "{path}: {candidates:?}"
        );
    }
    // even words that only one product has
    let found = catalog().find("Polymaker PolyLite PLA Pro");
    assert!(found.iter().any(|p| p.path == "polylite/PLA/pla_pro"));
    assert!(catalog().choose("PolyLite PLA Pro", None).is_err());
    assert!(catalog().choose("polylite/PLA/PLA_Pro", None).is_err());
    assert!(catalog().find("no such plastic").is_empty() && catalog().find(" ").is_empty());
}

#[test]
fn three_products_that_sound_alike_stay_apart() {
    let strength = |path: &str| {
        let values = product(path).mechanical.iter();
        let pulls = values.filter(|v| v.property == Kind::TensileStrength);
        let of = |d| {
            pulls
                .clone()
                .find(|v| v.direction == d)
                .map(|v| v.as_printed())
        };
        let both = (of(Direction::Flat), of(Direction::Upright));
        assert_eq!(pulls.count(), 2, "{path}");
        both
    };
    let pair = |a: &str, b: &str| (Some(a.to_string()), Some(b.to_string()));
    assert_eq!(
        strength("polylite/PLA/pla_pro"),
        pair("49.8 ± 0.4 MPa", "36.5 ± 0.6 MPa")
    );
    assert_eq!(
        strength("polysonic/PLA/pla_pro"),
        pair("41.2 ± 0.6 MPa", "33.6 ± 0.5 MPa")
    );
    assert_eq!(
        strength("overture/PLA/professional"),
        pair("36.3 ± 0.8 MPa", "29.7 ± 1.2 MPa")
    );
}

#[test]
fn products_are_found_by_both_ids_and_old_ids_are_refused_by_name() {
    let lite = product("polylite/PLA/pla_pro");
    assert_eq!(
        product("b1d1a945-1bc0-4340-b358-010e29ac7a16").path,
        lite.path
    );
    let moved = catalog().choose("6caf81d5-432f-469d-b8ab-723e0720efe5", None);
    let Err(NoProduct::Moved { to, .. }) = moved else {
        panic!("{moved:?}")
    };
    assert_eq!(to, "add_north/PETG/rigid_x");
    let none = catalog()
        .choose("polylite/PLA/pla_pro", Some("Black"))
        .unwrap_err();
    assert!(
        none.to_string()
            .contains("has no variant \"Black\". It has: army_beige"),
        "{none}"
    );
    // the number under the bars leads to the product, and still chooses nothing
    let found = catalog().find("6938936710950");
    assert!(
        found.iter().any(|p| p.path == "polylite/PLA/pla_pro"),
        "{found:?}"
    );
}

#[test]
fn a_variant_with_something_else_in_it_is_not_its_line() {
    let contents = |path: &str, variant: &str| {
        catalog()
            .choose(path, Some(variant))
            .unwrap_or_else(|e| panic!("{e}"))
            .contents()
    };
    assert_eq!(contents("polylite/PLA/pla_pro", "black"), Contents::AsLine);
    // every variant of these has fibers, and so had the bars of their sheets
    let fibers = product("bambu_lab/PLA/pla_cf");
    assert!(
        fibers
            .variants
            .iter()
            .all(|v| fibers.contents(v) == Contents::AsLine)
    );

    // its sheet is about PLA+, and its only color has a matte finish
    let plus = contents("primavalue/PLA/pla+", "matte_black");
    assert_eq!(plus, Contents::More(vec!["matte".into()]));

    let glows = |p: &&Product| p.path == "3d_fuel/PLA/tough_pro_pla";
    let line = catalog().products().iter().find(glows).unwrap();
    let more: Vec<_> = (line.variants.iter())
        .filter_map(|v| match line.contents(v) {
            Contents::More(more) => Some((v.id.as_str(), more)),
            Contents::AsLine => None,
        })
        .collect();
    assert!(
        more.iter().any(|(_, m)| m.contains(&"glow".to_string())),
        "{more:?}"
    );
    assert!(more.len() < line.variants.len() / 2, "{more:?}");

    // one color of the matte line has carbon fibers
    let matte = product("overture/PLA/matte_pla");
    let with_fibers = matte
        .variants
        .iter()
        .find(|v| v.traits.contains(&"contains_carbon_fiber".into()));
    let Contents::More(more) = matte.contents(with_fibers.unwrap()) else {
        panic!("fibers count as a color")
    };
    assert!(
        more.contains(&"contains_carbon_fiber".to_string()),
        "{more:?}"
    );
}

#[test]
fn units_are_converted_only_on_demand_and_right() {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b.abs();
    let mpa = |unit: Unit, count| unit.stress(count).unwrap().in_mpa();
    // 1 psi is 4.4482216152605 N on 25.4 mm x 25.4 mm
    assert!(near(mpa(Unit::Psi, 7700.0), 53.089_631_157_393_9));
    assert!(near(mpa(Unit::Ksi, 7.7), 53.089_631_157_393_9));
    assert!(near(mpa(Unit::Gpa, 2.35), 2350.0) && near(mpa(Unit::Mpa, 49.8), 49.8));
    assert!(near(Unit::Fahrenheit.celsius(140.0).unwrap(), 60.0));
    assert!(near(Unit::Fahrenheit.celsius(-40.0).unwrap(), -40.0));
    assert_eq!(Unit::Celsius.celsius(58.0), Some(58.0));
    assert_eq!(
        (Unit::Percent.stress(6.0), Unit::Mpa.celsius(6.0)),
        (None, None)
    );

    let sheet = &product("nebula/PLA/pla_colorfil").mechanical;
    let pull = sheet
        .iter()
        .find(|v| v.property == Kind::TensileStrength)
        .unwrap();
    assert_eq!(pull.as_printed(), "7700 psi");
}

#[test]
fn what_a_sheet_leaves_out_stays_left_out() {
    let values = |path: &str| product(path).mechanical.iter();
    let pull = |path: &str| {
        values(path)
            .find(|v| v.property == Kind::TensileStrength)
            .unwrap()
    };
    let silent = pull("3djake/PLA/eco_pla");
    assert_eq!(
        (silent.direction, silent.process()),
        (Direction::NotSaid, Process::Unknown)
    );
    assert_eq!(silent.plus_minus, None);
    assert_eq!(pull("arianeplast/PLA/cf_pla").process(), Process::Moulded);
    let count = |is: fn(&bloodcad_filaments::Published) -> bool| {
        catalog()
            .products()
            .iter()
            .flat_map(|p| &p.mechanical)
            .filter(|v| is(v))
            .count()
    };
    assert_eq!(count(|v| v.direction == Direction::NotSaid), 335);
    assert_eq!(count(|v| v.process() == Process::Moulded), 11);
}

#[test]
fn the_licence_goes_along() {
    let notices = include_str!("../../../NOTICES.md");
    assert!(notices.contains(LICENCE.trim()) && LICENCE.contains("Permission is hereby granted"));
    let name = ATTRIBUTION.split(" (").next().unwrap();
    assert!(notices.contains(name), "{name}");
    assert!(notices.contains(&Pin::bundled().unwrap().commit));
}
