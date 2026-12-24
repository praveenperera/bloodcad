//! The engineering supplement: what it holds, and what its reader refuses

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use bloodcad_filaments::{
    Catalog, Color, Comparisons, Confirmed, DataError, Index, Made, Measured, Reading, SourceFile,
    SourceKind, Supplement, Tested, Whose,
};
use bloodcad_strength::{Date, Known, LineWay, Meaning, Pulled, Values};

const INDEX: &str = include_str!("../data/supplement/index.json");
const FILES: &[(&str, &str)] = &include!("../data/supplement/files.in");
const CONFIRMED: &str = include_str!("../data/supplement/confirmed.json");

fn supplement() -> &'static Supplement {
    Supplement::bundled().unwrap_or_else(|e| panic!("{e}"))
}

fn catalog() -> &'static Catalog {
    Catalog::bundled().expect("the snapshot is whole")
}

/// A file with one record in which everything is said
const WHOLE: &str = r#"{
  "source": {"kind": "paper", "title": "On bars", "by": "A. Nobody", "address": "https://example.com/bars",
    "published": "2026", "revision": "not said", "licence": "CC BY 4.0", "read_on": "2026-12-24", "note": "not said"},
  "shared": {"standard": "ISO 527", "made": "printed", "reading": "printed", "note": "not said"},
  "records": [{"id": "one", "product": {"catalog": "polylite/PLA/pla_pro", "variant": "black"},
    "measured": {"kind": "strength", "unit": "MPa", "average": 40.5, "plus_minus": 1.5, "means": "standard deviation", "weakest": 38},
    "bars": 5, "print": {"printer": "a printer", "nozzle_mm": 0.4, "layer_mm": 0.2, "walls": 3, "infill_percent": 100,
      "pattern": "lines", "raster": "±45°", "nozzle_celsius": 215, "bed_celsius": 60, "speed_mm_s": 50},
    "direction": "crossed lines", "conditioning": "dried", "treated": "no", "water": "dry",
    "test_celsius": 23, "humidity_percent": 50, "found": "Table 1"}],
  "catalog_bars": []
}"#;

fn read(text: &str) -> Result<SourceFile, DataError> {
    let file = SourceFile::read("on-bars", text, &Whose::Dataset)?;
    file.check_products(catalog())?;
    Ok(file)
}

/// What the reader says about [`WHOLE`] with one text put in place of another, which has to be there
fn refused(from: &str, to: &str) -> String {
    refused_in(WHOLE, from, to)
}

fn refused_in(whole: &str, from: &str, to: &str) -> String {
    assert!(whole.contains(from), "{from}");
    match read(&whole.replacen(from, to, 1)) {
        Err(e @ DataError::Bad { .. }) => e.to_string(),
        other => panic!("{from} -> {to}: {other:?}"),
    }
}

#[test]
fn the_files_are_the_sealed_ones() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/supplement/sources");
    let on_disk: BTreeSet<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let listed: BTreeSet<String> = FILES.iter().map(|(n, _)| format!("{n}.json")).collect();
    assert_eq!(on_disk, listed);
    assert_eq!(supplement().sources().len(), FILES.len());
    assert_eq!(
        supplement().version().version,
        Index::read(INDEX).unwrap().version
    );
}

#[test]
fn one_changed_digit_is_noticed() {
    let (from, to) = ("\"average\": 26.3,", "\"average\": 62.3,");
    let changed: Vec<(&str, String)> = FILES
        .iter()
        .map(|(name, text)| match *name {
            "overture-easy-nylon" => (*name, text.replacen(from, to, 1)),
            _ => (*name, (*text).to_string()),
        })
        .collect();
    let changed: Vec<(&str, &str)> = changed.iter().map(|(n, t)| (*n, t.as_str())).collect();
    assert_ne!(changed, FILES);
    let read = Supplement::read(INDEX, &changed, CONFIRMED, catalog());
    assert!(matches!(read, Err(DataError::Changed { .. })), "{read:?}");
    // a file that is left out changes it too
    let read = Supplement::read(INDEX, &FILES[1..], CONFIRMED, catalog());
    assert!(matches!(read, Err(DataError::Changed { .. })), "{read:?}");
    // and so does a value that is confirmed in silence
    let bold = CONFIRMED.replacen("its number cannot be read", "fine", 1);
    assert_ne!(bold, CONFIRMED);
    let read = Supplement::read(INDEX, FILES, &bold, catalog());
    assert!(matches!(read, Err(DataError::Changed { .. })), "{read:?}");
}

