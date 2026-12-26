//! Parts that move and parts that go together, from a model to the page that plays them

#[path = "shared/folder.rs"]
mod folder;

use std::fs;
use std::path::{Path, PathBuf};

use folder::{Folder, assert_has};
use serde_json::{Value, json};

/// A crank that turns on its base beside a post, and a carriage that slides toward a wall
const MACHINE: &str = r#"//! A crank and a carriage on a base

/// How far the crank turns
input turn: Angle = 20deg in 1deg..=90deg
/// How far the carriage slides
input slide: Length = 25mm in 1mm..=60mm

fn build() -> Result<Design> {
    let base = part("base", box(width: 120mm, depth: 60mm, height: 4mm, center: (30mm, 0mm, -3mm))?)?
    let crank = part("crank", box(width: 20mm, depth: 4mm, height: 4mm, center: (10mm, 0mm, 2mm))?)?
    let post = part("post", box(width: 4mm, depth: 4mm, height: 8mm, center: (10mm, 10mm, 3mm))?)?
    let carriage = part("carriage", box(width: 20mm, depth: 10mm, height: 6mm, center: (0mm, -20mm, 3mm))?)?
    let wall = part("wall", box(width: 4mm, depth: 10mm, height: 6mm, center: (42mm, -20mm, 3mm))?)?
    let turns = motion(0deg, turn)?.with_part(crank, [turn_around(Z)])?.with_part(post)?.with_part(base)?
    let slides = motion(0mm, slide)?.with_part(carriage, [pushed_slide(X)])?.with_part(wall)?.with_part(base)?
    design(
        parts: [base, crank, post, carriage, wall],
        requirements: [
            turns.keeps_clear(0.5mm)?,
            turns.skips_rest("it hangs on a shaft that nobody prints")?,
            slides.keeps_clear(0.5mm)?,
        ],
    )
}
"#;

/// A box, a block inside of it and a lid, which go together in one of two orders
const STACK: &str = r#"//! A box with a block inside

/// Whether the block goes in before the lid
input block_first: Bool = true

fn build() -> Result<Design> {
    let room = box(width: 36mm, depth: 36mm, height: 19mm, center: (0mm, 0mm, 11.5mm))?
    let base = part("base", box(width: 40mm, depth: 40mm, height: 20mm, center: (0mm, 0mm, 10mm))?.cut(room)?)?
    let inner = part("inner", box(width: 35mm, depth: 35mm, height: 10mm, center: (0mm, 0mm, 7.2mm))?)?
    let lid = part("lid", box(width: 40mm, depth: 40mm, height: 3mm, center: (0mm, 0mm, 21.7mm))?)?
    let block = insert_step(inner, -Z, 40mm)?
    let cover = insert_step(lid, -Z, 40mm)?
    let steps = if block_first { [block, cover] } else { [cover, block] }
    let lifts = motion(0mm, 30mm)?.with_part(lid, [pushed_slide(Z)])?.with_part(base)?.with_part(inner)?
    design(
        parts: [base, inner, lid],
        requirements: [
            assembly_order(base: [base], steps)?,
            lifts.keeps_clear(0.1mm)?,
            inner.slides_free(Z, without: [lid])?,
            inner.stops_at(10mm, along: Z)?,
        ],
    )
}
"#;

/// All files in a folder, by their paths inside of it
fn files_in(folder: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next).expect("a folder") {
            let path: PathBuf = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let path = path.strip_prefix(folder).expect("inside").to_path_buf();
                out.push(path.display().to_string());
            }
        }
    }
    out.retain(|path| !path.starts_with('.'));
    out.sort();
    out
}

/// What the page has as its data
fn scene_of(page: &str) -> Value {
    let (_, rest) = page.split_once("var DATA = ").expect("the data");
    let (data, _) = rest.split_once(";\n").expect("its end");
    serde_json::from_str(data).expect("JSON")
}

fn answers(told: &str) -> Vec<Value> {
    let told: Value = serde_json::from_str(told).expect("JSON");
    told["report"]["answers"]
        .as_array()
        .expect("answers")
        .clone()
}

/// The verdict and the text of the answer with this start of a name
#[track_caller]
fn answer(told: &str, id: &str) -> (String, String) {
    let all = answers(told);
    let found = all
        .iter()
        .find(|own| own["id"].as_str().is_some_and(|name| name.starts_with(id)));
    let found = found.unwrap_or_else(|| panic!("no {id} in {told}"));
    let text = |key: &str| found[key].as_str().expect("text").to_owned();
    (text("verdict"), text("text"))
}

