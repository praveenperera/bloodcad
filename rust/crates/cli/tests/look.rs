//! One picture of a model: from a side, cut open, pulled apart, and without some of its parts

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const TIN: &str = r#"//! A tin with a lid and a ball in it

/// Across
input size: Length = 20mm in 10mm..=40mm

fn build() -> Result<Design> {
    let outside = box(width: size, depth: size, height: 10mm, center: (0mm, 0mm, 5mm))?
    let room = box(width: size - 4mm, depth: size - 4mm, height: 10mm, center: (0mm, 0mm, 7mm))?
    let lid = box(width: size, depth: size, height: 2mm, center: (0mm, 0mm, 11.5mm))?
    let block = box(width: 6mm, depth: 6mm, height: 6mm, center: (0mm, 0mm, 5.5mm))?
    design(parts: [part("tin", outside.cut(room)?)?, part("lid", lid)?, part("block", block)?])
}
"#;

/// The width and the height that a PNG file has in its head
fn size_of(png: &[u8]) -> [u32; 2] {
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    [16, 20].map(|at| u32::from_be_bytes(png[at..at + 4].try_into().expect("four bytes")))
}

/// Looks at the tin, and gives the answer with the picture that it names
fn looked(folder: &Folder, options: &[&str]) -> (Value, Vec<u8>) {
    let arguments = [&["look", "tin.fcad", "--json"], options].concat();
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 0, "{text}");
    assert_eq!(text.lines().count(), 1, "{text}");
    let answer: Value = serde_json::from_str(&text).expect("one JSON object");
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["problems"], json!([]));
    let path = answer["picture"].as_str().expect("a path");
    let png = fs::read(folder.0.join(path)).expect("the picture");
    let [width, height] = size_of(&png);
    assert_eq!([&answer["width"], &answer["height"]], [width, height]);
    (answer, png)
}

#[test]
fn a_look_without_options_is_a_sheet_beside_the_exports() {
    let folder = Folder::new("look", &[("tin.fcad", TIN)]);
    let (exit, text) = folder.told(&["look", "tin.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "printer with defaults, ",
            "wrote out/tin-look.png, 1500 x ",
            "view top, from +z\n",
            "parts tin, lid, block\n",
            "No check ran, and `feruscad check tin.fcad` runs them",
        ],
    );
    let (answer, _) = looked(&folder, &[]);
    assert_eq!(answer["file"], "tin.fcad");
    assert_eq!(answer["picture"], "out/tin-look.png");
    assert_eq!(answer["printer"]["chosen"], "defaults");
    assert_eq!(answer["view"], "sheet");
    assert_eq!(answer["views"].as_array().map(Vec::len), Some(6));
    assert_eq!(answer["cut"], Value::Null);
    assert_eq!(answer["explode"], 0);
    // an export does not mind the picture
    let (exit, text) = folder.told(&["export", "tin.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("tin-look.png"), "{text}");
}

#[test]
fn every_side_gives_another_picture() {
    let folder = Folder::new("sides", &[("tin.fcad", TIN)]);
    for (side, view) in [
        ("front", "front, from -y"),
        ("back", "back, from +y"),
        ("left", "left, from -x"),
        ("right", "right, from +x"),
        ("top", "top, from +z"),
        ("bottom", "bottom, from -z"),
        ("iso", "corner, from above, front right"),
    ] {
        let (answer, _) = looked(&folder, &["--view", side, "--out", "side.png"]);
        assert_eq!(answer["view"], side);
        assert_eq!(answer["views"], json!([view]));
        assert_eq!(answer["picture"], "side.png");
    }
}

#[test]
fn a_cut_opens_the_side_that_somebody_looks_from() {
    let folder = Folder::new("cuts", &[("tin.fcad", TIN)]);
    let (answer, cut) = looked(&folder, &["--view", "top", "--cut", "z=5"]);
    assert_eq!(answer["cut"], json!({"axis": "z", "at_mm": 5}));
    assert_eq!(answer["views"], json!(["cut, at z = 5"]));
    // a unit changes nothing
    let (_, same) = looked(&folder, &["--view", "top", "--cut", "z=5mm"]);
    assert!(cut == same, "another picture");
    let (_, whole) = looked(&folder, &["--view", "top"]);
    assert!(cut != whole, "nothing was cut");
    // from the front a level cut is a line, so the cut comes along
    let (answer, _) = looked(&folder, &["--view", "front", "--cut", "z=5"]);
    let views = json!(["front, cut at z = 5", "cut, at z = 5"]);
    assert_eq!(answer["views"], views);
    let (answer, _) = looked(&folder, &["--view", "iso", "--cut", "x=-1.5"]);
    assert_eq!(answer["views"], json!(["corner, cut at x = -1.5"]));
    let (answer, _) = looked(&folder, &["--cut", "y=0"]);
    assert_eq!(answer["views"][2], "cut open, at y = 0");
    assert_eq!(answer["views"][5], "cut, at y = 0");

    let missed = ["look", "tin.fcad", "--cut", "z=80", "--out", "none.png"];
    let (exit, text) = folder.told(&missed);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "error[out_of_range]: cut: it does not go through the parts\n",
            "tin from z = 0 to 10, lid from z = 10.5 to 12.5",
        ],
    );
    assert!(!folder.0.join("none.png").exists());
}