#[test]
fn a_whole_record_is_read_as_it_stands() {
    let file = read(WHOLE).unwrap();
    let [one] = &file.records[..] else {
        panic!("{:?}", file.records)
    };
    assert_eq!(one.id, "on-bars/one");
    let Measured::Strength(results) = &one.measured else {
        panic!("{:?}", one.measured)
    };
    let Values::Average {
        of,
        spread: Known::Is(spread),
        weakest: Known::Is(weakest),
    } = &results.values
    else {
        panic!("{results:?}")
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    assert!(near(of.get().in_mpa(), 40.5) && near(spread.by.in_mpa(), 1.5));
    assert_eq!(spread.means, Known::Is(Meaning::StandardDeviation));
    assert!(near(weakest.get().in_mpa(), 38.0));
    assert_eq!(one.pulled, Pulled::InLayers(Known::Is(LineWay::Crossed)));
    let Known::Is(Made::Printed(print)) = &one.made else {
        panic!("{:?}", one.made)
    };
    assert_eq!(
        (print.walls.clone(), print.infill_percent.clone()),
        (Known::Is(3), Known::Is(100.0))
    );
    assert_eq!(
        one.to_string(),
        "polylite/PLA/pla_pro, black: strength 40.5 ± 1.5, weakest 38 MPa, meaning of the ±: standard \
         deviation, crossed lines, printed, 100 % filled, printer: a printer, nozzle: 0.4 mm at 215 °C, bed: 60 °C, \
         layers: 0.2 mm, speed in mm/s: 50, walls: 3, pattern: lines, raster: ±45°, bars 5, at 23 °C, humidity in %: \
         50, before the test: dried, treatment: none, water: dry, by ISO 527"
    );
}

#[test]
fn units_are_the_ones_of_the_source() {
    let mpa = |unit: &str, number: &str| {
        let values = format!(
            "\"unit\": \"{unit}\", \"average\": {number}, \"plus_minus\": 0, \"means\": \"standard deviation\", \"weakest\": {number}"
        );
        let old = r#""unit": "MPa", "average": 40.5, "plus_minus": 1.5, "means": "standard deviation", "weakest": 38"#;
        assert!(WHOLE.contains(old));
        match &read(&WHOLE.replacen(old, &values, 1)).unwrap().records[0].measured {
            Measured::Strength(r) => match &r.values {
                Values::Average { of, .. } => of.get().in_mpa(),
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    };
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-9 * b;
    assert!(near(mpa("MPa", "50"), 50.0));
    assert!(near(mpa("GPa", "2.35"), 2350.0));
    // 1 psi is 4.4482216152605 N on 25.4 mm x 25.4 mm
    assert!(near(mpa("psi", "7700"), 53.089_631_157_393_9));
    assert!(near(mpa("ksi", "7.7"), 53.089_631_157_393_9));
}

#[test]
fn a_wrong_record_is_refused_with_its_place() {
    for (from, to, says) in [
        // no source
        (
            r#""address": "https://example.com/bars","#,
            "",
            "on-bars, source, address: it is missing",
        ),
        (
            r#""https://example.com/bars""#,
            r#"" ""#,
            "on-bars, source, address: it is empty",
        ),
        (
            r#""On bars""#,
            r#""not said""#,
            "on-bars, source, title: it has to be known",
        ),
        (
            r#""Table 1""#,
            r#""not said""#,
            "on-bars/one, found: it has to be known",
        ),
        (
            "2026-12-24",
            "2026-02-30",
            "on-bars, source, read_on: \"2026-02-30\" is no day",
        ),
        // no number
        (
            "40.5",
            "-40.5",
            "on-bars/one, measured, average: -40.5 is not above zero",
        ),
        (
            "40.5",
            "0",
            "on-bars/one, measured, average: 0 is not above zero",
        ),
        ("40.5", "NaN", "on-bars: expected value"),
        ("40.5", "1e999", "on-bars: number out of range"),
        (
            "40.5",
            "\"40.5\"",
            "on-bars/one, measured, average: it has to be a number",
        ),
        (
            "1.5",
            "-1.5",
            "on-bars/one, measured, plus_minus: -1.5 is below zero",
        ),
        (
            r#""weakest": 38"#,
            r#""weakest": 41"#,
            "the weakest bar cannot be above the average",
        ),
        // no unit, or one of something else
        (
            r#""unit": "MPa", "#,
            "",
            "on-bars/one, measured, unit: it is missing",
        ),
        (
            r#""MPa""#,
            r#""kJ/m2""#,
            "on-bars/one, measured, unit: \"kJ/m2\" is none of",
        ),
        (
            r#""means": "standard deviation", "#,
            "",
            "on-bars/one, measured, means: it is missing",
        ),
        // left out, misspelled or there twice
        (
            r#""humidity_percent": 50, "#,
            "",
            "humidity_percent: it is missing. Write \"not said\"",
        ),
        (
            r#""nozzle_mm""#,
            r#""nozzle""#,
            "on-bars/one, print, nozzle: there is no such field here",
        ),
        (
            r#""bars": 5,"#,
            r#""bars": 5, "bars": 6,"#,
            "\"bars\" is there twice",
        ),
        (
            r#""bars": 5,"#,
            r#""bars": 5, "note": "again","#,
            "on-bars/one, note: it is in \"shared\" too",
        ),
        (
            r#""bars": 5,"#,
            r#""bars": 0,"#,
            "on-bars/one, bars: without a bar there is no test",
        ),
        (
            r#""bars": 5,"#,
            r#""bars": 4.5,"#,
            "on-bars/one, bars: 4.5 is no count",
        ),
        // bars that cannot be
        (
            r#""infill_percent": 100"#,
            r#""infill_percent": 120"#,
            "120 is not between 0 and 100",
        ),
        (
            r#""test_celsius": 23"#,
            r#""test_celsius": -300"#,
            "-300 is no temperature",
        ),
        (
            r#""crossed lines""#,
            r#""XY""#,
            "on-bars/one, direction: \"XY\" is none of",
        ),
        (
            r#""made": "printed""#,
            r#""made": "molded""#,
            "only a printed bar has lines and layers",
        ),
        // products
        (
            "polylite/PLA/pla_pro",
            "PLA Pro",
            "on-bars/one, product: \"PLA Pro\" is no id of a product",
        ),
        (
            r#""black""#,
            r#""Black""#,
            "on-bars/one, product: polylite/PLA/pla_pro has no variant \"Black\"",
        ),
        (
            "polylite/PLA/pla_pro",
            "b1d1a945-1bc0-4340-b358-010e29ac7a16",
            "not by a uuid",
        ),
    ] {
        let found = refused(from, to);
        assert!(found.contains(says), "{from} -> {to}: {found}");
    }
    let start = WHOLE.find("[{\"id\"").unwrap() + 1;
    let end = WHOLE.find("}],").unwrap() + 1;
    let one = &WHOLE[start..end];
    let twice = refused(one, &format!("{one}, {one}"));
    assert!(
        twice.contains("records, number 2, id: on-bars/one is there twice"),
        "{twice}"
    );
}

/// Own tests and calibrations are nowhere yet. These are their empty forms, which nobody can take for a result
#[test]
fn own_tests_need_bars() {
    let empty = |kind: &str| {
        format!(
            r#"{{"source": {{"kind": "{kind}", "title": "Bars of the workshop", "by": "not yet", "address": "not yet",
              "published": "not said", "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"}},
             "shared": {{}}, "records": [], "catalog_bars": []}}"#
        )
    };
    for kind in ["own test", "paper", "data sheet", "standards body"] {
        let found = read(&empty(kind)).unwrap_err().to_string();
        assert!(
            found.contains("a source without records says nothing"),
            "{found}"
        );
    }
    let own = WHOLE.replacen("\"paper\"", "\"own test\"", 1);
    let average = read(&own).unwrap_err().to_string();
    assert!(
        average.contains("an own test has to give the value of each bar"),
        "{average}"
    );
    let values =
        r#""average": 40.5, "plus_minus": 1.5, "means": "standard deviation", "weakest": 38"#;
    let each = own.replacen(values, r#""each": [40, 41, 38, 42, 41.5]"#, 1);
    let file = read(&each).unwrap();
    assert_eq!(file.document.kind, SourceKind::OwnTest);
    assert_eq!(
        file.records[0].measured.as_printed(),
        "40, 41, 38, 42, 41.5 MPa"
    );
    for (from, to, says) in [
        (
            "[40, 41, 38, 42, 41.5]",
            "[]",
            "without a bar there is no test",
        ),
        (
            "[40, 41, 38, 42, 41.5]",
            "[40, 41]",
            "5 bars, and 2 values of single bars",
        ),
        (
            "\"made\": \"printed\"",
            "\"made\": \"not said\"",
            "only a printed bar has lines",
        ),
    ] {
        let found = refused_in(&each, from, to);
        assert!(found.contains(says), "{found}");
    }
}

