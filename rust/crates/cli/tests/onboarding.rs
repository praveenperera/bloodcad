//! The first commands of somebody new: a folder with a profile and a model, and a part to look at

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const STARTER: &str = include_str!("../../../models/starter.fcad");
const CLAMP: &str = include_str!("../../../models/clamp.fcad");

/// The clearances, which no preset knows
const UNMEASURED: [&str; 6] = [
    "fits_mm.press",
    "fits_mm.snug",
    "fits_mm.sliding",
    "fits_mm.loose",
    "hole_allowance_mm",
    "first_layer.relief_mm",
];

fn answer(folder: &Folder, arguments: &[&str]) -> (i32, Value) {
    let (exit, text) = folder.told(&[arguments, &["--json"]].concat());
    assert_eq!(text.lines().count(), 1, "{text}");
    let answer: Value = serde_json::from_str(&text).expect("one JSON object");
    assert_eq!(answer["ok"], exit == 0, "{text}");
    (exit, answer)
}

fn text_of(folder: &Folder, file: &str) -> String {
    fs::read_to_string(folder.0.join(file)).expect("a file")
}

/// Makes a folder with one model in it
fn folder_with(folder: &Folder, name: &str, model: &str) {
    let own = folder.0.join(name);
    fs::create_dir(&own).expect("a folder");
    fs::write(own.join(model), STARTER).expect("a file");
}

#[test]
fn each_preset_makes_a_folder_whose_model_holds() {
    let folder = Folder::new("presets", &[]);
    let (exit, list) = answer(&folder, &["init", "--list"]);
    assert_eq!(exit, 0);
    assert_eq!(list["unmeasured"], json!(UNMEASURED));
    let presets = list["presets"].as_array().expect("a list");
    let names: Vec<&str> = presets
        .iter()
        .map(|own| own["preset"].as_str().expect("a name"))
        .collect();
    let known = [
        "bambu-a1",
        "bambu-a1-mini",
        "bambu-p1s",
        "bambu-x1c",
        "bambu-h2d",
        "prusa-mk4",
        "prusa-core-one",
        "prusa-mini",
        "voron-2.4",
        "ender-3",
    ];
    assert_eq!(names, known);
    let (_, text) = folder.told(&["init", "--list"]);
    assert_has(&text, &known);
    // the list alone writes nothing
    assert_eq!(fs::read_dir(&folder.0).expect("a folder").count(), 0);

    for preset in presets {
        let name = preset["preset"].as_str().expect("a name");
        let (exit, made) = answer(&folder, &["init", name, "--printer", name]);
        assert_eq!(exit, 0);
        assert_eq!(made["preset"], name);
        assert_eq!(made["printer"]["bed_mm"], preset["bed_mm"]);
        assert_eq!(made["printer"]["unmeasured"], json!(UNMEASURED));
        let model = made["model"].as_str().expect("a model");
        assert_eq!(model, format!("{name}/starter.fcad"));
        let (exit, checked) = answer(&folder, &["check", model]);
        assert_eq!(exit, 0, "{checked}");
        assert_eq!(checked["printer"]["chosen"], "beside_model");
        assert_eq!(checked["printer"]["name"], made["printer"]["name"]);
    }
}

#[test]
fn a_folder_without_a_printer_says_what_nobody_knows() {
    let folder = Folder::new("init", &[]);
    let (exit, text) = folder.told(&["init"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "wrote printer.json\nwrote starter.fcad\n",
            "`feruscad init --list` has the printers with a preset",
            "nobody has measured the clearances of this printer",
            "`feruscad calibrate --printer printer.json`",
            "next: feruscad check starter.fcad\n",
        ],
    );
    assert_eq!(text_of(&folder, "starter.fcad"), STARTER);
    let (exit, _) = folder.told(&["check", "starter.fcad"]);
    assert_eq!(exit, 0);
}

