//! Which sizes a model takes, where they come from, and which printer they are for

#[path = "shared/folder.rs"]
mod folder;

use std::fs;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const TAG: &str = r#"//! A tag with a hole

/// Along x,
/// on the bed
input width: Length = 60mm in 20mm..=300mm
/// How many holes
input holes: Int = 1 in 0..=3
/// Slack, as a part of the width
input slack: Number = 0.5 in 0..=1
/// What it says
input words: Text = "O'Reilly & Co" in 1..=20
/// Whether it has a post
input post: Bool = true
/// How the post sits
input fit: Fit = .Sliding

fn build() -> Result<Design> {
    ensure(words.len() > 0 && slack >= 0, "no words")?
    let plate = part("plate", box(width, depth: 20mm, height: 3mm, center: (0mm, 0mm, 1.5mm))?)?
    let high = if post { 6mm + 1mm * holes } else { 6mm }
    let post = part("post", box(width: 5mm, depth: 5mm, height: high, center: (0mm, 10mm + 2.5mm + printer.gap(fit), high / 2))?)?
    design(parts: [plate, post], fits: [clearance(plate, post, fit)?])
}
"#;

/// Thin enough that the check of narrow walls warns
const THIN: &str = r#"//! A thin wall

/// Across
input wall: Length = 0.3mm in 0.2mm..=0.35mm

fn build() -> Result<Design> {
    design(parts: [part("wall", box(width: 80mm, depth: wall, height: 1mm, center: (0mm, 0mm, 0.5mm))?)?])
}
"#;

const PRINTER: &str =
    r#"{"format":"kit-printer","version":1,"name":"mine","fits_mm":{"sliding":0.25}}"#;

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

#[test]
fn the_list_has_each_size_with_its_default_range_and_meaning() {
    let folder = Folder::new("list", &[("tag.bcad", TAG)]);
    let (exit, text) = folder.told(&["list", "tag.bcad"]);
    let wanted = "\
A tag with a hole
  width=60mm  Length, 20mm to 300mm. Along x, on the bed
  holes=1  Int, 0 to 3. How many holes
  slack=0.5  Number, 0 to 1. Slack, as a part of the width
  words='O'\\''Reilly & Co'  Text, 1 to 20 characters. What it says
  post=true  Bool, false or true. Whether it has a post
  fit=Sliding  Fit, Press, Snug, Sliding or Loose. How the post sits
";
    assert_eq!((exit, text.as_str()), (0, wanted));

    let (exit, text) = folder.told(&["list", "tag.bcad", "--json"]);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (0, &json!(true)));
    assert_eq!(
        told["inputs"][0],
        json!({"name": "width", "doc": "Along x, on the bed", "type": "Length", "default": "60mm",
            "range": ["20mm", "300mm"], "choices": []})
    );
    let names = ["Press", "Snug", "Sliding", "Loose"];
    assert_eq!(told["inputs"][5]["choices"], json!(names));
    // the same as a check says about them
    let (_, check) = folder.told(&["check", "tag.bcad", "--json"]);
    assert_eq!(parsed(&check)["inputs"], told["inputs"]);
}

#[test]
fn the_list_of_a_model_with_errors_is_no_list() {
    let bad = TAG.replace("= 60mm in", "= 10mm in");
    let bare = "//! A block\n\nfn build() -> Result<Design> {\n    design(parts: [part(\"a\", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])\n}\n";
    let folder = Folder::new("list-bad", &[("bad.bcad", &bad), ("bare.bcad", bare)]);
    let (exit, text) = folder.told(&["list", "bad.bcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[bad_input]: the default of `width`",
            "refused: 1 error",
        ],
    );
    assert!(!text.contains("20mm to 300mm. Along"), "{text}");
    let (exit, text) = folder.told(&["list", "bad.bcad", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["ok"], &told["inputs"]),
        (1, &json!(false), &json!([]))
    );
    assert_eq!(told["problems"][0]["code"], "bad_input");
    assert_eq!(folder.told(&["list", "none.bcad"]).0, 2);
    let (exit, text) = folder.told(&["list", "bare.bcad"]);
    assert_eq!(exit, 0);
    assert_has(&text, &["it has no inputs"]);
}