#[test]
fn a_calibration_needs_both_sizes() {
    let old = r#"{"kind": "strength", "unit": "MPa", "average": 40.5, "plus_minus": 1.5, "means": "standard deviation", "weakest": 38}"#;
    let size = r#"{"kind": "calibration", "asked_mm": 20, "got_mm": 20.12, "size": "flat"}"#;
    let whole = WHOLE.replacen(old, size, 1);
    let file = read(&whole).unwrap();
    assert_eq!(
        file.records[0].measured.as_printed(),
        "flat asked 20 mm, got 20.12 mm"
    );
    let found = refused_in(&whole, r#""got_mm": 20.12, "#, "");
    assert!(
        found.contains("on-bars/one, measured, got_mm: it is missing"),
        "{found}"
    );
    let found = refused_in(&whole, "20.12", "0");
    assert!(found.contains("got_mm: 0 is not above zero"), "{found}");
}

const SHEET: &str = r#"{
  "source": {"kind": "data sheet", "title": "A sheet", "by": "A maker", "address": "ADDRESS", "published": "not said",
    "revision": "not said", "licence": "not said", "read_on": "2026-12-24", "note": "not said"},
  "shared": {}, "records": [],
  "catalog_bars": [{"id": "bars", "products": ["PRODUCT"], "print": {"printer": "not said", "nozzle_mm": "not said",
    "layer_mm": "not said", "walls": "not said", "infill_percent": 100, "pattern": "not said", "raster": "not said",
    "nozzle_celsius": "not said", "bed_celsius": "not said", "speed_mm_s": "not said"}, "lines": "not said",
    "conditioning": "not said", "treated": "not said", "water": "not said",
    "standard_of_pulls": "not said", "standard_of_bends": "not said", "test_celsius": "not said", "found": "Note 1", "note": "not said"}]
}"#;