#[test]
fn files_that_are_there_stay_as_they_are() {
    let mine =
        r#"{"format": "kit-printer", "version": 1, "name": "mine", "hole_allowance_mm": 0.3}"#;
    let folder = Folder::new(
        "kept",
        &[("printer.json", mine), ("part.fcad", "// mine\n")],
    );
    let (exit, text) = folder.told(&["init", "--printer", "ender-3"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "kept printer.json, which was there already\n",
            "kept part.fcad, which was there already\n",
            "it does not have the preset ender-3",
            "nobody has measured bed_mm.width",
            "next: feruscad check part.fcad\n",
        ],
    );
    assert_eq!(text_of(&folder, "printer.json"), mine);
    assert_eq!(text_of(&folder, "part.fcad"), "// mine\n");
    assert!(!folder.0.join("starter.fcad").exists());

    // only a profile, in a folder that is not there yet
    let only = ["init", "a/b", "--printer", "bambu-p1s", "--printer-only"];
    let (_, made) = answer(&folder, &only);
    let written = json!([{"file": "a/b/printer.json", "state": "written"}]);
    assert_eq!(made["files"], written);
    assert_eq!(made["model"], Value::Null);
    let (_, again) = answer(&folder, &only);
    assert_eq!(again["files"][0]["state"], "kept");
    // it is the same one, so the only note is about the clearances
    assert_eq!(again["notes"].as_array().map(Vec::len), Some(1), "{again}");

    // a model with the older ending counts as one
    folder_with(&folder, "old", "part.bcad");
    let (_, made) = answer(&folder, &["init", "old"]);
    assert_eq!(made["model"], "old/part.bcad");
    assert!(!folder.0.join("old/starter.fcad").exists());

    // one that nobody can read is told, and stays too
    fs::write(folder.0.join("printer.json"), "{").expect("a file");
    let (exit, text) = folder.told(&["init"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["No model beside it can be built"]);
    assert_eq!(text_of(&folder, "printer.json"), "{");
}

#[test]
fn an_unknown_preset_names_those_that_there_are() {
    let folder = Folder::new("unknown", &[]);
    let (exit, text) = folder.told(&["init", "--printer", "bambu-ps1"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "error[bad_command]: there is no printer preset \"bambu-ps1\"",
            "write --printer bambu-p1s. ",
            "bambu-a1, bambu-a1-mini, bambu-p1s, bambu-x1c, bambu-h2d, prusa-mk4, prusa-core-one, prusa-mini, voron-2.4, ender-3",
        ],
    );
    let (exit, told) = answer(&folder, &["init", "--printer", "makerbot"]);
    assert_eq!(exit, 2);
    let hint = told["problems"][0]["hint"].as_str().expect("a hint");
    assert!(hint.starts_with("The presets are bambu-a1, "), "{hint}");
    assert_eq!(fs::read_dir(&folder.0).expect("a folder").count(), 0);

    let (exit, _) = answer(&folder, &["init", "--list", "--printer", "ender-3"]);
    assert_eq!(exit, 2);
    fs::write(folder.0.join("file"), "").expect("a file");
    let (exit, told) = answer(&folder, &["init", "file"]);
    assert_eq!(exit, 2);
    assert_eq!(told["problems"][0]["code"], "unwritable_file");
}

#[test]
fn a_demo_writes_a_part_with_its_files_and_its_viewer() {
    let folder = Folder::new("demo", &[]);
    let (exit, told) = answer(&folder, &["demo", "--no-open", "--to", "show"]);
    assert_eq!(exit, 0, "{told}");
    assert_eq!(told["file"], "show/clamp.fcad");
    assert_eq!(told["parts"], json!(["base", "cap"]));
    let counts = &told["counts"];
    assert!(counts["holds"].as_u64().is_some_and(|own| own > 20));
    assert_eq!([&counts["warnings"], &counts["open"]], [0, 0]);
    assert_eq!(told["opened"], false);
    assert_eq!(told["notes"], json!([]));
    assert_eq!(told["viewer"], "show/out/clamp/viewer.html");
    assert_eq!(text_of(&folder, "show/clamp.fcad"), CLAMP);
    let page = text_of(&folder, "show/out/clamp/viewer.html");
    assert!(page.starts_with("<!DOCTYPE html>"));
    let step = text_of(&folder, "show/clamp.step");
    assert!(step.starts_with("ISO-10303-21;"));
    let files: Vec<&str> = told["files"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for file in [
        "clamp.3mf",
        "parts/base.stl",
        "parts/cap.stl",
        "viewer.html",
    ] {
        let file = format!("show/out/clamp/{file}");
        assert!(files.contains(&file.as_str()), "{file}");
        assert!(folder.0.join(&file).is_file(), "{file}");
    }

    // once more is fine, and nobody opens a browser where there is no terminal
    let (exit, text) = folder.told(&["demo", "--to", "show"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "checks  24 hold, 0 warn, 0 fail\n",
            "viewer  show/out/clamp/viewer.html, to open in any browser\n",
            "feruscad export show/clamp.fcad pipe=32mm --out show/out/clamp\n",
        ],
    );
    let bigger = [
        "export",
        "show/clamp.fcad",
        "pipe=32mm",
        "--out",
        "show/out/clamp",
    ];
    let (exit, text) = folder.told(&bigger);
    assert_eq!(exit, 0, "{text}");

    // a model that somebody changed is theirs
    let mine = CLAMP.replace("25mm in", "20mm in");
    fs::write(folder.0.join("show/clamp.fcad"), &mine).expect("a file");
    let (exit, text) = folder.told(&["demo", "--to", "show"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["is another model, so it stays as it is"]);
    assert_eq!(text_of(&folder, "show/clamp.fcad"), mine);
}

#[test]
fn a_demo_without_a_folder_makes_a_new_one_each_time() {
    let folder = Folder::new("demos", &[]);
    let made: Vec<String> = (0..2)
        .map(|_| {
            let (exit, told) = answer(&folder, &["demo", "--no-open"]);
            assert_eq!(exit, 0, "{told}");
            told["file"].as_str().expect("a path").into()
        })
        .collect();
    assert_ne!(made[0], made[1]);
    for file in made {
        let own = std::path::Path::new(&file).parent().expect("its folder");
        let name = own.file_name().and_then(|own| own.to_str());
        assert!(name.is_some_and(|own| own.starts_with("feruscad-demo-")));
        fs::remove_dir_all(own).expect("the folder of the demo");
    }
    assert_eq!(fs::read_dir(&folder.0).expect("a folder").count(), 0);
}

#[test]
fn a_demo_for_a_small_printer_says_what_does_not_hold() {
    let small = r#"{"format": "kit-printer", "version": 1, "bed_mm": {"width": 60, "depth": 60, "height": 60}}"#;
    let folder = Folder::new("small-demo", &[("printer.json", small)]);
    let (exit, text) = folder.told(&["demo", "--to", "."]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["fails bed:base"]);
}
