//! What has to pass before `bloodcad ready` writes a file, and what it says when nobody looked

#[path = "shared/folder.rs"]
mod folder;

use std::process::Command;

use folder::{Folder, assert_has};
use serde_json::Value;

/// A plate with a name of its own, so that it is no starter
const PLATE: &str = r#"//! A plate

/// Along x
input width: Length = 40mm in 20mm..=60mm

fn build() -> Result<Design> {
    ensure(width < 55mm, "a plate of 55 mm does not fit its drawer")?
    let plate = box(width, depth: 20mm, height: 4mm, center: (0mm, 0mm, 2mm))?
    design(parts: [part("plate", plate)?])
}
"#;

/// A post with a wide top, whose sides hang in the air
const TABLE: &str = r#"//! A table

fn build() -> Result<Design> {
    let post = box(width: 20mm, depth: 20mm, height: 25mm, center: (0mm, 0mm, 12.5mm))?
    let top = box(width: 80mm, depth: 30mm, height: 6mm, center: (0mm, 0mm, 27.5mm))?
    design(parts: [part("table", post.join(top)?)?])
}
"#;

/// Runs the command where no other program can be found
fn alone(folder: &Folder, arguments: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_bloodcad"))
        .args(arguments)
        .current_dir(&folder.0)
        .env("PATH", "")
        .output()
        .expect("the command runs");
    assert!(output.stderr.is_empty(), "{output:?}");
    let text = String::from_utf8(output.stdout).expect("text");
    (output.status.code().expect("an exit code"), text)
}

fn alone_json(folder: &Folder, arguments: &[&str]) -> (i32, Value) {
    let (exit, text) = alone(folder, &[arguments, &["--json"]].concat());
    (exit, serde_json::from_str(&text).expect("one JSON object"))
}

#[test]
fn without_docker_nothing_is_ready_and_nothing_is_written() {
    let folder = Folder::new("ready-alone", &[("plate.bcad", PLATE)]);
    let (exit, text) = alone(&folder, &["ready", "plate.bcad", "--no-ends"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "ok   the files of the parts, as another program reads them\n",
            "FAIL slicing was not done: OrcaSlicer runs in Docker, which is not here.",
            "NOT READY: see each FAIL above, ",
        ],
    );
    assert!(!text.contains("wrote "), "{text}");
    assert!(!folder.0.join("out/plate/plate.3mf").exists());

    let (exit, answer) = alone_json(&folder, &["ready", "plate.bcad", "--no-ends"]);
    assert_eq!(exit, 2);
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["export"], Value::Null);
    let ready = &answer["ready"];
    assert_eq!(ready["verdict"], "not_ready");
    assert_eq!(ready["slicer"]["state"], "not_done");
    assert_eq!(ready["slicer"]["plates"], Value::Array(Vec::new()));
}

#[test]
fn a_caller_who_leaves_the_slicer_out_gets_files_and_no_yes() {
    let folder = Folder::new("ready-unsliced", &[("plate.bcad", PLATE)]);
    let (exit, text) = alone(
        &folder,
        &["ready", "plate.bcad", "--no-slicer", "--builds", "0"],
    );
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "the model refuses it with width=60mm",
            "note OrcaSlicer was left out, so nobody knows whether it slices this\n",
            "NOT OPENED IN ORCASLICER, all else passed. To look at it, open out/plate/plate.3mf there, ",
        ],
    );
    assert!(!text.contains("READY"), "{text}");
    assert!(folder.0.join("out/plate/plate.3mf").is_file());
    let (exit, answer) = alone_json(&folder, &["ready", "plate.bcad", "--no-slicer"]);
    assert_eq!(exit, 0);
    assert_eq!(answer["ready"]["verdict"], "not_sliced");
    assert_eq!(answer["ready"]["slicer"]["state"], "left_out");
    assert!(answer["ends"].is_object());
}

