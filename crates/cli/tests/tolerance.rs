//! Tolerance stacks from a model to the words, the JSON and the files of a report

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::Value;

/// Two cubes above each other with a gap of 0.3 mm, each off by 0.2 mm or with a layer of the printer
const LID: &str = r#"//! A lid above a tray

/// How far the lid is off
input off: Length = 0.05mm in 0mm..=1mm
/// How far the lid is above the tray
input gap: Length = 0.3mm in 0mm..=1mm

fn build() -> Result<Design> {
    let tray = part("tray", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?
    let lid = part("lid", box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 15mm + gap))?)?
    let stack = clearance_stack("lid-gap", tray, lid, .AtLeast(0.1mm), tolerances: [
        part_tolerance("lid-size", lid, off),
        part_tolerance("tray-layers", tray, printer_tolerance(.Layers)),
    ])?
    design(parts: [tray, lid], requirements: [tolerance_stack(stack)])
}
"#;

/// A peg in a round hole. Each shift alone leaves 0.2 mm, and the two of a corner leave 0.076 mm
const PEG: &str = r#"//! A peg in a hole

/// The gap that has to stay
input least: Length = 0.02mm in 0mm..=1mm

fn build() -> Result<Design> {
    let hole = cylinder(radius: 5.5mm, height: 20mm, at: (0mm, 0mm, 0mm))?
    let plate = box(width: 30mm, depth: 30mm, height: 10mm, center: (0mm, 0mm, 5mm))?.cut(hole)?
    let peg = cylinder(radius: 5mm, height: 20mm, at: (0mm, 0mm, 0mm))?
    let plate = part("plate", plate)?
    let peg = part("peg", peg)?
    let stack = clearance_stack("peg-gap", plate, peg, .AtLeast(least), tolerances: [
        part_tolerance("peg-x", peg, .Shifted(along: X, plus: 0.3mm, minus: 0.3mm)),
        part_tolerance("peg-y", peg, .Shifted(along: Y, plus: 0.3mm, minus: 0.3mm)),
    ], samples: 20, seed: 7)?
    design(parts: [plate, peg], requirements: [tolerance_stack(stack)])
}
"#;

/// The exit code, the text and the answer in the JSON of a check
fn checked(folder: &Folder, words: &[&str]) -> (i32, String, Value) {
    let words = [&["check"], words].concat();
    let (exit, text) = folder.told(&words);
    let (same, json) = folder.told(&[&words[..], &["--json"]].concat());
    assert_eq!(exit, same);
    (exit, text, answer(&json))
}

fn answer(json: &str) -> Value {
    let json: Value = serde_json::from_str(json).expect("JSON");
    let answers = json["report"]["answers"].as_array().expect("answers");
    let mut own = answers
        .iter()
        .filter(|own| own.get("tolerance_stack").is_some());
    let found = own.next().expect("an answer about a stack").clone();
    assert!(own.next().is_none());
    found
}

#[test]
fn a_proven_stack_holds_and_says_so() {
    let folder = Folder::new("stack-proven", &[("lid.fcad", LID)]);
    let (exit, text, answer) = checked(&folder, &["lid.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "holds tolerance-stack:tray+lid/lid-gap: 0.15mm (should be at least 0.1mm) [PROVEN] the gap between tray and lid stays from 0.15 to 0.45 mm in every combination",
            "±0.1 mm of the printer (layers, a default that nobody measured)",
        ],
    );
    assert_eq!(answer["verdict"], "holds");
    assert_eq!(answer["evidence"], "proof");
    let stack = &answer["tolerance_stack"];
    assert_eq!(stack["evidence"], "proven");
    assert_eq!(stack["nominal_mm"], 0.3);
    assert_eq!(stack["worst_min_mm"], 0.15);
    assert_eq!(stack["worst_max_mm"], 0.45);
    assert_eq!(stack["samples"], Value::Null);
    assert_eq!(stack["witness"], Value::Null);
    let largest = &stack["contributors"][0];
    assert_eq!(largest["name"], "tray-layers");
    assert_eq!(largest["part"], "tray");
    assert_eq!(largest["origin"], "default");
    assert_eq!(largest["setting"], "first_layer.height_mm");
}

