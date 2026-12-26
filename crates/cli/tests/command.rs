//! The command as a caller meets it: exit codes, words and files

#[path = "shared/folder.rs"]
mod folder;

use std::fs;
use std::path::{Path, PathBuf};

use folder::{Folder, assert_has};
use serde_json::Value;

const BLOCK: &str = r#"//! A block

/// Along x
input width: Length = 20mm in 4mm..=300mm

fn build() -> Result<Design> {
    let block = box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?
    design(parts: [part("block", block)?], requirements: [])
}
"#;

/// A block that rests on a part in two pieces, which nothing can measure yet
const RESTS: &str = r#"//! A block on a long part

/// Along x
input width: Length = 20mm in 4mm..=300mm

fn build() -> Result<Design> {
    let long = box(width: 100mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let middle = plane(at: (0mm, 0mm, 0mm), facing: X)?
    let long = split("long", long, seams: [seam(middle, .Pins(diameter: 5mm, depth: 12mm, count: 2))?])?
    let block = part("block", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 12.5mm))?)?
    design(parts: [long, block], fits: [rests_on(block, long)?])
}
"#;

const LETTERS: &str = r#"//! Letters

/// The letters
input font: Font = "letters.ttf"

fn build() -> Result<Design> {
    let letters = font.draw("a", size: 10mm)?.extrude(2mm)?
    design(parts: [part("letters", letters)?])
}
"#;

/// The text of a field in one line of JSON
fn field<'a>(json: &'a str, name: &str) -> &'a str {
    let start = json.find(&format!("\"{name}\":")).expect("the field") + name.len() + 3;
    let rest = &json[start..];
    &rest[..rest.find([',', '}']).expect("its end")]
}

#[test]
fn a_size_comes_from_the_caller_in_any_unit() {
    let folder = Folder::new("size", &[("block.fcad", BLOCK)]);
    let check = |size: &str| folder.told(&["check", "block.fcad", size, "--json"]).1;
    let (cm, mm) = (check("width=6cm"), check("width=60mm"));
    assert_eq!(field(&cm, "volume_mm3"), "1500");
    assert_eq!(field(&cm, "digest"), field(&mm, "digest"));
    assert_ne!(field(&cm, "digest"), field(&check("width=61mm"), "digest"));
}

#[test]
fn a_wrong_size_is_refused_with_what_to_write() {
    let folder = Folder::new("wrong", &[("block.fcad", BLOCK)]);
    let cases = [
        ("widht=60mm", "error[unknown_size]", "write width=60mm"),
        ("width=60", "error[missing_unit]", "write width=60mm"),
        ("width=60deg", "error[unit_mismatch]", "write width=20mm"),
        ("width=wide", "error[unreadable_size]", "Write width=20mm"),
        (
            "width=301mm",
            "error[size_out_of_range]",
            "take a value from 4mm to 300mm",
        ),
    ];
    for (size, code, hint) in cases {
        let (exit, text) = folder.told(&["check", "block.fcad", size]);
        assert_eq!(exit, 1, "{size}");
        assert_has(&text, &[code, hint, size, "refused: 1 error"]);
    }
    let both = folder.told(&["check", "block.fcad", "width=1", "height=2mm"]);
    assert_has(
        &both.1,
        &["missing_unit", "unknown_size", "refused: 2 errors"],
    );
    // what is no size at all never reaches the model
    assert_eq!(
        folder.run(&["check", "block.fcad", "60mm"]).status.code(),
        Some(2)
    );
}

/// A plate with holes on a leg, which has every kind of size
const SHELF: &str = r#"//! A plate with holes

/// From left to right
input width: Length = 60mm in 20mm..=300mm
/// Turn of the leg
input lean: Angle = 0deg in -45deg..=45deg
/// Holes in a row
input holes: Int = 2 in 0..=8
/// With a leg of its own
input legs: Bool = true

fn build() -> Result<Design> {
    if holes * 10mm > width { return Err(fault("each hole takes 10 mm of the width")) }
    let plate = box(width, depth: 20mm, height: 4mm, center: (0mm, 0mm, 2mm))?
    let tools = for i in 0..holes { box(width: 6mm, depth: 6mm, height: 6mm, center: (10mm * (i - (holes - 1) / 2), 0mm, 2mm))? }
    let plate = part("plate", plate.cut_all(tools)?)?
    let leg = box(width: 10mm, depth: 10mm, height: 30mm, center: (0mm, 0mm, -15mm))?
    let leg = part("leg", leg.moved(turn(lean, around: Z))?)?
    design(parts: if legs { [plate, leg] } else { [plate] })
}
"#;

/// Plain numbers, with decimals and below zero
const COIL: &str = r#"//! A block as long as a coil has turns

/// Of the wire
input turns: Number = 2.5 in 0.5..=20
/// Of width to height
input ratio: Number = -0.125 in -1..=1

