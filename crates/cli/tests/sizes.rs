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
    let folder = Folder::new("list", &[("tag.fcad", TAG)]);
    let (exit, text) = folder.told(&["list", "tag.fcad"]);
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

    let (exit, text) = folder.told(&["list", "tag.fcad", "--json"]);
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
    let (_, check) = folder.told(&["check", "tag.fcad", "--json"]);
    assert_eq!(parsed(&check)["inputs"], told["inputs"]);
}

#[test]
fn the_list_of_a_model_with_errors_is_no_list() {
    let bad = TAG.replace("= 60mm in", "= 10mm in");
    let bare = "//! A block\n\nfn build() -> Result<Design> {\n    design(parts: [part(\"a\", box(width: 9mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])\n}\n";
    let folder = Folder::new("list-bad", &[("bad.fcad", &bad), ("bare.fcad", bare)]);
    let (exit, text) = folder.told(&["list", "bad.fcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[bad_input]: the default of `width`",
            "refused: 1 error",
        ],
    );
    assert!(!text.contains("20mm to 300mm. Along"), "{text}");
    let (exit, text) = folder.told(&["list", "bad.fcad", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["ok"], &told["inputs"]),
        (1, &json!(false), &json!([]))
    );
    assert_eq!(told["problems"][0]["code"], "bad_input");
    assert_eq!(folder.told(&["list", "none.fcad"]).0, 2);
    let (exit, text) = folder.told(&["list", "bare.fcad"]);
    assert_eq!(exit, 0);
    assert_has(&text, &["it has no inputs"]);
}

#[test]
fn a_warning_is_marked_and_counted_apart_from_what_holds() {
    let folder = Folder::new("warned", &[("thin.fcad", THIN), ("tag.fcad", TAG)]);
    let counts = |arguments: &[&str]| {
        let all = [&["check"], arguments, &["--json"]].concat();
        let told = parsed(&folder.told(&all).1);
        let answers = told["report"]["answers"]
            .as_array()
            .expect("answers")
            .clone();
        let sum: u64 = ["holds", "warnings", "skipped", "excepted", "open"]
            .iter()
            .map(|own| told["report"]["counts"][own].as_u64().expect("a count"))
            .sum();
        assert_eq!(sum, answers.len() as u64);
        (told["report"]["counts"].clone(), answers)
    };
    let (thin, answers) = counts(&["thin.fcad"]);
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
    let (_, text) = folder.told(&["check", "thin.fcad"]);
    assert_has(
        &text,
        &[&format!(" hold, {} hold with a warning\n", warned.len())],
    );

    // what fails is open, and an exception makes it neither right nor open
    let wide = [("width", "width=300mm"), ("holes", "holes=3")].map(|own| own.1);
    let (all, answers) = counts(&[&["tag.fcad"][..], &wide].concat());
    assert!(
        answers.iter().all(|own| own["is_warning"] == false),
        "{answers:?}"
    );
    assert_eq!(all["open"], 1);
    let except = ["--except", "bed:plate"];
    let (all, _) = counts(&[&["tag.fcad"][..], &wide, &except].concat());
    assert_eq!((&all["open"], &all["excepted"]), (&json!(0), &json!(1)));
}

