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

/// A bearing in a bore of its own size, turned so that the facets of the two are a little in each other
const BEARING: &str = "fn build() -> Result<Design> {
    let bearing = cylinder(radius: 11mm, height: 7mm, at: (0mm, 0mm, 3mm))?
    let bearing = reference(\"bearing\", bearing, place: turn(1.7deg, around: Z))?
    let block = box(width: 40mm, depth: 40mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let bore = cylinder(radius: 11mm, height: 8mm, at: (0mm, 0mm, 3mm))?
    let housing = part(\"housing\", block.cut(bore)?)?
    design(parts: [housing, bearing], fits: [FIT])
}
";

#[test]
fn a_bearing_in_a_bore_of_its_size_is_ready() {
    let model = BEARING.replace("FIT", "bearing.seats(housing)?");
    let folder = Folder::new("reference-seated", &[("bearing.fcad", &model)]);
    let ready = ["ready", "bearing.fcad", "--no-slicer", "--out", "made"];
    let (exit, text) = folder.told(&ready);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["ok   the files of the parts, as another program reads them"],
    );
    let list = fs::read_to_string(folder.0.join("made/parts.json")).expect("the list");
    let list: Value = serde_json::from_str(&list).expect("JSON");
    assert_eq!(
        list["overlaps"],
        json!([{"parts": ["bearing", "housing"], "at_most_mm": 0.02}])
    );

    // without a seat the same overlap is a fault, and no file is there
    let loose = BEARING.replace("FIT", "");
    let folder = Folder::new("reference-unseated", &[("bearing.fcad", &loose)]);
    let (exit, text) = folder.told(&ready);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["fails overlap:housing+bearing"]);
    assert!(!folder.0.join("made/parts.json").exists());
}

#[test]
fn parts_that_press_are_ready_too() {
    // a round pin, and a square one whose walls meet in corners that are deeper than each of them
    let models = [
        (
            "cylinder(radius: 5.05mm, height: 12mm, at: (0mm, 0mm, 0mm))?",
            "cylinder(radius: 5mm, height: 14mm, at: (0mm, 0mm, -1mm))?",
        ),
        (
            "box(width: 10.13mm, depth: 10.13mm, height: 12mm, center: (0mm, 0mm, 6mm))?",
            "box(width: 10mm, depth: 10mm, height: 14mm, center: (0mm, 0mm, 6mm))?",
        ),
    ];
    for (k, (pin, hole)) in models.into_iter().enumerate() {
        let model = format!(
            "fn build() -> Result<Design> {{
    let pin = part(\"pin\", {pin})?
    let block = box(width: 30mm, depth: 30mm, height: 12mm, center: (0mm, 0mm, 6mm))?
    let block = part(\"block\", block.cut({hole})?)?
    design(parts: [block, pin], fits: [block.press(pin, overlap: 0.05mm)?])
}}
"
        );
        let folder = Folder::new(&format!("reference-pressed-{k}"), &[("pin.fcad", &model)]);
        let (exit, text) = folder.told(&["ready", "pin.fcad", "--no-slicer", "--out", "made"]);
        assert_eq!(exit, 0, "{text}");
    }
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