fn build() -> Result<Design> {
    design(parts: [part("coil", box(width: 10mm * turns, depth: 10mm + 1mm * ratio, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])
}
"#;

#[test]
fn sizes_of_every_kind_change_the_parts() {
    let folder = Folder::new("kinds", &[("shelf.fcad", SHELF), ("coil.fcad", COIL)]);
    let whole = "part plate: size (60mm, 20mm, 4mm), from (-30mm, -10mm, 0mm), volume 4512mm3, rough solid mass 5.6g\n";
    let wide = "part plate: size (80mm, 20mm, 4mm), from (-40mm, -10mm, 0mm), volume 6400mm3, rough solid mass 7.9g\n";
    // the leg is told in its place below the plate, and not the way it prints
    let leg = "part leg: size (10mm, 10mm, 30mm), from (-5mm, -5mm, -30mm), volume 3000mm3, rough solid mass 3.7g\n";
    let all = ["width=80 mm", "holes=0", "legs=false", "lean=10deg"];
    for (model, sizes, parts) in [
        ("shelf.fcad", &[][..], &[whole, leg][..]),
        ("shelf.fcad", &all, &[wide]),
        (
            "coil.fcad",
            &["turns=3.25"],
            &["size (32.5mm, 9.875mm, 5mm)"],
        ),
        (
            "coil.fcad",
            &["turns= 3.25 "],
            &["size (32.5mm, 9.875mm, 5mm)"],
        ),
        ("coil.fcad", &["ratio=0.5"], &["size (25mm, 10.5mm, 5mm)"]),
        (
            "coil.fcad",
            &["turns=0.7500000004"],
            &["size (7.5mm, 9.875mm, 5mm)"],
        ),
    ] {
        let (exit, text) = folder.told(&[&["check", model], sizes].concat());
        assert_eq!(exit, 0, "{text}");
        assert_has(&text, parts);
        let count = text.lines().filter(|l| l.starts_with("part ")).count();
        assert_eq!(count, parts.len(), "{text}");
    }
}

#[test]
fn each_wrong_size_is_told_by_itself_and_all_of_them_in_one_run() {
    let folder = Folder::new("each", &[("shelf.fcad", SHELF), ("coil.fcad", COIL)]);
    let (wide, holes) = ("take a value from 20mm to 300mm", "write holes=2");
    let switch = "write legs=true or legs=false";
    for (model, size, code, hint) in [
        ("shelf.fcad", "lean=5mm", "unit_mismatch", "write lean=0deg"),
        (
            "shelf.fcad",
            "width=",
            "unreadable_size",
            "Write width=60mm",
        ),
        (
            "shelf.fcad",
            "width=nan",
            "unreadable_size",
            "Write width=60mm",
        ),
        (
            "shelf.fcad",
            "width=nanmm",
            "unreadable_size",
            "Write width=60mm",
        ),
        (
            "shelf.fcad",
            "width=infmm",
            "unreadable_size",
            "Write width=60mm",
        ),
        (
            "shelf.fcad",
            "width=1e400mm",
            "unreadable_size",
            "the number is too large",
        ),
        ("shelf.fcad", "width=19.99mm", "size_out_of_range", wide),
        ("shelf.fcad", "width=300.01mm", "size_out_of_range", wide),
        ("shelf.fcad", "holes=2.5", "unreadable_size", holes),
        ("shelf.fcad", "holes=2mm", "unreadable_size", holes),
        (
            "shelf.fcad",
            "holes=9",
            "size_out_of_range",
            "take a value from 0 to 8",
        ),
        ("shelf.fcad", "legs=2", "unreadable_size", switch),
        ("shelf.fcad", "legs=onmm", "unreadable_size", switch),
        (
            "coil.fcad",
            "turns=2.5mm",
            "unit_mismatch",
            "write turns=2.5",
        ),
        (
            "coil.fcad",
            "turns=2 laps",
            "unreadable_size",
            "there is no unit \"laps\"",
        ),
        (
            "coil.fcad",
            "turns=21",
            "size_out_of_range",
            "take a value from 0.5 to 20",
        ),
        (
            "coil.fcad",
            "ratio=half",
            "unreadable_size",
            "Write ratio=-0.125",
        ),
        (
            "coil.fcad",
            "ratio=45deg",
            "unit_mismatch",
            "write ratio=-0.125",
        ),
    ] {
        let (exit, text) = folder.told(&["check", model, size]);
        assert_eq!(exit, 1, "{size}");
        let (code, place) = (format!("error[{code}]: "), format!("argument {size}\n"));
        assert_has(&text, &[&code, &place, hint, "refused: 1 error,"]);
    }

    let shelf = |sizes: &[&str]| {
        let (exit, text) = folder.told(&[&["check", "shelf.fcad"], sizes].concat());
        assert_eq!(exit, 1, "{text}");
        text
    };
    let three = shelf(&["width=1mm", "holes=99", "nope=1"]);
    let arguments = [
        "argument width=1mm\n",
        "argument holes=99\n",
        "argument nope=1\n",
    ];
    assert_has(&three, &arguments);
    assert_has(
        &three,
        &[
            "the inputs are width, lean, holes, legs",
            "refused: 3 errors",
        ],
    );
    let twice = shelf(&["width=30mm", "width=40mm"]);
    assert_has(
        &twice,
        &["error[duplicate_argument]: `width` is given twice"],
    );

    // both are right by themselves, and the model says why they do not go together
    let crowded = shelf(&["holes=7"]);
    let why = "error[refused]: each hole takes 10 mm of the width\n";
    assert_has(&crowded, &[why, "refused by the model itself,"]);
    let long = shelf(&["width=300mm", "legs=false"]);
    assert_has(
        &long,
        &["fails bed:plate: 22mm (should be at most 0mm) over the edge"],
    );
}

#[test]
fn a_command_line_that_says_nothing_clear_ends_with_the_usage() {
    let folder = Folder::new("usage", &[("shelf.fcad", SHELF)]);
    let model = "shelf.fcad";
    for (arguments, why) in [
        (&["print"][..], "unrecognized subcommand 'print'"),
        (&["check"], "<FILE>"),
        (&["export"], "<FILE>"),
        (
            &["export", model, "--out"],
            "a value is required for '--out",
        ),
        (&["check", model, "width"], "a size is written NAME=VALUE"),
        (&["check", model, "=5mm"], "a size is written NAME=VALUE"),
        // what only one of the two commands does is no option of the other
        (&["check", model, "--step", "a.step"], "'--step'"),
        (&["check", model, "--anew"], "'--anew'"),
        (&["export", model, "--ends"], "'--ends'"),
        (
            &["check", model, "--printer", "a", "--printer", "b"],
            "'--printer <FILE>' cannot be used multiple times",
        ),
        (
            &["export", model, "--out", "a", "--out", "b"],
            "'--out <FOLDER>' cannot be used multiple times",
        ),
    ] {
        let output = folder.run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        let told = String::from_utf8(output.stderr).expect("text");
        assert!(told.starts_with("error: "), "{told}");
        assert_has(&told, &[why, "try '--help'"]);
    }
    let output = folder.run(&[]);
    assert_eq!(output.status.code(), Some(2));
    let told = String::from_utf8(output.stderr).expect("text");
    assert_has(&told, &["Usage: feruscad <COMMAND>", "check ", "export "]);
    let left = fs::read_dir(&folder.0).expect("a folder").count();
    assert_eq!(left, 1, "only the model is there");
}

#[test]
fn only_an_answer_that_nothing_can_give_is_offered_as_an_exception() {
    let folder = Folder::new("bed", &[("block.fcad", RESTS)]);
    let (exit, text) = folder.told(&["check", "block.fcad", "width=300mm"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "fails bed:block",
            "nothing can tell yet whether rests-on:block+long holds",
            "--except rests-on:block+long",
        ],
    );
    assert!(!text.contains("--except bed:block"), "{text}");
    // it says itself what helps, and a hint with the same words only makes the answer longer
    assert!(!text.contains("hint: for bed:block"), "{text}");
    assert_eq!(
        text.matches("22mm (should be at most 0mm) over the edge")
            .count(),
        1,
        "{text}"
    );
    let except = ["--except", "bed:block"];
    let wide = [&["check", "block.fcad", "width=300mm"][..], &except].concat();
    let (_, text) = folder.told(&wide);
    assert_has(&text, &["fails (excepted) bed:block"]);
}

#[test]
fn an_exception_that_names_no_requirement_is_an_error() {
    let folder = Folder::new("except", &[("block.fcad", BLOCK)]);
    let with = |id: &str, more: &[&str]| {
        folder.told(&[&["check", "block.fcad", "--except", id][..], more].concat())
    };
    assert_eq!(with("contact:block", &[]).0, 0);

    let (exit, text) = with("contact:blok", &[]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[unknown_exception]: no requirement of this design is named contact:blok",
            "hint: write --except contact:block",
            "refused: 1 exception names no requirement",
        ],
    );
    // one run tells about the wrong name and about the part
    let (_, text) = with("contact:blok", &["width=300mm"]);
    assert_has(
        &text,
        &[
            "fails bed:block: 22mm (should be at most 0mm) over the edge",
            "unknown_exception",
        ],
    );
    let (exit, text) = with("nonsense", &[]);
    assert_eq!(exit, 1);
    assert_has(&text, &["The requirements are ", "bed:block, "]);

    // also where all that the design needs is excepted
    let (exit, text) = with("contact:block", &["--except", "bed:blok", "--json"]);
    assert_eq!((exit, field(&text, "ok")), (1, "false"));
    assert_has(
        &text,
        &["\"unknown_exception\"", "write --except bed:block"],
    );
    let (exit, _) = folder.told(&[
        "export",
        "block.fcad",
        "--except",
        "contact:block",
        "--except",
        "bed:blok",
        "--out",
        "made",
    ]);
    assert_eq!(exit, 1);
    assert!(!folder.0.join("made").exists());
}

#[test]
fn both_ends_of_every_range_are_built() {
    let folder = Folder::new("ends", &[("block.fcad", BLOCK)]);
    let arguments = ["check", "block.fcad", "--ends"];
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "holds with width=4mm",
            "fails with width=300mm",
            "1 of 2 ends failed",
        ],
    );
    let small = BLOCK.replace("300mm", "200mm");
    fs::write(folder.0.join("block.fcad"), small).expect("a file");
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["holds with width=4mm", "holds with width=200mm", "\nok, "],
    );
}