#[test]
fn a_printer_beside_the_model_is_used_and_named() {
    let folder = Folder::new("beside", &[("tag.fcad", TAG)]);
    let check = |more: &[&str]| folder.told(&[&["check", "tag.fcad"], more].concat());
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
    let none = json!({"chosen": "none", "left_mm": 0, "right_mm": 0, "front_mm": 0, "back_mm": 0});
    assert_eq!(
        printer,
        json!({"chosen": "defaults", "file": null, "name": null, "bed_margin": none})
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
        json!({"chosen": "beside_model", "file": "printer.json", "name": "mine", "bed_margin": none})
    );
    assert_ne!(beside, plain);
    assert_eq!(digest(&["--printer", "printer.json"]).1, beside);

    // the caller wins, also over a broken one that nobody asked for
    let (printer, other) = digest(&["--printer", "other.json"]);
    assert_eq!(
        printer,
        json!({"chosen": "by_caller", "file": "other.json", "name": "other", "bed_margin": none})
    );
    assert_ne!(other, beside);
    fs::write(folder.0.join("printer.json"), "{").expect("a file");
    assert_eq!(digest(&["--printer", "other.json"]).1, other);

    // it lies beside the model and not where the command runs
    fs::create_dir(folder.0.join("deep")).expect("a folder");
    fs::write(folder.0.join("deep/tag.fcad"), TAG).expect("a file");
    let (exit, text) = folder.told(&["check", "deep/tag.fcad"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(&text, &["printer with defaults"]);
}

#[test]
fn a_broken_printer_beside_the_model_never_becomes_the_defaults() {
    let folder = Folder::new("broken", &[("tag.fcad", TAG)]);
    let path = folder.0.join("printer.json");
    let refused = |what: &str| {
        for command in ["check", "export"] {
            let (exit, text) = folder.told(&[command, "tag.fcad"]);
            assert_eq!(exit, 2, "{what}: {text}");
            assert_has(
                &text,
                &[
                    "error[bad_printer_profile]: printer.json",
                    "it lies beside the model, so it is used by itself",
                ],
            );
        }
        let (exit, text) = folder.told(&["check", "tag.fcad", "--json"]);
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

#[test]
fn sizes_of_a_file_are_those_of_the_command_line() {
    let values = r#"{"sizes": {"width": "8cm", "holes": 2, "slack": 0.25, "post": false, "words": "Ada L.", "fit": "loose"}}"#;
    let folder = Folder::new("values", &[("tag.fcad", TAG), ("sizes.json", values)]);
    let check = |more: &[&str]| {
        let (exit, text) = folder.told(&[&["check", "tag.fcad", "--json"], more].concat());
        let told = parsed(&text);
        assert_eq!((exit, &told["ok"]), (0, &json!(true)), "{text}");
        (told["report"]["digest"].clone(), told)
    };
    let written = [
        "width=80mm",
        "holes=2",
        "slack=0.25",
        "post=false",
        "words=Ada L.",
        "fit=Loose",
    ];
    let (of_file, told) = check(&["--file", "sizes.json"]);
    assert_eq!(of_file, check(&written).0);
    assert_ne!(of_file, check(&[]).0);
    assert_eq!(told["values_file"], "sizes.json");
    assert_eq!(check(&[]).1["values_file"], Value::Null);
    let (_, text) = folder.told(&["check", "tag.fcad", "--file", "sizes.json"]);
    assert_has(
        &text,
        &["sizes from sizes.json\n", "part plate: size (80mm, "],
    );

    // the command line wins, and what it leaves out still comes from the file
    let mut wider = written;
    wider[0] = "width=90mm";
    assert_eq!(
        check(&["--file", "sizes.json", "width=90mm"]).0,
        check(&wider).0
    );
}

#[test]
fn a_wrong_size_in_a_file_is_an_error_and_names_the_file() {
    let folder = Folder::new("bad-values", &[("tag.fcad", TAG)]);
    let told = |values: &str, more: &[&str]| {
        fs::write(folder.0.join("sizes.json"), values).expect("a file");
        folder.told(&[&["check", "tag.fcad", "--file", "sizes.json"], more].concat())
    };
    for (size, code, about, hint) in [
        (
            r#""widht": "80mm""#,
            "unknown_size",
            "widht=80mm in sizes.json",
            r#"write "width": "80mm""#,
        ),
        (
            r#""width": 80"#,
            "missing_unit",
            "width=80 in sizes.json",
            r#"write "width": "80mm""#,
        ),
        (
            r#""width": "80deg""#,
            "unit_mismatch",
            "width=80deg in sizes.json",
            r#""width": "60mm""#,
        ),
        (
            r#""width": "350mm""#,
            "size_out_of_range",
            "width=350mm in",
            "from 20mm to 300mm",
        ),
        (
            r#""holes": 2.0"#,
            "unreadable_size",
            "holes=2.0 in",
            r#""holes": "1""#,
        ),
        (
            r#""post": "maybe""#,
            "unreadable_size",
            "post=maybe in",
            "post=true or post=false",
        ),
    ] {
        let values = format!(r#"{{"sizes": {{{size}}}}}"#);
        let (exit, text) = told(&values, &[]);
        assert_eq!(exit, 1, "{text}");
        assert_has(
            &text,
            &[&format!("error[{code}]"), about, hint, "refused: 1 error"],
        );
    }
    // also where the command line has a right one, and together with what is wrong there
    let bad = r#"{"sizes": {"width": 80, "depth": "3mm"}}"#;
    let (exit, text) = told(bad, &["width=80mm", "holes=9"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "argument width=80 in sizes.json",
            "argument depth=3mm in sizes.json",
            "argument holes=9\n",
            "refused: 3 errors",
        ],
    );
    // what is no file with sizes never reaches the model
    for values in ["", r#"{"sizes": {"width": "80mm", "width": "80mm"}}"#] {
        let (exit, text) = told(values, &["--json"]);
        let answer = parsed(&text);
        assert_eq!((exit, &answer["ok"]), (2, &json!(false)));
        assert_eq!(answer["problems"][0]["code"], "bad_values_file");
    }
    let (exit, text) = folder.told(&["export", "tag.fcad", "--file", "none.json"]);
    assert_eq!(exit, 2);
    assert_has(&text, &["error[missing_file]: none.json cannot be read"]);
    assert!(!folder.0.join("out").exists());
}

/// The longest crank needs a longer rod than the one as given, and the rod can stand at its low end only with a short crank
const CRANK: &str = r#"//! A rod and a crank

/// Between its bearings
input rod: Length = 40mm in 20mm..=60mm
/// From its axis to its pin
input crank: Length = 10mm in 5mm..=30mm

fn build() -> Result<Design> {
    ensure(rod >= crank * 2, "the crank of {crank} hits the rod of {rod}")?
    design(parts: [part("rod", box(width: rod, depth: crank, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])
}
"#;

/// The names and values of the sizes in a list of builds, with what came of them
fn results(builds: &Value) -> Vec<(String, String)> {
    let builds = builds.as_array().expect("a list");
    let text = |own: &Value| own.as_str().expect("a text").to_string();
    let result = |own: &Value| {
        let sizes = own["sizes"].as_array().expect("sizes").iter();
        let sizes = sizes.map(|own| format!("{}={}", text(&own["name"]), text(&own["value"])));
        (sizes.collect::<Vec<_>>().join(" "), text(&own["result"]))
    };
    builds.iter().map(result).collect()
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter()
        .map(|(a, b)| ((*a).into(), (*b).into()))
        .collect()
}

#[test]
fn what_the_model_refuses_at_an_end_is_no_failure() {
    let folder = Folder::new("crank", &[("crank.fcad", CRANK)]);
    let check = ["check", "crank.fcad", "--ends"];
    let (exit, text) = folder.told(&check);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "holds with rod=20mm\nholds with rod=60mm\nholds with crank=5mm\n",
            "the model refuses it with crank=30mm: the crank of 30mm hits the rod of 40mm\n",
            "4 ends: 3 hold, the model refuses 1, which is no failure\n",
            "together: all 4 pairs of ends, in builds of all 4 combinations\n",
            "\nok, ",
        ],
    );
    let (exit, text) = folder.told(&[&check[..], &["--json"]].concat());
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (0, &json!(true)));
    let alone = [
        ("rod=20mm", "holds"),
        ("rod=60mm", "holds"),
        ("crank=5mm", "holds"),
        ("crank=30mm", "model_refuses"),
    ];
    assert_eq!(results(&told["ends"]["alone"]), pairs(&alone));
    let refused = &told["ends"]["alone"][3];
    assert_eq!(refused["problems"][0]["code"], "refused");
    assert_eq!(refused["report"], Value::Null);
    let together = &told["ends"]["together"];
    assert_eq!(
        (
            &together["pairs"],
            &together["pairs_tried"],
            &together["builds"]
        ),
        (&json!(4), &json!(4), &json!(4))
    );
    // the long rod takes the long crank, though the model refuses that crank with the rod as given
    let sets = results(&together["sets"]);
    assert!(
        sets.contains(&("rod=60mm crank=30mm".into(), "holds".into())),
        "{sets:?}"
    );

    // the same refusal of the sizes as given is one, and then nobody tries the ends
    let (exit, text) = folder.told(&[&check[..], &["crank=30mm"]].concat());
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "the ends of the ranges were not tried",
            "refused by the model itself",
        ],
    );
    let (exit, text) = folder.told(&[&check[..], &["crank=30mm", "--json"]].concat());
    let told = parsed(&text);
    assert_eq!(
        (exit, &told["ok"], &told["ends"]),
        (1, &json!(false), &Value::Null)
    );
}

/// Every trouble that a model can have at one end, and that is not a word of its own
const TROUBLE: &str = r#"//! A block with troubles

/// What goes wrong
input trouble: Trouble = .Nothing

enum Trouble { Nothing, Shape, HandedOn, Bed, Unknown, Endless }

fn block(width: Length) -> Result<Solid> {
    box(width, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))
}

fn build() -> Result<Design> {
    let wide = match trouble {
        .Shape => block(0mm)?
        .HandedOn => match block(0mm) {
            Ok(own) => own
            Err(why) => return Err(why)
        }
        .Bed => block(900mm)?
        _ => block(100mm)?
    }
    let rounds = if trouble == .Endless { 9000000 } else { 1 }
    for i in 0..rounds { let _x = i }
    let middle = plane(at: (0mm, 0mm, 0mm), facing: X)?
    let long = if trouble == .Unknown {
        split("long", wide, seams: [seam(middle, .Pins(diameter: 5mm, depth: 12mm, count: 2))?])?
    } else {
        part("long", wide)?
    }
    let top = part("top", box(width: 20mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 12.5mm))?)?
    design(parts: [long, top], fits: [rests_on(top, long)?])
}
"#;