#[test]
fn a_model_that_does_not_hold_is_told_before_any_slicer_is_looked_for() {
    let folder = Folder::new("ready-refused", &[("plate.bcad", PLATE)]);
    let (exit, text) = alone(&folder, &["ready", "plate.bcad", "width=58mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "does not fit its drawer",
            "NOT READY: refused by the model itself",
        ],
    );
    assert!(!text.contains("Docker"), "{text}");
    let (exit, answer) = alone_json(&folder, &["ready", "plate.bcad", "width=58mm"]);
    assert_eq!(exit, 1);
    assert_eq!(answer["ready"], Value::Null);
}

#[test]
fn an_end_that_fails_keeps_all_files_back() {
    let broken = PLATE.replace("ensure(width < 55mm", "let _hole = box(width: 55mm - width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?\n    ensure(width < 99mm");
    let folder = Folder::new("ready-ends", &[("plate.bcad", &broken)]);
    let (exit, text) = alone(&folder, &["ready", "plate.bcad", "--no-slicer"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["width=60mm", "NOT READY: refused: "]);
    assert!(!folder.0.join("out/plate/plate.3mf").exists());
}

#[test]
fn a_fault_of_the_model_counts_more_than_a_slicer_that_is_not_there() {
    let broken = PLATE.replace("ensure(width < 55mm", "let _hole = box(width: 55mm - width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?\n    ensure(width < 99mm");
    let folder = Folder::new("ready-both", &[("plate.bcad", &broken)]);
    let (exit, text) = alone(&folder, &["ready", "plate.bcad"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &["FAIL slicing was not done: ", "NOT READY: refused: "],
    );
}

#[test]
fn a_folder_that_does_not_take_the_files_is_no_fault_of_the_model() {
    let folder = Folder::new("ready-taken", &[("plate.bcad", PLATE), ("taken", "")]);
    for command in [
        &["export", "plate.bcad", "--out", "taken"][..],
        &["ready", "plate.bcad", "--out", "taken", "--no-slicer"],
    ] {
        let (exit, text) = alone(&folder, command);
        assert_eq!(exit, 2, "{text}");
        assert_has(&text, &["taken", "error["]);
    }
}

#[test]
fn ends_that_were_left_out_are_told() {
    let folder = Folder::new("ready-no-ends", &[("plate.bcad", PLATE)]);
    let (exit, text) = alone(
        &folder,
        &["ready", "plate.bcad", "--no-ends", "--no-slicer"],
    );
    assert_eq!(exit, 0, "{text}");
    let note = "note the ends of the ranges were left out. Before others change the sizes: bloodcad check plate.bcad --ends\n";
    assert_has(&text, &[note]);
}

#[test]
fn a_variant_that_fails_at_its_ends_is_named_beside_one_that_fails_to_build() {
    let model = r#"//! A plate with modes

/// Along x
input width: Length = 40mm in 20mm..=60mm
/// Which kind
input mode: Text = "good" in 3..=4

fn build() -> Result<Design> {
    let _check = if mode == "bad" {
        box(width: 30mm - width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
    } else if mode == "end" {
        box(width: 55mm - width, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
    } else {
        box(width: 1mm, depth: 1mm, height: 1mm, center: (0mm, 0mm, 0mm))?
    }
    let plate = box(width, depth: 20mm, height: 4mm, center: (0mm, 0mm, 2mm))?
    design(parts: [part("plate", plate)?])
}
"#;
    let variants = r#"{"variants": {"good": {"mode": "good"}, "end": {"mode": "end"}, "bad": {"mode": "bad"}}}"#;
    let folder = Folder::new(
        "ready-variants",
        &[("plate.bcad", model), ("v.json", variants)],
    );
    let (exit, text) = alone(
        &folder,
        &["ready", "plate.bcad", "--file", "v.json", "--no-slicer"],
    );
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "held back: the files of all variants go out together, and end, bad is not ready",
            "NOT READY: refused: 1 of 4 ends failed",
            "refused: 0 of 3 variants are ready. Look at end, bad\n",
        ],
    );
    assert!(!folder.0.join("out").exists());
}

#[test]
fn warnings_at_the_ends_are_counted_on_the_last_line_of_ready() {
    let model = r#"//! A base with a rib

/// Across the rib
input rib: Length = 2mm in 0.2mm..=4mm

fn build() -> Result<Design> {
    let base = box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let top = box(width: 16mm, depth: rib, height: 5mm, center: (0mm, 0mm, 11.5mm))?
    design(parts: [part("part", base.join(top)?)?])
}
"#;
    let variants = r#"{"variants": {"thick": {"rib": "2mm"}, "thin": {"rib": "0.3mm"}}}"#;
    let folder = Folder::new(
        "ready-end-warnings",
        &[("rib.bcad", model), ("v.json", variants)],
    );
    let (exit, text) = alone(&folder, &["ready", "rib.bcad", "--no-slicer"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "warns body-width:part at 1 of 3 sizes, first with rib=0.2mm",
            "NOT OPENED IN ORCASLICER, all else passed. To look at it, open out/rib/rib.3mf there, with 1 warning, ",
        ],
    );

    let (exit, text) = alone(
        &folder,
        &["ready", "rib.bcad", "--file", "v.json", "--no-slicer"],
    );
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "open out/rib/thick/rib.3mf there, with 1 warning, ",
            "open out/rib/thin/rib.3mf there, with 1 warning, ",
            "\nok: all 2 variants, with 2 warnings\n",
        ],
    );
}