#[test]
fn files_that_are_missing_or_no_files_are_told() {
    let folder = Folder::new("files", &[("letters.fcad", LETTERS), ("bad.fcad", "\u{0}")]);
    let (exit, text) = folder.told(&["check", "none.fcad"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[missing_file]: none.fcad cannot be read"]);
    let (exit, text) = folder.told(&["check", "none.fcad", "--json"]);
    assert_eq!(
        (exit, field(&text, "ok"), field(&text, "code")),
        (2, "false", "\"missing_file\"")
    );

    // the default lies beside the model, and the path of a caller goes from where they are
    let (exit, text) = folder.told(&["check", "letters.fcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[missing_file]",
            "letters.ttf",
            "from the folder of the model",
        ],
    );
    let (exit, text) = folder.told(&["check", "letters.fcad", "font=other.ttf"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "argument font=other.ttf",
            "from the folder where the command runs",
        ],
    );
    let (exit, _) = folder.told(&["export", "letters.fcad", "--out", "made"]);
    assert_eq!((exit, folder.0.join("made").exists()), (1, false));
    // a folder is no file, and neither is a device that never ends
    for path in [".", "/dev/zero"] {
        let (exit, text) = folder.told(&["check", "letters.fcad", &format!("font={path}")]);
        assert_eq!(exit, 1);
        assert_has(&text, &["error[missing_file]", "it is no file"]);
    }
    let (exit, text) = folder.told(&["check", "bad.fcad"]);
    assert_eq!(exit, 1, "{text}");
}

#[test]
fn a_refused_export_says_that_the_files_there_are_old() {
    let folder = Folder::new("export", &[("block.fcad", BLOCK)]);
    let arguments = ["export", "block.fcad", "width=300mm", "--out", "made"];
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert!(!text.contains("older"), "{text}");
    assert!(!folder.0.join("made").exists());
    fs::create_dir(folder.0.join("made")).expect("a folder");
    fs::write(folder.0.join("made/block.3mf"), "from before").expect("a file");
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &["nothing was written. Nobody can tell whether the files in made are of this design"],
    );
    let (_, text) = folder.told(&[&arguments[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"unknown\"");

    // a design that is right, and a place that takes no files, is no refusal of the model
    let (exit, text) = folder.told(&["export", "block.fcad", "--out", "block.fcad/made"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["failed: the files are not written"]);
}

#[test]
fn a_check_says_when_exported_files_are_stale() {
    let folder = Folder::new("stale", &[("My Block_2.fcad", BLOCK)]);
    let export = ["export", "My Block_2.fcad", "--out", "made"];
    let check = ["check", "My Block_2.fcad", "--out", "made"];
    assert!(!folder.told(&check).1.contains("stale"));
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    // the file with all plates has the name of the model, in letters that every system takes
    assert!(folder.0.join("made/my-block-2.3mf").exists(), "{text}");
    let stale = "The files in made are stale: they are not of this design";
    let (exit, text) = folder.told(&check);
    assert_eq!((exit, text.contains("stale")), (0, false), "{text}");

    // another size, another shape, and a report that somebody else wrote
    let (exit, text) = folder.told(&[&check[..], &["width=21mm"]].concat());
    assert_eq!((exit, text.contains(stale)), (0, true), "{text}");
    let taller = BLOCK
        .replace("height: 5mm", "height: 6mm")
        .replace("2.5mm)", "3mm)");
    fs::write(folder.0.join("My Block_2.fcad"), taller).expect("a file");
    let (exit, text) = folder.told(&check);
    assert_eq!((exit, text.contains(stale)), (0, true), "{text}");
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"stale\"");
    assert_has(&text, &["\"made/my-block-2.3mf\""]);
    assert_eq!(folder.told(&export).0, 0);
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"of_this_design\"");

    // files that somebody changed are never replaced, and are not those of another design
    fs::write(folder.0.join("made/parts/block.stl"), "by hand").expect("a file");
    let (exit, text) = folder.told(&check);
    assert_eq!((exit, text.contains("stale")), (0, false), "{text}");
    let changed = "changed made/parts/block.stl: somebody changed it since an export wrote it";
    assert_has(&text, &[changed]);
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"changed\"");
    assert_has(&text, &["\"changed\":[\"made/parts/block.stl\"]"]);
    // the same with another size, where all others are stale
    let (_, text) = folder.told(&[&check[..], &["width=21mm"]].concat());
    assert_has(&text, &[stale, changed, "stale made/my-block-2.3mf"]);
    assert!(!text.contains("stale made/parts/block.stl"), "{text}");
    // a model without a design has nothing to compare
    let (_, text) = folder.told(&[&check[..], &["width=bad"]].concat());
    assert_has(
        &text,
        &["Nobody can tell whether the files in made are of this design"],
    );
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &["error[not_ours]", "failed: the files are not written"],
    );
    let kept = fs::read_to_string(folder.0.join("made/parts/block.stl"));
    assert_eq!(kept.expect("a file"), "by hand");
}

/// What a kill leaves after the first file of another design is in its place, while the report still is of this one
#[test]
fn a_check_tells_files_that_a_killed_export_of_another_design_left() {
    let folder = Folder::new("killed", &[("block.fcad", BLOCK)]);
    let export = ["export", "block.fcad", "--out"];
    assert_eq!(folder.told(&[&export[..], &["made"]].concat()).0, 0);
    let wider = [&export[..], &["wider", "width=30mm"]].concat();
    assert_eq!(folder.told(&wider).0, 0);
    let [from, to] = ["wider", "made"].map(|own| folder.0.join(own));
    // an export writes the hashes of its files into the list before it moves the first one
    let list = ".print-files.json";
    let hash = |own: &Path| {
        let all = fs::read(own.join(list)).expect("the list");
        let all: Value = serde_json::from_slice(&all).expect("JSON");
        let files = all["files"].as_array().expect("files").iter();
        let mut own = files.filter(|file| file["path"] == "block.3mf");
        own.next().expect("the project")["sha256"][0]
            .as_str()
            .expect("a hash")
            .to_string()
    };
    let [new, old] = [&from, &to].map(|own| hash(own));
    let text = fs::read_to_string(to.join(list)).expect("the list");
    let both = text.replace(&format!("\"{old}\""), &format!("\"{new}\",\"{old}\""));
    assert_ne!(both, text);
    fs::write(to.join(list), both).expect("the list");
    fs::rename(from.join("block.3mf"), to.join("block.3mf")).expect("a file in its place");
    let check = ["check", "block.fcad", "--out", "made"];
    let (_, text) = folder.told(&check);
    assert_has(
        &text,
        &[
            "The files in made are stale: they are not of this design. Do not print them, and export again",
            "stale made/block.3mf: it is of another design or of an earlier state of this one",
        ],
    );
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"stale\"");
    assert_has(&text, &["\"stale\":[\"made/block.3mf\"]", "\"missing\":[]"]);

    // a file that is gone is nothing to print, and the others are right
    fs::remove_file(to.join("block.3mf")).expect("a file");
    let (_, text) = folder.told(&check);
    let missing = "missing made/block.3mf: an export wrote it and it is gone";
    assert_has(
        &text,
        &["The files in made are not complete. Export again", missing],
    );
    assert!(
        !text.contains("Do not print") && !text.contains("stale"),
        "{text}"
    );
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"incomplete\"");
    assert_has(&text, &["\"stale\":[]", "\"missing\":[\"made/block.3mf\"]"]);
}

/// Without a design nobody can compare files, but a folder without any holds nothing to print
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
    use std::os::unix::fs::PermissionsExt;

    let folder = Folder::new("unread", &[("bad.fcad", "model { design(parts: [none]) }")]);
    let made = folder.0.join("made");
    let state = || {
        let (exit, text) = folder.told(&["check", "bad.fcad", "--out", "made", "--json"]);
        assert_eq!(exit, 1, "{text}");
        let start = text.find("\"files_there\":").expect("the files there");
        ["state", "reason"].map(|name| field(&text[start..], name).to_string())
    };
    let nothing = ["\"nothing\"", "null"];
    assert_eq!(state(), nothing);
    fs::create_dir(&made).expect("a folder");
    assert_eq!(state(), nothing);

    fs::write(made.join("block.3mf"), "from before").expect("a file");
    let compared = "\"the model gives no design to compare them with\"";
    assert_eq!(state(), ["\"unknown\"", compared]);

    // the superuser can read any folder
    let mode = |mode| fs::set_permissions(&made, fs::Permissions::from_mode(mode));
    mode(0o000).expect("permissions");
    let is_closed = fs::read_dir(&made).is_err();
    let told = state();
    mode(0o755).expect("permissions");
    if is_closed {
        assert_eq!(told[0], "\"unknown\"");
        assert!(told[1].contains("the folder cannot be read"), "{told:?}");
    }
}

/// What a kill leaves in the list while an export with `--anew` replaces the files
#[test]
fn a_folder_whose_export_anew_was_killed_takes_only_another_one() {
    let folder = Folder::new("cut-off", &[("block.fcad", BLOCK)]);
    let export = ["export", "block.fcad", "--out", "made"];
    assert_eq!(folder.told(&export).0, 0);
    let list = folder.0.join("made/.print-files.json");
    let text = fs::read_to_string(&list).expect("the list");
    let mixed = text.replacen('{', "{\"is_mixed\": true,", 1);
    fs::write(&list, mixed).expect("the list");

    let hint = "hint: export with `--anew` once more, which replaces all of them that nobody changed by hand";
    let check = ["check", "block.fcad", "--out", "made"];
    let (exit, text) = folder.told(&check);
    assert_eq!(exit, 0, "{text}");
    let unknown = "Nobody can tell whether the files in made are of this design";
    assert_has(&text, &[unknown, hint]);
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"unknown\"");

    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["error[order_changed]", hint]);
    assert_eq!(text.matches("was cut off").count(), 1, "{text}");

    let (exit, text) = folder.told(&[&export[..], &["--anew"]].concat());
    assert_eq!(exit, 0, "{text}");
    assert_eq!(folder.told(&export).0, 0);
    let (_, text) = folder.told(&[&check[..], &["--json"]].concat());
    assert_eq!(field(&text, "state"), "\"of_this_design\"");
}

