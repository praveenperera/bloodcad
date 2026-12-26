//! Coverage and counterexamples for a check of declared ranges.

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const DISCRETE: &str = r#"
enum Style { Plain, Wide }
/// Number of holes
input holes: Int = 1 in 1..=4
/// Depth style
input style: Style = .Plain
/// Raise the top for a rib
input rib: Bool = false

fn build() -> Result<Design> {
    let depth = if style == .Wide { 12mm } else { 10mm }
    let height = if rib { 6mm } else { 5mm }
    let width = 10mm + holes * 1mm
    design(parts: [part("a", box(width, depth: depth, height: height, center: (0mm, 0mm, height / 2))?)?])
}
"#;

const CONTINUOUS: &str = r#"
/// Width of the part
input width: Length = 10mm in 10mm..=18mm

fn build() -> Result<Design> {
    design(parts: [part("a", box(width, depth: 10mm, height: 5mm, center: (0mm, 0mm, 2.5mm))?)?])
}
"#;

fn check(folder: &Folder, extra: &[&str]) -> (i32, Value) {
    let args = ["check", "model.fcad", "--json"];
    let (exit, text) = folder.told(&[args.as_slice(), extra].concat());
    (
        exit,
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}")),
    )
}

fn regions<'a>(result: &'a Value, status: &str) -> &'a [Value] {
    result["ranges"][status]
        .as_array()
        .unwrap_or_else(|| panic!("{result}"))
}