#[test]
fn a_check_proves_that_a_crank_and_a_carriage_go_free() {
    let folder = Folder::new("free", &[("machine.fcad", MACHINE)]);
    let (exit, told) = folder.told(&["check", "machine.fcad", "--json"]);
    assert_eq!(exit, 0, "{told}");
    assert_eq!(answer(&told, "motion:base+crank+post").0, "holds");
    assert_eq!(answer(&told, "motion:base+carriage+wall").0, "holds");
}

#[test]
fn a_check_says_at_which_place_of_the_drive_parts_meet() {
    let folder = Folder::new("meet", &[("machine.fcad", MACHINE)]);
    let (exit, told) = folder.told(&[
        "check",
        "machine.fcad",
        "turn=90deg",
        "slide=50mm",
        "--json",
    ]);
    assert_eq!(exit, 1, "{told}");
    // a corner of the post is atan(8 / 12) around, less asin(2 / 14.422) for half of the crank: 25.719
    for (id, parts, at) in [
        (
            "motion:base+crank+post",
            "crank and post meet when the drive is at ",
            ("deg", 25.719),
        ),
        (
            "motion:base+carriage+wall",
            "carriage and wall meet when the drive is at ",
            ("mm", 30.0),
        ),
    ] {
        let (verdict, text) = answer(&told, id);
        assert_eq!(verdict, "fails");
        let (_, rest) = text.split_once(parts).expect(&text);
        let (number, _) = rest.split_once(at.0).expect(&text);
        let found: f64 = number.parse().expect("a number");
        assert!((found - at.1).abs() < 0.005, "{text}");
    }
}

#[test]
fn a_check_refuses_an_order_in_which_the_lid_is_in_the_way() {
    let folder = Folder::new("order", &[("stack.fcad", STACK)]);
    let (exit, told) = folder.told(&["check", "stack.fcad", "--json"]);
    assert_eq!(exit, 0, "{told}");
    let id = "assembly-order:base+inner+lid";
    assert_eq!(answer(&told, id).0, "holds");
    let (exit, told) = folder.told(&["check", "stack.fcad", "block_first=false", "--json"]);
    assert_eq!(exit, 1, "{told}");
    let (verdict, text) = answer(&told, "assembly-order:base+lid+inner");
    assert_eq!(verdict, "fails");
    assert_has(
        &text,
        &["step 2 does not work", "inner goes toward -z", "meets lid"],
    );
}