#[test]
fn every_other_trouble_at_an_end_is_a_failure() {
    let folder = Folder::new("trouble", &[("trouble.fcad", TROUBLE)]);
    let (exit, text) = folder.told(&["check", "trouble.fcad", "--ends", "--json"]);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (1, &json!(false)), "{text}");
    let names = ["Shape", "HandedOn", "Bed", "Unknown", "Endless"];
    let wanted = names.map(|own| (format!("trouble={own}"), "fails".to_string()));
    assert_eq!(results(&told["ends"]["alone"]), wanted);
    let alone = |at: usize| &told["ends"]["alone"][at];
    for (at, code) in [(0, "degenerate"), (1, "degenerate"), (4, "too_many_steps")] {
        assert_eq!(alone(at)["problems"][0]["code"], code, "{}", alone(at));
    }
    let verdicts = |at: usize| {
        let answers = alone(at)["report"]["answers"].as_array().expect("answers");
        let bad = answers.iter().filter(|own| own["verdict"] != "holds");
        bad.map(|own| (own["id"].clone(), own["verdict"].clone()))
            .collect::<Vec<_>>()
    };
    assert!(verdicts(2).contains(&(json!("bed:long"), json!("fails"))));
    assert!(verdicts(3).iter().any(|own| own.1 == "not_supported"));
    assert_eq!(alone(2)["evidence"], "sampled");
    assert_eq!(alone(4)["evidence"], "none");
    let unknown = alone(3)["report"]["answers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|answer| answer["verdict"] == "not_supported")
        .unwrap();
    assert_eq!(unknown["evidence"], "none");

    let (exit, text) = folder.told(&["check", "trouble.fcad", "--ends"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "fails with trouble=Bed\nfails bed:long: ",
            "fails with trouble=Endless\nerror[too_many_steps]",
            "5 ends: 0 hold, 5 failed\n",
            "refused: 5 of 5 ends failed, ",
        ],
    );
}

