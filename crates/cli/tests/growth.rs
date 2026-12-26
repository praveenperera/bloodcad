//! What the command says about the size of a design and about how much it grew

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::Value;

const SHELF: &str = r#"//! A plate on pins

/// Along x
input width: Length = 52mm in 20mm..=200mm
/// Along y
input depth: Length = 84mm in 20mm..=200mm
/// Pins beside it
input pins: Int = 1 in 0..=8

fn build() -> Result<Design> {
    let petg = filament(1, "White PETG", color: rgb(255, 255, 255))?
    let plate = rectangle(width, height: depth)?.with_holes([
        rectangle(width: 4mm, height: 4mm, at: (-6mm, 0mm))?,
        rectangle(width: 4mm, height: 4mm, at: (6mm, 0mm))?,
    ])?
    let plate = part("wall-plate", plate.extrude(10mm)?, filament: petg)?
    let pins = for i in 0..pins {
        part("pin-{i}", box(width: 10mm, depth: 10mm, height: 10mm, center: (150mm + 20mm * i, 0mm, 5mm))?)?
    }
    design(parts: [[plate], pins].flat())
}
"#;

fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

/// Every place where a text speaks of a mass
fn masses(text: &str) -> Vec<&str> {
    text.match_indices("mass")
        .map(|(at, _)| &text[text.floor_char_boundary(at.saturating_sub(13))..at])
        .collect()
}

#[test]
fn a_check_tells_the_rough_mass_and_never_that_of_a_print() {
    let folder = Folder::new("mass", &[("shelf.fcad", SHELF)]);
    let (code, text) = folder.told(&["check", "shelf.fcad"]);
    assert_eq!(code, 0, "{text}");
    assert_has(
        &text,
        &[
            "volume 43360mm3, rough solid mass 55.1g\n",
            "volume 1000mm3, rough solid mass 1.2g\n",
            "all parts: solid volume 44.4cm3, rough solid mass 56.3g (100% solid, PETG 1.27g/cm3 and PLA 1.24g/cm3, PLA assumed where nobody chose a filament). It is no sliced print mass, which depends on walls, infill and supports\n",
        ],
    );
    for before in masses(&text) {
        let is_honest = before.ends_with("rough solid ") || before.ends_with("sliced print ");
        assert!(is_honest, "{before:?} in\n{text}");
    }

    let made = json(&folder.told(&["check", "shelf.fcad", "--json"]).1);
    let solid = &made["solid"];
    assert_eq!(solid["volume_mm3"], 44360);
    assert_eq!(solid["rough_solid_mass_g"], 56.3072);
    assert_eq!(solid["is_assumed"], true);
    assert_eq!(solid["plastics"][0]["name"], "PETG");
    let meaning = solid["meaning"].as_str().expect("a text");
    assert!(meaning.contains("no sliced print mass"), "{meaning}");
    assert_eq!(made["parts"][1]["rough_solid_mass_g"], 1.24);

    // without a design there is nothing to weigh
    let refused = json(
        &folder
            .told(&["check", "shelf.fcad", "width=1mm", "--json"])
            .1,
    );
    assert_eq!(refused["solid"], Value::Null);
}

#[test]
fn an_export_into_the_same_folder_tells_what_changed() {
    let folder = Folder::new("growth", &[("shelf.fcad", SHELF)]);
    let export = |sizes: &[&str]| {
        let (code, text) =
            folder.told(&[&["export", "shelf.fcad", "--out", "made"], sizes].concat());
        assert_eq!(code, 0, "{text}");
        text
    };
    let first = export(&[]);
    assert_has(&first, &["rough solid mass"]);
    assert!(!first.contains("the last export"), "{first}");
    let report = || fs::read(folder.0.join("made/report.json")).expect("a report");
    let before = report();
    assert_has(
        &export(&[]),
        &["no change since the last export. It is the same design\n"],
    );
    assert_eq!(report(), before);

    let grown = export(&["width=78mm", "depth=108mm", "pins=3"]);
    assert_has(
        &grown,
        &[
            "changes since the last export:\n  parts: 2 -> 4 (+2)\n  volume: 44.4 -> 86.9cm3 (+96%)\n",
            "  rough solid mass: 56.3 -> 110g. That is 100% solid, and no sliced print mass\n",
            "  wall-plate: 52 x 84 x 10 -> 78 x 108 x 10mm (+93% footprint area)\n",
            "  added: pin-1, pin-2\n",
        ],
    );

    let shrunk = json(&export(&["pins=0", "--json"]));
    let delta = &shrunk["export"]["delta"];
    assert_eq!(delta["parts"], serde_json::json!({"before": 4, "after": 1}));
    assert_eq!(
        delta["removed"],
        serde_json::json!(["pin-0", "pin-1", "pin-2"])
    );
    let plate = &delta["resized"][0];
    assert_eq!(plate["size_mm"]["after"], serde_json::json!([52, 84, 10]));
    let by = plate["footprint_percent"].as_f64().expect("a number");
    assert!((by + 48.148).abs() < 0.01, "{by}");
    assert!(
        delta["text"]
            .as_str()
            .is_some_and(|own| own.contains("(-3)"))
    );
}

#[test]
fn a_first_export_and_one_beside_a_lost_report_have_no_delta() {
    let folder = Folder::new("lost", &[("shelf.fcad", SHELF)]);
    let export = || {
        let (code, text) = folder.told(&["export", "shelf.fcad", "--out", "made", "--json"]);
        assert_eq!(code, 0, "{text}");
        json(&text)["export"].clone()
    };
    assert_eq!(export()["delta"], Value::Null);
    let report = folder.0.join("made/report.json");
    fs::remove_file(&report).expect("the report goes");
    let again = export();
    assert_eq!(again["delta"], Value::Null);
    assert_eq!(again["notes"], serde_json::json!([]));
    assert!(report.is_file());
    assert_eq!(export()["delta"]["is_same_design"], true);
}