#[test]
fn parts_move_apart_and_some_stay_out() {
    let folder = Folder::new("apart", &[("tin.fcad", TIN)]);
    let front = ["--view", "front"];
    let (_, whole) = looked(&folder, &front);
    let apart = [&front[..], &["--explode", "0.4"]].concat();
    let (answer, pulled) = looked(&folder, &apart);
    assert_eq!(answer["explode"], 0.4);
    assert_eq!(answer["parts"], json!(["tin", "lid", "block"]));
    assert!(pulled != whole, "nothing moved");
    let hiding = [&apart[..], &["--hide", "tin", "--hide", "lid"]].concat();
    let (answer, alone) = looked(&folder, &hiding);
    assert_eq!(answer["parts"], json!(["block"]));
    assert_eq!(answer["hidden"], json!(["tin", "lid"]));
    assert!(alone != pulled, "nothing is hidden");

    let (exit, text) = folder.told(&["look", "tin.fcad", "--hide", "top", "--json"]);
    assert_eq!(exit, 2, "{text}");
    let answer: Value = serde_json::from_str(&text).expect("one JSON object");
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["problems"][0]["code"], "unknown_part");
    assert_has(&text, &["the parts are tin, lid, block"]);
}

#[test]
fn a_look_shows_a_design_that_the_checks_refuse_and_none_without_a_design() {
    // the lid goes through the tin
    let low = TIN.replace("11.5mm))?", "9.5mm))?");
    let broken = TIN.replace("outside.cut(room)?", "outside.cut(rom)?");
    let files = [("tin.fcad", low.as_str()), ("broken.fcad", broken.as_str())];
    let folder = Folder::new("refused", &files);
    let (exit, _) = folder.told(&["check", "tin.fcad"]);
    assert_eq!(exit, 1);
    let (answer, _) = looked(&folder, &["size=30mm"]);
    let note = answer["notes"][0].as_str().expect("a note");
    assert!(note.starts_with("collision 1: tin and lid share"), "{note}");

    // the model itself is wrong, which is told as by a check
    let (exit, text) = folder.told(&["look", "broken.fcad", "--json"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &[r#""ok":false"#, "rom"]);
    let (exit, text) = folder.told(&["look", "tin.fcad", "size=3mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["error[size_out_of_range]"]);
    assert!(!folder.0.join("out/broken-look.png").exists());
}

#[test]
fn a_look_refuses_what_it_cannot_read_and_writes_no_other_file() {
    let folder = Folder::new("wrong-look", &[("tin.fcad", TIN)]);
    for (option, value, told) in [
        ("--view", "up", "iso, sheet"),
        ("--cut", "z", "AXIS=MM"),
        ("--cut", "w=3", "AXIS=MM"),
        ("--cut", "z=nan", "AXIS=MM"),
        ("--cut", "z=3cm", "AXIS=MM"),
        ("--explode", "1.5", "from 0 to 1"),
        ("--explode", "-1", "from 0 to 1"),
        ("--out", "tin.fcad", "ends in .png"),
    ] {
        let (exit, text) = folder.told(&["look", "tin.fcad", option, value, "--json"]);
        assert_eq!(exit, 2, "{text}");
        assert_has(&text, &[r#""code":"bad_command""#, told]);
    }
    let kept = fs::read_to_string(folder.0.join("tin.fcad")).expect("the model");
    assert_eq!(kept, TIN);
    let missing = folder.told(&["look", "none.fcad", "--json"]);
    assert_eq!(missing.0, 2);
    assert_has(&missing.1, &["missing_file"]);
}

#[test]
fn a_look_is_at_one_variant() {
    let values = r#"{"variants": {"small": {"size": "12mm"}, "large": {"size": "36mm"}}}"#;
    let folder = Folder::new("variant", &[("tin.fcad", TIN), ("sizes.json", values)]);
    let (exit, text) = folder.told(&["look", "tin.fcad", "--file", "sizes.json"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["add --variant with one of small, large"]);
    let one = ["--file", "sizes.json", "--variant", "small"];
    let (answer, _) = looked(&folder, &one);
    assert_eq!(answer["views"][0], "top, from +z");
}