/// Each size holds at both ends alone, and two of them do not go together
const REACH: &str = r#"//! A block of three lengths

/// The first
input a: Length = 50mm in 10mm..=150mm
/// The second
input b: Length = 50mm in 10mm..=150mm
/// Its depth
input c: Length = 20mm in 10mm..=30mm

fn build() -> Result<Design> {
    design(parts: [part("block", box(width: a + b, depth: c, height: 10mm, center: (0mm, 0mm, 5mm))?)?])
}
"#;

#[test]
fn ends_that_only_fail_together_are_found_within_the_builds() {
    let folder = Folder::new("reach", &[("reach.fcad", REACH)]);
    let check = |more: &[&str]| {
        let (exit, text) = folder.told(&[&["check", "reach.fcad"], more].concat());
        (exit, text)
    };
    let (exit, text) = check(&["--ends"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "6 ends: 6 hold\n",
            "fails with a=150mm b=150mm\nfails bed:block: ",
            "together: all 12 pairs of ends, in builds of ",
            " of 20 combinations\nthe other combinations, and values between the ends, can still go wrong\n",
            "refused: 1 combination of ends failed, ",
        ],
    );
    let (exit, text) = check(&["--ends", "--json"]);
    let together = parsed(&text)["ends"]["together"].clone();
    assert_eq!(exit, 1);
    let sets = results(&together["sets"]);
    let failed: Vec<_> = sets.iter().filter(|own| own.1 == "fails").collect();
    assert_eq!(
        failed,
        [&("a=150mm b=150mm".to_string(), "fails".to_string())]
    );
    assert_eq!(together["combinations"], 20);

    // what was left out is told, and never called all
    let (exit, text) = check(&["--ends", "--builds", "1"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "together: 3 of 12 pairs of ends, in builds of 1 of 20 combinations. --builds 2 tries more\n",
        ],
    );
    let (exit, text) = check(&["--ends", "--builds", "0"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["only one size moved at a time. --builds 40 also tries them together\n"],
    );
    assert!(!text.contains("all 12"), "{text}");
    let (_, text) = check(&["--ends", "--builds", "1", "--json"]);
    let together = &parsed(&text)["ends"]["together"];
    assert_eq!(
        (
            &together["builds"],
            &together["most_builds"],
            &together["pairs_tried"]
        ),
        (&json!(1), &json!(1), &json!(3))
    );
    // it is about nothing without the ends
    assert_eq!(
        folder
            .run(&["check", "reach.fcad", "--builds", "9"])
            .status
            .code(),
        Some(2)
    );
    assert_eq!(check(&["--json"]).0, 0);
    assert_eq!(parsed(&check(&["--json"]).1)["ends"], Value::Null);
}

#[test]
fn a_warning_is_told_once_with_the_size_where_it_is_worst() {
    let folder = Folder::new("worst", &[("thin.fcad", THIN)]);
    let (exit, text) = folder.told(&["check", "thin.fcad", "--ends", "--json"]);
    let told = parsed(&text);
    assert_eq!(exit, 0, "{text}");
    let warnings = told["ends"]["warnings"].as_array().expect("a list");
    let thin: Vec<&Value> = warnings
        .iter()
        .filter(|own| own["id"] == "body-width:wall")
        .collect();
    assert_eq!(thin.len(), 1, "{warnings:?}");
    let (first, worst) = (&thin[0]["first"], &thin[0]["worst"]);
    assert_eq!((&thin[0]["times"], &thin[0]["of"]), (&json!(3), &json!(3)));
    assert_eq!(
        (&first["sizes"], &worst["sizes"]),
        (&json!("as given"), &json!("wall=0.2mm"))
    );
    assert_eq!(
        (&first["measured"], &worst["measured"]),
        (&json!("0.3mm"), &json!("0.2mm"))
    );
    let (_, text) = folder.told(&["check", "thin.fcad", "--ends"]);
    assert_has(
        &text,
        &[
            "warns with wall=0.2mm: ",
            "warns body-width:wall at 3 of 3 sizes, worst with wall=0.2mm, where it is 0.2mm and should be at least ",
            "ok, with 1 warning, ",
        ],
    );

    // a warning that shows up only at an end is still counted on the last line
    let rib = r#"//! A base with a rib

/// Across the rib
input rib: Length = 2mm in 0.2mm..=4mm

fn build() -> Result<Design> {
    let base = box(width: 20mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let top = box(width: 16mm, depth: rib, height: 5mm, center: (0mm, 0mm, 11.5mm))?
    design(parts: [part("part", base.join(top)?)?])
}
"#;
    fs::write(folder.0.join("rib.fcad"), rib).expect("a file");
    let (exit, text) = folder.told(&["check", "rib.fcad", "--ends"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "warns body-width:part at 1 of 3 sizes, first with rib=0.2mm",
            "ok, with 1 warning, ",
        ],
    );
}

#[test]
fn a_character_that_nobody_sees_is_refused_with_its_place() {
    let folder = Folder::new("hidden", &[("tag.fcad", TAG)]);
    for (words, shown, hint) in [
        (
            "ab\u{200b}",
            "ab\\u{200b}",
            "character 3, U+200B, cannot be shown",
        ),
        ("a\nb", "a\\u{a}b", "character 2, U+000A, cannot be shown"),
        (
            "\u{1b}[31m",
            "\\u{1b}[31m",
            "character 1, U+001B, cannot be shown",
        ),
        // its length is right for whoever counts what they see
        (
            "abcdefghijklmnopqrst\u{fe0f}",
            "abcdefghijklmnopqrst\\u{fe0f}",
            "character 21, U+FE0F, cannot be shown",
        ),
        ("\u{2003}\u{a0}", "\u{2003}\u{a0}", "it has only blanks"),
    ] {
        let (exit, text) = folder.told(&["check", "tag.fcad", &format!("words={words}")]);
        assert_eq!(exit, 1, "{text}");
        assert_has(
            &text,
            &[
                &format!("error[unreadable_size]: words={shown} is no Text\n"),
                &format!("--> argument words={shown}\n"),
                hint,
            ],
        );
        let values = json!({"sizes": {"words": words}}).to_string();
        fs::write(folder.0.join("sizes.json"), values).expect("a file");
        let check = ["check", "tag.fcad", "--file", "sizes.json", "--json"];
        let (exit, text) = folder.told(&check);
        let problem = &parsed(&text)["problems"][0];
        assert_eq!((exit, &problem["code"]), (1, &json!("unreadable_size")));
    }
    // blanks and letters of any language are fine
    let (exit, text) = folder.told(&["check", "tag.fcad", "words=Øé 名前"]);
    assert_eq!(exit, 0, "{text}");

    // a model cannot begin with one either
    let bad = TAG.replace("O'Reilly & Co", "O'Reilly\\nCo");
    fs::write(folder.0.join("tag.fcad"), bad).expect("a file");
    let (exit, text) = folder.told(&["list", "tag.fcad"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "error[bad_input]: the default of `words` is no Text",
            "character 9, U+000A",
        ],
    );
}

const VARIANTS: &str = r#"{"sizes": {"post": false, "width": "70mm"}, "variants": {"small": {"width": "40mm"}, "plain": {}}}"#;

/// The files in a folder, with what they hold
fn contents(folder: &Folder, path: &str) -> Vec<(String, Vec<u8>)> {
    let entries = fs::read_dir(folder.0.join(path)).expect("a folder");
    let mut out: Vec<(String, Vec<u8>)> = entries
        .map(|own| own.expect("a file").path())
        .filter(|own| own.is_file())
        .map(|own| (own.display().to_string(), fs::read(&own).expect("a file")))
        .collect();
    out.sort();
    out
}

#[test]
fn each_variant_of_a_file_is_a_build_with_a_folder_of_its_own() {
    let folder = Folder::new("variants", &[("tag.fcad", TAG), ("v.json", VARIANTS)]);
    let export = ["export", "tag.fcad", "--file", "v.json", "--json"];
    let (exit, text) = folder.told(&export);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (0, &json!(true)), "{text}");
    assert_eq!(
        (&told["values_file"], &told["problems"]),
        (&json!("v.json"), &json!([]))
    );
    let variants = told["variants"].as_array().expect("a list");
    let names: Vec<&Value> = variants.iter().map(|own| &own["variant"]).collect();
    assert_eq!(names, [&json!("small"), &json!("plain")]);
    // each is what the same sizes on the command line give
    for (at, width) in [(0, "width=40mm"), (1, "width=70mm")] {
        let (_, one) = folder.told(&["check", "tag.fcad", "post=false", width, "--json"]);
        let one = parsed(&one);
        assert_eq!(variants[at]["ok"], true);
        assert_eq!(variants[at]["report"]["digest"], one["report"]["digest"]);
        assert_eq!(one["variant"], Value::Null);
        let keys = |own: &Value| {
            own.as_object()
                .expect("fields")
                .keys()
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&variants[at]), keys(&one));
    }
    for name in ["small", "plain"] {
        assert!(
            folder.0.join(format!("out/tag/{name}/tag.3mf")).is_file(),
            "{name}"
        );
    }
    assert!(!folder.0.join("out/tag/tag.3mf").exists());

    // the command line wins over all of the file, and one can be taken alone
    let plain = [
        "check",
        "tag.fcad",
        "--file",
        "v.json",
        "--variant",
        "plain",
    ];
    let (exit, text) = folder.told(&[&plain[..], &["width=50mm"]].concat());
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "sizes from v.json, variant plain\n",
            "part plate: size (50mm, ",
        ],
    );
    assert!(!text.contains("variant small"), "{text}");
    let (_, text) = folder.told(&[&plain[..], &["width=50mm", "--json"]].concat());
    assert_eq!(parsed(&text)["variant"], "plain");
    let (exit, text) = folder.told(&["check", "tag.fcad", "--file", "v.json"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "sizes from v.json\n\nvariant small\n",
            "part plate: size (40mm, ",
            "\nvariant plain\n",
            "part plate: size (70mm, ",
            "\nok: all 2 variants\n",
        ],
    );
}

