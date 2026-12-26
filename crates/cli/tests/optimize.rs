//! Optimization through the command and language.

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};
use serde_json::Value;

const BLOCK: &str = r#"
/// Variable wall thickness
input width: Length = 10mm in 1mm..=12mm

fn build() -> Result<Design> {
    let block = part("block", box(width, depth: 10mm, height: 8mm, center: (0mm, 0mm, 4mm))?, least_width: 2mm)?
    let location = if width > 10mm { 10mm } else { width }
    let mate = part("mate", box(width: 4mm, depth: 10mm, height: 8mm, center: (location / 2 + 2.25mm, 0mm, 4mm))?)?
    design(parts: [block, mate], fits: [clearance(block, mate, gap: 0.25mm)?])
}
"#;

const BRACKET: &str = r#"
fn build() -> Result<Design> {
    let post = box(width: 8mm, depth: 8mm, height: 20mm, center: (0mm, 0mm, 10mm))?
    let cap = box(width: 30mm, depth: 24mm, height: 4mm, center: (0mm, 0mm, 20mm))?
    let bracket = part("bracket", post.join(cap)?, most_overhang: 0mm2)?
    design(parts: [bracket])
}
"#;

fn output(folder: &Folder, args: &[&str]) -> (i32, Value) {
    let (code, text) = folder.told(args);
    (
        code,
        serde_json::from_str(&text).unwrap_or_else(|_| panic!("{text}")),
    )
}

fn best(output: &Value) -> &Value {
    &output["evaluations"][output["best"].as_u64().unwrap() as usize]
}

fn has_failed(evaluation: &Value, id_prefix: &str) -> bool {
    evaluation["report"]["answers"]
        .as_array()
        .is_some_and(|answers| {
            answers.iter().any(|answer| {
                answer["verdict"] == "fails"
                    && answer["id"].as_str().unwrap().starts_with(id_prefix)
            })
        })
}

#[test]
fn searches_bounds_deterministically_and_rejects_thin_walls_and_clashes() {
    let folder = Folder::new("bounded", &[("block.fcad", BLOCK)]);
    let args = ["optimize", "block.fcad", "--goal", "mass", "--json"];
    let (code, first) = output(&folder, &args);
    assert_eq!(code, 0, "{first}");
    let (_, second) = output(&folder, &args);
    assert_eq!(first, second);
    let best = best(&first);
    let baseline = &first["evaluations"][0];
    assert_eq!(best["feasible"], true);
    assert_eq!(best["metric"]["basis"], "rough_solid_mass");
    assert!(
        best["metric"]["value"].as_f64().unwrap() < baseline["metric"]["value"].as_f64().unwrap()
    );
    let attempts = first["evaluations"].as_array().unwrap();
    assert!(
        attempts
            .iter()
            .any(|e| has_failed(e, "body-width:") && e["feasible"] == false),
        "{first}"
    );
    assert!(
        attempts
            .iter()
            .any(|e| has_failed(e, "overlap:") && e["feasible"] == false),
        "{first}"
    );
}

#[test]
fn orientation_search_rejects_overhang_and_replays_its_winner() {
    let folder = Folder::new("orientation", &[("bracket.fcad", BRACKET)]);
    let (code, first) = output(
        &folder,
        &[
            "optimize",
            "bracket.fcad",
            "--goal",
            "height",
            "--orientations",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{first}");
    let baseline = &first["evaluations"][0];
    assert!(has_failed(baseline, "overhang"), "{first}");
    assert_eq!(baseline["feasible"], false);
    let winner = best(&first);
    assert_eq!(winner["feasible"], true);
    assert_ne!(winner["candidate"]["orientation"], "modeled");
    assert!(
        winner["metric"]["value"].as_f64().unwrap()
            <= baseline["metric"]["value"].as_f64().unwrap()
    );
    let mut replay: Vec<_> = first["replay"]
        .as_array()
        .unwrap()
        .iter()
        .skip(1)
        .map(|word| word.as_str().unwrap())
        .collect();
    replay.insert(1, "--json");
    let (code, again) = output(&folder, &replay);
    assert_eq!(code, 0, "{again}");
    assert_eq!(winner, best(&again));
}

#[test]
fn budget_stops_name_the_limit_and_keep_completed_results() {
    let folder = Folder::new("budgets", &[("block.fcad", BLOCK)]);
    let (code, found) = output(
        &folder,
        &[
            "optimize",
            "block.fcad",
            "--goal",
            "volume",
            "--evaluations",
            "1",
            "--json",
        ],
    );
    assert_eq!(code, 0, "{found}");
    assert_eq!(found["stop_reason"], "evaluation_limit");
    assert_eq!(found["evaluations"].as_array().unwrap().len(), 1);
    let (code, stopped) = output(
        &folder,
        &[
            "optimize",
            "block.fcad",
            "--goal",
            "volume",
            "--seconds",
            "0",
            "--json",
        ],
    );
    assert_eq!(code, 1, "{stopped}");
    assert_eq!(stopped["stop_reason"], "time_budget");
    assert_eq!(stopped["evaluations"], serde_json::json!([]));
}

#[test]
fn invalid_material_and_missing_price_are_explainable_even_with_zero_time() {
    let folder = Folder::new("invalid-material", &[("block.fcad", BLOCK)]);
    for (goal, option, message) in [
        ("mass", Some("--density=NaN"), "density"),
        ("volume", Some("--price-per-kg=NaN"), "price"),
        ("cost", None, "--price-per-kg"),
    ] {
        let mut args = vec![
            "optimize",
            "block.fcad",
            "--goal",
            goal,
            "--seconds",
            "0",
            "--json",
        ];
        args.extend(option);
        let (code, rejected) = output(&folder, &args);
        assert_eq!(code, 2, "{rejected}");
        let problem = &rejected["problems"][0];
        assert_has(problem["message"].as_str().unwrap(), &[message]);
        let diagnostic = problem["code"].as_str().unwrap();
        assert_eq!(diagnostic, "bad_command");
        let (code, explanation) = folder.told(&["explain", diagnostic]);
        assert_eq!(code, 0, "{explanation}");
    }
}

#[test]
fn missing_ranges_and_impossible_searches_are_refused() {
    let unbounded = BLOCK.replace(" in 1mm..=12mm", "");
    let folder = Folder::new(
        "no-feasible",
        &[("bad.fcad", &unbounded), ("bracket.fcad", BRACKET)],
    );
    let (code, rejected) = output(
        &folder,
        &["optimize", "bad.fcad", "--goal", "volume", "--json"],
    );
    assert_eq!(code, 1, "{rejected}");
    assert_eq!(rejected["problems"][0]["code"], "bad_input");
    assert_has(
        rejected["problems"][0]["message"].as_str().unwrap(),
        &["has no range"],
    );
    let (code, found) = output(
        &folder,
        &["optimize", "bracket.fcad", "--goal", "height", "--json"],
    );
    assert_eq!(code, 1, "{found}");
    assert_eq!(found["stop_reason"], "no_feasible_found");
    assert!(found["best"].is_null());
}
