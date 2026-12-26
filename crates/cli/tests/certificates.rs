//! From a model to a certificate that another program proves again

#[path = "shared/folder.rs"]
mod folder;

use std::fs;
use std::path::Path;

use feruscad_check::{CertificateReport, Limits, check_certificate};
use folder::{Folder, assert_has};
use serde_json::{Value, json};

/// A lid on a box, with a lip that has a gap to the walls
const BOX: &str = r#"//! A box with its lid

/// Between the lip and each wall
input play: Length = 0.3mm in -1mm..=1mm

fn build() -> Result<Design> {
    let cup = box(width: 40mm, depth: 30mm, height: 20mm, center: (0mm, 0mm, 10mm))?
    let cup = cup.cut(box(width: 36mm, depth: 26mm, height: 20mm, center: (0mm, 0mm, 12mm))?)?
    let lip = box(width: 36mm - 2 * play, depth: 26mm - 2 * play, height: 3mm, center: (0mm, 0mm, 18.5mm))?
    let lid = box(width: 40mm, depth: 30mm, height: 2mm, center: (0mm, 0mm, 21mm))?.join(lip)?
    let cup = part("cup", cup)?
    let lid = part("lid", lid, print: turn(180deg, around: X))?
    design(parts: [cup, lid], fits: [
        rests_on(lid, cup)?,
        clearance(cup, lid, gap: 0.3mm, pulled: (0mm, 0mm, 0.5mm))?,
    ])
}
"#;

/// A frame around a rail that is closed at both ends
const CAUGHT: &str = r#"//! A ring on a spool

fn disk(z: Length) -> Result<Solid> { cylinder(radius: 10mm, height: 2mm, at: (0mm, 0mm, z)) }

fn build() -> Result<Design> {
    let spool = cylinder(radius: 4mm, height: 20mm, at: (0mm, 0mm, 0mm))?
    let spool = spool.join(disk(0mm)?)?.join(disk(18mm)?)?
    let ring = cylinder(radius: 9mm, height: 5mm, at: (0mm, 0mm, 7mm))?
    let ring = ring.cut(cylinder(radius: 5mm, height: 7mm, at: (0mm, 0mm, 6mm))?)?
    design(parts: [part("spool", spool)?, part("ring", ring)?])
}
"#;

fn judged(folder: &Folder, export: &str, certificate: &str) -> CertificateReport {
    let [export, certificate] = [export, certificate].map(|name| folder.0.join(name));
    check_certificate(&export, &certificate, &Limits::USUAL).expect("the files can be read")
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).expect("a file")).expect("JSON")
}

#[test]
fn an_export_with_its_certificate_is_proven_again() {
    let folder = Folder::new("certified", &[("box.fcad", BOX)]);
    let export = [
        "export",
        "box.fcad",
        "--out",
        "out",
        "--certificate",
        "out/box.json",
    ];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    let told = "wrote out/box.json: 3 certified, 0 refuted, 0 unsupported\nok, ";
    assert_has(&text, &[told]);
    let report = judged(&folder, "out", "out/box.json");
    assert!(report.is_certified(), "{report:?}");
    assert_eq!(report.counts(), [3, 0, 0, 0]);

    let (_, answer) = folder.told(&[&export[..], &["--json"]].concat());
    let answer: Value = serde_json::from_str(&answer).expect("JSON");
    let own = &answer["certificate"];
    assert_eq!(own["file"], json!("out/box.json"));
    let counts = ["certified", "refuted", "unsupported"].map(|word| own[word].as_u64());
    assert_eq!(counts, [Some(3), Some(0), Some(0)]);
    assert_eq!(own["claims"][0]["outcome"], json!("certified"));
    assert_eq!(own["claims"][0]["reason"], Value::Null);
}

/// A check writes no other files, and the certificate is the one for the files that an export writes
#[test]
fn a_check_gives_the_certificate_of_the_export() {
    let folder = Folder::new("certified-check", &[("box.fcad", BOX)]);
    let (exit, text) = folder.told(&["check", "box.fcad", "--certificate", "box.json"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &["wrote box.json: 3 certified, 0 refuted, 0 unsupported\n"],
    );
    assert!(!folder.0.join("out").exists());
    let (exit, text) = folder.told(&["export", "box.fcad", "--out", "out"]);
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("certified"), "{text}");
    assert!(judged(&folder, "out", "box.json").is_certified());

    // other sizes give other files, and the certificate is not about them
    let (exit, text) = folder.told(&["export", "box.fcad", "play=0.31mm", "--out", "other"]);
    assert_eq!(exit, 0, "{text}");
    let report = judged(&folder, "other", "box.json");
    assert!(!report.is_certified());
    assert_eq!(
        report.faults,
        ["the certificate is about another mesh of lid"]
    );
}