#[test]
fn one_bad_variant_keeps_the_files_of_all_from_being_written() {
    let bad = VARIANTS.replace("{}}}", r#"{"width": "300mm", "holes": 3, "post": true}}}"#);
    let folder = Folder::new("bad-variant", &[("tag.fcad", TAG), ("v.json", &bad)]);
    let export = ["export", "tag.fcad", "--file", "v.json"];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "held back: the files of all variants go out together, and plain is not ready",
            "refused: 0 of 2 variants are written. Look at plain\n",
        ],
    );
    assert!(!folder.0.join("out").exists());
    let (exit, text) = folder.told(&[&export[..], &["--json"]].concat());
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (1, &json!(false)));
    let small = &told["variants"][0];
    assert_eq!(
        (
            &small["ok"],
            &small["export"],
            &small["report"]["counts"]["open"]
        ),
        (&json!(false), &Value::Null, &json!(0))
    );

    // a file that somebody changed in the last folder keeps the first one as it is
    fs::write(folder.0.join("v.json"), VARIANTS).expect("a file");
    assert_eq!(folder.told(&export).0, 0);
    let small = contents(&folder, "out/tag/small");
    fs::write(folder.0.join("out/tag/plain/tag.3mf"), "mine").expect("a file");
    let other = VARIANTS.replace("40mm", "45mm");
    fs::write(folder.0.join("v.json"), other).expect("a file");
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["out/tag/plain/tag.3mf", "Look at plain\n"]);
    assert!(!text.contains("\nwrote "), "{text}");
    assert_eq!(contents(&folder, "out/tag/small"), small);
}