#[test]
fn a_warning_is_marked_and_counted_apart_from_what_holds() {
    let folder = Folder::new("warned", &[("thin.bcad", THIN), ("tag.bcad", TAG)]);
    let counts = |arguments: &[&str]| {
        let all = [&["check"], arguments, &["--json"]].concat();
        let told = parsed(&folder.told(&all).1);
        let answers = told["report"]["answers"]
            .as_array()
            .expect("answers")
            .clone();
        let sum: u64 = ["holds", "warnings", "excepted", "open"]
            .iter()
            .map(|own| told["report"]["counts"][own].as_u64().expect("a count"))
            .sum();
        assert_eq!(sum, answers.len() as u64);
        (told["report"]["counts"].clone(), answers)
    };
    let (thin, answers) = counts(&["thin.bcad"]);
    let warned: Vec<&Value> = answers
        .iter()
        .filter(|own| own["is_warning"] == true)
        .collect();
    assert!(
        warned.iter().any(|own| own["id"] == "body-width:wall"),
        "{answers:?}"
    );
    assert!(warned.iter().all(|own| own["verdict"] == "holds"));
    assert_eq!(thin["warnings"], warned.len());
    assert_eq!((&thin["open"], &thin["excepted"]), (&json!(0), &json!(0)));
    let (_, text) = folder.told(&["check", "thin.bcad"]);
    assert_has(
        &text,
        &[&format!(" hold, {} hold with a warning\n", warned.len())],
    );

    // what fails is open, and an exception makes it neither right nor open
    let wide = [("width", "width=300mm"), ("holes", "holes=3")].map(|own| own.1);
    let (all, answers) = counts(&[&["tag.bcad"][..], &wide].concat());
    assert!(
        answers.iter().all(|own| own["is_warning"] == false),
        "{answers:?}"
    );
    assert_eq!(all["open"], 1);
    let except = ["--except", "bed:plate"];
    let (all, _) = counts(&[&["tag.bcad"][..], &wide, &except].concat());
    assert_eq!((&all["open"], &all["excepted"]), (&json!(0), &json!(1)));
}

#[test]
fn a_printer_beside_the_model_is_used_and_named() {
    let folder = Folder::new("beside", &[("tag.bcad", TAG)]);
    let check = |more: &[&str]| folder.told(&[&["check", "tag.bcad"], more].concat());
    let digest = |more: &[&str]| {
        let told = parsed(&check(&[more, &["--json"]].concat()).1);
        (told["printer"].clone(), told["report"]["digest"].clone())
    };
    let (exit, text) = check(&[]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["printer with defaults, as no printer.json lies beside the model\n"],
    );
    let (printer, plain) = digest(&[]);
    assert_eq!(
        printer,
        json!({"chosen": "defaults", "file": null, "name": null})
    );

    fs::write(folder.0.join("printer.json"), PRINTER).expect("a file");
    fs::write(
        folder.0.join("other.json"),
        PRINTER.replace("mine", "other"),
    )
    .expect("a file");
    let (exit, text) = check(&[]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["printer \"mine\" from printer.json, which lies beside the model\n"],
    );
    let (printer, beside) = digest(&[]);
    assert_eq!(
        printer,
        json!({"chosen": "beside_model", "file": "printer.json", "name": "mine"})
    );
    assert_ne!(beside, plain);
    assert_eq!(digest(&["--printer", "printer.json"]).1, beside);

    // the caller wins, also over a broken one that nobody asked for
    let (printer, other) = digest(&["--printer", "other.json"]);
    assert_eq!(
        printer,
        json!({"chosen": "by_caller", "file": "other.json", "name": "other"})
    );
    assert_ne!(other, beside);
    fs::write(folder.0.join("printer.json"), "{").expect("a file");
    assert_eq!(digest(&["--printer", "other.json"]).1, other);

    // it lies beside the model and not where the command runs
    fs::create_dir(folder.0.join("deep")).expect("a folder");
    fs::write(folder.0.join("deep/tag.bcad"), TAG).expect("a file");
    let (exit, text) = folder.told(&["check", "deep/tag.bcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["printer with defaults"]);
}

#[test]
fn a_broken_printer_beside_the_model_never_becomes_the_defaults() {
    let folder = Folder::new("broken", &[("tag.bcad", TAG)]);
    let path = folder.0.join("printer.json");
    let refused = |what: &str| {
        for command in ["check", "export"] {
            let (exit, text) = folder.told(&[command, "tag.bcad"]);
            assert_eq!(exit, 2, "{what}: {text}");
            assert_has(
                &text,
                &[
                    "error[bad_printer_profile]: printer.json",
                    "it lies beside the model, so it is used by itself",
                ],
            );
        }
        let (exit, text) = folder.told(&["check", "tag.bcad", "--json"]);
        assert_eq!((exit, &parsed(&text)["ok"]), (2, &json!(false)), "{what}");
        assert!(!folder.0.join("out").exists(), "{what}");
    };
    for text in [
        "",
        "{",
        r#"{"fits":{"sliding":0.25}}"#,
        r#"{"format":"kit-printer","version":1,"name":"mine","fits_mm":{"slidign":0.25}}"#,
    ] {
        fs::write(&path, text).expect("a file");
        refused(text);
    }
    fs::write(&path, [0xff, 0xfe]).expect("a file");
    refused("bytes that are no text");
    fs::remove_file(&path).expect("a file");
    fs::create_dir(&path).expect("a folder");
    refused("a folder");
    fs::remove_dir(&path).expect("a folder");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("nowhere.json", &path).expect("a link");
        refused("a link that leads nowhere");
    }
}
