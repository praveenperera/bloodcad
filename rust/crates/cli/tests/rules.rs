//! Rules between the inputs of a model, as a caller meets them

#[path = "shared/folder.rs"]
mod folder;

use folder::{Folder, assert_has};
use serde_json::{Value, json};

const TUBE: &str = r#"//! A tube

/// Outside
input diameter: Length = 20mm in 5mm..=90mm
/// Of the tube
input wall: Length = 2mm in 1mm..=10mm
/// Along the tube
input height: Length = 20mm in 10mm..=50mm

require diameter > 2 * wall + 2mm, "the walls leave no hole"
require height <= 3 * diameter

fn build() -> Result<Design> {
    dbg("the model runs")
    let outer = cylinder(radius: diameter / 2, height, at: (0mm, 0mm, 0mm))?
    let hole = cylinder(radius: diameter / 2 - wall, height: height + 2mm, at: (0mm, 0mm, -1mm))?
    design(parts: [part("tube", outer.cut(hole)?)?])
}
"#;

const HOLE: &str = r#"require diameter > 2 * wall + 2mm, "the walls leave no hole""#;

fn parsed(text: &str) -> Value {
    serde_json::from_str(text).expect("one JSON object")
}

fn tube(name: &str) -> Folder {
    Folder::new(name, &[("tube.fcad", TUBE)])
}

#[test]
fn the_rules_stand_beside_the_inputs() {
    let folder = tube("rules-list");
    let (exit, text) = folder.told(&["list", "tube.fcad"]);
    let wanted = "\
A tube
  diameter=20mm  Length, 5mm to 90mm. Outside
  wall=2mm  Length, 1mm to 10mm. Of the tube
  height=20mm  Length, 10mm to 50mm. Along the tube
  require diameter > 2 * wall + 2mm, \"the walls leave no hole\"
  require height <= 3 * diameter
";
    assert_eq!((exit, text.as_str()), (0, wanted));

    let (exit, text) = folder.told(&["list", "tube.fcad", "--json"]);
    let told = parsed(&text);
    assert_eq!(exit, 0);
    let rules = told["rules"].as_array().expect("a list");
    assert_eq!(rules.len(), 2);
    let own = &rules[0];
    assert_eq!(own["text"], "diameter > 2 * wall + 2mm");
    assert_eq!(own["reason"], "the walls leave no hole");
    assert_eq!(own["inputs"], json!(["diameter", "wall"]));
    let place = (&own["span"]["line"], &own["span"]["column"]);
    assert_eq!(place, (&json!(10), &json!(9)));
    assert_eq!(rules[1]["reason"], Value::Null);

    // whoever builds it sees the same, also where the sizes break one
    for command in ["check", "export"] {
        for size in ["wall=3mm", "wall=10mm"] {
            let (_, text) = folder.told(&[command, "tube.fcad", size, "--json"]);
            assert_eq!(parsed(&text)["rules"], told["rules"], "{command} {size}");
            let (_, text) = folder.told(&[command, "tube.fcad", size]);
            assert_has(&text, &[HOLE, "\nrequire height <= 3 * diameter\n"]);
        }
    }
}

#[test]
fn sizes_that_break_a_rule_are_refused_before_the_model_runs() {
    let folder = tube("rules-broken");
    for (command, out) in [
        ("check", "made"),
        ("export", "made"),
        ("ready", "made"),
        ("look", "made.png"),
    ] {
        let (exit, text) = folder.told(&[command, "tube.fcad", "wall=10mm", "--out", out]);
        assert_eq!(exit, 1, "{text}");
        assert_has(
            &text,
            &[
                "error[broken_rule]: these sizes break the rule `diameter > 2 * wall + 2mm`: the walls leave no hole\n  --> tube.fcad:10:9\n",
                "found: diameter=20mm, wall=10mm\n",
                "hint: change `diameter` or `wall`, or the rule in the model\n",
                "refused: 1 input rule is broken, checked in",
            ],
        );
        for part in ["the model runs", "built in", "part tube"] {
            assert!(!text.contains(part), "{part:?} in\n{text}");
        }
        assert!(!folder.0.join(out).exists(), "{command} wrote files");

        let (exit, text) =
            folder.told(&[command, "tube.fcad", "wall=10mm", "diameter=5mm", "--json"]);
        let told = parsed(&text);
        assert_eq!((exit, &told["ok"]), (1, &json!(false)));
        assert_eq!(told["problems"][0]["code"], "broken_rule");
        assert_eq!(told["log"], json!([]));
        let broken = told["broken_rules"].as_array().expect("a list");
        assert_eq!(broken.len(), 2, "both are told at once");
        assert_eq!(
            broken[0]["values"],
            json!([{"name": "diameter", "value": "5mm"}, {"name": "wall", "value": "10mm"}])
        );
    }
}

#[test]
fn sizes_of_a_file_and_of_the_command_line_are_judged_together() {
    // the size of the file breaks a rule beside the default, and not beside that of the command line
    let values =
        r#"{"sizes": {"wall": "10mm"}, "variants": {"thick": {"diameter": "60mm"}, "thin": {}}}"#;
    let folder = Folder::new("rules-file", &[("tube.fcad", TUBE), ("sizes.json", values)]);
    let from = |more: &[&str]| {
        let all = [&["check", "tube.fcad", "--file", "sizes.json"], more].concat();
        folder.told(&all)
    };
    let (exit, text) = from(&["diameter=40mm"]);
    assert_eq!(exit, 0, "{text}");
    let (exit, text) = from(&[]);
    assert_eq!(exit, 1);
    assert_has(
        &text,
        &[
            "refused: 1 input rule is broken",
            "refused: 1 of 2 variants hold. Look at thin\n",
        ],
    );
}