#[test]
fn a_certificate_that_somebody_changed_is_rejected() {
    let folder = Folder::new("certified-changed", &[("box.fcad", BOX)]);
    let (exit, text) = folder.told(&[
        "export",
        "box.fcad",
        "--out",
        "out",
        "--certificate",
        "box.json",
    ]);
    assert_eq!(exit, 0, "{text}");
    let whole = read_json(&folder.0.join("box.json"));
    let claims = whole["claims"].as_array().expect("a list");
    let gap = claims.iter().position(|own| own["claim"] == "clearance");
    let gap = gap.expect("a clearance");
    let steps = format!("/claims/{gap}/separation/steps");
    let all = whole.pointer(&steps).and_then(Value::as_array);
    let plane = all.and_then(|all| all.iter().position(|step| step.get("plane").is_some()));
    let plane = format!("{steps}/{}/plane", plane.expect("a plane"));
    let changes = [
        (format!("/claims/{gap}/min_gap_mm"), json!(0.31)),
        (format!("{plane}/normal"), json!([0.0, 0.6, 0.8])),
        (format!("{plane}/offset_mm"), json!(100.0)),
        (format!("{steps}/0"), json!({"split_first": 0})),
        (format!("/claims/{gap}/separation/first_order/0"), json!(1)),
        (format!("/claims/{gap}/first"), json!("lid")),
    ];
    for (at, to) in changes {
        let mut own = whole.clone();
        *own.pointer_mut(&at).expect("it is there") = to;
        fs::write(folder.0.join("changed.json"), own.to_string()).expect("a file");
        let report = judged(&folder, "out", "changed.json");
        assert_eq!(report.counts(), [2, 0, 0, 1], "{at}");
        assert!(!report.is_certified());
    }

    // one bit of one corner, as a file that went bad or was made better by hand
    let mesh = folder.0.join("out/parts/cup.stl");
    let mut bytes = fs::read(&mesh).expect("a file");
    bytes[84 + 12] ^= 1;
    fs::write(&mesh, bytes).expect("a file");
    let [out, certificate] = ["out", "box.json"].map(|name| folder.0.join(name));
    let refused = check_certificate(&out, &certificate, &Limits::USUAL);
    let why = refused.expect_err("another file").to_string();
    assert_has(&why, &["cup.stl is not the file that parts.json describes"]);
}

/// The checks pass, and the certificate says what it has no proof for
#[test]
fn parts_that_catch_each_other_are_told_as_unsupported() {
    let folder = Folder::new("certified-caught", &[("ring.fcad", CAUGHT)]);
    let export = [
        "export",
        "ring.fcad",
        "--out",
        "out",
        "--certificate",
        "ring.json",
    ];
    let (exit, text) = folder.told(&export);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "unsupported spool and ring share no material deeper than 0.001mm: no straight way was found",
            "wrote ring.json: 0 certified, 0 refuted, 1 unsupported\n",
        ],
    );
    let report = judged(&folder, "out", "ring.json");
    assert_eq!(report.counts(), [0, 0, 1, 0]);
    assert!(!report.is_certified());
    let own = read_json(&folder.0.join("ring.json"));
    assert_eq!(own["claims"][0]["outcome"], json!("unsupported"));
    assert_eq!(own["claims"][0]["reason"], json!("no_straight_way"));
}

/// A design that is refused has witnesses, but an export of it writes nothing
#[test]
fn parts_in_each_other_are_refuted() {
    let folder = Folder::new("certified-refuted", &[("box.fcad", BOX)]);
    let wide = ["box.fcad", "play=-0.5mm", "--certificate", "box.json"];
    let (exit, text) = folder.told(&[&["check"], &wide[..]].concat());
    assert_eq!(exit, 1, "{text}");
    assert_has(
        &text,
        &[
            "refuted cup and lid share no material deeper than 0.001mm: a ball ",
            "wrote box.json: 0 certified, 3 refuted, 0 unsupported\n",
            "refused: ",
        ],
    );
    let whole = fs::read(folder.0.join("box.json")).expect("a file");
    let (exit, text) = folder.told(&[&["export"], &wide[..]].concat());
    assert_eq!(exit, 1, "{text}");
    let told = "note no certificate was written, as the design does not hold\n";
    assert_has(&text, &[told]);
    assert_eq!(fs::read(folder.0.join("box.json")).expect("a file"), whole);
}