#[test]
fn a_part_that_is_gone_takes_its_files_along_only_when_asked() {
    let aside =
        "part(\"other\", box(width: 5mm, depth: 5mm, height: 5mm, center: (0mm, 20mm, 2.5mm))?)?";
    let two = BLOCK.replace(
        "part(\"block\", block)?",
        &format!("part(\"block\", block)?, {aside}"),
    );
    let folder = Folder::new("anew", &[("block.fcad", &two)]);
    let export = ["export", "block.fcad", "--out", "made"];
    let has_other = || folder.0.join("made/parts/other.stl").exists();
    let (exit, text) = folder.told(&export);
    assert_eq!((exit, has_other()), (0, true), "{text}");

    fs::write(folder.0.join("block.fcad"), BLOCK).expect("a file");
    let (exit, text) = folder.told(&export);
    assert_eq!((exit, has_other()), (0, true), "{text}");
    let left =
        "left made/parts/other.stl: it is of an earlier export, and this design no longer has it";
    assert_has(&text, &[left]);
    // a file that somebody changed stays, and may not be mixed with the new ones
    let assembled = folder.0.join("made/assembled/other.stl");
    fs::write(&assembled, "by hand").expect("a file");
    let anew = [&export[..], &["--anew"]].concat();
    let (exit, text) = folder.told(&anew);
    assert_eq!((exit, has_other()), (0, false), "{text}");
    assert!(folder.0.join("made/parts/block.stl").exists());
    assert_eq!(fs::read_to_string(&assembled).expect("a file"), "by hand");
    assert!(!text.contains("left made/parts"), "{text}");
    let left = "left made/assembled/other.stl: somebody changed it, so it stays. It belongs to the parts as they lay before";
    assert_has(&text, &[left, "do not open it together with the new files"]);
    let (_, text) = folder.told(&[&anew[..], &["--json"]].concat());
    assert_eq!(field(&text, "file"), "\"block.fcad\"");
    assert_has(&text, &["\"left\":[{\"file\":\"made/assembled/other.stl\""]);
}

/// Two blocks of 10 mm beside each other
const BLOCKS: &str = r#"//! Two blocks

/// From the middle of one to that of the other
input way: Length = 10.2mm in 0mm..=20mm
/// Wanted between them
input gap: Length = 0.2mm in 0.001mm..=1mm

fn build() -> Result<Design> {
    let a = part("a", box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 5mm))?)?
    let b = part("b", box(width: 10mm, depth: 10mm, height: 10mm, center: (way, 0mm, 5mm))?)?
    design(parts: [a, b], fits: [clearance(a, b, gap)?])
}
"#;

#[test]
fn a_fit_that_is_not_there_is_refused() {
    let folder = Folder::new("fits", &[("blocks.fcad", BLOCKS)]);
    let told = |sizes: &[&str]| folder.told(&[&["check", "blocks.fcad"], sizes].concat());
    let (exit, text) = told(&[]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["holds clearance:a+b: 0.2mm"]);

    // both in the same place
    let (exit, text) = told(&["way=0mm"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &["fails overlap:a+b: 1000mm3", "fails clearance:a+b: 0mm"],
    );

    // they touch
    let (exit, text) = told(&["way=10mm", "gap=0.03mm"]);
    assert_eq!(exit, 1);
    let hint = "hint: for clearance:a+b, move the faces of one of the two";
    assert_has(
        &text,
        &["holds overlap:a+b", "fails clearance:a+b: 0mm", hint],
    );
    assert!(!text.contains("--except"), "{text}");

    // no check of a gap this small could tell it from parts that touch
    let (exit, text) = told(&["gap=0.01mm"]);
    assert_eq!(exit, 1);
    assert_has(&text, &["error[no_gap]", "hint: ask for more than 0.02mm"]);
}

/// Two blocks whose corners are 50 mm apart
const PAIR: &str = r#"//! Two blocks

/// Of each block
input size: Length = 10mm in 1mm..=60mm

fn block(x: Length) -> Result<Solid> { box(width: size, depth: 10mm, height: 10mm, center: (x + size / 2, 5mm, 5mm)) }

fn build() -> Result<Design> {
    design(parts: [part("one", block(0mm)?)?, part("two", block(50mm)?)?])
}
"#;

#[test]
fn parts_that_overlap_are_told_with_the_place_and_get_no_files() {
    let folder = Folder::new("overlap", &[("pair.fcad", PAIR)]);
    // 10 x 10 x 10 mm are in both
    let (exit, text) = folder.told(&["check", "pair.fcad", "size=60mm"]);
    assert_eq!(exit, 1);
    let line = "fails overlap:one+two: 1000mm3 (should be at most 0mm3) of shared material in the finished object, inside 10 x 10 x 10 mm around (55, 5, 5) [evidence: bounded]\n";
    assert_has(&text, &[line, "refused: 1 of "]);
    for size in ["size=60mm", "size=0.5mm"] {
        let export = ["export", "pair.fcad", size, "--out", "bad", "--json"];
        let (exit, text) = folder.told(&export);
        assert_eq!((exit, field(&text, "ok")), (1, "false"), "{text}");
        assert!(!folder.0.join("bad").exists(), "{size}");
    }
    // the same blocks without the overlap do get theirs
    let (exit, text) = folder.told(&["export", "pair.fcad", "--out", "good"]);
    assert_eq!(exit, 0, "{text}");
    assert!(folder.0.join("good/pair.3mf").is_file());
}

#[test]
fn a_font_or_a_printer_that_is_none_is_refused() {
    let files = [
        ("letters.fcad", LETTERS),
        ("letters.ttf", "only words"),
        ("blocks.fcad", BLOCKS),
        ("words.json", r#"{"fits":{"sliding":0.25}}"#),
        (
            "wide.json",
            r#"{"format":"kit-printer","version":1,"name":"mine","fits_mm":{"sliding":0.25}}"#,
        ),
    ];
    let folder = Folder::new("fonts", &files);
    let (exit, text) = folder.told(&["check", "letters.fcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[bad_font]",
            "letters.fcad:4:7",
            "hint: use another font file",
        ],
    );

    let (exit, text) = folder.told(&["check", "blocks.fcad", "--printer", "words.json"]);
    assert_eq!(exit, 2);
    assert_has(
        &text,
        &["error[bad_printer_profile]: words.json", "\"fits\""],
    );
    let (exit, text) = folder.told(&["check", "blocks.fcad", "--printer", "wide.json"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["so they are defaults", "fits_mm.loose"]);
    assert!(!text.contains("fits_mm.sliding"), "{text}");
}

#[test]
fn the_formatter_changes_files_in_place_and_leaves_broken_ones() {
    let ugly = BLOCK.replace("(width, depth: 5mm", "( width,depth:5mm");
    let files = [
        ("ugly.fcad", &*ugly),
        ("block.fcad", BLOCK),
        ("broken.fcad", "fn {"),
    ];
    let folder = Folder::new("fmt", &files);
    let read = |name: &str| fs::read_to_string(folder.0.join(name)).expect("a file");
    assert_eq!(
        folder.told(&["fmt", "--check", "ugly.fcad", "block.fcad"]),
        (1, "would change: ugly.fcad\n".into())
    );
    assert_eq!(read("ugly.fcad"), ugly);
    assert_eq!(
        folder.told(&["fmt", "ugly.fcad", "block.fcad"]),
        (0, "formatted: ugly.fcad\n".into())
    );
    assert_eq!(read("ugly.fcad"), BLOCK);
    let (exit, text) = folder.told(&["fmt", "broken.fcad"]);
    assert_eq!(exit, 1);
    assert_has(&text, &["broken.fcad:1:"]);
    assert_eq!(read("broken.fcad"), "fn {");
}

#[cfg(unix)]
#[test]
fn the_formatter_replaces_a_file_whole_or_not_at_all() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let ugly = BLOCK.replace("(width, depth: 5mm", "( width,depth:5mm");
    let folder = Folder::new("whole", &[("real.fcad", &ugly)]);
    let real = folder.0.join("real.fcad");
    let mode = |path: &PathBuf, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("permissions");
    };
    let names = || fs::read_dir(&folder.0).expect("a folder").count();

    // no file may be made beside it, as on a full disk
    mode(&folder.0, 0o555);
    let (exit, text) = folder.told(&["fmt", "real.fcad"]);
    mode(&folder.0, 0o755);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[unwritable_file]: real.fcad: "]);
    assert_eq!(fs::read_to_string(&real).expect("a file"), ugly);

    mode(&real, 0o444);
    assert_eq!(folder.told(&["fmt", "real.fcad"]).0, 2);
    assert_eq!(fs::read_to_string(&real).expect("a file"), ugly);

    mode(&real, 0o640);
    symlink("real.fcad", folder.0.join("link.fcad")).expect("a link");
    assert_eq!(
        folder.told(&["fmt", "link.fcad"]),
        (0, "formatted: link.fcad\n".into())
    );
    assert_eq!(fs::read_to_string(&real).expect("a file"), BLOCK);
    let kept = fs::metadata(&real).expect("a file").permissions().mode();
    assert_eq!(kept & 0o777, 0o640);
    let link = fs::symlink_metadata(folder.0.join("link.fcad")).expect("a link");
    assert!(link.is_symlink());
    assert_eq!(names(), 2, "nothing is left beside them");
    assert_has(
        &folder.told(&["fmt", "none.fcad"]).1,
        &["error[missing_file]: none.fcad: "],
    );
}

#[test]
fn a_step_file_says_what_is_in_it() {
    let folder = Folder::new("listing", &[("wrong.step", "no such file")]);
    let motor = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../feruscad/tests/samples/motor.step"
    );
    let (exit, text) = folder.told(&["listing", motor]);
    assert_eq!(exit, 0);
    assert_has(
        &text,
        &[
            "2 bodies",
            "body 1 \"motor\": 42.3 x 42.3 x 60",
            "4 holes, each 2.5 wide",
        ],
    );
    let (exit, text) = folder.told(&["listing", motor, "plug", "--json"]);
    assert_eq!((exit, field(&text, "ok")), (0, "true"));
    assert_has(&text, &["6 x 16 x 10"]);
    assert!(!text.contains("4 holes"), "{text}");
    let (exit, text) = folder.told(&["listing", motor, "gear"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[not_found]", "\"plug\"", "hint: "]);
    let (exit, text) = folder.told(&["listing", "wrong.step", "--json"]);
    assert_eq!((exit, field(&text, "ok")), (2, "false"));
    assert_eq!(folder.told(&["listing", "none.step"]).0, 2);
}

