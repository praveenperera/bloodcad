//! The engineering supplement: what it holds, and what its reader refuses

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use feruscad_filaments::{
    Catalog, Color, Comparisons, Confirmed, DataError, Index, Made, Measured, Reading, SourceFile,
    SourceKind, Supplement, Tested, Together, Whose,
};
use feruscad_strength::{Date, Known, LineWay, Meaning, Pulled, Treated, Values};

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
    file.together(catalog())?;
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
    assert!(near(of.get().in_mpa(), 40.5) && near(spread.by().in_mpa(), 1.5));
    assert_eq!(*spread.means(), Known::Is(Meaning::StandardDeviation));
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

/// Editions of a sheet with the same averages tell one thing about the bars, and what they contradict is not known
#[test]
fn an_edition_adds_what_the_present_one_leaves_out() {
    let of = |name: &str| FILES.iter().find(|(n, _)| *n == name).unwrap().1;
    let cospla = of("polymaker-polylite-cospla");
    let together = |text: &str| {
        let file = SourceFile::read("polymaker-polylite-cospla", text, &Whose::Dataset)?;
        file.together(catalog())
    };
    let all = together(cospla).unwrap();
    let Together::OneSeries {
        others,
        settings,
        conditioning,
        treated,
        differ,
        larger,
        ..
    } = &all["polymaker-polylite-cospla/bars-of-b"]
    else {
        panic!("{all:?}")
    };
    assert_eq!(others, &["older edition V5.3", "newer edition V5.5"]);
    assert_eq!(treated, &Known::Is(Treated::No));
    assert_eq!(conditioning.said().unwrap(), "at room temperature for 24 h");
    assert_eq!(settings.nozzle_heat, Known::NotSaid);
    assert_eq!(settings.walls, Known::Is(2));
    let differ: Vec<String> = differ.iter().map(ToString::to_string).collect();
    assert_eq!(
        differ,
        [
            "heat of the nozzle 230 °C now, 210 °C in V5.3, 230 °C in V5.5",
            "heat of the bed 50 °C now, 25 °C in V5.3, 50 °C in V5.5",
            "layers at the top and the bottom 3 now, 4 in V5.3"
        ]
    );
    // the other ± across the layers is smaller, so it changes nothing
    let [larger] = &larger[..] else {
        panic!("{larger:?}")
    };
    assert_eq!(larger.edition, "newer edition V5.5");
    assert_eq!(
        larger.result.to_string(),
        "strength in a pull along the layers 49.8 ± 0.9 MPa"
    );

    // one other average, and nobody knows which of the two a spool is
    let newer = cospla.rfind("36.5").unwrap();
    let mut other = cospla.to_string();
    other.replace_range(newer..newer + 4, "36.4");
    let Together::OtherAverages {
        why,
        editions,
        same_series,
    } = &together(&other).unwrap()["polymaker-polylite-cospla/bars-of-b"]
    else {
        panic!("expected OtherAverages");
    };
    assert_eq!(
        why,
        "newer edition V5.5 gives strength in a pull across the layers 36.4 ± 0.3 MPa in place of \
         strength in a pull across the layers 36.5 ± 0.6 MPa"
    );
    assert_eq!(editions, &["polymaker-polylite-cospla/v5.5-of-b"]);
    assert!(
        same_series
            .as_ref()
            .is_some_and(|s| s.others.iter().any(|o| o.contains("V5.3")))
    );
    assert!(matches!(
        together(&other).unwrap()["polymaker-polylite-cospla/bars-of-a"],
        Together::OneSeries { .. }
    ));

    // nor do bars of another standard or shape, though every average is the same
    let edition = cospla.find("v5.3-of-a").unwrap();
    let in_edition = |from: &str, to: &str| {
        let (before, after) = cospla.split_at(edition);
        assert!(after.contains(from), "{from}");
        together(&format!("{before}{}", after.replacen(from, to, 1)))
    };
    for (from, to, says) in [
        (
            r#""standard_of_pulls": "ISO 527, GB/T 1040""#,
            r#""standard_of_pulls": "ASTM D638""#,
            "strength in a pull by ASTM D638 in place of ISO 527, GB/T 1040",
        ),
        (
            r#""standard_of_bends": "ISO 178, GB/T 9341""#,
            r#""standard_of_bends": "not said""#,
            "strength in a bend by not said in place of ISO 178, GB/T 9341",
        ),
        (
            r#""radius": 25"#,
            r#""radius": 60"#,
            "pulls of bars of 150 x 20 x 4 mm, 114 mm between the ends, 10 mm wide for 80 mm, roundings of 60 mm \
             in place of 150 x 20 x 4 mm, 114 mm between the ends, 10 mm wide for 80 mm, roundings of 25 mm",
        ),
        (
            r#""between_supports": 60"#,
            r#""between_supports": 64"#,
            "bends of bars of 80 x 10 x 4 mm, 64 mm between the supports in place of 80 x 10 x 4 mm, 60 mm",
        ),
    ] {
        let all = in_edition(from, to).unwrap();
        let Together::OtherTests { why } = &all["polymaker-polylite-cospla/bars-of-a"] else {
            panic!("{all:?}")
        };
        assert!(
            why.starts_with("older edition V5.3 gives ") && why.contains(says),
            "{why}"
        );
    }
    // a sheet that draws no bar contradicts none
    let bend = r#""bend_mm": {"length": 80, "between_supports": 60, "width": 10, "thickness": 4}"#;
    let all = in_edition(bend, r#""bend_mm": "not said""#).unwrap();
    assert!(matches!(
        all["polymaker-polylite-cospla/bars-of-a"],
        Together::OneSeries { .. }
    ));

    let not_compared = |from: &str, to: &str| {
        assert!(cospla.contains(from), "{from}");
        together(&cospla.replacen(from, to, 1))
            .unwrap_err()
            .to_string()
    };
    let strength = r#"{"property": "tensile_strength", "direction": "Z", "unit": "MPa", "average": 16.7, "plus_minus": 0.4},"#;
    for (from, to, says) in [
        (
            strength,
            "",
            "it needs one result to compare with strength in a pull across the layers 16.7",
        ),
        (
            strength,
            &strength.replacen("tensile", "yield", 1),
            "it needs one result to compare with strength in a pull across the layers 16.7",
        ),
        (
            strength,
            &format!("{strength} {}", strength.replacen("tensile", "yield", 1)),
            "nothing here can be compared with yield strength across the layers 16.7",
        ),
        (
            strength,
            &strength.replacen("MPa", "%", 1),
            "unit: no strength in a pull is in %",
        ),
        (
            strength,
            &strength.replacen("MPa", "GPa", 1),
            "has another unit than",
        ),
        (
            r#""of": "bars-of-a""#,
            r#""of": "bars""#,
            "it is about bars that the file does not have",
        ),
        (
            r#""of": "bars-of-a""#,
            r#""of": "records""#,
            "it is about bars that the file does not have",
        ),
        (r#""age": "older""#, r#""age": "old""#, "is none of"),
        (r#""shapes": {"#, r#""bars": {"#, "shapes: it is missing"),
        (
            r#""here": "4""#,
            r#""here": "3""#,
            "it is the same, so leave it out",
        ),
    ] {
        let found = not_compared(from, to);
        assert!(found.contains(says), "{found}");
    }

    let petg = of("polymaker-polylite-petg");
    let digest = refused_in(petg, "PMJ2QLQUXUXJQLM57B3V2REHH6LE7YFN", "no digest");
    assert!(digest.contains("is no SHA-1 in base 32"), "{digest}");
    let pro = of("polymaker-polylite-pla-pro");
    let same = refused_in(pro, r#""here": 6"#, r#""here": 15.5"#);
    assert!(same.contains("it is the same, so leave it out"), "{same}");
    for field in ["editions", "replaces"] {
        let to = format!(r#""catalog_bars": [], "{field}": []"#);
        let paper = refused(r#""catalog_bars": []"#, &to);
        assert!(
            paper.contains("only a data sheet in the dataset has this"),
            "{paper}"
        );
    }
}

/// An edition may say which results it does not have, but only what is true
#[test]
fn an_edition_says_what_it_lacks() {
    let petg = FILES.iter().find(|(n, _)| *n == "overture-petg").unwrap().1;
    let read = |text: &str| {
        let file = SourceFile::read("overture-petg", text, &Whose::Dataset)?;
        file.together(catalog())
    };
    let all = read(petg).unwrap();
    let Together::OtherAverages { why, editions, .. } = &all["overture-petg/bars"] else {
        panic!("{all:?}")
    };
    assert_eq!(editions, &["overture-petg/v1.1"]);
    assert!(
        why.contains("older edition Version 1.1 gives")
            && why.contains("1472 ± 270 MPa in place of"),
        "{why}"
    );
    let lacks = r#"{"property": "tensile_strength", "direction": "Z"},"#;
    let edition = petg.find("\"lacks\"").unwrap();
    assert_eq!(petg[edition..].matches(lacks).count(), 1);
    let old = r#""average": 1472"#;
    for (from, to, says) in [
        (
            lacks,
            "",
            "it needs one result to compare with strength in a pull across the layers 45.7",
        ),
        (
            lacks,
            r#"{"property": "tensile_strength", "direction": "XY"},"#,
            "it needs one result to compare with strength in a pull along the layers 47.9",
        ),
        (
            lacks,
            &format!(r#"{lacks} {{"property": "yield_strength", "direction": "Z"}},"#),
            "it says that it lacks yield strength across the layers, which the present edition does not have either",
        ),
        (
            lacks,
            r#"{"property": "strength", "direction": "Z"},"#,
            "is none of",
        ),
        (
            r#""of": "bars""#,
            r#""of": "records""#,
            "it needs one result to compare with",
        ),
        (
            r#""revision": "Version 5.2""#,
            r#""revision": "not said""#,
            "the present edition needs a version too, so that somebody can name it",
        ),
        (old, r#""average": "not said""#, "average"),
        (
            r#""lacks": ["#,
            r#""lacks": [], "extra": ["#,
            "leave it out if it lacks nothing",
        ),
        (
            r#""revision": "Version 1.1""#,
            r#""revision": " version 5.2 ""#,
            "another edition already uses version",
        ),
    ] {
        assert!(petg.contains(from), "{from}");
        let found = read(&petg.replacen(from, to, 1)).unwrap_err().to_string();
        assert!(found.contains(says), "{found}");
    }
    // plus_minus of 0 is accepted in an edition result just like in a record
    let zero_spread = petg.replacen(r#""plus_minus": 270"#, r#""plus_minus": 0"#, 1);
    assert!(read(&zero_spread).is_ok());

    // an edition that lacks results must never become OneSeries even when remaining averages match
    let matching = petg
        .replacen(
            r#""standard_of_pulls": "ASTM D638 (ISO 527, GB/T 1040)""#,
            r#""standard_of_pulls": "not said""#,
            1,
        )
        .replacen(
            r#""standard_of_bends": "ASTMD790 (ISO 178, GB/T 9341)""#,
            r#""standard_of_bends": "not said""#,
            1,
        )
        .replacen(r#""average": 1472"#, r#""average": 2311.1"#, 1)
        .replacen(r#""average": 31.9"#, r#""average": 47.9"#, 1)
        .replacen(r#""average": 6.8"#, r#""average": 9.3"#, 1);
    let incomplete = read(&matching).unwrap();
    assert!(
        matches!(&incomplete["overture-petg/bars"], Together::OtherTests { why } if why.contains("lacks")),
        "{:?}",
        incomplete["overture-petg/bars"]
    );
}

/// Sibling catalog_bars inside one edition do not cross-contaminate, and mixing a OneSeries edition with an
/// OtherAverages edition keeps the OneSeries larger spread, contradicting-setting warnings and treatment
#[test]
fn sibling_bars_stay_apart_and_mixed_editions_keep_one_series_bounds() {
    let cospla = FILES
        .iter()
        .find(|(n, _)| *n == "polymaker-polylite-cospla")
        .unwrap()
        .1;
    let read = |text: &str| {
        let file = SourceFile::read("polymaker-polylite-cospla", text, &Whose::Dataset)?;
        file.together(catalog())
    };
    // merge v5.5-of-a and v5.5-of-b into one edition carrying both bars-of-a (matching) and bars-of-b (differing average)
    let split_marker = r#"          "found": "Mechanical properties, and how to make specimens",
          "note": "3 layers at the top and the bottom"
        }
      ]
    },
    {
      "id": "v5.5-of-b",
      "age": "newer",
      "address": "https://polymaker.com/download/8484",
      "revision": "V5.5",
      "read_on": "2026-12-24",
      "standard_of_pulls": "ISO 527, GB/T 1040",
      "standard_of_bends": "ISO 178, GB/T 9341",
      "shapes": {
        "pull_mm": {"length": 150, "between_ends": 114, "narrow_length": 80, "width": 20, "narrow_width": 10, "radius": 25, "thickness": 4},
        "bend_mm": {"length": 80, "between_supports": 60, "width": 10, "thickness": 4}
      },
      "bars": ["#;
    let combined_v55 = cospla
        .replacen(
            split_marker,
            r#"          "found": "Mechanical properties, and how to make specimens",
          "note": "3 layers at the top and the bottom"
        },"#,
            1,
        )
        .replacen(
            r#"{"property": "tensile_strength", "direction": "XY", "unit": "MPa", "average": 49.8, "plus_minus": 0.9}"#,
            r#"{"property": "tensile_strength", "direction": "XY", "unit": "MPa", "average": 30.0, "plus_minus": 0.9}"#,
            1,
        );
    assert_ne!(combined_v55, cospla);
    let split = read(&combined_v55).unwrap();
    assert!(
        matches!(
            &split["polymaker-polylite-cospla/bars-of-a"],
            Together::OneSeries { .. }
        ),
        "{:?}",
        split["polymaker-polylite-cospla/bars-of-a"]
    );
    let Together::OtherAverages {
        editions,
        same_series: Some(series),
        ..
    } = &split["polymaker-polylite-cospla/bars-of-b"]
    else {
        panic!("{:?}", split["polymaker-polylite-cospla/bars-of-b"]);
    };
    assert_eq!(editions, &["polymaker-polylite-cospla/v5.5-of-a"]);
    assert!(!series.differ.is_empty());
    assert_eq!(series.treated, Known::Is(Treated::No));

    // keep v5.5-of-b as OneSeries (with larger ± 0.9 on bars-of-b) and make v5.3-of-b a rival with another average
    let mixed = cospla.replacen(
        r#"{"property": "tensile_strength", "direction": "XY", "unit": "MPa", "average": 49.8, "plus_minus": 0.4}"#,
        r#"{"property": "tensile_strength", "direction": "XY", "unit": "MPa", "average": 30.0, "plus_minus": 0.4}"#,
        1,
    );
    assert_ne!(mixed, cospla);
    let mixed = read(&mixed).unwrap();
    let Together::OtherAverages {
        editions,
        same_series: Some(series),
        ..
    } = &mixed["polymaker-polylite-cospla/bars-of-b"]
    else {
        panic!("{:?}", mixed["polymaker-polylite-cospla/bars-of-b"]);
    };
    assert_eq!(editions, &["polymaker-polylite-cospla/v5.3-of-b"]);
    assert!(
        series
            .larger
            .iter()
            .any(|l| l.edition.contains("V5.5") && l.result.plus_minus == Some(0.9)),
        "{:?}",
        series.larger
    );
    assert!(series.differ.is_empty(), "{:?}", series.differ);
}

/// Every edition was compared. Those of Polymaker have the same averages, and only the sheets of its PC leave the
/// treatment open. The older sheets of Overture have others
#[test]
fn every_edition_is_of_one_series_or_named_as_another() {
    let mut open = Vec::new();
    let mut settled = BTreeSet::new();
    let mut others = BTreeSet::new();
    for file in supplement().sources() {
        let bars = file.catalog_bars.iter();
        for (id, product) in bars.flat_map(|b| b.products.iter().map(|p| (&b.id, p))) {
            match supplement().together(id) {
                Some(Together::OneSeries { treated, .. }) => match treated {
                    Known::Is(Treated::No) => {
                        settled.insert(product.as_str());
                    }
                    _ => open.push(product.as_str()),
                },
                Some(Together::OtherAverages { .. }) => {
                    others.insert(product.as_str());
                }
                Some(Together::OtherTests { why }) => panic!("{id}: {why}"),
                None => {}
            }
        }
    }
    assert_eq!(open, ["polylite/PC/pc"]);
    let expected = [
        "polylite/PETG/petg",
        "polylite/PLA/cospla_version_a",
        "polylite/PLA/cospla_version_b",
        "polylite/PLA/pla",
        "polylite/PLA/pla_cf",
        "polylite/PLA/pla_pro",
        "polysonic/PLA/pla",
        "polysonic/PLA/pla_pro",
    ];
    assert_eq!(settled, expected.into());
    let expected = [
        "overture/PETG/petg",
        "overture/PETG/petg_refill",
        "overture/PLA/matte_pla",
        "overture/PLA/pla",
        "overture/PLA/pla_refill",
        "overture/PLA/professional",
        "overture/PLA/super",
    ];
    assert_eq!(others, expected.into());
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
    let unclear = |r: &feruscad_filaments::Record| {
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
