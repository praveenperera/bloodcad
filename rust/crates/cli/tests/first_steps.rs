//! What somebody runs first: a folder for a printer, and a finished example

#[path = "shared/folder.rs"]
mod folder;

use std::fs;
use std::path::Path;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const PRESETS: [&str; 10] = [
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

/// What the report says of a profile with only a bed and a first layer
const UNMEASURED: [&str; 6] = [
    "fits_mm.press",
    "fits_mm.snug",
    "fits_mm.sliding",
    "fits_mm.loose",
    "hole_allowance_mm",
    "first_layer.relief_mm",
];

fn parsed(text: &str) -> Value {
    assert_eq!(text.lines().count(), 1, "{text}");
    serde_json::from_str(text).expect("one JSON object")
}

fn text_of(path: &Path) -> String {
    fs::read_to_string(path).expect("a file")
}

#[test]
fn a_folder_gets_a_profile_and_a_model_that_holds_with_it() {
    let folder = Folder::new("init", &[]);
    fs::create_dir(folder.0.join("draft.fcad")).expect("a folder");
    let (exit, text) = folder.told(&["init", "--printer", "bambu-p1s"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "wrote printer.json: Bambu Lab P1S, 0.4 mm nozzle, bed 256mm x 256mm x 256mm\n",
            "wrote starter.fcad, a box with a lid\n",
            "nobody has measured them on your printer: fits_mm.press, ",
            "  feruscad calibrate --printer printer.json\n",
            "  feruscad check starter.fcad\n",
        ],
    );
    // the report still says what nobody has measured, and no more than that
    let (exit, text) = folder.told(&["check", "starter.fcad", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["printer"]["chosen"]),
        (0, &json!("beside_model"))
    );
    let note = format!("so they are defaults: {}", UNMEASURED.join(", "));
    assert!(
        told["report"]["notes"][0]["text"]
            .as_str()
            .expect("a note")
            .ends_with(&note)
    );
}

#[test]
fn what_is_in_a_folder_stays() {
    let mine = r#"{"format": "kit-printer", "version": 1, "name": "mine"}"#;
    let folder = Folder::new(
        "init-kept",
        &[("clip.fcad", "mine"), ("printer.json", mine)],
    );
    fs::create_dir(folder.0.join("archive.fcad")).expect("a folder");
    let told = |arguments: &[&str]| {
        let (exit, text) = folder.told(&[&["init", "--json"], arguments].concat());
        assert_eq!(exit, 0, "{text}");
        parsed(&text)
    };
    let own = told(&["--printer", "ender-3"]);
    assert_eq!(own["printer"]["state"], "kept");
    // the profile is another one than the caller asked for, and the answer says so
    assert_eq!(
        (&own["printer"]["preset"], &own["printer"]["name"]),
        (&json!(null), &json!("mine"))
    );
    assert_eq!(own["model"], json!({"file": "clip.fcad", "state": "kept"}));
    assert_eq!(text_of(&folder.0.join("printer.json")), mine);
    assert_eq!(text_of(&folder.0.join("clip.fcad")), "mine");
    assert!(!folder.0.join("starter.fcad").exists());
    let (_, text) = folder.told(&["init", "--printer", "ender-3"]);
    assert_has(
        &text,
        &["it stays as it is: mine", "it is not that of ender-3"],
    );

    // one that nobody has changed makes room for another
    let state = |arguments: &[&str]| {
        let own = told(&[&["deep/new"], arguments].concat());
        assert_eq!(own["model"], json!({"file": null, "state": "left_out"}));
        let printer = &own["printer"];
        (printer["state"].clone(), printer["bed_mm"]["width"].clone())
    };
    let only = "--printer-only";
    assert_eq!(state(&[only]), (json!("written"), json!(256)));
    assert_eq!(
        state(&[only, "--printer", "prusa-mini"]),
        (json!("replaced"), json!(180))
    );
    assert_eq!(
        state(&[only, "--printer", "prusa-mini"]),
        (json!("kept"), json!(180))
    );
    assert_eq!(
        state(&[only, "--printer", "ender-3"]),
        (json!("replaced"), json!(220))
    );
    assert_eq!(state(&[only]), (json!("kept"), json!(220)));

    // a broken one is nothing to go on with
    fs::write(folder.0.join("deep/new/printer.json"), "{").expect("a file");
    let (exit, text) = folder.told(&["init", "deep/new"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["deep/new/printer.json", "it stays as it is"]);
    assert!(!folder.0.join("deep/new/starter.fcad").exists());
}

#[test]
fn every_printer_of_the_list_can_be_taken_and_no_other() {
    let folder = Folder::new("init-list", &[]);
    let (exit, text) = folder.told(&["init", "--list", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["ok"], &told["problems"]),
        (0, &json!(true), &json!([]))
    );
    let all = told["presets"].as_array().expect("a list");
    let ids: Vec<&str> = all
        .iter()
        .filter_map(|own| own["preset"].as_str())
        .collect();
    assert_eq!(ids, PRESETS);
    let (exit, text) = folder.told(&["init", "--list"]);
    assert_eq!(exit, 0);
    assert_has(&text, &PRESETS);
    assert_eq!(fs::read_dir(&folder.0).expect("a folder").count(), 0);

    for own in all {
        let id = own["preset"].as_str().expect("a name");
        let (exit, text) = folder.told(&["init", id, "--printer", id, "--printer-only", "--json"]);
        let told = parsed(&text);
        assert_eq!(
            (exit, &told["printer"]["bed_mm"]),
            (0, &own["bed_mm"]),
            "{text}"
        );
        assert_eq!(told["printer"]["unmeasured"], json!(UNMEASURED), "{id}");
    }

    for wrong in ["bambu-p1p", "bambu-p1"] {
        let (exit, text) = folder.told(&["init", "new", "--printer", wrong]);
        assert_eq!(exit, 2);
        assert_has(
            &text,
            &["error[bad_command]", "write --printer bambu-p1s. "],
        );
        assert_has(&text, &PRESETS);
    }
    let (exit, text) = folder.told(&["init", "new", "--printer", "toaster", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["problems"][0]["code"]),
        (2, &json!("bad_command"))
    );
    assert!(!folder.0.join("new").exists());
}

#[test]
fn a_demo_leaves_all_files_of_an_export_and_runs_again() {
    let folder = Folder::new("demo", &[]);
    for _ in 0..2 {
        let (exit, text) = folder.told(&["demo", "--to", "try/it", "--no-open", "--json"]);
        let told = parsed(&text);
        assert_eq!(
            (exit, &told["ok"], &told["opened"]),
            (0, &json!(true), &json!(false)),
            "{text}"
        );
        assert_eq!(told["counts"]["warnings"], 0, "{text}");
        let files = told["files"].as_array().expect("files").iter();
        let files = files.chain([&told["model"], &told["viewer"], &told["step"]]);
        let files: Vec<&str> = files.filter_map(Value::as_str).collect();
        for ending in [
            ".fcad",
            ".stl",
            ".3mf",
            ".step",
            "viewer.html",
            "overview.png",
        ] {
            assert!(
                files.iter().any(|own| own.ends_with(ending)),
                "{ending}: {text}"
            );
        }
        for file in files {
            assert!(folder.0.join(file).is_file(), "{file}");
        }
    }
    let model = "try/it/tube-clamp.fcad";
    let (exit, text) = folder.told(&["demo", "--to", "try/it"]);
    assert_eq!(exit, 0, "{text}");
    // the output of a test is no terminal, so nothing opens
    assert_has(
        &text,
        &[
            "checks hold.",
            "\nviewer try/it/out/tube-clamp/viewer.html\n",
            model,
        ],
    );
    let (exit, text) = folder.told(&["check", model, "tube=32mm"]);
    assert_eq!(exit, 0, "{text}");

    fs::write(folder.0.join(model), "mine").expect("a file");
    let (exit, text) = folder.told(&["demo", "--to", "try/it"]);
    assert_eq!(exit, 2);
    assert_has(
        &text,
        &["error[unwritable_file]", "take another folder with --to"],
    );
    assert_eq!(text_of(&folder.0.join(model)), "mine");
}

#[test]
fn a_demo_for_a_bed_that_is_too_small_says_what_a_check_says() {
    let bed = r#"{"width": 40, "depth": 40, "height": 40}"#;
    let printer = format!(r#"{{"format": "kit-printer", "version": 1, "bed_mm": {bed}}}"#);
    let folder = Folder::new("demo-small", &[("printer.json", &printer)]);
    let (exit, text) = folder.told(&["demo", "--to", ".", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["ok"], &told["export"]),
        (1, &json!(false), &json!(null))
    );
    assert!(
        told["report"]["counts"]["open"].as_u64() > Some(0),
        "{text}"
    );
    assert!(!folder.0.join("tube-clamp.step").exists());
}