#[test]
fn a_preview_plays_what_the_model_asks_and_has_no_other_files() {
    let folder = Folder::new("preview", &[("stack.fcad", STACK)]);
    let (exit, told) = folder.told(&["export", "stack.fcad", "--out", "o", "--viewer-only"]);
    assert_eq!(exit, 0, "{told}");
    assert_has(&told, &["wrote o/viewer.html", "wrote o/report.json"]);
    let out = folder.0.join("o");
    assert_eq!(files_in(&out), ["report.json", "viewer.html"]);

    let page = fs::read_to_string(out.join("viewer.html")).expect("the page");
    let scene = scene_of(&page);
    let names: Vec<&str> = scene["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .map(|part| part["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(names, ["base", "inner", "lid"]);
    let step = |name: &str, part: usize| json!({"name": name, "parts": [part], "toward": [0.0, 0.0, -1.0], "distance": 40.0});
    assert_eq!(
        scene["tracks"],
        json!([
            {"kind": "assembly", "name": "Assembly order", "steps": [step("inner", 1), step("lid", 2)]},
            {"kind": "motion", "name": "lid", "unit": "mm", "from": 0.0, "to": 30.0, "movers": [
                {"parts": [2], "moves": [{"slide": {"along": [0.0, 0.0, 1.0], "ratio": 1.0}}]},
            ]},
        ])
    );
    assert_has(
        &page,
        &["id=\"btnUp\"", "Y up", "\"Ghost\"", "id=\"btnPlay\""],
    );
    assert!(!page.contains("100dvh"));

    // the report is that of the design, and says that there is nothing to print
    let report = fs::read_to_string(out.join("report.json")).expect("the report");
    let report: Value = serde_json::from_str(&report).expect("JSON");
    assert_eq!(report["is_preview"], true);
    assert_eq!(report["files"], json!([]));
    let (exit, _) = folder.told(&["export", "stack.fcad", "--out", "all"]);
    assert_eq!(exit, 0);
    let whole = fs::read_to_string(folder.0.join("all/report.json")).expect("the report");
    let whole: Value = serde_json::from_str(&whole).expect("JSON");
    assert_eq!(whole["digest"], report["digest"]);
    assert_eq!(whole["answers"], report["answers"]);
    assert_eq!(whole.get("is_preview"), None);
    // a full export has the same page
    let same = fs::read_to_string(folder.0.join("all/viewer.html")).expect("the page");
    assert_eq!(same, page);
}

#[test]
fn requirements_on_one_motion_share_a_track() {
    let folder = Folder::new("tracks", &[("machine.fcad", MACHINE)]);
    let (exit, told) = folder.told(&["export", "machine.fcad", "--out", "o", "--viewer-only"]);
    assert_eq!(exit, 0, "{told}");
    let page = fs::read_to_string(folder.0.join("o/viewer.html")).expect("the page");
    let tracks = &scene_of(&page)["tracks"];
    let names: Vec<&Value> = tracks
        .as_array()
        .expect("tracks")
        .iter()
        .map(|own| &own["name"])
        .collect();
    assert_eq!(names, ["crank", "carriage"]);
    assert_eq!(tracks[0]["unit"], "deg");
    assert_eq!(tracks[0]["to"], 20.0);
}

#[test]
fn a_preview_takes_no_part_in_the_places_of_an_export() {
    let two = |first: &str, second: &str| {
        let cube = |name: &str, x: i32| {
            format!(
                "part(\"{name}\", box(width: 9mm, depth: 9mm, height: 9mm, center: ({x}mm, 0mm, 4.5mm))?)?"
            )
        };
        format!(
            "//! Two cubes\n\nfn build() -> Result<Design> {{\n    design(parts: [{}, {}])\n}}\n",
            cube(first, 0),
            cube(second, 20)
        )
    };
    let folder = Folder::new("places", &[("two.fcad", &two("a", "b"))]);
    let export = ["export", "two.fcad", "--out", "o"];
    let preview = ["export", "two.fcad", "--out", "o", "--viewer-only"];
    assert_eq!(folder.told(&export).0, 0);
    let out = folder.0.join("o");
    let before = files_in(&out);
    let order = fs::read(out.join("part-order.json")).expect("the order");

    // a part is gone, so an export asks what should become of its place
    fs::write(folder.0.join("two.fcad"), two("c", "b")).expect("a file");
    let (exit, told) = folder.told(&export);
    assert_ne!(exit, 0);
    assert_has(&told, &["order_changed"]);
    let (exit, told) = folder.told(&preview);
    assert_eq!(exit, 0, "{told}");
    assert_has(
        &told,
        &[
            "wrote o/viewer.html",
            "left o/two.3mf",
            "a preview does not replace it",
        ],
    );
    assert_eq!(files_in(&out), before);
    assert_eq!(fs::read(out.join("part-order.json")).expect("it"), order);

    // files of another design never pass for those of this one
    let (exit, told) = folder.told(&["check", "two.fcad", "--out", "o"]);
    assert_eq!(exit, 0, "{told}");
    assert_has(&told, &["The files in o are stale", "stale o/two.3mf"]);

    // an export goes on from the one before the preview
    fs::write(folder.0.join("two.fcad"), two("a", "b")).expect("a file");
    let (exit, told) = folder.told(&export);
    assert_eq!(exit, 0, "{told}");
    let (_, told) = folder.told(&["check", "two.fcad", "--out", "o"]);
    assert!(!told.contains("stale"), "{told}");
}

#[test]
fn a_folder_with_a_preview_alone_has_no_files_to_print() {
    let folder = Folder::new("alone", &[("stack.fcad", STACK)]);
    let preview = ["export", "stack.fcad", "--out", "o", "--viewer-only"];
    assert_eq!(folder.told(&preview).0, 0);
    let (exit, told) = folder.told(&["check", "stack.fcad", "--out", "o", "--json"]);
    assert_eq!(exit, 0);
    let told: Value = serde_json::from_str(&told).expect("JSON");
    assert_eq!(told["files_there"]["state"], "nothing", "{told}");
    // the list of the folder is gone, so nobody knows what else came from an export
    for entry in fs::read_dir(folder.0.join("o")).expect("a folder") {
        let path = entry.expect("an entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        if name.starts_with('.') && path.is_file() {
            fs::remove_file(&path).expect("a file");
        }
    }
    let (_, told) = folder.told(&["check", "stack.fcad", "--out", "o"]);
    assert_has(&told, &["The files in o are stale"]);
}

/// The state of the files in `o`, and the lists of those that are stale, missing and changed
fn files_there(folder: &Folder) -> (String, [Vec<String>; 3]) {
    let (_, told) = folder.told(&["check", "stack.fcad", "--out", "o", "--json"]);
    let told: Value = serde_json::from_str(&told).expect("JSON");
    let there = &told["files_there"];
    let lists = ["stale", "missing", "changed"].map(|list| {
        let files = there[list].as_array().into_iter().flatten();
        files
            .map(|file| file.as_str().expect("a path").to_owned())
            .collect()
    });
    (there["state"].as_str().expect("a state").to_owned(), lists)
}

/// Adds a line to a file, as somebody would who changes it by hand
fn change(path: &Path) {
    let mut bytes = fs::read(path).expect("a file");
    bytes.push(b'\n');
    fs::write(path, bytes).expect("a file");
}

#[test]
fn a_file_changed_beside_a_preview_is_told_as_changed() {
    let folder = Folder::new("edited", &[("stack.fcad", STACK)]);
    let export = ["export", "stack.fcad", "--out", "o"];
    assert_eq!(folder.told(&export).0, 0);
    let preview = [&export[..], &["--viewer-only"]].concat();
    assert_eq!(folder.told(&preview).0, 0);
    let (state, [stale, missing, changed]) = files_there(&folder);
    let project = "o/stack.3mf".to_owned();
    assert_eq!(state, "stale");
    assert!(stale.contains(&project), "{stale:?}");
    assert_eq!([missing, changed], [vec![], Vec::<String>::new()]);

    change(&folder.0.join(&project));
    let (state, [stale, missing, changed]) = files_there(&folder);
    assert_eq!(state, "stale");
    assert!(!stale.is_empty() && !stale.contains(&project), "{stale:?}");
    assert_eq!([missing, changed], [vec![], vec![project]]);
    // that is what the next export refuses to replace
    let (exit, told) = folder.told(&export);
    assert_ne!(exit, 0);
    assert_has(&told, &["not_ours", "stack.3mf"]);
}

#[test]
fn a_changed_preview_viewer_is_reported_and_kept() {
    let folder = Folder::new("viewer", &[("stack.fcad", STACK)]);
    let preview = ["export", "stack.fcad", "--out", "o", "--viewer-only"];
    assert_eq!(folder.told(&preview).0, 0);
    change(&folder.0.join("o/viewer.html"));
    let (state, lists) = files_there(&folder);
    assert_eq!(state, "changed");
    assert_eq!(lists, [vec![], vec![], vec!["o/viewer.html".to_owned()]]);
    let (exit, told) = folder.told(&preview);
    assert_ne!(exit, 0);
    assert_has(&told, &["not_ours", "viewer.html"]);
}

#[test]
fn pictures_beside_a_preview_do_not_count_even_when_changed() {
    let folder = Folder::new("pictures", &[("stack.fcad", STACK)]);
    let export = ["export", "stack.fcad", "--out", "o"];
    assert_eq!(folder.told(&export).0, 0);
    change(&folder.0.join("o/pictures/overview.png"));
    let preview = [&export[..], &["--viewer-only"]].concat();
    assert_eq!(folder.told(&preview).0, 0);
    let (state, [stale, missing, changed]) = files_there(&folder);
    assert_eq!(state, "stale");
    assert!(stale.iter().any(|file| file == "o/stack.3mf"));
    assert!(
        !stale.iter().any(|file| file.ends_with(".png")),
        "{stale:?}"
    );
    assert_eq!([missing, changed], [vec![], Vec::<String>::new()]);
}

#[test]
fn a_changed_report_of_a_preview_is_told_as_changed() {
    let folder = Folder::new("report", &[("stack.fcad", STACK)]);
    let preview = ["export", "stack.fcad", "--out", "o", "--viewer-only"];
    assert_eq!(folder.told(&preview).0, 0);
    change(&folder.0.join("o/report.json"));
    let (state, lists) = files_there(&folder);
    assert_eq!(state, "changed");
    assert_eq!(lists, [vec![], vec![], vec!["o/report.json".to_owned()]]);
}

#[test]
fn files_that_are_gone_beside_a_preview_do_not_count() {
    let folder = Folder::new("gone", &[("stack.fcad", STACK)]);
    let export = ["export", "stack.fcad", "--out", "o"];
    assert_eq!(folder.told(&export).0, 0);
    let preview = [&export[..], &["--viewer-only"]].concat();
    assert_eq!(folder.told(&preview).0, 0);
    let out = folder.0.join("o");
    for file in files_in(&out) {
        if !["report.json", "viewer.html"].contains(&file.as_str()) {
            fs::remove_file(out.join(file)).expect("a file");
        }
    }
    assert_eq!(files_there(&folder).0, "nothing");
}

#[test]
fn a_preview_goes_with_no_option_about_other_files() {
    let folder = Folder::new("options", &[("stack.fcad", STACK)]);
    for other in [
        &["--anew"][..],
        &["--layout", "repack"],
        &["--step", "all.step"],
        &["--certificate", "proof.json"],
    ] {
        let line = [&["export", "stack.fcad", "--viewer-only"], other].concat();
        assert_eq!(folder.run(&line).status.code(), Some(2), "{line:?}");
    }
    // a design that does not hold has no preview either
    let line = [
        "export",
        "stack.fcad",
        "block_first=false",
        "--viewer-only",
        "--out",
        "o",
    ];
    assert_eq!(folder.told(&line).0, 1);
    assert!(!folder.0.join("o/viewer.html").exists());
}

const MOVING: &str = r#"fn build() -> Result<Design> {
    let arm = reference("arm", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 0mm, 2mm))?)?
    let guide = part("guide", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 8mm, 2mm))?)?
    let slide = slide_clearance(moving: arm, still: guide, along: X, from: 0mm, to: 10mm, gap: 1mm)?
    design(parts: [arm, guide], requirements: [slide])
}
"#;
const INSERT: &str = r#"fn build() -> Result<Design> {
    let base = part("base", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 2mm))?)?
    let lid = reference("lid", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 8mm))?)?
    let order = assembly_order(base: [base], steps: [insert_step(lid, -Z, 40mm)?])?
    design(parts: [base, lid], requirements: [order])
}
"#;