#[test]
fn what_is_wrong_in_any_variant_is_told_at_once() {
    let bad = r#"{"sizes": {"width": 80}, "variants": {"small": {"holes": 9}, "wide": {"widht": "9mm"}}}"#;
    let folder = Folder::new("wrong", &[("tag.fcad", TAG), ("v.json", bad)]);
    // also when somebody asks for another one
    for more in [&[][..], &["--variant", "small"]] {
        let check = [&["check", "tag.fcad", "--file", "v.json", "slack=9"], more].concat();
        let (exit, text) = folder.told(&check);
        assert_eq!(exit, 1);
        assert_has(
            &text,
            &[
                "argument width=80 in v.json\n",
                "argument holes=9 in variant small of v.json\n",
                "argument widht=9mm in variant wide of v.json\n",
                "argument slack=9\n",
                "refused: 4 errors",
            ],
        );
    }
    let (_, text) = folder.told(&["check", "tag.fcad", "--file", "v.json", "--json"]);
    let told = parsed(&text);
    assert_eq!(
        (&told["ok"], &told["variants"]),
        (&json!(false), &json!([]))
    );
    assert_eq!(told["problems"].as_array().map(Vec::len), Some(3));

    fs::write(folder.0.join("v.json"), VARIANTS).expect("a file");
    let file = ["--file", "v.json"];
    for (arguments, told) in [
        (
            &["check", "tag.fcad", "--variant", "smal"][..],
            "hint: write --variant small",
        ),
        (
            &["check", "tag.fcad", "--variant", "huge"],
            "there is no variant \"huge\"\n  hint: the variants are small, plain",
        ),
        (
            &["check", "tag.fcad", "--ends"],
            "add --variant with one of small, plain",
        ),
        (
            &["export", "tag.fcad", "--step", "a.step"],
            "--step is for one build",
        ),
    ] {
        let (exit, text) = folder.told(&[arguments, &file].concat());
        assert_eq!(exit, 2, "{text}");
        assert_has(&text, &["error[bad_values_file]: ", told]);
    }
    let run = folder.run(&["check", "tag.fcad", "--variant", "small"]);
    assert_eq!(run.status.code(), Some(2));
    assert!(!folder.0.join("out").exists());
}

