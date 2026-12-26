//! The plate that measures a printer, from the command to its files

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const PLATE: &str = include_str!("../../../models/calibration.fcad");

const PRINTER: &str = r#"{
  "format": "kit-printer", "version": 1, "name": "mine",
  "bed_mm": { "width": 120, "depth": 120, "height": 100 },
  "first_layer": { "height_mm": 0.3 }
}"#;

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

#[test]
fn the_plate_has_the_files_and_the_answer_of_an_export() {
    let folder = Folder::new("calibrate", &[("calibration.fcad", PLATE)]);
    let (exit, text) = folder.told(&["calibrate", "rod=4.98mm"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "printer with defaults, as this plate is there to measure it\n",
            "part gauge: size (88mm, 66mm, 5mm)",
            "part foot-30: ",
            "wrote out/calibration/calibration.3mf",
            "The numbers go into printer.json beside your models\n",
        ],
    );

    // the last line sends the reader to a page that is there
    let page = "printers.md#print-the-calibration-plate";
    assert_has(&text, &[page]);
    let (exit, text) = folder.told(&["guide", page]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["| `hole_allowance_mm` |"]);

    let ours = parsed(&folder.told(&["calibrate", "rod=4.98mm", "--json"]).1);
    let export = ["export", "calibration.fcad", "rod=4.98mm", "--json"];
    let (exit, text) = folder.told(&[&export[..], &["--out", "other"]].concat());
    assert_eq!(exit, 0, "{text}");
    let theirs = parsed(&text);
    assert_eq!(ours["report"], theirs["report"]);
    let fields = |own: &Value| {
        let own = own.as_object().expect("an object");
        own.keys().cloned().collect::<Vec<String>>()
    };
    assert_eq!(fields(&ours), fields(&theirs));
    for file in [
        "calibration.3mf",
        "parts/gauge.stl",
        "parts/key.stl",
        "parts/foot-0.stl",
        "parts/foot-30.stl",
        "report.json",
    ] {
        let read = |out: &str| fs::read(folder.0.join(out).join(file)).expect("a file");
        assert!(read("out/calibration") == read("other"), "{file}");
    }
}

/// A profile that is there already says what somebody found out before, so it does not go into a new measurement
#[test]
fn only_a_printer_that_the_caller_names_counts() {
    // broken, so any look at it would be refused
    let folder = Folder::new("calibrate-printer", &[("printer.json", "{")]);
    let digest = |more: &[&str]| {
        let (exit, text) = folder.told(&[&["calibrate", "--json"], more].concat());
        assert_eq!(exit, 0, "{text}");
        let told = parsed(&text);
        (told["printer"].clone(), told["report"]["digest"].clone())
    };
    let (printer, usual) = digest(&[]);
    let none = json!({"chosen": "none", "left_mm": 0, "right_mm": 0, "front_mm": 0, "back_mm": 0});
    assert_eq!(
        printer,
        json!({"chosen": "defaults", "file": null, "name": null, "bed_margin": none})
    );
    fs::write(folder.0.join("mine.json"), PRINTER).expect("a file");
    let (printer, mine) = digest(&["--printer", "mine.json", "--anew"]);
    assert_eq!(
        printer,
        json!({"chosen": "by_caller", "file": "mine.json", "name": "mine", "bed_margin": none})
    );
    // the feet have a step as high as the first layer
    assert_ne!(mine, usual);

    let (exit, text) = folder.told(&["calibrate", "--printer", "printer.json"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["error[bad_printer_profile]: printer.json"]);
}

#[test]
fn a_plate_that_cannot_be_made_leaves_no_files_and_does_not_ask_to_print_them() {
    let folder = Folder::new("calibrate-refused", &[]);
    for (words, exit, message) in [
        (&["rod=9mm"][..], 1, "error[size_out_of_range]: rod=9mm"),
        (&["rod=4.98"], 1, "hint: write rod=4.98mm"),
        (&["pin=5mm"], 1, "error[unknown_size]"),
        (&["rod=8mm", "--printer", "tiny.json"], 1, "fails bed:gauge"),
    ] {
        let tiny = PRINTER.replace("120", "60");
        fs::write(folder.0.join("tiny.json"), tiny).expect("a file");
        let (told, text) = folder.told(&[&["calibrate"], words].concat());
        assert_eq!(told, exit, "{words:?}: {text}");
        assert_has(&text, &[message]);
        assert!(!text.contains("Print calibration.3mf"), "{text}");
        assert!(!folder.0.join("out").exists(), "{words:?}");
    }
}