#[test]
fn codes_and_calls_can_be_looked_up() {
    let folder = Folder::new("look", &[]);
    let (exit, text) = folder.told(&["explain", "error[open_path]:"]);
    assert_eq!(exit, 0);
    assert_has(&text, &["open_path: ", "wrong:", "right:", ".close()?"]);
    let (exit, text) = folder.told(&["explain", "nonsense"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["there is no code nonsense"]);
    let (exit, text) = folder.told(&["calls", "extrude"]);
    assert_eq!(exit, 0);
    assert_has(&text, &["extrude(drawing: Drawing, height: Length"]);
    let (exit, text) = folder.told(&["calls", "Loop"]);
    assert_eq!(exit, 0);
    assert_has(
        &text,
        &[
            "circle(radius: Length, at: Option<Point2>) -> Result<Loop>",
            "extrude(",
        ],
    );
    // as a model writes it
    let (exit, text) = folder.told(&["calls", "printer.hole"]);
    assert_eq!(exit, 0);
    assert_has(
        &text,
        &["hole(printer: Printer, diameter: Length) -> Length"],
    );
    let (exit, text) = folder.told(&["calls", "fillet_edges"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["drawing.rounded(1mm)?"]);
    assert_eq!(folder.told(&["calls", "body.zzz(..)"]).0, 2);
    let (exit, text) = folder.told(&["calls", "zzz"]);
    assert_eq!(exit, 2);
    assert_has(
        &text,
        &[
            "no call has \"zzz\" in its name or its text",
            "`feruscad guide recipes.md`",
        ],
    );
    assert_eq!(folder.told(&["guide", "recipes.md"]).0, 0);

    // which values need their names
    let (_, text) = folder.told(&["calls", "blend"]);
    assert_has(
        &text,
        &["\n    values without names go in this order, and always by name: radius, cell\n"],
    );
    let (_, text) = folder.told(&["calls", "circle"]);
    assert_has(&text, &["\n    always by name: radius\n"]);
    let (_, text) = folder.told(&["calls", "circle", "--json"]);
    assert_has(&text, &[r#""always_named":["radius"],"in_order":false"#]);

    // names come first, and then the calls that tell of it in their text
    let (exit, text) = folder.told(&["calls", "thread"]);
    assert_eq!(exit, 0);
    let (named, told) = text
        .split_once("\nThe text of these has the word too:\n")
        .expect("both");
    assert_has(named, &["threaded_rod("]);
    let of = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|line| !line.starts_with(' '));
        lines.map(str::to_owned).collect()
    };
    let (named, told) = (of(named), of(told));
    let has_name = |own: &String| {
        let name = own.split(['(', ':']).next().unwrap_or_default();
        let name = name.rsplit('.').next().unwrap_or_default();
        name.to_lowercase().contains("thread")
    };
    assert!(named.iter().all(has_name), "{named:?}");
    assert!(!told.is_empty() && !told.iter().any(has_name), "{told:?}");
    let (_, json) = folder.told(&["calls", "thread", "--json"]);
    let json: Value = serde_json::from_str(&json).expect("one JSON object");
    for (field, all) in [("calls", named), ("mentions", told)] {
        assert_eq!(json[field].as_array().map(Vec::len), Some(all.len()));
    }
}

#[test]
fn a_split_part_says_what_it_prints_as() {
    let folder = Folder::new("pieces", &[("block.fcad", RESTS)]);
    let (_, text) = folder.told(&["check", "block.fcad"]);
    assert_has(
        &text,
        &[
            "part long: size (100mm, 20mm, 10mm)",
            "piece long-1: prints on plate 1 with size (50mm, 20mm, 10mm), volume 9470.586mm3",
            "piece long-pin-2: prints on plate 1 with size (5mm, 5mm, 24mm), volume 466.24mm3",
        ],
    );
    // the other part prints as it is, so only the JSON lists it once more
    assert!(!text.contains("piece block"), "{text}");
    let (_, json) = folder.told(&["check", "block.fcad", "--json"]);
    let block = r#"{"name":"block","plate":1,"size_mm":[20,5,5],"volume_mm3":500}"#;
    assert_has(&json, &[block]);
}

/// Two blocks with 0.4 mm between them, one of which a bearing lets go to each side
const LOOSE: &str = r#"//! Two blocks

/// How far the bearing lets the second one go
input worn: Length = 0.1mm in 0mm..=1mm

fn build() -> Result<Design> {
    let block = box(width: 10mm, depth: 10mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let frame = part("frame", block)?
    let slide = part("slide", block.moved((10.4mm, 0mm, 0mm))?)?
    let loose = play_of([slide], sources: [Z.bearing_play(radial: worn)?])?
    let clear = [frame, slide].keeps_clear_with_play(least: 0.2mm, play: [loose])?
    design(parts: [frame, slide], requirements: [clear])
}
"#;

#[test]
fn a_clearance_with_play_tells_a_program_what_it_rests_on() {
    let folder = Folder::new("loose", &[("loose.fcad", LOOSE)]);
    let evidence = |size: &str| {
        let (_, json) = folder.told(&["check", "loose.fcad", size, "--json"]);
        let answer: Value = serde_json::from_str(&json).expect("one JSON object");
        let mut all = answer["report"]["answers"]
            .as_array()
            .expect("answers")
            .iter();
        let own = all.find(|own| own.get("play_evidence").is_some());
        let own = own.expect("an answer with evidence");
        (own["verdict"].clone(), own["play_evidence"].clone())
    };
    let (verdict, proven) = evidence("worn=0.1mm");
    assert_eq!(verdict, "holds");
    assert_eq!(
        (&proven["kind"], &proven["is_proven"]),
        (&"proven".into(), &true.into())
    );
    assert_eq!(proven["proven_min_gap_mm"], 0.3);

    let (verdict, clash) = evidence("worn=0.5mm");
    assert_eq!(verdict, "fails");
    assert_eq!(
        (&clash["kind"], &clash["is_proven"]),
        (&"collides".into(), &false.into())
    );
    let pose = &clash["pose"][0];
    assert_eq!(pose["part"], "slide");
    assert_eq!(pose["shift_mm"][0], -0.5);
    // they go 0.1 mm into each other, over a side of 10 mm by 10 mm
    assert_eq!(clash["shared_mm3"], 10);
    assert!(clash.get("drive").is_none() && pose["turn_axis"].is_null());
}

#[test]
fn a_wrong_argument_is_told_in_json_too() {
    let folder = Folder::new("misused", &[("block.fcad", BLOCK)]);
    for (arguments, told) in [
        (&["check", "block.fcad", "width"][..], "width"),
        (&["check", "block.fcad", "--seconds", "0"], "--seconds"),
        (&["check", "block.fcad", "--nope"], "--nope"),
        (&["check"], "required"),
        (&["nope"], "nope"),
    ] {
        let output = folder.run(&[arguments, &["--json"]].concat());
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        let text = String::from_utf8(output.stdout).expect("text");
        assert_eq!(text.lines().count(), 1, "{text}");
        let answer: Value = serde_json::from_str(&text).expect("one JSON object");
        assert_eq!(answer["ok"], false);
        let problem = &answer["problems"][0];
        assert_eq!(problem["code"], "bad_command");
        let message = problem["message"].as_str().expect("a message");
        assert!(message.contains(told), "{message}");

        // for a person it stays as it is
        let output = folder.run(arguments);
        assert_eq!(output.status.code(), Some(2), "{output:?}");
        assert!(output.stdout.is_empty(), "{output:?}");
        assert!(!output.stderr.is_empty(), "{output:?}");
    }
    let help = folder.run(&["check", "--help", "--json"]);
    assert_eq!(help.status.code(), Some(0), "{help:?}");
}

#[test]
fn a_step_file_holds_the_finished_object_for_a_cad_program() {
    let round = BLOCK.replace(
        "box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?",
        "cylinder(radius: width / 2, height: 5mm, at: (0mm, 0mm, 0mm))?",
    );
    let folder = Folder::new("step", &[("disk.fcad", &round), ("old.step", "old")]);
    let export = ["export", "disk.fcad", "--step", "old.step"];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["wrote old.step: 1 body, 3 faces, 1 exact curve\n"]);
    let (_, json) = folder.told(&[&export[..], &["--json"]].concat());
    let told =
        r#""step":{"file":"old.step","bodies":1,"faces":3,"exact_curves":1,"faceted_curves":0,"#;
    assert_has(&json, &[told]);
    let (_, listing) = folder.told(&["listing", "old.step"]);
    assert_has(&listing, &["block"]);

    // no other file is taken, and one that cannot be written is told
    let slip = folder.run(&["export", "disk.fcad", "--step", "disk.fcad"]);
    assert_eq!(slip.status.code(), Some(2));
    let kept = fs::read_to_string(folder.0.join("disk.fcad")).expect("the model");
    assert_eq!(kept, round);
    let nowhere = [
        "export",
        "disk.fcad",
        "--out",
        "new",
        "--step",
        "none/disk.step",
    ];
    let (exit, text) = folder.told(&nowhere);
    assert!(!folder.0.join("new/disk.3mf").exists());
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "STEP file none/disk.step",
            "name a file in a folder that is there",
            "failed: the files are not written, ",
        ],
    );

    // a design that is refused leaves the file as it was
    let before = fs::read_to_string(folder.0.join("old.step")).expect("a file");
    let (exit, _) = folder.told(&[&export[..], &["width=290mm"]].concat());
    assert_eq!(exit, 1);
    let after = fs::read_to_string(folder.0.join("old.step")).expect("a file");
    assert!(before == after, "the file is of the design before");
}

