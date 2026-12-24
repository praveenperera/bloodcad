//! The command as a caller meets it: exit codes, words and files

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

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

/// A folder of its own that goes away with the test
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let path = std::env::temp_dir().join(format!("bloodcad-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).expect("a folder");
        for (name, text) in files {
            fs::write(path.join(name), text).expect("a file");
        }
        Self(path)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bloodcad"))
            .args(arguments)
            .current_dir(&self.0)
            .output()
            .expect("the command runs")
    }

    /// The exit code and what it prints
    fn told(&self, arguments: &[&str]) -> (i32, String) {
        let output = self.run(arguments);
        assert!(output.stderr.is_empty(), "{output:?}");
        let text = String::from_utf8(output.stdout).expect("text");
        (output.status.code().expect("an exit code"), text)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The text of a field in one line of JSON
fn field<'a>(json: &'a str, name: &str) -> &'a str {
    let start = json.find(&format!("\"{name}\":")).expect("the field") + name.len() + 3;
    let rest = &json[start..];
    &rest[..rest.find([',', '}']).expect("its end")]
}

fn assert_has(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "no {part:?} in\n{text}");
    }
}

#[test]
fn a_size_comes_from_the_caller_in_any_unit() {
    let folder = Folder::new("size", &[("block.bcad", BLOCK)]);
    let check = |size: &str| folder.told(&["check", "block.bcad", size, "--json"]).1;
    let (cm, mm) = (check("width=6cm"), check("width=60mm"));
    assert_eq!(field(&cm, "volume_mm3"), "1500");
    assert_eq!(field(&cm, "digest"), field(&mm, "digest"));
    assert_ne!(field(&cm, "digest"), field(&check("width=61mm"), "digest"));
}

#[test]
fn a_wrong_size_is_refused_with_what_to_write() {
    let folder = Folder::new("wrong", &[("block.bcad", BLOCK)]);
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
        let (exit, text) = folder.told(&["check", "block.bcad", size]);
        assert_eq!(exit, 1, "{size}");
        assert_has(&text, &[code, hint, size, "refused: 1 error"]);
    }
    let both = folder.told(&["check", "block.bcad", "width=1", "height=2mm"]);
    assert_has(
        &both.1,
        &["missing_unit", "unknown_size", "refused: 2 errors"],
    );
    // what is no size at all never reaches the model
    assert_eq!(
        folder.run(&["check", "block.bcad", "60mm"]).status.code(),
        Some(2)
    );
}

#[test]
fn only_an_answer_that_nothing_can_give_is_offered_as_an_exception() {
    let folder = Folder::new("bed", &[("block.bcad", RESTS)]);
    let (exit, text) = folder.told(&["check", "block.bcad", "width=300mm"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "fails bed:block",
            "hint: change the model so that bed:block holds",
            "nothing can tell yet whether rests-on:block+long holds",
            "--except rests-on:block+long",
        ],
    );
    assert!(!text.contains("--except bed:block"), "{text}");
    let except = ["--except", "bed:block"];
    let wide = [&["check", "block.bcad", "width=300mm"][..], &except].concat();
    let (_, text) = folder.told(&wide);
    assert_has(&text, &["fails (excepted) bed:block"]);
}

#[test]
fn an_exception_that_names_no_requirement_is_an_error() {
    let folder = Folder::new("except", &[("block.bcad", BLOCK)]);
    let with = |id: &str, more: &[&str]| {
        folder.told(&[&["check", "block.bcad", "--except", id][..], more].concat())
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
    assert_has(&text, &["so that bed:block holds", "unknown_exception"]);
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
        "block.bcad",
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
    let folder = Folder::new("ends", &[("block.bcad", BLOCK)]);
    let arguments = ["check", "block.bcad", "--ends"];
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "holds with width=4mm",
            "refused with width=300mm",
            "1 of 2 edges",
        ],
    );
    let small = BLOCK.replace("300mm", "200mm");
    fs::write(folder.0.join("block.bcad"), small).expect("a file");
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["holds with width=4mm", "holds with width=200mm", "\nok, "],
    );
}