#[test]
fn ends_that_a_rule_does_not_allow_are_told_apart() {
    let folder = tube("rules-ends");
    let (exit, text) = folder.told(&["check", "tube.fcad", "--ends"]);
    assert_eq!(exit, 0, "{text}");
    assert_has(
        &text,
        &[
            "\nruled out by input rule with wall=10mm: require diameter > 2 * wall + 2mm, \"the walls leave no hole\"\n",
            "\nruled out by input rule with diameter=5mm: ",
            "\n6 ends: 4 hold, 2 are ruled out by input rules and not built\n",
            "\nholds with diameter=90mm wall=10mm height=50mm\n",
            "\nruled out by input rules and not built: 3 pairs and 3 combinations of ends\n",
            "\ntogether: all 9 other pairs of ends, in builds of ",
            "\nok, checked in",
        ],
    );

    let (_, text) = folder.told(&["check", "tube.fcad", "--ends", "--json"]);
    let told = parsed(&text);
    let ends = &told["ends"];
    let alone = ends["alone"].as_array().expect("a list");
    let results: Vec<&str> = alone
        .iter()
        .map(|own| own["result"].as_str().expect("a word"))
        .collect();
    assert_eq!(
        results,
        ["ruled_out", "holds", "holds", "ruled_out", "holds", "holds"]
    );
    assert_eq!(
        alone[3]["broken_rules"][0]["inputs"],
        json!(["diameter", "wall"])
    );
    assert_eq!(alone[3]["log"], json!([]), "the model ran");
    assert_eq!(alone[1]["broken_rules"], json!([]));
    assert_eq!(ends["all_ruled_out"], false);
    let together = &ends["together"];
    let count = |name: &str| together[name].as_u64().expect("a count");
    assert_eq!(count("pairs"), 12);
    assert_eq!((count("pairs_tried"), count("pairs_ruled_out")), (9, 3));
    assert_eq!(count("ruled_out"), 3);
}

#[test]
fn a_failure_at_an_end_is_no_smaller_beside_a_rule() {
    // without the first rule the wall is wider than the tube, and that gives no shape
    let text = TUBE.replace(HOLE, "require wall < 9mm || height > 10mm");
    let folder = Folder::new("rules-fail", &[("tube.fcad", &text)]);
    let (exit, text) = folder.told(&["check", "tube.fcad", "--ends"]);
    assert_eq!(exit, 1, "{text}");
    assert_has(&text, &["\nfails with wall=10mm\n", " failed, checked in"]);
}

#[test]
fn ends_that_no_rule_allows_are_no_success() {
    let text = "//! A block

/// Across
input width: Length = 20mm in 10mm..=30mm
/// Along
input depth: Length = 20mm in 10mm..=30mm

require width == 20mm
require depth == width

fn build() -> Result<Design> {
    design(parts: [part(\"block\", box(width, depth, height: 5mm, center: (0mm, 0mm, 0mm))?)?])
}
";
    let folder = Folder::new("rules-all", &[("block.fcad", text)]);
    let (exit, text) = folder.told(&["check", "block.fcad"]);
    assert_eq!(exit, 0, "{text}");
    for more in [&[][..], &["--builds", "0"]] {
        let all = [&["check", "block.fcad", "--ends"], more].concat();
        let (exit, text) = folder.told(&all);
        assert_eq!(exit, 1, "{text}");
        assert_has(
            &text,
            &[
                "\n4 ends: 0 hold, 4 are ruled out by input rules and not built\n",
                "\nnothing was built at the ends, so nothing is known about them. Narrow the ranges to sizes that go together, or change the rules\n",
                "\nrefused: every end is ruled out by input rules, so none was built, checked in",
            ],
        );
    }
    let (exit, text) = folder.told(&["check", "block.fcad", "--ends", "--json"]);
    let told = parsed(&text);
    assert_eq!((exit, &told["ok"]), (1, &json!(false)));
    assert_eq!(told["ends"]["all_ruled_out"], true);
    assert_eq!(told["ends"]["together"]["builds"], 0);
}

#[test]
fn defaults_that_break_a_rule_are_an_error_of_the_model() {
    let text = TUBE.replace("= 2mm in 1mm", "= 10mm in 1mm");
    let folder = Folder::new("rules-default", &[("tube.fcad", &text)]);
    for command in [
        &["list", "tube.fcad"][..],
        &["check", "tube.fcad", "--ends"],
        &["export", "tube.fcad", "--out", "made"],
        // a size that would do does not make the model right
        &["check", "tube.fcad", "wall=2mm"],
    ] {
        let (exit, text) = folder.told(command);
        assert_eq!(exit, 1, "{text}");
        assert_has(
            &text,
            &[
                "error[bad_rule]: the defaults break the rule `diameter > 2 * wall + 2mm`: the walls leave no hole\n",
                "found: diameter=20mm, wall=10mm\n",
                "refused: 1 error",
            ],
        );
    }
    let (_, text) = folder.told(&["check", "tube.fcad", "--ends"]);
    assert_has(&text, &["the ends of the ranges were not tried"]);
    assert!(!folder.0.join("made").exists());
}

#[test]
fn a_rule_keeps_its_meaning_through_fmt() {
    let text = TUBE.replace(
        HOLE,
        "require diameter>2*wall+2mm ,\"the walls leave no hole\"",
    );
    let folder = Folder::new("rules-fmt", &[("tube.fcad", &text)]);
    for _ in 0..2 {
        let (exit, _) = folder.told(&["fmt", "tube.fcad"]);
        assert_eq!(exit, 0);
        let now = std::fs::read_to_string(folder.0.join("tube.fcad")).expect("the model");
        assert_eq!(now, TUBE);
    }
}