#[test]
fn playback_uses_the_scene_index_in_both_exports() {
    let split = MOVING
        .replace(
            "    design(",
            r#"    let bar = box(width: 40mm, depth: 10mm, height: 4mm, center: (80mm, 0mm, 2mm))?
    let beam = split("beam", bar, seams: bar.seams(along: X, pieces: 2, joint: .Flat)?)?
    design("#,
        )
        .replace("arm, guide]", "arm, guide, beam]");
    for (name, model, group, part, index) in [
        ("slide-arm", MOVING, "movers", "arm", 1),
        (
            "slide-printed",
            &MOVING.replace("reference(", "part("),
            "movers",
            "arm",
            0,
        ),
        ("insert-lid", INSERT, "steps", "lid", 1),
        ("split-arm", &split, "movers", "arm", 3),
    ] {
        let folder = Folder::new(name, &[("play.fcad", model)]);
        for (out, extra) in [("preview", &["--viewer-only"][..]), ("full", &[][..])] {
            let (exit, text) = folder
                .told(&[&["export", "play.fcad", "--out", out, "--json"][..], extra].concat());
            assert_eq!(exit, 0, "{text}");
            let page = fs::read_to_string(folder.0.join(out).join("viewer.html")).unwrap();
            let scene = scene_of(&page);
            assert_eq!(scene["parts"][index]["name"], part);
            assert_eq!(scene["tracks"][0][group][0]["parts"], json!([index]));
        }
    }
}

const TWO_SLIDES: &str = r#"fn build() -> Result<Design> {
    let arm = part("arm", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 0mm, 2mm))?)?
    let guide = part("guide", box(width: 4mm, depth: 4mm, height: 4mm, center: (8mm, 8mm, 2mm))?)?
    let slide = slide_clearance(moving: arm, still: guide, along: X, from: 0mm, to: 10mm, gap: 5mm)?
    let lift = slide_clearance(moving: arm, still: guide, along: Y, from: 0mm, to: 8mm, gap: 1mm)?
    design(parts: [arm, guide], requirements: [slide,lift])
}
"#;

#[test]
fn a_motion_exception_is_for_only_one_question() {
    let one = TWO_SLIDES
        .lines()
        .filter(|line| !line.contains("let lift"))
        .collect::<Vec<_>>()
        .join("\n")
        .replace("slide,lift", "slide");
    let folder = Folder::new("one-motion", &[("one.fcad", &one)]);
    let waived = "--except=motion:arm+guide";
    let (exit, text) = folder.told(&["check", "one.fcad", waived, "--json"]);
    assert_eq!(exit, 0, "{text}");
    assert_eq!(answer(&text, "motion:arm+guide").0, "fails");
    for order in ["slide,lift", "lift,slide"] {
        let model = TWO_SLIDES.replace("slide,lift", order);
        fs::write(folder.0.join("two.fcad"), model).unwrap();
        for args in [
            &["check", "two.fcad", "--json"][..],
            &["export", "two.fcad", "--json", "--out", "waived", waived],
        ] {
            let (exit, text) = folder.told(args);
            assert_eq!(exit, 1, "{text}");
            assert_has(&text, &["asked_twice", "motion of arm, guide"]);
            assert!(!folder.0.join("waived/parts.json").exists());
        }
    }
}
