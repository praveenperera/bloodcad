//! How long a build may take, as the caller says

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const BOX: &str = r#"//! A box

/// Across
input width: Length = 20mm in 5mm..=50mm

fn build() -> Result<Design> {
    design(parts: [part("a", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])
}
"#;

/// It would build spheres for much longer than a second, in fewer steps than a run has
const SLOW: &str = r#"//! A slow box

/// How many
input rounds: Int = 2 in 1..=300000

fn build() -> Result<Design> {
    for i in 0..rounds {
        let _ = sphere(radius: 10mm, center: (0mm, 0mm, 1mm * i))?
    }
    design(parts: [part("a", box(width: 5mm, depth: 5mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])
}
"#;

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

#[test]
fn a_caller_can_say_how_long_a_build_may_take() {
    let folder = Folder::new("seconds", &[("slow.fcad", SLOW)]);
    for command in ["check", "export"] {
        let (exit, text) = folder.told(&[command, "slow.fcad", "rounds=300000", "--seconds", "1"]);
        assert_eq!(exit, 1, "{text}");
        assert_has(&text, &["refused: 1 error"]);
        // the clock is read in each step of the geometry and also between them, and either can be the one that ends it
        let in_a_step = text.contains("give the run more time with `--seconds`");
        let between = text.contains("the model takes more than 1 s\n");
        assert!(in_a_step || between, "{text}");
        // what ends is the build and no limit for the whole command
        let (exit, text) = folder.told(&[command, "slow.fcad", "--seconds", "3600"]);
        assert_eq!(exit, 0, "{text}");
    }
    // an end that nobody could build is a failure and no refusal of the model
    let (exit, text) = folder.told(&["check", "slow.fcad", "--ends", "--seconds", "1", "--json"]);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (1, &json!(false)), "{text}");
    let results: Vec<&Value> = told["ends"]["alone"]
        .as_array()
        .expect("both ends")
        .iter()
        .map(|own| &own["result"])
        .collect();
    assert_eq!(results, ["holds", "fails"]);
}

#[test]
fn a_time_that_is_none_is_refused() {
    let folder = Folder::new("no-seconds", &[("box.fcad", BOX)]);
    for wrong in ["0", "3601", "1.5", "-1", "2m", ""] {
        let given = format!("--seconds={wrong}");
        for command in ["check", "export"] {
            let output = folder.run(&[command, "box.fcad", &given]);
            let said = String::from_utf8(output.stderr).expect("text");
            assert_eq!(output.status.code(), Some(2), "{given}: {said}");
            assert!(output.stdout.is_empty(), "{given}");
            assert_has(&said, &["--seconds"]);
        }
        assert!(!folder.0.join("out").exists(), "{given}");
    }
    let said = String::from_utf8(folder.run(&["check", "--help"]).stdout).expect("text");
    assert_has(&said, &["from 1 to 3600", "[default: 120]"]);
}