#[test]
fn what_a_sheet_says_about_bars_cannot_go_to_other_values() {
    let sheet = |path: &str, address: &str| {
        SHEET
            .replacen("PRODUCT", path, 1)
            .replacen("ADDRESS", address, 1)
    };
    let address = |path: &str| {
        let product = catalog().product(path).unwrap();
        product.mechanical[0].source_url.clone()
    };
    let pro = address("polylite/PLA/pla_pro");
    assert_eq!(
        read(&sheet("polylite/PLA/pla_pro", &pro))
            .unwrap()
            .catalog_bars
            .len(),
        1
    );

    // nothing reads what is shared by no record
    let own = sheet("polylite/PLA/pla_pro", &pro);
    let shared = refused_in(
        &own,
        r#""shared": {}"#,
        r#""shared": {"standard": "ISO 527"}"#,
    );
    assert!(
        shared.contains("on-bars, shared, standard: there is no such field here"),
        "{shared}"
    );

    let says = |path: &str, address: &str| read(&sheet(path, address)).unwrap_err().to_string();
    let other = says("polysonic/PLA/pla_pro", &pro);
    assert!(other.contains("on-bars/bars, products: polysonic/PLA/pla_pro: the catalog has no value of it from this address"), "{other}");
    let molded = says("arianeplast/PLA/cf_pla", &address("arianeplast/PLA/cf_pla"));
    assert!(molded.contains("its bars were molded"), "{molded}");
    let told = says("bambu_lab/PLA/pla_cf", &address("bambu_lab/PLA/pla_cf"));
    assert!(
        told.contains("the catalog itself says how its bars were printed"),
        "{told}"
    );

    let users = Whose::User("mine.json".into());
    let of_user = SourceFile::read("mine", &sheet("polylite/PLA/pla_pro", &pro), &users);
    let of_user = of_user.unwrap_err().to_string();
    assert!(
        of_user.contains("only a data sheet in the dataset"),
        "{of_user}"
    );
}