#[test]
fn a_stack_that_was_only_tried_never_holds() {
    let folder = Folder::new("stack-sampled", &[("peg.fcad", PEG)]);
    let (exit, text, answer) = checked(&folder, &["peg.fcad"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "not_clear tolerance-stack:plate+peg/peg-gap",
            "[SAMPLED] 4 corners and 20 random combinations gave",
        ],
    );
    assert!(!text.contains("[PROVEN]"), "{text}");
    assert_eq!(answer["verdict"], "not_clear");
    assert_eq!(answer["evidence"], "none");
    let stack = &answer["tolerance_stack"];
    assert_eq!(stack["evidence"], "sampled");
    assert_eq!(stack["samples"]["corners_checked"], 4);
    assert_eq!(stack["samples"]["random_samples"], 20);
    assert_eq!(stack["samples"]["unclear_samples"], 0);
    // the least that came up keeps the limit, and what is proven does not
    let least = |own: &Value| own.as_f64().expect("a number");
    assert!(least(&stack["samples"]["observed_min_mm"]) > 0.02);
    assert!(least(&stack["worst_min_mm"]) < 0.02);
    assert_eq!(stack["witness"], Value::Null);
}

#[test]
fn a_stack_that_breaks_names_its_combination_and_gets_no_files() {
    let folder = Folder::new("stack-fails", &[("lid.fcad", LID)]);
    let (exit, text, answer) = checked(&folder, &["lid.fcad", "off=0.2mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "fails tolerance-stack:tray+lid/lid-gap: 0mm",
            "it is 0 mm with lid-size = +0.2 mm, tray-layers = +0.1 mm",
        ],
    );
    assert_eq!(answer["evidence"], "sampled");
    let witness = &answer["tolerance_stack"]["witness"];
    assert_eq!(witness["length_mm"], 0.0);
    assert_eq!(witness["is_at_most"], false);
    assert_eq!(witness["values"][0]["name"], "lid-size");
    assert_eq!(witness["values"][0]["size_mm"], 0.2);
    assert_eq!(witness["values"][1]["size_mm"], 0.1);

    let (exit, text) = folder.told(&["export", "lid.fcad", "off=0.2mm", "--out", "made"]);
    assert_eq!(exit, 1, "{text}");
    assert!(!folder.0.join("made/report.json").exists());
}

#[test]
fn parts_that_touch_prove_nothing_about_a_gap() {
    let model = LID.replace(".AtLeast(0.1mm)", ".AtMost(1mm)");
    let folder = Folder::new("stack-touch", &[("lid.fcad", &model)]);
    let (exit, text, answer) = checked(&folder, &["lid.fcad", "gap=0mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["not_clear tolerance-stack", "[NOT PROVEN]"]);
    let stack = &answer["tolerance_stack"];
    assert_eq!(stack["evidence"], "not-proven");
    assert_eq!(stack["worst_min_mm"], Value::Null);
    assert!(stack["reason"].as_str().expect("words").contains("meet"));
}

#[test]
fn the_report_of_an_export_has_the_same_stack() {
    let folder = Folder::new("stack-export", &[("lid.fcad", LID)]);
    let export = ["export", "lid.fcad", "--out", "made"];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["[PROVEN] the gap between tray and lid"]);
    let (_, json) = folder.told(&[&export[..], &["--json"]].concat());
    let report = fs::read_to_string(folder.0.join("made/report.json")).expect("a report");
    let report: Value = serde_json::from_str(&report).expect("JSON");
    let answers = report["answers"].as_array().expect("answers");
    let own = answers.iter().find_map(|own| own.get("tolerance_stack"));
    assert_eq!(own, Some(&answer(&json)["tolerance_stack"]));
}

/// A measured profile is told apart from a default
#[test]
fn a_measured_printer_is_named_as_such() {
    let printer =
        r#"{ "format": "kit-printer", "version": 1, "first_layer": { "height_mm": 0.24 } }"#;
    let folder = Folder::new(
        "stack-printer",
        &[("lid.fcad", LID), ("printer.json", printer)],
    );
    let (_, text, answer) = checked(&folder, &["lid.fcad"]);
    assert_has(&text, &["±0.12 mm of the printer (layers, measured)"]);
    assert_eq!(
        answer["tolerance_stack"]["contributors"][0]["origin"],
        "measured"
    );
}
