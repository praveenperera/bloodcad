//! Model examples from source through the public command

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const MODEL: &str = r#"//! Two blocks

/// Across the base
input width: Length = 10mm in 5mm..=20mm

fn build() -> Result<Design> {
    ensure(width != 5mm, "the base needs room for screws")?
    let base = part("base", box(width, depth: 10mm, height: 4mm, center: (0mm, 0mm, 0mm))?)?
    let lid = part("lid", box(width, depth: 10mm, height: 4mm, center: (0mm, 0mm, 0mm))?, place: (0mm, 0mm, 6mm))?
    design(parts: [base, lid])
}

/// Dimensions of the largest version
test "wide blocks" {
given width=20mm
holds
part count is 2
has part "lid"
volume of "base" between 799mm3 and 801mm3
volume of design at least 1599mm3
size x of "lid" between 19.99mm and 20.01mm
low x of "base" at least -10.01mm
low z of "lid" between 3.99mm and 4.01mm
high z of design at most 8.01mm
gap between "base" and "lid" between 1.99mm and 2.01mm
parts "base" and "lid" are separate
}

test "narrow blocks" {
    given width = 5mm
    refuses "refused" because "room for screws"
}
"#;

fn parsed(folder: &Folder, arguments: &[&str]) -> (i32, Value) {
    let (exit, text) = folder.told(arguments);
    (exit, serde_json::from_str(&text).expect("one JSON object"))
}