/// Two editions of a sheet with the same results tell one thing about the bars, and what they contradict is not known
#[test]
fn an_older_edition_adds_what_the_present_one_leaves_out() {
    const OLDER: &str = r#""found": "Note 1", "older_edition": {"address": "https://example.org/old.pdf",
      "kept_at": "https://example.org/kept", "revision": "V1", "read_on": "2026-12-24", "found": "Note 2: the bars rested"}"#;
    let own = SHEET.replacen(r#""found": "Note 1""#, OLDER, 1);
    let product = catalog().product("polylite/PLA/pla_pro").unwrap();
    let own = own.replacen("PRODUCT", &product.path, 1).replacen(
        "ADDRESS",
        &product.mechanical[0].source_url,
        1,
    );
    let two = |present: &str, older: &str| {
        let heats = format!(r#""nozzle_celsius": {{"present": {present}, "older": {older}}}"#);
        own.replacen(r#""nozzle_celsius": "not said""#, &heats, 1)
    };
    let file = read(&two("230", "210")).unwrap();
    let bars = &file.catalog_bars[0];
    assert_eq!(bars.settings.nozzle_heat, Known::NotSaid);
    assert_eq!(
        bars.settings.editions_differ[0].to_string(),
        "nozzle 230 °C now and 210 °C before"
    );
    assert_eq!(bars.older.as_ref().unwrap().revision, "V1");
    let line = bars.to_string();
    assert!(
        line.contains("its editions differ: nozzle 230 °C now and 210 °C before")
            && line.ends_with("older edition: V1, https://example.org/old.pdf"),
        "{line}"
    );

    // two heats that are one, a heat that is none, and two heats without a second edition
    let same = read(&two("230", "230")).unwrap_err().to_string();
    assert!(
        same.contains("print, nozzle_celsius: both editions say the same"),
        "{same}"
    );
    let cold = read(&two("230", "-300")).unwrap_err().to_string();
    assert!(
        cold.contains("nozzle_celsius, older: -300 is no temperature"),
        "{cold}"
    );
    let alone = refused_in(&two("230", "210"), OLDER, r#""found": "Note 1""#);
    assert!(
        alone.contains("print, nozzle_celsius: it has to be a number"),
        "{alone}"
    );
    let misspelled = refused_in(&own, "older_edition", "older_editon");
    assert!(
        misspelled.contains("older_editon: there is no such field here"),
        "{misspelled}"
    );
    let undated = refused_in(
        &own,
        r#""read_on": "2026-12-24", "found": "Note 2"#,
        r#""found": "Note 2"#,
    );
    assert!(
        undated.contains("older_edition, read_on: it is missing"),
        "{undated}"
    );
}

/// Numbers that were compared with the documents by eye, one of each kind
#[test]
fn values_are_those_of_their_documents() {
    let says = |id: &str| {
        let records = supplement().sources().iter().flat_map(|s| &s.records);
        let mut found = records.filter(|r| r.id == id);
        let one = found.next().unwrap_or_else(|| panic!("no {id}"));
        assert!(found.next().is_none());
        one.to_string()
    };
    // the catalog has 50.3 MPa for the same plastic when it is dry
    assert_eq!(
        says("overture-easy-nylon/wet-upright-strength"),
        "overture/PA6/easy_nylon, color not said: strength 14.4 ± 1.8 MPa, meaning of the ±: not said, across \
         the layers, printed, 100 % filled, printer: not said, nozzle: not said at 265 °C, bed: 50 °C, layers: not \
         said, speed in mm/s: 45, walls: not said, pattern: not said, raster: not said, bars not said, at not said, \
         humidity in %: not said, before the test: annealed at 80 °C for 30 min, then 15 days in air with a \
         humidity of 50 %, treatment: annealed at 80 °C for 30 min, water: damp, by ISO 527, GB/T 1040"
    );
    // the catalog has 110 MPa for lines along the pull
    assert!(
        says("fiberthree-pa-cf-pro/crossed-strength").contains("strength 85 MPa, crossed lines")
    );
    assert!(
        says("fiberthree-pa-cf-pro/square-strength")
            .contains("strength 70 MPa, square to the lines")
    );
    assert!(says("3d-fuel-tough-pro-pla/yx-strength").contains("strength 32 MPa, in the layers"));
}

#[test]
fn a_product_that_nobody_names_is_not_one_of_the_catalog() {
    let of = |id: &str| {
        let mut sources = supplement().sources().iter();
        &sources.find(|s| s.document.id == id).unwrap().records
    };
    assert!(
        of("walls-load-2025")
            .iter()
            .all(|r| matches!(r.tested, Tested::NotNamed(_) | Tested::Named { .. }))
    );
    // a paper that writes "transparent" does not say which of the clear ones it is
    let unclear = |r: &bloodcad_filaments::Record| {
        matches!(
            &r.tested,
            Tested::Catalog {
                color: Color::Unclear(_),
                ..
            }
        )
    };
    assert!(of("petg-heat-treatment-2021").iter().all(unclear));
}

#[test]
fn the_example_of_the_guide_is_a_whole_file() {
    let guide = include_str!("../../../docs/filaments.md");
    let example = guide
        .split("```json")
        .nth(1)
        .and_then(|t| t.split("```").next());
    let file = read(example.expect("the guide has an example")).unwrap();
    assert_eq!(file.records[0].measured.as_printed(), "40.5 ± 1.5 MPa");
}

#[test]
fn a_standard_of_a_sheet_cannot_replace_the_one_of_the_catalog() {
    let product = catalog().product("polylite/PLA/pla_pro").unwrap();
    let sheet = SHEET.replacen("PRODUCT", &product.path, 1).replacen(
        "ADDRESS",
        &product.mechanical[0].source_url,
        1,
    );
    let with = |standard: &str| {
        let own = format!(r#""standard_of_pulls": "{standard}""#);
        read(&sheet.replacen(r#""standard_of_pulls": "not said""#, &own, 1))
    };
    assert!(with("ISO 527, GB/T 1040").is_ok());
    let other = with("ASTM D638").unwrap_err().to_string();
    assert!(
        other.contains("the catalog names ISO 527, GB/T 1040 for a value, and not ASTM D638"),
        "{other}"
    );
}

#[test]
fn a_value_that_changed_after_the_comparison_is_not_confirmed() {
    let path = "polylite/PLA/pla_pro";
    let address = &catalog().product(path).unwrap().mechanical[0].source_url;
    let mut list = Comparisons::default();
    let none = BTreeMap::new();
    let count = list.add(
        catalog(),
        address,
        "2026-12-24",
        BTreeSet::new(),
        none.clone(),
    );
    assert_eq!(count.unwrap(), 12);

    let strength = |catalog: &Catalog| {
        let product = catalog.product(path).unwrap();
        let mut values = product.mechanical.iter();
        values
            .find(|v| v.as_printed() == "36.5 ± 0.6 MPa" || v.as_printed() == "63.5 ± 0.6 MPa")
            .unwrap()
            .clone()
    };
    let value = strength(catalog());
    let day = Confirmed::WordForWord(Date::new(2026, 12, 24).unwrap());
    assert_eq!(list.clone().current(catalog()).of(path, &value), day);

    // the same address in a later snapshot, with two digits the other way round
    let snapshot = include_str!("../data/ofd/catalog.ndjson");
    let at = snapshot.find(&format!("\"path\":\"{path}\"")).unwrap();
    let (before, from_there) = snapshot.split_at(at);
    let later = format!("{before}{}", from_there.replacen("36.5", "63.5", 1));
    let later = Catalog::read(&later).unwrap();
    let value = strength(&later);
    assert_eq!(value.value, 63.5);
    assert_eq!(
        list.clone().current(&later).of(path, &value),
        Confirmed::NotCompared
    );
    let open = list.open(&later);
    assert!(open[address].iter().any(|line| line.contains("63.5")));
    assert!(!list.open(catalog()).contains_key(address));

    let nobody = list.add(
        catalog(),
        "https://example.com",
        "2026-12-24",
        BTreeSet::new(),
        none.clone(),
    );
    assert!(nobody.unwrap_err().to_string().contains("no value from"));
    let day = list.add(catalog(), address, "2026-12-32", BTreeSet::new(), none);
    assert!(day.unwrap_err().to_string().contains("is no day"));
    // what was refused is not in the list
    assert!(Comparisons::read(&list.to_text()).is_ok());
}

#[test]
fn a_number_off_a_graph_is_read_twice() {
    let with = |reading: &str| WHOLE.replacen(r#""reading": "printed""#, reading, 1);
    let twice = r#""reading": {"off_a_graph_within": 0.5, "read_again": 40.9}"#;
    let file = read(&with(twice)).unwrap();
    let both = Reading::OffAGraph {
        within: 0.5,
        again: 40.9,
    };
    assert_eq!(file.records[0].reading, both);

    let once = refused_in(&with(twice), r#", "read_again": 40.9"#, "");
    assert!(once.contains("read_again: it is missing"), "{once}");
    let apart = refused_in(&with(twice), "40.9", "41.1");
    assert!(
        apart.contains("reading, read_again: 41.1 is further from 40.5 than the 0.5"),
        "{apart}"
    );
}