/// A box with a hollow, whose wall and width can leave nothing of it
const HOLLOW: &str = r#"//! A tray

/// Along x
input width: Length = 40mm in 10mm..=80mm
/// Around the hollow
input wall: Length = 2mm in 1mm..=30mm

fn build() -> Result<Design> {
    let room = box(width: width - 2 * wall, depth: 20mm, height: 20mm, center: (0mm, 0mm, 14mm))?
    let whole = box(width, depth: 30mm, height: 20mm, center: (0mm, 0mm, 10mm))?
    design(parts: [part("tray", whole.cut(room)?)?])
}
"#;

#[test]
fn the_size_that_breaks_a_model_is_named() {
    let folder = Folder::new("blame", &[("tray.fcad", HOLLOW)]);
    // a wide box takes the thick wall, and a thin wall the narrow box
    let (exit, text) = folder.told(&["check", "tray.fcad", "wall=25mm", "width=30mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &["it works with wall at its default, 2mm. The cause may"],
    );
    let (exit, text) = folder.told(&["check", "tray.fcad", "wall=19mm", "width=30mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &["it works with width at its default, 40mm, or with wall at its default, 2mm."],
    );
    let (_, text) = folder.told(&["check", "tray.fcad", "wall=19mm", "width=30mm", "--json"]);
    let answer: Value = serde_json::from_str(&text).expect("one JSON object");
    assert_eq!(answer["blame"]["cause"], "one_size");
    assert_eq!(answer["blame"]["sizes"][1]["name"], "wall");

    // a model that is wrong by itself has no size to blame, and a build that works none either
    let broken = HOLLOW.replace("width - 2 * wall", "wall - wall");
    let folder = Folder::new("blame-model", &[("tray.fcad", &broken)]);
    let (_, text) = folder.told(&["check", "tray.fcad", "wall=3mm"]);
    assert_has(&text, &["it fails with all sizes at their defaults too"]);
    let (_, text) = folder.told(&["check", "tray.fcad", "--json"]);
    let answer: Value = serde_json::from_str(&text).expect("one JSON object");
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["blame"], Value::Null);
}
#[test]
fn refined_inputs_keep_units_and_round_trip_through_fmt() {
    let model = r#"
type Wall=Length where(value>=0.8mm)
/// The thickness
input wall:Wall=0.8mm in 0mm..=4mm
fn keep(type:Wall)->Wall { let where=type; where }
fn build()->Result<Design> {
    design(parts:[part("wall",box(width:16mm,depth:keep(wall),height:4mm,center:(0mm,0mm,2mm))?)?])
}
"#;
    let folder = Folder::new("refined-size", &[("wall.fcad", model)]);
    assert_eq!(folder.told(&["fmt", "--check", "wall.fcad"]).0, 1);
    assert_eq!(folder.told(&["fmt", "wall.fcad"]).0, 0);
    assert_eq!(folder.told(&["fmt", "--check", "wall.fcad"]).0, 0);
    let formatted = fs::read_to_string(folder.0.join("wall.fcad")).expect("formatted model");
    assert!(formatted.contains("type Wall = Length where (value >= 0.8mm)"));

    let (exit, text) = folder.told(&["list", "wall.fcad", "--json"]);
    let listed = parsed(&text);
    assert_eq!(exit, 0, "{text}");
    assert_eq!(listed["inputs"][0]["type"], "Wall");
    assert_eq!(listed["inputs"][0]["default"], "0.8mm");

    let (exit, text) = folder.told(&["check", "wall.fcad", "wall=0.08cm"]);
    assert_eq!(exit, 0, "{text}");
    let (exit, text) = folder.told(&["check", "wall.fcad", "wall=0.79mm"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &["refinement_failed", "Wall", "0.79mm", "value >= 0.8mm"],
    );
}

#[test]
fn check_reports_evidence_in_text_and_deterministic_json() {
    let folder = Folder::new("evidence", &[("thin.fcad", THIN)]);
    let check = || {
        let (exit, text) = folder.told(&["check", "thin.fcad", "--ends", "--json"]);
        assert_eq!(exit, 0, "{text}");
        text
    };
    fn remove_timings(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for key in ["check_ms", "build_ms", "verify_ms"] {
                    fields.remove(key);
                }
                fields.values_mut().for_each(remove_timings);
            }
            Value::Array(items) => items.iter_mut().for_each(remove_timings),
            _ => {}
        }
    }
    let mut json = parsed(&check());
    let mut second = parsed(&check());
    remove_timings(&mut json);
    remove_timings(&mut second);
    assert_eq!(json, second);
    let answers = json["report"]["answers"].as_array().unwrap();
    for (id, evidence) in [
        ("closed:wall", "exhaustive"),
        ("bed:wall", "bounded"),
        ("body-width:wall", "sampled"),
    ] {
        let answer = answers.iter().find(|a| a["id"] == id).unwrap();
        assert_eq!(answer["evidence"], evidence, "{answer}");
    }
    assert_eq!(json["report"]["notes"][0]["evidence"], "none");
    assert_eq!(json["ends"]["evidence"], "sampled");
    assert_eq!(json["ends"]["alone"][0]["evidence"], "sampled");
    let (_, text) = folder.told(&["check", "thin.fcad"]);
    assert_has(
        &text,
        &[
            "[evidence: exhaustive]",
            "[evidence: bounded]",
            "[evidence: sampled]",
            "[evidence: none]",
        ],
    );
}