#[test]
fn a_number_of_walls_that_nobody_prints_is_refused() {
    let folder = Folder::new("ready-walls", &[("plate.bcad", PLATE)]);
    for walls in [
        &["--walls", "0"][..],
        &["--walls", "51"],
        &["--walls", "x"],
        &["--walls", "3", "--no-slicer"],
    ] {
        let output = folder.run(&[&["ready", "plate.bcad"], walls].concat());
        assert_eq!(output.status.code(), Some(2), "{walls:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
    }
}

#[test]
#[ignore = "needs Docker, and downloads OrcaSlicer the first time"]
fn orca_slicer_judges_the_files_that_are_written() {
    let settled = TABLE.replace(
        "part(\"table\", post.join(top)?)",
        "part(\"table\", post.join(top)?, supports: .Everywhere)",
    );
    let off = settled.replace(".Everywhere", ".Off");
    let folder = Folder::new(
        "ready-orca",
        &[
            ("plate.bcad", PLATE),
            ("table.bcad", TABLE),
            ("settled.bcad", &settled),
            ("off.bcad", &off),
        ],
    );
    let (exit, text) = folder.told(&["ready", "plate.bcad", "--walls", "3"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "ok   OrcaSlicer opens and slices it, with every part whole and in its place\n",
            " g of PLA in 20 layers, ",
            "with 3 walls and 15% infill\n",
            "READY: open out/plate/plate.3mf in OrcaSlicer, ",
        ],
    );
    let (_, answer) = {
        let (exit, text) = folder.told(&["ready", "plate.bcad", "--no-ends", "--json"]);
        let answer: Value = serde_json::from_str(&text).expect("one JSON object");
        (exit, answer)
    };
    let slicer = &answer["ready"]["slicer"];
    assert_eq!(slicer["state"], "done");
    let grams = slicer["plates"][0]["grams"].as_f64().expect("a number");
    // 3.2 cm3 weigh 4 g when they are full
    assert!((1.0..4.5).contains(&grams), "{grams}");

    let (exit, text) = folder.told(&["ready", "table.bcad"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &["FAIL table would print in the air", "supports: .Everywhere"],
    );
    assert!(!folder.0.join("out/table/table.3mf").exists());
    // without a limit for what hangs over, this only repeats what the slicer does anyway
    let (exit, text) = folder.told(&["ready", "off.bcad"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["FAIL table would print in the air"]);
    let (exit, text) = folder.told(&["ready", "settled.bcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["of supports\n", "READY: "]);

    // nobody made a part of the starter yet
    let (_, _) = folder.told(&["new", "clip"]);
    let (exit, text) = folder.told(&["ready", "clip.bcad", "--no-ends"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["ALL CHECKS PASSED for a trial"]);
}