#[test]
fn a_certificate_write_failure_takes_precedence_over_refusal() {
    let folder = Folder::new("refused-unwritten", &[("box.fcad", BOX)]);
    let (exit, text) = folder.told(&[
        "check",
        "box.fcad",
        "play=-0.5mm",
        "--certificate",
        "none/box.json",
    ]);
    assert_eq!(exit, 2, "{text}");
    assert_has(
        &text,
        &[
            "refused: ",
            "certificate none/box.json",
            "name a file in a folder that is there",
        ],
    );
}

#[test]
fn a_real_design_is_certified_whole() {
    let bassinet = include_str!("../../../models/bassinet.fcad");
    let folder = Folder::new("certified-bassinet", &[("bassinet.fcad", bassinet)]);
    let (exit, text) = folder.told(&[
        "export",
        "bassinet.fcad",
        "--out",
        "out",
        "--certificate",
        "own.json",
    ]);
    assert_eq!(exit, 0, "{text}");
    let report = judged(&folder, "out", "own.json");
    assert!(report.is_certified(), "{:#?}", report.claims);
    assert_eq!(report.counts(), [7, 0, 0, 0]);
}

#[test]
fn a_file_that_cannot_be_written_is_told() {
    let sizes = r#"{"variants": {"tight": {"play": "0.3mm"}, "loose": {"play": "0.5mm"}}}"#;
    let folder = Folder::new(
        "certified-nowhere",
        &[("box.fcad", BOX), ("sizes.json", sizes)],
    );
    let nowhere = ["--certificate", "none/box.json"];
    for command in ["check", "export"] {
        let (exit, text) = folder.told(&[&[command, "box.fcad"], &nowhere[..]].concat());
        assert_eq!(exit, 2, "{text}");
        assert_has(
            &text,
            &[
                "certificate none/box.json",
                "name a file in a folder that is there",
                "failed: the certificate is not written, ",
            ],
        );
    }
    // the model is no place for it, and one file is not for several designs
    let slip = folder.run(&["check", "box.fcad", "--certificate", "box.fcad"]);
    assert_eq!(slip.status.code(), Some(2));
    let kept = fs::read_to_string(folder.0.join("box.fcad")).expect("the model");
    assert_eq!(kept, BOX);
    let all = ["--file", "sizes.json", "--certificate", "own.json"];
    let (exit, text) = folder.told(&[&["check", "box.fcad"], &all[..]].concat());
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["--certificate is for one build"]);
}

#[test]
fn a_check_without_it_says_nothing_about_it() {
    let folder = Folder::new("certified-not", &[("box.fcad", BOX)]);
    let (_, text) = folder.told(&["check", "box.fcad"]);
    assert!(!text.contains("certif"), "{text}");
    let (_, answer) = folder.told(&["check", "box.fcad", "--json"]);
    assert_has(&answer, &[r#""certificate":null"#]);
}

const MIXED: &str = r#"/// Motor depth
input depth: Length = 10mm in 10mm..=20mm
fn build() -> Result<Design> {
    let base = part("base", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 2mm))?)?
    let lid = part("lid", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 8mm))?)?
    let motor = reference("motor", box(width: 10mm, depth, height: 4mm, center: (25mm, 0mm, 2mm))?)?
    design(parts: [base, lid, motor])
}
"#;

#[test]
fn certificates_cover_every_manifest_part_and_pair() {
    for (name, fit, expected) in [
        ("motor-alone", "", [1, 0, 2, 0]),
        (
            "motor-fit",
            ", fits: [clearance(base, motor, gap: 15mm)?]",
            [2, 0, 1, 0],
        ),
        (
            "motor-pulled",
            ", fits: [clearance(base, motor, gap: 16mm, pulled: (1mm, 0mm, 0mm))?]",
            [2, 0, 2, 0],
        ),
    ] {
        let model = MIXED.replace("motor])", &format!("motor]{fit})"));
        let folder = Folder::new(name, &[("mixed.fcad", &model)]);
        let (exit, text) = folder.told(&[
            "export",
            "mixed.fcad",
            "--out",
            "out",
            "--certificate",
            "out/cert.json",
            "--json",
        ]);
        assert_eq!(exit, 0, "{text}");
        let answer: Value = serde_json::from_str(&text).unwrap();
        let counts = ["certified", "refuted", "unsupported"]
            .map(|key| answer["certificate"][key].as_u64().unwrap() as usize);
        assert_eq!(counts, expected[..3]);
        let report = judged(&folder, "out", "out/cert.json");
        assert!(report.faults.is_empty(), "{report:?}");
        assert_eq!(report.counts(), expected);
        let path = folder.0.join("out/cert.json");
        let original = read_json(&path);
        let mut missing = original.clone();
        missing["claims"].as_array_mut().unwrap().remove(0);
        fs::write(&path, missing.to_string()).unwrap();
        assert_eq!(
            judged(&folder, "out", "out/cert.json").faults,
            ["nothing is said about base and lid"]
        );
        fs::write(&path, original.to_string()).unwrap();
        let list = folder.0.join("out/parts.json");
        let mut manifest = read_json(&list);
        manifest["parts"]
            .as_array_mut()
            .unwrap()
            .retain(|part| part["id"] != "base");
        fs::write(list, manifest.to_string()).unwrap();
        assert_eq!(
            judged(&folder, "out", "out/cert.json").faults,
            ["the certificate has a part base, which is not there"]
        );
    }
}