#[test]
fn the_margin_of_the_bed_comes_from_the_caller_or_the_profile() {
    let folder = Folder::new("margin", &[("tag.fcad", TAG)]);
    let edges = r#""bed_margin_mm":{"left":20,"right":10,"front":25,"back":10}}"#;
    let uneven = PRINTER.replace("}}", &format!("}},{edges}"));
    fs::write(folder.0.join("uneven.json"), uneven).expect("a file");
    let check = |more: &[&str]| folder.told(&[&["check", "tag.fcad"], more].concat());
    let (exit, text) = check(&["--bed-margin", "15"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["The bed keeps 15 mm along each edge free by --bed-margin\n"],
    );
    let (exit, text) = check(&["--printer", "uneven.json"]);
    assert_eq!(exit, 0, "{text}");
    let told = "The bed keeps 20 mm on the left, 10 mm on the right, 25 mm in front and 10 mm behind free\n";
    assert_has(&text, &[told]);
    let margin = |more: &[&str]| {
        let told = parsed(&check(&[more, &["--json"]].concat()).1);
        (
            told["printer"]["bed_margin"].clone(),
            told["report"]["digest"].clone(),
        )
    };
    let (own, first) = margin(&["--printer", "uneven.json"]);
    assert_eq!(
        own,
        json!({"chosen": "profile", "left_mm": 20, "right_mm": 10, "front_mm": 25, "back_mm": 10})
    );
    // the caller wins over the profile, also with none at all
    let (own, second) = margin(&["--printer", "uneven.json", "--bed-margin", "7.5mm"]);
    assert_eq!(
        own,
        json!({"chosen": "by_caller", "left_mm": 7.5, "right_mm": 7.5, "front_mm": 7.5, "back_mm": 7.5})
    );
    assert_ne!(first, second);
    let (own, _) = margin(&["--printer", "uneven.json", "--bed-margin", "0"]);
    assert_eq!(
        (&own["chosen"], &own["left_mm"]),
        (&json!("by_caller"), &json!(0))
    );

    // a profile that says that there is none is told apart from one that says nothing
    let zero = PRINTER.replace("}}", r#"},"bed_margin_mm":0}"#);
    fs::write(folder.0.join("zero.json"), zero).expect("a file");
    fs::write(folder.0.join("plain.json"), PRINTER).expect("a file");
    for (file, chosen) in [("zero.json", "profile"), ("plain.json", "none")] {
        let (own, _) = margin(&["--printer", file]);
        assert_eq!(
            own,
            json!({"chosen": chosen, "left_mm": 0, "right_mm": 0, "front_mm": 0, "back_mm": 0})
        );
    }

    for bad in ["wide", "128", "--bed-margin=-1"] {
        let args = match bad.starts_with("--") {
            true => vec![bad],
            false => vec!["--bed-margin", bad],
        };
        let (exit, text) = check(&[&args[..], &["--json"]].concat());
        assert_eq!(exit, 2, "{bad}: {text}");
    }
    let (_, text) = check(&["--bed-margin", "128"]);
    assert_has(&text, &["256 mm", "hint: give a smaller --bed-margin"]);
}

#[test]
fn arithmetic_and_index_failures_are_definite_when_trying_defaults() {
    for (code, expression) in [
        ("bad_index", "[10][index]"),
        ("not_finite", "1mm / ((1 - index) * 1mm)"),
        ("whole_too_large", "9007199254740992 + index"),
    ] {
        for (default, cause) in [(1, "the_model"), (0, "together")] {
            let line = format!(
                "let index = if width == 40mm && wall == 2mm {{ {default} }} else {{ 1 }}\n    dbg({expression})\n    let room ="
            );
            let model = HOLLOW.replace("let room =", &line);
            let folder = Folder::new("blame-arithmetic", &[("tray.fcad", &model)]);
            let (exit, text) =
                folder.told(&["check", "tray.fcad", "width=30mm", "wall=3mm", "--json"]);
            let answer: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(exit, 1, "{answer}");
            assert_eq!(answer["problems"][0]["code"], code, "{answer}");
            assert_eq!(answer["blame"]["cause"], cause, "{answer}");
        }
    }
}
