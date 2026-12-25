//! The command line: its status, its text and its JSON

use std::io::pipe;
use std::path::Path;
use std::process::{Command, Output};

use crate::made::{folder, plate, stl};

const ALL: &[&str] = &[
    "--surface",
    "0.01",
    "--precision",
    "0.5",
    "--bounds",
    "0.001",
    "--center",
    "0.001",
    "--volume",
    "0.01",
    "--area",
    "0.01",
    "--pose",
    "0.001",
    "--settings",
    "same",
    "--faces",
    "same",
    "--bytes",
    "any",
];

fn run(a: &Path, b: &Path, more: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_feruscad-compare"));
    command.arg("exports").arg(a).arg(b).args(more);
    command.output().expect("it can be run")
}

#[test]
fn a_reader_that_leaves_early_gets_the_status_of_the_answer() {
    let one = folder(&[("a.stl", stl(&plate([5.0, 5.0], 8.0, 3.0)))]);
    let two = folder(&[("a.stl", stl(&plate([5.05, 5.0], 8.0, 3.0)))]);
    for (other, status) in [(&one, 0), (&two, 1)] {
        // the other end is closed before the program begins
        let (reader, writer) = pipe().expect("a pipe can be made");
        drop(reader);
        let out = Command::new(env!("CARGO_BIN_EXE_feruscad-compare"))
            .arg("exports")
            .args([one.path(), other.path()])
            .args(ALL)
            .stdout(writer)
            .output()
            .expect("it can be run");
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!((out.status.code(), &*said), (Some(status), ""));
    }
}

#[test]
fn a_file_has_its_name_without_the_ending_in_capitals_or_not() {
    let data = stl(&plate([5.0, 5.0], 8.0, 3.0));
    let files = folder(&[("Plate.STL", data.clone()), ("other.stl", data)]);
    let [one, two] = ["Plate.STL", "other.stl"].map(|name| files.path().join(name));
    for (a, b, name) in [(&one, &two, "Plate"), (&two, &one, "other")] {
        let out = run(a, b, ALL);
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(0), "{said}");
        assert!(said.lines().any(|l| l.trim_end() == name), "{said}");
    }
}

#[test]
fn the_status_tells_the_outcome() {
    let one = folder(&[("a.stl", stl(&plate([5.0, 5.0], 8.0, 3.0)))]);
    let two = folder(&[("a.stl", stl(&plate([5.05, 5.0], 8.0, 3.0)))]);
    let none = folder::<&str>(&[]);
    let same = run(one.path(), one.path(), ALL);
    assert_eq!(same.status.code(), Some(0));
    let text = String::from_utf8(same.stdout).expect("it is text");
    assert!(
        text.ends_with("they agree in all 11 things that were judged. Not judged: bytes\n"),
        "{text}"
    );
    let differs = run(one.path(), two.path(), ALL);
    assert_eq!(differs.status.code(), Some(1));
    let text = String::from_utf8(differs.stdout).expect("it is text");
    assert!(text.contains("FAILS      surface there"), "{text}");
    assert_eq!(run(none.path(), none.path(), ALL).status.code(), Some(2));
    assert_eq!(
        run(one.path(), &none.path().join("no"), ALL).status.code(),
        Some(2)
    );
}

#[test]
fn a_limit_that_was_left_out_is_no_limit_that_holds() {
    let one = folder(&[("a.stl", stl(&plate([5.0, 5.0], 8.0, 3.0)))]);
    for i in (0..ALL.len()).step_by(2) {
        let mut less = ALL.to_vec();
        less.drain(i..i + 2);
        let out = run(one.path(), one.path(), &less);
        assert_eq!(out.status.code(), Some(2), "without {}", ALL[i]);
        let why = String::from_utf8(out.stderr).expect("it is text");
        assert!(why.contains(ALL[i]) && out.stdout.is_empty(), "{why}");
        for wrong in ["-1", "nan", "inf", "", "Same"] {
            let mut bad = ALL.to_vec();
            bad[i + 1] = wrong;
            assert_eq!(
                run(one.path(), one.path(), &bad).status.code(),
                Some(2),
                "{} {wrong}",
                ALL[i]
            );
        }
    }
}

#[test]
fn json_has_every_finding_with_its_verdict() {
    let one = folder(&[("a.stl", stl(&plate([5.0, 5.0], 8.0, 3.0)))]);
    let two = folder(&[("a.stl", stl(&plate([5.05, 5.0], 8.0, 3.0)))]);
    let mut more = ALL.to_vec();
    more.push("--json");
    let out = run(one.path(), two.path(), &more);
    assert_eq!(out.status.code(), Some(1));
    let told: serde_json::Value = serde_json::from_slice(&out.stdout).expect("it is JSON");
    assert_eq!(told["verdict"]["is"], "differ");
    assert_eq!(
        (&told["verdict"]["fails"], &told["verdict"]["holds"]),
        (&3.into(), &8.into())
    );
    assert_eq!(
        (&told["asked"]["surface"], &told["asked"]["bytes"]),
        (&0.01.into(), &"any".into())
    );
    let body = &told["groups"][1];
    assert_eq!(
        (&body["about"]["kind"], &body["about"]["part"]),
        (&"body".into(), &"a".into())
    );
    let findings = body["findings"].as_array().expect("it is a list");
    let of = |what: &str| {
        findings
            .iter()
            .find(|f| f["what"] == what)
            .expect("it is there")
    };
    let there = of("surface-there");
    assert_eq!(
        (&there["verdict"], &there["unit"], &there["limit"]),
        (&"fails".into(), &"mm".into(), &0.01.into())
    );
    assert!((there["apart"].as_f64().expect("it is a number") - 0.05).abs() < 1e-6);
    assert!((there["at"]["x"].as_f64().expect("it is a number") - 9.0).abs() < 4.1);
    assert_eq!(
        (&of("tunnels")["first"], &of("tunnels")["verdict"]),
        (&1.into(), &"holds".into())
    );
    assert_eq!(of("triangles")["verdict"], "told");
}
