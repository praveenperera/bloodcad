//! A fault of the program itself

#![cfg(target_os = "linux")]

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

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

/// A model runs in a thread with 512 MB for its stack, so a system that gives less makes the program fail for real
#[test]
fn a_fault_of_the_program_is_told_as_one_and_not_as_one_of_the_model() {
    use std::process::Command;

    let folder = Folder::new("crash", &[("box.bcad", BOX)]);
    let told = |arguments: &str| {
        let program = env!("CARGO_BIN_EXE_bloodcad");
        let output = Command::new("sh")
            .args(["-c", &format!("ulimit -v 500000; exec \"$0\" {arguments}")])
            .arg(program)
            .current_dir(&folder.0)
            .output()
            .expect("the command runs");
        // the line that Rust prints by itself would come before anybody knows what was written
        assert!(output.stderr.is_empty(), "{output:?}");
        let text = String::from_utf8(output.stdout).expect("text");
        (output.status.code(), text)
    };
    let (exit, text) = told("export box.bcad");
    assert_eq!(exit, Some(3), "{text}");
    assert!(text.starts_with("error[internal]: bloodcad itself failed at "));
    assert_has(
        &text,
        &[
            "run.rs:",
            "the system gives no thread",
            "says nothing about whether box.bcad is right",
            "\ncrashed: no files were written\n",
        ],
    );
    assert!(!text.contains("refused"), "{text}");
    assert!(!folder.0.join("out").exists());

    let (exit, text) = told("check box.bcad --json");
    let json = parsed(&text);
    assert_eq!(exit, Some(3), "{text}");
    assert_eq!(
        (
            &json["ok"],
            &json["crashed"],
            &json["files"],
            &json["written"]
        ),
        (
            &json!(false),
            &json!(true),
            &json!(["box.bcad"]),
            &json!([])
        )
    );
    assert_eq!(json["problems"][0]["code"], "internal");
    // with what it needs the same model holds
    assert_eq!(folder.told(&["export", "box.bcad"]).0, 0);
}