#[test]
fn exhausts_the_discrete_product_and_reports_an_exact_remainder() {
    let folder = Folder::new("all-discrete", &[("model.fcad", DISCRETE)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(report["ranges"]["all_proven"], true);
    assert_eq!(report["ranges"]["builds"], 16);
    assert_eq!(regions(&report, "proven").len(), 16);
    let cases: std::collections::BTreeSet<_> = regions(&report, "proven")
        .iter()
        .map(|region| {
            let axes = &region["region"];
            (
                axes[0]["low"].as_str().unwrap(),
                axes[1]["choices"][0].as_str().unwrap(),
                axes[2]["choices"][0].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(cases.len(), 16);

    let (exit, limited) = check(&folder, &["--ranges", "--builds", "1"]);
    assert_eq!(exit, 1, "{limited}");
    assert_eq!(limited["ranges"]["all_proven"], false);
    assert_eq!(regions(&limited, "proven").len(), 1);
    let rest = regions(&limited, "open");
    assert_eq!(rest.len(), 3);
    assert_eq!(rest.last().unwrap()["region"][0]["low"], "2");
    assert_eq!(rest.last().unwrap()["region"][0]["high"], "4");

    let (_, none) = check(&folder, &["--all-sizes", "--builds", "0"]);
    assert_eq!(none["ranges"]["builds"], 0);
    assert_eq!(regions(&none, "open").len(), 1);
}

#[test]
fn checks_input_rules_for_each_assignment() {
    let model = DISCRETE.replace("fn build", "require !rib || holes < 4\n\nfn build");
    let folder = Folder::new("range-rules", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert_eq!(regions(&report, "proven").len(), 14);
    let failed = regions(&report, "failed");
    assert_eq!(failed.len(), 2);
    for region in failed {
        let witness = &region["counterexamples"][0];
        assert_eq!(witness["problems"][0]["code"], "broken_rule");
        assert_eq!(witness["inputs"][0]["value"], "4");
        assert_eq!(witness["inputs"][2]["value"], "true");
    }
}

#[test]
fn raises_the_region_budget_for_explicit_build_limits() {
    let model = CONTINUOUS
        .replace(
            "input width: Length = 10mm in 10mm..=18mm",
            "input steps: Int = 1 in 1..=2049",
        )
        .replace(
            "    design(parts:",
            "    let width = 10mm + steps * 0.001mm\n    design(parts:",
        );
    let folder = Folder::new("large-discrete", &[("model.fcad", &model)]);
    let (exit, report) = check(
        &folder,
        &["--all-sizes", "--builds", "2049", "--seconds", "60"],
    );
    let ranges = &report["ranges"];
    assert_eq!(ranges["builds"], 2049, "{:?}", regions(&report, "open"));
    assert_eq!(exit, 0);
    assert_eq!(ranges["all_proven"], true);
    assert_eq!(regions(&report, "proven").len(), 2049);
    assert!(regions(&report, "open").is_empty());
}

#[test]
fn finds_an_interior_integer_that_breaks_geometry() {
    let model = DISCRETE.replace("10mm + holes * 1mm", "if holes == 3 { -1mm } else { 10mm }");
    let folder = Folder::new("integer-hole", &[("model.fcad", &model)]);
    assert_eq!(check(&folder, &["--ends"]).0, 0);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert_eq!(report["ranges"]["all_proven"], false);
    assert_eq!(regions(&report, "proven").len(), 12);
    let failed = regions(&report, "failed");
    assert_eq!(failed.len(), 4);
    for region in failed {
        let witness = &region["counterexamples"][0];
        assert_eq!(witness["inputs"][0], json!({"name": "holes", "value": "3"}));
        assert!(
            !witness["problems"][0]["reason"]
                .as_str()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn proves_a_wall_bound_and_samples_its_geometry() {
    let model = CONTINUOUS.replace("fn build() -> Result<Design> {",
        "let hole = 4mm\nfn build() -> Result<Design> {\n    let wall: Length = (width - hole) / 2\n    ensure(wall > 2mm && wall.squared() > 4mm2, \"the hole needs a wall\")?");
    let folder = Folder::new("proven-wall", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(report["ranges"]["all_proven"], false);
    assert!(regions(&report, "proven").is_empty());
    let sampled = regions(&report, "sampled");
    assert_eq!(sampled.len(), 4);
    for region in sampled {
        assert_eq!(region["guards"][0]["verdict"], "proven", "{report}");
        assert_eq!(region["samples"], 3);
    }
}

#[test]
fn samples_a_division_with_an_unsupported_numerator_and_a_nonzero_divisor() {
    let model = CONTINUOUS
        .replace(
            "fn build() -> Result<Design> {",
            "/// Raise the part\ninput tall: Bool = false\n\nfn build() -> Result<Design> {\n    let height = if tall { 8mm } else { 6mm }\n    let half = height / 2",
        )
        .replace("height: 5mm, center: (0mm, 0mm, 2.5mm)", "height: height, center: (0mm, 0mm, half)");
    let folder = Folder::new("known-divisor", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    let open = regions(&report, "open");
    assert!(open.is_empty(), "{:?}", open.first());
    assert_eq!(exit, 0, "{report}");
    let sampled = regions(&report, "sampled");
    assert_eq!(sampled.len(), 8);
    assert!(
        sampled
            .iter()
            .all(|region| region["guards"] == json!([]) && region["samples"] == 3)
    );
}

#[test]
fn reports_the_unknown_divisor_in_a_chain_of_divisions() {
    let model = CONTINUOUS.replace(
        "    design(parts:",
        "    let divisor = if width > 14mm { 1 } else { 2 }\n    let width = width / divisor / 2\n    design(parts:",
    );
    let folder = Folder::new("unknown-divisor", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert!(regions(&report, "failed").is_empty());
    let open = regions(&report, "open");
    assert_eq!(open.len(), 64);
    for region in open {
        let guards = region["guards"].as_array().unwrap();
        assert_eq!(guards.len(), 1, "{region}");
        assert_eq!(guards[0]["condition"], "width / divisor", "{region}");
        assert_eq!(guards[0]["verdict"], "open", "{region}");
        assert_eq!(region["samples"], 3);
    }
}

#[test]
fn leaves_a_divisor_whose_bound_contains_zero_open() {
    let model = CONTINUOUS.replace("fn build() -> Result<Design> {",
        "fn build() -> Result<Design> {\n    let ratio = 1mm / (width - width + 0.001mm)\n    ensure(ratio > 0, \"positive ratio\")?");
    let folder = Folder::new("open-division", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert_eq!(report["ranges"]["all_proven"], false);
    assert!(regions(&report, "proven").is_empty());
    assert!(regions(&report, "sampled").is_empty());
    assert!(regions(&report, "failed").is_empty());
    assert_eq!(regions(&report, "open").len(), 64);
    for region in regions(&report, "open") {
        assert_eq!(region["guards"][0]["verdict"], "open");
        assert_eq!(region["samples"], 3);
    }
}

#[test]
fn leaves_division_open_after_an_unsupported_boolean_operand() {
    let model = CONTINUOUS.replace(
        "fn build() -> Result<Design> {",
        "enum Mode { A, B }\n/// Select the build mode\ninput mode: Mode = .A\n\nfn build() -> Result<Design> {",
    );
    for operator in ["&&", "||"] {
        let model = model.replace(
            "    design(parts:",
            &format!(
                "    let active = (mode == .A) {operator} (1mm / (width - 13.7mm) > 0)\n    let width = if active {{ width + 1mm }} else {{ width }}\n    design(parts:"
            ),
        );
        let folder = Folder::new("boolean-divisor", &[("model.fcad", &model)]);
        let (exit, report) = check(&folder, &["--all-sizes"]);
        assert_eq!(exit, 1, "{report}");
        assert!(regions(&report, "failed").is_empty(), "{report}");
        assert!(!regions(&report, "sampled").is_empty(), "{report}");
        let open = regions(&report, "open");
        assert_eq!(open.len(), 2, "{report}");
        for region in open {
            assert_eq!(region["guards"][0]["condition"], "1mm / (width - 13.7mm)");
            assert_eq!(region["guards"][0]["verdict"], "open");
            assert_eq!(region["samples"], 3);
        }
    }
}

#[test]
fn leaves_a_remainder_with_a_possible_zero_divisor_open() {
    let model = CONTINUOUS.replace(
        "    design(parts:",
        "    let rest = width % (width - 13.7mm)\n    let width = width + rest\n    design(parts:",
    );
    let folder = Folder::new("open-remainder", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert!(regions(&report, "failed").is_empty(), "{report}");
    assert!(!regions(&report, "sampled").is_empty(), "{report}");
    let open = regions(&report, "open");
    assert_eq!(open.len(), 1, "{report}");
    assert_eq!(
        open[0]["guards"][0]["condition"],
        "width % (width - 13.7mm)"
    );
    assert_eq!(open[0]["guards"][0]["verdict"], "open");
    assert_eq!(open[0]["samples"], 3);
}

#[test]
fn samples_a_remainder_with_an_unsupported_numerator_and_a_nonzero_divisor() {
    let model = CONTINUOUS.replace(
        "    design(parts:",
        "    let length = if width < 14mm { width } else { width + 1mm }\n    let rest = length % 2mm\n    let width = width + rest\n    design(parts:",
    );
    let folder = Folder::new("known-remainder-divisor", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 0, "{report}");
    assert!(regions(&report, "open").is_empty(), "{report}");
    assert_eq!(regions(&report, "sampled").len(), 4, "{report}");
}

#[test]
fn records_a_singularity_as_a_concrete_failure() {
    let model = CONTINUOUS.replace("fn build() -> Result<Design> {",
        "fn build() -> Result<Design> {\n    ensure((1mm / (width - 14mm)).abs() > 0, \"finite positive ratio\")?");
    let folder = Folder::new("zero-division", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    let witness = &regions(&report, "failed")[0]["counterexamples"][0];
    assert_eq!(witness["inputs"][0]["value"], "14mm");
    assert_eq!(witness["problems"][0]["code"], "not_finite");
    assert!(
        regions(&report, "open")
            .iter()
            .any(|r| r["guards"][0]["verdict"] == "open")
    );
}

#[test]
fn subdivision_finds_and_bounds_an_interior_refusal() {
    let model = CONTINUOUS.replace("fn build() -> Result<Design> {",
        "fn build() -> Result<Design> {\n    ensure((width - 12mm).abs() > 0.4mm, \"the hole meets the boss\")?");
    let folder = Folder::new("bumps-cross", &[("model.fcad", &model)]);
    assert_eq!(check(&folder, &["--ends"]).0, 0);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    let failed = regions(&report, "failed");
    assert!(
        failed
            .iter()
            .any(|region| region["guards"][0]["verdict"] == "refuted")
    );
    assert!(
        failed.iter().any(
            |region| region["counterexamples"]
                .as_array()
                .unwrap()
                .iter()
                .any(|witness| {
                    witness["inputs"][0]["value"] == "12mm"
                        && witness["problems"][0]["reason"] == "the hole meets the boss"
                })
        ),
        "{report}"
    );
}

#[test]
fn samples_geometry_at_corners_and_midpoints_until_the_budget_ends() {
    let folder = Folder::new("sampled-geometry", &[("model.fcad", CONTINUOUS)]);
    let (exit, report) = check(&folder, &["--all-sizes", "--seconds", "5"]);
    assert_eq!(exit, 0, "{report}");
    assert_eq!(report["ranges"]["builds"], 12);
    assert_eq!(report["ranges"]["all_proven"], false);
    assert!(regions(&report, "proven").is_empty());
    assert!(regions(&report, "open").is_empty());
    let sampled = regions(&report, "sampled");
    assert_eq!(sampled.len(), 4);
    assert_eq!(sampled[0]["region"][0]["includes_low"], true);
    assert_eq!(sampled[1]["region"][0]["includes_low"], false);
    assert_eq!(
        sampled[0]["region"][0]["high"],
        sampled[1]["region"][0]["low"]
    );

    let (exit, limited) = check(&folder, &["--all-sizes", "--builds", "4"]);
    assert_eq!(exit, 1, "{limited}");
    assert_eq!(limited["ranges"]["builds"], 4);
    assert_eq!(regions(&limited, "sampled").len(), 1);
    assert_eq!(regions(&limited, "open").len(), 2);
    assert_eq!(regions(&limited, "open")[0]["samples"], 1);
    let (exit, text) = folder.told(&["check", "model.fcad", "--all-sizes", "--builds", "4"]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "0 proven, 1 sampled, 0 failed, 2 open",
            "build budget reached",
        ],
    );
}

#[test]
fn samples_an_interior_geometry_failure_with_no_scalar_guard() {
    let model = CONTINUOUS.replace(
        "box(width,",
        "box(width: if width > 10.5mm && width < 11.5mm { -1mm } else { width },",
    );
    let folder = Folder::new("geometry-interior", &[("model.fcad", &model)]);
    assert_eq!(check(&folder, &["--ends"]).0, 0);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert_eq!(
        regions(&report, "failed")[0]["counterexamples"][0]["inputs"][0]["value"],
        "11mm"
    );
}

#[test]
fn leaves_a_division_used_as_a_dimension_open() {
    let model = CONTINUOUS.replace(
        "    design(parts:",
        "    let scale = 1mm / (width - width + 0.001mm)\n    let width = width * scale / 1000\n    design(parts:",
    );
    let folder = Folder::new("open-dimension", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes"]);
    assert_eq!(exit, 1, "{report}");
    assert!(regions(&report, "failed").is_empty());
    let open = regions(&report, "open");
    assert_eq!(open.len(), 64);
    assert!(
        open.iter()
            .all(|region| { region["guards"][0]["verdict"] == "open" && region["samples"] == 3 })
    );
}

#[test]
fn a_shared_time_limit_leaves_the_unvisited_cases_open() {
    let model = CONTINUOUS.replace(
        "input width: Length = 10mm in 10mm..=18mm",
        "input rounds: Int = 300000 in 300000..=300001",
    ).replace(
        "    design(parts:",
        "    for i in 0..rounds {\n        let _ = sphere(radius: 10mm, center: (0mm, 0mm, 1mm * i))?\n    }\n    let width = 10mm\n    design(parts:",
    );
    let folder = Folder::new("range-time", &[("model.fcad", &model)]);
    let (exit, report) = check(&folder, &["--all-sizes", "--seconds", "1"]);
    assert_eq!(exit, 1, "{report}");
    assert!(regions(&report, "failed").is_empty());
    assert!(
        regions(&report, "open")
            .iter()
            .any(|region| region["reason"] == "time budget reached")
    );
    assert!(report["ranges"]["builds"].as_u64().unwrap() <= 1);
}