#[test]
fn a_larger_motor_changes_the_design_but_not_the_print() {
    let folder = Folder::new("larger-motor", &[("mixed.fcad", MIXED)]);
    let export = |depth| {
        let (exit, text) = folder.told(&["export", "mixed.fcad", depth, "--out", "out", "--json"]);
        assert_eq!(exit, 0, "{text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    export("depth=10mm");
    let after = export("depth=20mm");
    let delta = &after["export"]["delta"];
    assert_eq!(delta["is_same_design"], false);
    assert_eq!(delta["resized"], json!([]));
    for side in ["before", "after"] {
        assert_eq!(delta["parts"][side], 2);
        assert_eq!(delta["volume_mm3"][side], 800);
        assert_eq!(delta["rough_solid_mass_g"][side], 0.992);
    }
}

fn contents(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(path.clone(), fs::read(path).unwrap());
            }
        }
    }
    files
}

#[test]
fn a_certificate_cannot_replace_any_file_of_an_export() {
    let model = r#"fn build() -> Result<Design> {
    let base = part("base", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 2mm))?)?
    let lid = part("lid", box(width: 10mm, depth: 10mm, height: 4mm, center: (0mm, 0mm, 8mm))?)?
    design(parts: [base, lid])
}
"#;
    let folder = Folder::new("certificate-target", &[("plain.fcad", model)]);
    let out = folder.0.join("out");
    fs::create_dir(&out).unwrap();
    let export = |certificate: &str| {
        let (exit, text) = folder.told(&[
            "export",
            "plain.fcad",
            "--out",
            "out",
            "--certificate",
            certificate,
            "--json",
        ]);
        (exit, serde_json::from_str::<Value>(&text).unwrap())
    };
    for existing in [false, true] {
        if existing {
            let (exit, text) = export("out/cert.json");
            assert_eq!(exit, 0, "{text}");
            assert_eq!(
                judged(&folder, "out", "out/cert.json").counts(),
                [1, 0, 0, 0]
            );
            fs::write(folder.0.join("plain.fcad"), model.replace("8mm", "12mm")).unwrap();
        }
        let before = contents(&out);
        for name in [
            "parts.json",
            "report.json",
            "part-order.json",
            ".print-files.json",
        ] {
            let (exit, result) = export(&format!("out/../out/./{name}"));
            assert_eq!(exit, 2, "{result}");
            assert_eq!(result["ok"], false);
            assert_has(&result.to_string(), &["the export already writes", name]);
            assert_eq!(contents(&out), before);
        }
    }
    fs::write(out.join("cert.json"), "old").unwrap();
    let (exit, text) = export("out/cert.json");
    assert_eq!(exit, 0, "{text}");
    assert_eq!(
        judged(&folder, "out", "out/cert.json").counts(),
        [1, 0, 0, 0]
    );
}

#[cfg(unix)]
#[test]
fn a_certificate_link_cannot_replace_a_mesh() {
    let folder = Folder::new("certificate-link", &[("mixed.fcad", MIXED)]);
    let args = ["export", "mixed.fcad", "--out", "out"];
    assert_eq!(folder.told(&args).0, 0);
    let out = folder.0.join("out");
    std::os::unix::fs::symlink(out.join("parts/base.stl"), folder.0.join("alias.json")).unwrap();
    let before = contents(&out);
    let (exit, text) =
        folder.told(&[&args[..], &["depth=20mm", "--certificate", "alias.json"]].concat());
    assert_eq!(exit, 2, "{text}");
    assert_has(&text, &["the export already writes", "base.stl"]);
    assert_eq!(contents(&out), before);
}