#[test]
fn a_step_file_tells_which_faces_nobody_can_measure() {
    let oval = BLOCK.replace(
        "box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?",
        "ellipse(radius_x: width / 2, radius_y: 6mm)?.extrude(5mm)?",
    );
    let folder = Folder::new("facets", &[("oval.fcad", &oval)]);
    let export = ["export", "oval.fcad", "--step", "oval.stp"];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "0 exact curves. 1 curved face is flat facets, so no program can read a size from that\n",
        ],
    );
    let (_, json) = folder.told(&[&export[..], &["--json"]].concat());
    assert_has(&json, &[r#""exact_curves":0,"faceted_curves":1,"#]);
}

#[test]
fn a_picture_that_stays_is_a_note_and_no_failure() {
    let folder = Folder::new("pictures", &[("block.fcad", BLOCK)]);
    let export = ["export", "block.fcad", "--out", "made"];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["pictures/overview.png\n", "viewer.html\n"]);
    assert!(!text.contains("note: "), "{text}");

    let picture = folder.0.join("made/pictures/overview.png");
    fs::write(&picture, "drawn over by hand").expect("a file");
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["note: pictures/overview.png: it was not written"]);
    assert!(!text.contains("wrote made/pictures/overview.png"), "{text}");
    let (_, json) = folder.told(&[&export[..], &["--json"]].concat());
    assert_has(
        &json,
        &[r#""notes":["pictures/overview.png: it was not written"#],
    );
    let kept = fs::read_to_string(&picture).expect("the picture");
    assert_eq!(kept, "drawn over by hand");

    let viewer = folder.0.join("made/viewer.html");
    fs::write(&viewer, "<!-- edited viewer -->").expect("a file");
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["note: viewer.html: it was not written"]);
    assert!(!text.contains("wrote made/viewer.html"), "{text}");
    assert_eq!(
        fs::read_to_string(&viewer).expect("the viewer"),
        "<!-- edited viewer -->"
    );
}

/// A plate with a red top, which is `BODY`
const TILE: &str = r#"//! A tile

fn build() -> Result<Design> {
    let white = filament(slot: 1, name: "white", color: rgb(255, 255, 255))?
    let red = filament(slot: 2, name: "red", color: rgb(200, 20, 20))?
    let plate = box(width: 40mm, depth: 20mm, height: 3mm, center: (0mm, 0mm, 0mm))?
    let shape = plate.painted().with_color(rgb(255, 255, 255))?
    let shape = shape.with_face_color(faces().facing(Z), rgb(200, 20, 20))?
    design(parts: [part_of_bodies("tile", [BODY])?])
}
"#;

