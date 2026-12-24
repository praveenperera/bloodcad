//! The parts of an export, measured as any other file

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use bloodcad::{Point3, Solid, mm};
use folder::{Folder, assert_has};
use serde_json::{Value, json};

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

fn block(size: [f64; 3], center: [f64; 3]) -> Solid {
    let [width, depth, height] = size.map(mm);
    let [x, y, z] = center.map(mm);
    Solid::block(width, depth, height, Point3::new(x, y, z)).expect("a block")
}

fn stl(solid: &Solid) -> String {
    bloodcad::write_stl_text(std::slice::from_ref(solid), "part").expect("a file")
}

fn slotted() -> Solid {
    let whole = block([10.0, 20.0, 8.0], [5.0, 10.0, 4.0]);
    let slot = block([5.0, 30.0, 8.0], [4.5, 10.0, 7.0]);
    whole.cut(&slot).expect("a slot")
}

#[test]
fn a_file_is_measured_with_its_walls_gaps_and_the_way_to_another_one() {
    let beside = block([10.0, 20.0, 8.0], [19.0, 10.0, 4.0]);
    let folder = Folder::new(
        "measure",
        &[
            ("a.stl", &stl(&slotted())),
            ("b.stl", &stl(&beside)),
            ("bad.stl", "no triangles"),
            ("part.txt", "text"),
        ],
    );
    let (exit, text) = folder.told(&["measure", "a.stl", "b.stl"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "a.stl\n  read in mm, as the format names no unit\n",
            "  size: (10, 20, 8) mm, from (0, 0, 0) mm to (10, 20, 8) mm\n  volume: 1100mm3\n",
            "  thinnest wall: 2mm from (",
            "  narrowest gap: 5mm from (",
            "\ndistance: 4mm from (10, ",
        ],
    );
    let (exit, text) = folder.told(&["measure", "a.stl", "b.stl", "--json"]);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (0, &json!(true)));
    let first = &told["parts"][0];
    assert_eq!(
        (
            &first["size_mm"],
            &first["thinnest_wall"]["size_mm"],
            &first["features"]
        ),
        (&json!([10, 20, 8]), &json!(2), &Value::Null)
    );
    assert_eq!(
        (&told["between"]["state"], &told["between"]["distance_mm"]),
        (&json!("apart"), &json!(4))
    );

    // inside of the first one, half in it, and flush with it
    for (size, x, state, told) in [
        (
            1.0,
            1.0,
            "overlapping",
            "distance: none, they share 1mm3 of material\n",
        ),
        (
            2.0,
            0.0,
            "overlapping",
            "distance: none, they share 4mm3 of material\n",
        ),
        (2.0, -1.0, "touching", "distance: 0mm, they touch at (0, "),
    ] {
        let small = block([size; 3], [x, 2.0, 1.5]);
        fs::write(folder.0.join("e.stl"), stl(&small)).expect("a file");
        let (_, text) = folder.told(&["measure", "a.stl", "e.stl"]);
        assert_has(&text, &[told]);
        let (_, text) = folder.told(&["measure", "a.stl", "e.stl", "--json"]);
        assert_eq!(parsed(&text)["between"]["state"], state);
    }

    for (file, code, why) in [
        ("none.stl", "missing_file", "none.stl cannot be read"),
        ("bad.stl", "", "bad.stl: "),
        ("part.txt", "bad_file", "does not end in .stl"),
    ] {
        let (exit, text) = folder.told(&["measure", file]);
        assert_eq!(exit, 2, "{text}");
        assert_has(&text, &[&format!("error[{code}"), why]);
        let (exit, text) = folder.told(&["measure", file, "--json"]);
        assert_eq!((exit, &parsed(&text)["ok"]), (2, &json!(false)));
    }
}

const HOLED: &str = r#"//! A plate with a hole and a loose block

/// Along x
input width: Length = 20mm in 20mm..=50mm

fn build() -> Result<Design> {
    let plate = box(width, depth: 20mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?
    let hole = cylinder(radius: 1.6mm, height: 9mm, at: (-5mm, 0mm, -2mm))?
    let block = box(width: 4mm, depth: 4mm, height: 4mm, center: (0mm, 40mm, 2mm))?
    design(parts: [part("plate", plate.cut(hole)?)?, part("block", block)?])
}
"#;

#[test]
fn the_parts_of_an_export_tell_their_features_and_faces() {
    let folder = Folder::new("features", &[("holed.bcad", HOLED)]);
    let (exit, text) = folder.told(&["export", "holed.bcad", "--out", "out", "--step", "a.step"]);
    assert_eq!(exit, 0, "{text}");
    // a slicer has the parts in the middle of its bed
    for (file, at) in [
        ("out/assembly.3mf", "(123, 112, 5)"),
        ("a.step", "(-5, 0, 5)"),
    ] {
        let (exit, text) = folder.told(&["measure", file, "--features"]);
        assert_eq!(exit, 0, "{file}: {text}");
        assert_has(
            &text,
            &[
                &format!("{file} plate\n  size: (20, 20, 5) mm, "),
                &format!("  features:\n    hole, 3.2 mm, through, 5 mm long, at {at} along -z\n"),
                &format!("{file} block\n  size: (4, 4, 4) mm, "),
                "  no features\n",
                "distance: 28mm from (",
            ],
        );
        assert!(!text.contains("names no unit"), "{text}");
    }
    let (_, text) = folder.told(&["measure", "a.step", "--faces"]);
    assert_has(
        &text,
        &[
            "    hole or inner round, radius 1.6mm, axis through (-5, 0, -2) mm along (0, 0, 1), ",
            "    flat, faces (0, 0, 1), middle (",
        ],
    );
    let (_, text) = folder.told(&["measure", "a.step", "--faces", "--json"]);
    let faces = parsed(&text)["parts"][0]["faces"].as_array().map(Vec::len);
    assert_eq!(faces, Some(7));
}
