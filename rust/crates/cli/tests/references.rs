//! The model of the page about reference parts, checked and exported by the command

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

/// The only model of the page
fn drive() -> &'static str {
    let page = include_str!("../../../docs/reference-parts.md");
    let (_, rest) = page.split_once("```fcad drive.fcad\n").expect("a model");
    rest.split_once("```").expect("its end").0
}

#[test]
fn a_model_with_bought_hardware_passes_and_exports() {
    let folder = Folder::new("references", &[("drive.fcad", drive())]);
    let (exit, _) = folder.told(&["fmt", "drive.fcad", "--check"]);
    assert_eq!(exit, 0);
    let (exit, text) = folder.told(&["check", "drive.fcad", "--ends"]);
    assert_eq!(exit, 0, "{text}");
    let (exit, text) = folder.told(&["check", "drive.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "part bracket: size (50mm, 40mm, 6mm)",
            "reference part motor: size (28mm, 28mm, 41mm)",
            "holds clearance:motor+bracket: 0mm",
            "holds overlap:bracket+motor",
        ],
    );
    for asked in [
        "overhang:motor",
        "body-width:motor",
        "bed:motor",
        "foot:motor",
        "warns ",
    ] {
        assert!(!text.contains(asked), "{asked}: {text}");
    }
    let (_, told) = folder.told(&["check", "drive.fcad", "--json"]);
    let told: Value = serde_json::from_str(&told).expect("JSON");
    let roles = [0, 1].map(|k| &told["parts"][k]["role"]);
    assert_eq!(roles, ["printed", "reference"]);

    let (exit, text) = folder.told(&["export", "drive.fcad", "--out", "made"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "wrote made/parts/bracket.stl",
            "wrote made/assembled/motor.stl",
        ],
    );
    assert!(!text.contains("parts/motor"), "{text}");
    let made = |name: &str| fs::read_to_string(folder.0.join("made").join(name)).expect(name);
    let list: Value = serde_json::from_str(&made("parts.json")).expect("JSON");
    assert_eq!(list["part_counts"], json!({"printed": 1, "reference": 1}));
    assert_eq!(list["parts"][1]["id"], "motor");
    assert_eq!(list["parts"][1]["role"], "reference");
    assert_eq!(list["plates"][0]["parts"], json!(["bracket"]));
    assert!(!made("part-order.json").contains("motor"));
    assert_has(
        &made("viewer.html"),
        &["\"name\":\"motor\",\"role\":\"reference\",\"color\":\"#5a6473\""],
    );
    // a second check knows the files as its own
    let (exit, text) = folder.told(&["check", "drive.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert!(
        !text.contains("stale") && !text.contains("changed"),
        "{text}"
    );
}

#[test]
fn hardware_in_the_way_or_too_close_stops_the_export() {
    let cases = [
        // the motor stands 1 mm deep in the bracket
        (
            "at: (0mm, 0mm, 6mm)",
            "at: (0mm, 0mm, 5mm)",
            "fails overlap:bracket+motor",
        ),
        // it floats over it
        (
            "at: (0mm, 0mm, 6mm)",
            "at: (0mm, 0mm, 7mm)",
            "fails clearance:motor+bracket",
        ),
        // the bore is too narrow for what the fit asks
        (
            "shaft / 2 + gap",
            "shaft / 2 + gap / 2",
            "fails clearance:bracket+motor/0,0,2",
        ),
    ];
    for (k, (old, new, answer)) in cases.into_iter().enumerate() {
        let model = drive().replace(old, new);
        assert_ne!(model, drive());
        let folder = Folder::new(
            &format!("reference-in-the-way-{k}"),
            &[("drive.fcad", &model)],
        );
        let (exit, text) = folder.told(&["export", "drive.fcad", "--out", "made"]);
        assert_eq!(exit, 1, "{text}");
        assert_has(&text, &[answer]);
        assert!(!folder.0.join("made/parts.json").exists());
    }
}
