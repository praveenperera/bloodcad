//! The command as a caller meets it: exit codes, words and files

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const BLOCK: &str = r#"//! A block

/// Along x
input width: Length = 20mm in 1mm..=300mm

fn build() -> Result<Design> {
    let block = box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?
    design(parts: [part("block", block)?], requirements: [])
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
        ("width=wide", "error[bad_size]", "Write width=20mm"),
        (
            "width=301mm",
            "error[size_out_of_range]",
            "take a value from 1mm to 300mm",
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
fn a_requirement_that_does_not_hold_refuses_the_design_and_names_the_exception() {
    let folder = Folder::new("bed", &[("block.bcad", BLOCK)]);
    let (exit, text) = folder.told(&["check", "block.bcad", "width=300mm"]);
    assert_eq!(exit, 1);
    assert_has(&text, &["fails bed:block", "--except bed:block"]);
    let (_, text) = folder.told(&[
        "check",
        "block.bcad",
        "width=300mm",
        "--except",
        "bed:block",
    ]);
    assert_has(&text, &["fails bed:block, excepted"]);
    assert!(!text.contains("--except bed:block"), "{text}");
}

#[test]
fn both_ends_of_every_range_are_built() {
    let folder = Folder::new("ends", &[("block.bcad", BLOCK)]);
    let except = ["--except", "printing:block"];
    let arguments = [&["check", "block.bcad", "--ends"][..], &except].concat();
    let (exit, text) = folder.told(&arguments);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "holds with width=1mm",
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
        &["holds with width=1mm", "holds with width=200mm", "\nok, "],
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