#[test]
fn files_that_are_missing_or_no_files_are_told() {
    let folder = Folder::new("files", &[("letters.bcad", LETTERS), ("bad.bcad", "\u{0}")]);
    let (exit, text) = folder.told(&["check", "none.bcad"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[missing_file]: none.bcad cannot be read"]);
    let (exit, text) = folder.told(&["check", "none.bcad", "--json"]);
    assert_eq!(
        (exit, field(&text, "ok"), field(&text, "code")),
        (2, "false", "\"missing_file\"")
    );

    // the default lies beside the model, and the path of a caller goes from where they are
    let (exit, text) = folder.told(&["check", "letters.bcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[missing_file]",
            "letters.ttf",
            "from the folder of the model",
        ],
    );
    let (exit, text) = folder.told(&["check", "letters.bcad", "font=other.ttf"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "argument font=other.ttf",
            "from the folder where the command runs",
        ],
    );
    // a folder is no file, and neither is a device that never ends
    for path in [".", "/dev/zero"] {
        let (exit, text) = folder.told(&["check", "letters.bcad", &format!("font={path}")]);
        assert_eq!(exit, 1);
        assert_has(&text, &["error[missing_file]", "it is no file"]);
    }
    let (exit, text) = folder.told(&["check", "bad.bcad"]);
    assert_eq!(exit, 1, "{text}");
}

#[test]
fn a_refused_export_says_that_the_files_there_are_old() {
    let folder = Folder::new("export", &[("block.bcad", BLOCK)]);
    let arguments = ["export", "block.bcad", "width=300mm", "--out", "made"];
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert!(!text.contains("older"), "{text}");
    assert!(!folder.0.join("made").exists());
    fs::create_dir(folder.0.join("made")).expect("a folder");
    fs::write(folder.0.join("made/block.3mf"), "from before").expect("a file");
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert_has(&text, &["nothing was written. The files in made are older"]);

    // a design that is right, and a place that takes no files, is no refusal of the model
    let (exit, text) = folder.told(&["export", "block.bcad", "--out", "block.bcad/made"]);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["failed: the files are not written"]);
}

#[test]
fn the_formatter_changes_files_in_place_and_leaves_broken_ones() {
    let ugly = BLOCK.replace("(width, depth: 5mm", "( width,depth:5mm");
    let files = [
        ("ugly.bcad", &*ugly),
        ("block.bcad", BLOCK),
        ("broken.bcad", "fn {"),
    ];
    let folder = Folder::new("fmt", &files);
    let read = |name: &str| fs::read_to_string(folder.0.join(name)).expect("a file");
    assert_eq!(
        folder.told(&["fmt", "--check", "ugly.bcad", "block.bcad"]),
        (1, "would change: ugly.bcad\n".into())
    );
    assert_eq!(read("ugly.bcad"), ugly);
    assert_eq!(
        folder.told(&["fmt", "ugly.bcad", "block.bcad"]),
        (0, "formatted: ugly.bcad\n".into())
    );
    assert_eq!(read("ugly.bcad"), BLOCK);
    let (exit, text) = folder.told(&["fmt", "broken.bcad"]);
    assert_eq!(exit, 1);
    assert_has(&text, &["broken.bcad:1:"]);
    assert_eq!(read("broken.bcad"), "fn {");
}

#[cfg(unix)]
#[test]
fn the_formatter_replaces_a_file_whole_or_not_at_all() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    let ugly = BLOCK.replace("(width, depth: 5mm", "( width,depth:5mm");
    let folder = Folder::new("whole", &[("real.bcad", &ugly)]);
    let real = folder.0.join("real.bcad");
    let mode = |path: &PathBuf, mode: u32| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("permissions");
    };
    let names = || fs::read_dir(&folder.0).expect("a folder").count();

    // no file may be made beside it, as on a full disk
    mode(&folder.0, 0o555);
    let (exit, text) = folder.told(&["fmt", "real.bcad"]);
    mode(&folder.0, 0o755);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[unwritable_file]: real.bcad: "]);
    assert_eq!(fs::read_to_string(&real).expect("a file"), ugly);

    mode(&real, 0o444);
    assert_eq!(folder.told(&["fmt", "real.bcad"]).0, 2);
    assert_eq!(fs::read_to_string(&real).expect("a file"), ugly);

    mode(&real, 0o640);
    symlink("real.bcad", folder.0.join("link.bcad")).expect("a link");
    assert_eq!(
        folder.told(&["fmt", "link.bcad"]),
        (0, "formatted: link.bcad\n".into())
    );
    assert_eq!(fs::read_to_string(&real).expect("a file"), BLOCK);
    let kept = fs::metadata(&real).expect("a file").permissions().mode();
    assert_eq!(kept & 0o777, 0o640);
    let link = fs::symlink_metadata(folder.0.join("link.bcad")).expect("a link");
    assert!(link.is_symlink());
    assert_eq!(names(), 2, "nothing is left beside them");
    assert_has(
        &folder.told(&["fmt", "none.bcad"]).1,
        &["error[missing_file]: none.bcad: "],
    );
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
        &["circle(radius: Length) -> Result<Loop>", "extrude("],
    );
    assert_eq!(folder.told(&["calls", "zzz"]).0, 2);
}