#[test]
fn measures_geometry_and_checks_refusals_after_formatting() {
    let profile = r#"{"format":"kit-printer","version":1,"name":"Bench printer"}"#;
    let folder = Folder::new(
        "model-tests-geometry",
        &[("blocks.fcad", MODEL), ("bench.json", profile)],
    );
    assert_eq!(folder.told(&["fmt", "blocks.fcad"]).0, 0);
    let formatted = std::fs::read_to_string(folder.0.join("blocks.fcad")).unwrap();
    assert!(
        formatted
            .lines()
            .any(|line| line == r#"    low x of "base" at least -10.01mm"#)
    );
    assert_has(
        &formatted,
        &["    given width = 20mm", "    gap between", "    refuses"],
    );
    assert_eq!(folder.told(&["fmt", "blocks.fcad", "--check"]).0, 0);
    let (exit, result) = parsed(&folder, &["test", "blocks.fcad", "--json"]);
    assert_eq!(exit, 0, "{result}");
    assert_eq!(
        result["counts"],
        json!({"pass": 2, "fail": 0, "not_clear": 0})
    );
    assert_eq!(
        result["tests"][0]["description"],
        "Dimensions of the largest version"
    );
    assert_eq!(result["tests"][1]["findings"][0]["code"], "refused");
    let (exit, text) = folder.told(&["test", "blocks.fcad"]);
    assert_eq!(exit, 0);
    assert_has(
        &text,
        &[
            "pass wide blocks",
            "pass narrow blocks",
            "2 passed, 0 failed, 0 not clear",
        ],
    );
    let (exit, result) = parsed(
        &folder,
        &["test", "blocks.fcad", "--printer", "bench.json", "--json"],
    );
    assert_eq!(exit, 0, "{result}");
    assert_eq!(result["printer"]["name"], "Bench printer");
    assert_eq!(result["printer"]["chosen"], "by_caller");
    assert!(!folder.0.join("out").exists());
}

#[test]
fn accepts_contact_and_a_matching_failed_check() {
    let model = MODEL.replace("0mm, 0mm, 6mm", "0mm, 0mm, 4mm");
    let model = model.split("/// Dimensions").next().unwrap();
    let model = format!(
        r#"{model}
test "contact" {{
    holds
    parts "base" and "lid" touch
    gap between "base" and "lid" at most 0mm
}}
"#
    );
    let collision = model.replace("0mm, 0mm, 4mm", "0mm, 0mm, 3mm");
    let collision = collision.split("test \"contact\"").next().unwrap();
    let collision = format!(
        "{collision}\ntest \"clash\" {{ refuses \"overlap:base+lid\" because \"shared material\" }}"
    );
    let folder = Folder::new(
        "model-tests-contact",
        &[("contact.fcad", &model), ("clash.fcad", &collision)],
    );
    for file in ["contact.fcad", "clash.fcad"] {
        let (exit, result) = parsed(&folder, &["test", file, "--json"]);
        assert_eq!(exit, 0, "{result}");
        assert_eq!(result["tests"][0]["status"], "pass");
    }
}

#[test]
fn fails_when_refusal_holds_or_has_the_wrong_reason() {
    let model = format!(
        r#"{MODEL}
test "unexpected hold" {{ refuses }}
test "wrong reason" {{ given width = 5mm; refuses "refused" because "no such reason" }}
test "wrong size" {{ holds; size x of "base" at most 1mm }}
"#
    );
    let folder = Folder::new("model-tests-fail", &[("blocks.fcad", &model)]);
    let (exit, result) = parsed(&folder, &["test", "blocks.fcad", "--json"]);
    assert_eq!(exit, 1, "{result}");
    assert_eq!(
        result["counts"],
        json!({"pass": 2, "fail": 3, "not_clear": 0})
    );
    assert_eq!(result["tests"][2]["findings"][0]["code"], "unexpected_hold");
    let (exit, result) = parsed(
        &folder,
        &["test", "blocks.fcad", "--filter", "wide", "--json"],
    );
    assert_eq!(exit, 0, "{result}");
    assert_eq!(result["tests"].as_array().unwrap().len(), 1);
    // A normal build uses defaults and ignores failing test expectations.
    assert_eq!(folder.told(&["check", "blocks.fcad"]).0, 0);
    assert_eq!(folder.told(&["export", "blocks.fcad"]).0, 0);
}

#[test]
fn reports_invalid_declarations_and_usage_with_exit_two() {
    let no_tests = MODEL.split("/// Dimensions").next().unwrap();
    let bad_name = format!("{MODEL}\ntest \"bad input\" {{ given unknown = 5mm; holds }}");
    let bad_unit = format!("{MODEL}\ntest \"bad size\" {{ given width = 5mm3; holds }}");
    let bad_range = format!("{MODEL}\ntest \"bad range\" {{ given width = 50mm; holds }}");
    let bad_assert =
        format!("{MODEL}\ntest \"bad assertion\" {{ holds; volume of design at least 5mm }}");
    let folder = Folder::new(
        "model-tests-invalid",
        &[
            ("none.fcad", no_tests),
            ("unknown.fcad", &bad_name),
            ("units.fcad", &bad_unit),
            ("range.fcad", &bad_range),
            ("assert.fcad", &bad_assert),
            ("bad-profile.json", "{}"),
        ],
    );
    for (file, code) in [
        ("unknown.fcad", "unknown_size"),
        ("units.fcad", "unit_mismatch"),
        ("range.fcad", "size_out_of_range"),
        ("assert.fcad", "unexpected_token"),
    ] {
        let (exit, result) = parsed(&folder, &["test", file, "--filter", "wide", "--json"]);
        assert_eq!(exit, 2, "{result}");
        assert_eq!(result["problems"][0]["code"], code, "{result}");
        assert_eq!(folder.told(&["fmt", file, "--check"]).0, 1);
    }
    for args in [
        vec!["test", "none.fcad", "--json"],
        vec!["test", "unknown.fcad", "--seconds", "0", "--json"],
        vec!["test", "missing.fcad", "--json"],
        vec!["test", "none.fcad", "--filter", "missing", "--json"],
        vec![
            "test",
            "none.fcad",
            "--printer",
            "bad-profile.json",
            "--json",
        ],
    ] {
        assert_eq!(parsed(&folder, &args).0, 2);
    }
}

#[test]
fn a_timed_out_run_cannot_satisfy_even_an_unqualified_refusal() {
    let model = r#"/// How many spheres to try
input rounds: Int = 1 in 1..=300000
fn build() -> Result<Design> {
    for i in 0..rounds {
        let _ = sphere(radius: 10mm, center: (0mm, 0mm, i * 1mm))?
    }
    design(parts: [part("a", box(width: 8mm, depth: 8mm, height: 8mm, center: (0mm, 0mm, 0mm))?)?])
}
test "slow" { given rounds = 300000; refuses }
test "next" { holds }
"#;
    let folder = Folder::new("model-tests-timeout", &[("slow.fcad", model)]);
    let (exit, result) = parsed(&folder, &["test", "slow.fcad", "--seconds", "1", "--json"]);
    assert_eq!(exit, 1, "{result}");
    assert_eq!(
        result["counts"],
        json!({"pass": 1, "fail": 0, "not_clear": 1})
    );
    assert_eq!(result["tests"][0]["findings"][0]["code"], "budget");
}

#[test]
fn an_unsupported_check_is_unclear_for_both_expectations() {
    let model = r#"//! A block on a long part

/// Along x
input width: Length = 20mm in 4mm..=300mm

fn build() -> Result<Design> {
    let long = box(width: 100mm, depth: 20mm, height: 10mm, center: (0mm, 0mm, 5mm))?
    let middle = plane(at: (0mm, 0mm, 0mm), facing: X)?
    let long = split("long", long, seams: [seam(middle, .Pins(diameter: 5mm, depth: 12mm, count: 2))?])?
    let block = part("block", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 12.5mm))?)?
    design(parts: [long, block], fits: [rests_on(block, long)?])
}
test "unknown holding" { holds }
test "unknown refusal" { given width = 300mm; refuses "bed:block" }
"#;
    let folder = Folder::new("model-tests-unsupported", &[("rests.fcad", model)]);
    let (exit, result) = parsed(&folder, &["test", "rests.fcad", "--json"]);
    assert_eq!(exit, 1, "{result}");
    assert_eq!(
        result["counts"],
        json!({"pass": 0, "fail": 0, "not_clear": 2})
    );
    let findings = result["tests"][1]["findings"].as_array().unwrap();
    assert!(
        findings
            .iter()
            .any(|finding| finding["code"] == "bed:block" && finding["status"] == "fail")
    );
    assert!(findings.iter().any(
        |finding| finding["code"] == "rests-on:block+long" && finding["status"] == "not_clear"
    ));
}

#[test]
fn given_uses_the_value_of_an_underscored_integer() {
    let model = r#"/// Number of rounds
input rounds: Int = 1 in 1..=300_000

fn build() -> Result<Design> {
    ensure(rounds == 300000, "wrong count")?
    design(parts: [part("a", box(width: 8mm, depth: 8mm, height: 8mm, center: (0mm, 0mm, 0mm))?)?])
}
test "large count" { given rounds = 300_000; holds }
"#;
    let folder = Folder::new("model-tests-integer", &[("count.fcad", model)]);
    let (exit, result) = parsed(&folder, &["test", "count.fcad", "--json"]);
    assert_eq!(exit, 0, "{result}");
    assert_eq!(result["tests"][0]["status"], "pass");
}