#[test]
fn the_filaments_of_painted_faces_are_told_beside_the_one_of_the_body() {
    let painted = TILE.replace("BODY", r#"painted_body("tile", shape, [red, white])?"#);
    let plain = TILE.replace("BODY", r#"body("tile", shape.solid(), red)?"#);
    let folder = Folder::new(
        "tile",
        &[("painted.fcad", &painted), ("plain.fcad", &plain)],
    );
    let (exit, text) = folder.told(&["check", "painted.fcad", "--json"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[r#""filament":"white","filaments":["red","white"]"#],
    );
    let (exit, text) = folder.told(&["check", "plain.fcad", "--json"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &[r#""filament":"red","low_mm""#]);
}

#[test]
fn a_failure_without_an_answer_is_a_warning_and_the_files_are_written() {
    let steps = "    let holes = for i in 0..=1 { circle(radius: i * 2mm) }
    dbg(holes[1]?.area())
    design(parts: [part(\"block\", block)?], requirements: [])";
    let text = BLOCK.replace(
        "    design(parts: [part(\"block\", block)?], requirements: [])",
        steps,
    );
    let folder = Folder::new("unanswered", &[("block.fcad", &text)]);
    let (exit, text) = folder.told(&["export", "block.fcad", "--out", "made"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "warning[unanswered_failure]: this step failed, and nothing answered it",
            "circle(radius: i * 2mm)",
            "\nok, ",
        ],
    );
    assert!(folder.0.join("made/block.3mf").exists(), "{text}");
    let (exit, json) = folder.told(&["check", "block.fcad", "--json"]);
    assert_eq!(exit, 0, "{json}");
    assert_has(
        &json,
        &[r#""code":"unanswered_failure""#, r#""severity":"warning""#],
    );
    // a check that failed is an error, and there is no file
    let text = BLOCK.replace(
        "    design(parts: [part(\"block\", block)?], requirements: [])",
        "    let _ = ensure(1mm > 2mm, \"the wall is too thin\")
    design(parts: [part(\"block\", block)?], requirements: [])",
    );
    let folder = Folder::new("unanswered-check", &[("block.fcad", &text)]);
    let (exit, text) = folder.told(&["export", "block.fcad", "--out", "made"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "error[unanswered_check]: this check failed, and nothing answered it: the wall is too thin",
        ],
    );
    assert!(!folder.0.join("made").exists(), "{text}");
}

#[test]
fn one_text_gives_the_same_errors_in_every_process() {
    // each of them could be told in more than one way: which type holds itself, the order of the enums that have a case, and which
    // of two names that are as near is meant
    let build = "fn build() -> Result<Design> {
    let own = VALUE
    design(parts: [part(\"block\", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}
";
    let types = "struct Alpha { b: Option<Beta> }\nstruct Beta { a: Option<Alpha> }\n";
    let cases = "enum One { Same }\nenum Two { Same }\nenum Three { Same }\n";
    let names = "let sizeb = 1mm\nlet sizec = 2mm\nlet sized = 3mm\n";
    let calls = "fn quuxb() -> Int { 1 }\nfn quuxc() -> Int { 2 }\nfn quuxd() -> Int { 3 }\n";
    let near_types = "struct Lidb { x: Int }\nstruct Lidc { x: Int }\nstruct Lidd { x: Int }\nfn w(_own: Lida) -> Int { 1 }\n";
    let files = [
        ("types.fcad", types, "1", "`Alpha` holds itself"),
        (
            "cases.fcad",
            cases,
            ".Same",
            "write `One.Same` or `Two.Same` or `Three.Same`",
        ),
        ("names.fcad", names, "sizea", "`sizeb`"),
        ("calls.fcad", calls, "quuxa()", "`quuxb`"),
        ("near.fcad", near_types, "1", "`Lidb`"),
    ]
    .map(|(file, items, value, first)| {
        let text = format!("//! Two ways\n\n{items}{}", build.replace("VALUE", value));
        (file, text, first)
    });
    let written: Vec<(&str, &str)> = files.iter().map(|own| (own.0, own.1.as_str())).collect();
    let folder = Folder::new("same-errors", &written);
    // without the time at the end
    let errors = |file: &str| {
        let (exit, text) = folder.told(&["check", file]);
        assert_eq!(exit, 1, "{text}");
        let (errors, _) = text.rsplit_once(", checked in").expect("it says its time");
        errors.to_string()
    };
    for (file, _, first) in &files {
        let first_time = errors(file);
        assert_has(&first_time, &[first]);
        for _ in 0..15 {
            assert_eq!(errors(file), first_time);
        }
    }
}

#[test]
fn existing_bcad_models_check_export_and_format_identically_to_fcad() {
    let model = BLOCK.replace("300mm", "200mm");
    let ugly = model.replace("(width, depth: 5mm", "( width,depth:5mm");
    let folder = Folder::new(
        "bcad-compat",
        &[
            ("widget.fcad", &model),
            ("widget.bcad", &model),
            ("ugly.fcad", &ugly),
            ("ugly.bcad", &ugly),
        ],
    );

    // check and check --ends succeed without warnings and yield the same digest and geometry
    let (exit_fcad, text_fcad) = folder.told(&["check", "widget.fcad"]);
    let (exit_bcad, text_bcad) = folder.told(&["check", "widget.bcad"]);
    assert_eq!((exit_fcad, exit_bcad), (0, 0), "{text_fcad}\n{text_bcad}");
    assert!(!text_fcad.contains("warning"), "{text_fcad}");
    assert!(!text_bcad.contains("warning"), "{text_bcad}");
    assert_eq!(folder.told(&["check", "widget.bcad", "--ends"]).0, 0);

    let (exit_j_fcad, json_fcad) = folder.told(&["check", "widget.fcad", "--json"]);
    let (exit_j_bcad, json_bcad) = folder.told(&["check", "widget.bcad", "--json"]);
    assert_eq!((exit_j_fcad, exit_j_bcad), (0, 0));
    assert_eq!(field(&json_fcad, "ok"), "true");
    assert_eq!(field(&json_bcad, "ok"), "true");
    assert_eq!(field(&json_fcad, "digest"), field(&json_bcad, "digest"));
    assert_eq!(
        field(&json_fcad, "volume_mm3"),
        field(&json_bcad, "volume_mm3")
    );
    assert_eq!(field(&json_bcad, "file"), "\"widget.bcad\"");

    // export writes identical slicer files, STLs, metadata, and report
    let (exit_e_fcad, text_e_fcad) = folder.told(&["export", "widget.fcad", "--out", "out-fcad"]);
    let (exit_e_bcad, text_e_bcad) = folder.told(&["export", "widget.bcad", "--out", "out-bcad"]);
    assert_eq!(exit_e_fcad, 0, "{text_e_fcad}");
    assert_eq!(exit_e_bcad, 0, "{text_e_bcad}");
    for rel in [
        "widget.3mf",
        "plate-1.3mf",
        "assembly.3mf",
        "parts/block.stl",
        "assembled/block.stl",
        "parts.json",
        "part-order.json",
        "report.json",
    ] {
        let from_fcad = fs::read(folder.0.join("out-fcad").join(rel)).expect(rel);
        let from_bcad = fs::read(folder.0.join("out-bcad").join(rel)).expect(rel);
        assert_eq!(from_bcad, from_fcad, "exported {rel} differs for .bcad");
    }

    // fmt --check and fmt behave identically on .bcad and .fcad
    assert_eq!(
        folder.told(&["fmt", "--check", "ugly.bcad"]),
        (1, "would change: ugly.bcad\n".into())
    );
    assert_eq!(
        folder.told(&["fmt", "ugly.fcad", "ugly.bcad"]),
        (0, "formatted: ugly.fcad\nformatted: ugly.bcad\n".into())
    );
    let formatted_fcad = fs::read_to_string(folder.0.join("ugly.fcad")).expect("fcad");
    let formatted_bcad = fs::read_to_string(folder.0.join("ugly.bcad")).expect("bcad");
    assert_eq!(formatted_bcad, model);
    assert_eq!(formatted_bcad, formatted_fcad);
    assert_eq!(
        folder.told(&["fmt", "--check", "ugly.bcad"]),
        (0, String::new())
    );
}

#[test]
fn pre_rename_bloodcad_export_folder_is_recognized_as_current() {
    let model = BLOCK.replace("300mm", "200mm");
    let folder = Folder::new("legacy-out", &[("widget.bcad", &model)]);
    let (exit, text) = folder.told(&["export", "widget.bcad", "--out", "out-legacy"]);
    assert_eq!(exit, 0, "{text}");

    let report_path = folder.0.join("out-legacy/report.json");
    let report = fs::read_to_string(&report_path).expect("report");
    assert!(report.contains("\"format\": \"feruscad-report\""));
    let legacy = report
        .replacen(
            "\"format\": \"feruscad-report\"",
            "\"format\": \"bloodcad-report\"",
            1,
        )
        .replacen("\"version\": 2", "\"version\": 1", 1);
    fs::write(&report_path, &legacy).expect("legacy report");
    // simulate an archive copied without .print-files.json so the report format and digest govern
    fs::remove_file(folder.0.join("out-legacy/.print-files.json")).expect("list");

    let (exit, text) = folder.told(&["check", "widget.bcad", "--out", "out-legacy"]);
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("stale"), "{text}");
    assert!(!text.contains("changed"), "{text}");
    assert!(!text.contains("Nobody can tell"), "{text}");

    let (exit_json, json) = folder.told(&["check", "widget.bcad", "--out", "out-legacy", "--json"]);
    assert_eq!(exit_json, 0, "{json}");
    assert_eq!(field(&json, "state"), "\"of_this_design\"", "{json}");
}

/// A plate with a counterbored hole through it, a blind one, two pockets, a round boss and two posts
const FEATURES: &str = r#"//! A plate with holes

fn build() -> Result<Design> {
    let plate = box(width: 60mm, depth: 30mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let plate = plate.drill(at: (-20mm, 0mm, 10mm), way: -Z, radius: 2.25mm, head: .Counterbore(radius: 4mm, depth: 4.4mm))?
    let plate = plate.drill(at: (0mm, 0mm, 10mm), way: -Z, radius: 1.5mm, depth: 7mm)?
    let plate = plate.join(cylinder(radius: 4mm, height: 9mm, at: (20mm, 0mm, 5mm))?)?
    let six = regular(sides: 6, across: 7mm, at: (-10mm, 8mm))?
    let long = rectangle(width: 12mm, height: 5mm, at: (12mm, -8mm))?
    let plate = plate.cut_all([six.extrude(4mm)?.moved(Z * 7mm)?, long.extrude(4mm)?.moved(Z * 7mm)?])?
    let plate = plate.join(regular(sides: 6, across: 6mm, at: (5mm, 9mm))?.extrude(9mm)?.moved(Z * 5mm)?)?
    let plate = plate.join(rectangle(width: 8mm, height: 4mm, at: (-20mm, -10mm))?.extrude(9mm)?.moved(Z * 5mm)?)?
    design(parts: [part("plate", plate)?])
}
"#;

#[test]
fn a_check_lists_the_holes_of_each_part_when_asked() {
    let folder = Folder::new("features", &[("plate.fcad", FEATURES)]);
    let (exit, text) = folder.told(&["check", "plate.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("features of"), "{text}");
    let (exit, text) = folder.told(&["check", "plate.fcad", "--features"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "features of plate:\n",
            "  hole, 4.5 mm, through, 10 mm long, counterbore 8 mm wide and 4.4 mm deep, at (-20, 0, 10) along -z\n",
            "  hole, 3 mm, blind, 7 mm deep, flat floor, at (0, 0, 10) along -z\n",
            "  boss, 8 mm, 4 mm high, at (20, 0, 10) along z\n",
            "  thinnest wall: 3mm from ",
        ],
    );

    let read = |args: &[&str]| {
        let (exit, text) = folder.told(args);
        assert_eq!(exit, 0, "{text}");
        serde_json::from_str::<serde_json::Value>(&text).expect("one JSON object")
    };
    let all = read(&["check", "plate.fcad", "--json"]);
    assert!(all["features"].is_null());
    let all = read(&["check", "plate.fcad", "--features", "--json"]);
    let body = &all["features"][0]["bodies"][0];
    assert_eq!(all["features"][0]["name"], "plate");
    let of = |kind: &str| -> Vec<&serde_json::Value> {
        let own = body["features"].as_array().expect("a list");
        own.iter().filter(|own| own["kind"] == kind).collect()
    };
    let holes = of("hole");
    assert_eq!(holes.len(), 2);
    let wide = holes
        .iter()
        .find(|own| own["through"] == true)
        .expect("the one that goes through");
    assert_eq!(wide["diameter_mm"], 4.5);
    assert_eq!(wide["mouth"]["kind"], "counterbore");
    assert_eq!(wide["mouth"]["diameter_mm"], 8);
    assert_eq!(wide["mouth"]["depth_mm"], 4.4);
    let blind = holes
        .iter()
        .find(|own| own["through"] == false)
        .expect("the blind one");
    assert_eq!(blind["diameter_mm"], 3);
    assert_eq!(blind["depth_mm"], 7);
    assert_eq!(of("boss")[0]["diameter_mm"], 8);
    // the outline of a pocket and a post comes as numbers too
    let shapes = |kind: &str| -> Vec<String> {
        let mut own: Vec<String> = of(kind)
            .iter()
            .map(|own| own["shape"].to_string())
            .collect();
        own.sort();
        own
    };
    assert_eq!(
        shapes("pocket"),
        [
            r#"{"across_mm":7,"kind":"regular","sides":6}"#,
            r#"{"kind":"rectangle","length_mm":12,"width_mm":5}"#,
        ]
    );
    assert_eq!(
        shapes("post"),
        [
            r#"{"across_mm":6,"kind":"regular","sides":6}"#,
            r#"{"kind":"rectangle","length_mm":8,"width_mm":4}"#,
        ]
    );
    // no direction has a zero below zero
    for own in body["features"].as_array().expect("a list") {
        assert!(!own["along"].to_string().contains("-0"), "{own}");
    }
    assert!(body["problem"].is_null() && body["wall_problem"].is_null());
    let wall = body["thinnest_wall"]["size_mm"].as_f64().expect("a size");
    assert!((wall - 3.0).abs() < 1e-6, "{wall}");
}

/// Two plates of 112 mm, which lie on one bed side by side without a margin
const WIDE: &str = r#"//! Two wide blocks

fn build() -> Result<Design> {
    let a = part("a", box(width: 112mm, depth: 200mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?
    let b = part("b", box(width: 112mm, depth: 200mm, height: 5mm, center: (200mm, 0mm, 2.5mm))?)?
    design(parts: [a, b])
}
"#;

#[test]
fn a_new_margin_needs_a_new_layout_and_says_what_moved() {
    let folder = Folder::new("layout", &[("wide.fcad", WIDE)]);
    let export = |more: &[&str]| {
        let start = ["export", "wide.fcad", "--out", "made"];
        folder.told(&[&start[..], more].concat())
    };
    let ids = || {
        let order = fs::read_to_string(folder.0.join("made/part-order.json")).expect("a file");
        let order: Value = serde_json::from_str(&order).expect("JSON");
        let parts = order["parts"].as_array().expect("a list").iter();
        let parts = parts.map(|p| (p["id"].to_string(), p["plate"].to_string()));
        parts.collect::<Vec<_>>()
    };
    let pairs = |plates: [&str; 2]| {
        let all = [("\"a\"", plates[0]), ("\"b\"", plates[1])];
        all.map(|(id, plate)| (id.to_owned(), plate.to_owned()))
    };
    let (exit, text) = export(&["--json"]);
    assert_eq!(
        (exit, field(&text, "layout")),
        (0, "\"preserve\""),
        "{text}"
    );
    assert_has(&text, &["\"moved\":[]"]);
    assert_eq!(ids(), pairs(["1", "1"]));

    let margin = ["--bed-margin", "15"];
    for more in [&[][..], &["--layout", "preserve"]] {
        let (exit, text) = export(&[&margin[..], more].concat());
        assert_eq!(exit, 2, "{text}");
        assert_has(&text, &["export with the layout repack"]);
        assert_eq!(ids(), pairs(["1", "1"]));
    }
    let (exit, text) = export(&[&margin[..], &["--layout", "repack"]].concat());
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["layout repack: 2 parts moved, and each kept its place in the list\n"],
    );
    assert_eq!(text.matches("\nmoved ").count(), 2, "{text}");
    assert_eq!(ids(), pairs(["1", "2"]));
    // the margin stays with the caller, and without it all goes back
    let (exit, text) = export(&["--layout", "repack", "--json"]);
    assert_eq!((exit, field(&text, "layout")), (0, "\"repack\""), "{text}");
    let told: Value = serde_json::from_str(&text).expect("JSON");
    let moved = told["export"]["moved"].as_array().expect("a list");
    assert_eq!(moved.len(), 2);
    assert_eq!(moved[1]["part"], "b");
    assert_eq!(moved[1]["slot"], 2);
    assert_eq!(moved[1]["from"]["plate"], 2);
    assert_eq!(moved[1]["to"]["plate"], 1);

    // both names of a fresh start go together, and nothing else goes with it
    for more in [&["--anew"][..], &["--anew", "--layout", "regenerate"]] {
        let (exit, text) = export(&[more, &["--json"]].concat());
        assert_eq!(
            (exit, field(&text, "layout")),
            (0, "\"regenerate\""),
            "{text}"
        );
    }
    for other in ["preserve", "repack"] {
        for command in ["export", "ready"] {
            let args = [command, "wide.fcad", "--anew", "--layout", other];
            let refused = folder.run(&args);
            assert_eq!(refused.status.code(), Some(2));
            let text = String::from_utf8(refused.stderr).expect("text");
            let wanted = format!("'--anew' cannot be used with '--layout {other}'");
            assert_has(&text, &[&wanted]);
            let (exit, text) = folder.told(&[&args[..], &["--json"]].concat());
            assert_eq!((exit, field(&text, "ok")), (2, "false"), "{text}");
        }
    }
    let (exit, _) = export(&["--layout", "shuffle", "--json"]);
    assert_eq!(exit, 2);
}

#[test]
fn a_new_layout_tells_the_same_places_as_its_report_and_which_plate_somebody_changed() {
    let folder = Folder::new("layout-left", &[("wide.fcad", WIDE)]);
    let export = |more: &[&str]| {
        let start = ["export", "wide.fcad", "--out", "made"];
        folder.told(&[&start[..], more].concat())
    };
    let repack = ["--layout", "repack"];
    assert_eq!(export(&["--bed-margin", "15"]).0, 0);
    let plate = folder.0.join("made/plate-2.3mf");
    fs::write(&plate, "mine").expect("a file");
    let (exit, text) = export(&[&repack[..], &["--json"]].concat());
    assert_eq!(exit, 0, "{text}");
    let told: Value = serde_json::from_str(&text).expect("JSON");
    let report = fs::read_to_string(folder.0.join("made/report.json")).expect("a file");
    let report: Value = serde_json::from_str(&report).expect("JSON");
    let moved = told["export"]["moved"].as_array().expect("a list");
    assert_eq!(moved.len(), 2);
    for (own, other) in moved
        .iter()
        .zip(report["moved"].as_array().expect("a list"))
    {
        assert_eq!((&own["part"], &own["slot"]), (&other["id"], &other["slot"]));
        for at in ["from", "to"] {
            let (own, other) = (&own[at], &other[at]);
            assert_eq!(
                (&own["plate"], &own["is_turned"]),
                (&other["plate"], &other["is_turned"])
            );
            // one of them writes 0 and the other 0.0
            let spot = |at: &Value| [0, 1].map(|i| at["spot_mm"][i].as_f64().expect("a number"));
            assert_eq!(spot(own).map(f64::to_bits), spot(other).map(f64::to_bits));
        }
    }
    // the plate is gone from the design, and stays only since somebody changed it
    let left = told["export"]["left"].as_array().expect("a list");
    assert_eq!(left.len(), 1, "{left:?}");
    let meaning = left[0]["text"].as_str().expect("text");
    assert!(
        meaning.starts_with("somebody changed it, so it stays"),
        "{meaning}"
    );
    assert_eq!(fs::read(&plate).expect("a file"), b"mine");
}
