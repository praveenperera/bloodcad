//! The kits and the examples of the reference in the language, against its frozen results and against the numbers that its
//! own tests name. Every number is measured in the files that the command writes

use std::f64::consts::{PI, TAU};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use feruscad::{
    Angle, Axis, Direction, FileUnit, Follow, Font, MeshFile, Motion, Move, Nozzle, Point3, Solid,
    degrees, mm,
};
use feruscad_check::{Limits, Model, Point, read_file};
use feruscad_compare::{Asked, AskedOfCases, Frozen, Limit, Outcome, Sameness, Verdict, against};
use feruscad_trig::{asin, atan2, hypot, sin, sin_cos_degrees};
use serde_json::Value;
use tempfile::TempDir;

fn rust() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn squared(x: f64) -> f64 {
    x * x
}

/// What the command said
struct Told {
    is_good: bool,
    text: String,
}

fn run(command: &str, model: &str, options: &[&str], values: &[&str]) -> Told {
    let output = Command::new(env!("CARGO_BIN_EXE_feruscad"))
        .arg(command)
        .args(options)
        .arg(rust().join(format!("models/{model}.fcad")))
        .args(values)
        .output()
        .expect("the command runs");
    let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
    // 1 is a refusal, and all else is a fault of the command
    let code = output.status.code();
    assert!(
        matches!(code, Some(0 | 1)),
        "{model} {values:?}: {code:?} {text}"
    );
    Told {
        is_good: code == Some(0),
        text,
    }
}

/// The files of a model
struct Made(TempDir);

impl Made {
    fn new(model: &str, values: &[&str]) -> Self {
        Self::with(model, &[], values)
    }

    fn with(model: &str, options: &[&str], values: &[&str]) -> Self {
        let out = TempDir::new().expect("a folder");
        let folder = out.path().display().to_string();
        let told = run(
            "export",
            model,
            &[&["--out", &folder][..], options].concat(),
            values,
        );
        assert!(told.is_good, "{model} {values:?}: {}", told.text);
        assert!(
            !told.text.contains("warning: "),
            "{model} {values:?}: {}",
            told.text
        );
        Self(out)
    }

    /// A part where it goes in the finished object
    fn file(&self, part: &str) -> PathBuf {
        self.0.path().join(format!("assembled/{part}.stl"))
    }

    fn solid(&self, part: &str) -> Solid {
        solid(&self.file(part))
    }

    /// Asks the checker, which shares no code with the engine
    #[track_caller]
    fn has(&self, facts: &str) {
        let all = Model::load(self.0.path(), &Limits::USUAL).expect("the files");
        let judged = all.measure(facts).expect("facts that can be read");
        assert!(judged.holds(), "{}", judged.told);
    }
}

fn solid(file: &Path) -> Solid {
    let bytes = fs::read(file).expect("a file");
    let mesh = MeshFile::stl(&bytes, FileUnit::Millimeter).expect("an STL file");
    mesh.solid().expect("a closed surface")
}

/// The error of a model that must not come out
#[track_caller]
fn refused(model: &str, values: &[&str], code: &str, words: &str) {
    let told = run("check", model, &[], values);
    assert!(!told.is_good, "{model} {values:?} is refused");
    let start = format!("error[{code}]: ");
    let error = told.text.lines().find_map(|line| line.strip_prefix(&start));
    let error = error.unwrap_or_else(|| panic!("{model} {values:?}: no {code} in {}", told.text));
    assert!(error.contains(words), "{model} {values:?}: {error}");
}

/// The ends of the ranges that the model itself refuses by one of its rules, which is an answer: every other end holds
#[track_caller]
fn refused_ends(model: &str) -> Vec<String> {
    // one size at a time, as in the reference. Ends that stand together have their own tests
    let told = run("check", model, &["--ends", "--builds", "0", "--json"], &[]);
    assert!(told.is_good, "{model}: {}", told.text);
    let answer: Value = serde_json::from_str(&told.text).expect("one JSON object");
    let ends = answer["ends"]["alone"].as_array().expect("the ends");
    let word = |own: &Value| own.as_str().expect("a text").to_owned();
    let mut refused = Vec::new();
    for end in ends {
        let size = &end["sizes"][0];
        let size = format!("{}={}", word(&size["name"]), word(&size["value"]));
        match end["result"].as_str() {
            Some("holds") => {}
            Some("model_refuses") => refused.push(size),
            other => panic!("{model} {size}: {other:?} in {}", told.text),
        }
    }
    assert!(ends.len() > refused.len(), "{model}: no end holds");
    refused
}

/// The limits that the reference sets for its own ports, in crates/compare/README.md
fn usual() -> Asked {
    Asked {
        surface: Limit::Most(0.02),
        precision: "0.001".parse().expect("a precision"),
        bounds: Limit::Most(0.01),
        center: Limit::Most(0.01),
        volume: Limit::Most(0.1),
        area: Limit::Most(0.5),
        pose: Limit::Most(0.001),
        settings: Sameness::Same,
        faces: Sameness::Any,
        bytes: Sameness::Any,
    }
}

/// Builds every case of the reference, and compares its files and its refusals
///
/// The examples of the reference write surfaces only, so theirs are compared with the ones in a `folder` of the export
fn agrees(set: &str, model: &str, folder: Option<&str>, files: Asked) {
    let frozen = Frozen::read(&rust().join(format!("reference/{set}.json"))).expect("the results");
    let is_here = |id: &str| id.split('/').next() == Some(model);
    let cases: Vec<_> = frozen
        .cases
        .iter()
        .filter(|case| is_here(case.id.as_str()))
        .collect();
    assert!(!cases.is_empty(), "{model} has cases");

    let out = TempDir::new().expect("a folder");
    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(case) = cases.get(next.fetch_add(1, Ordering::Relaxed)) {
            let id = case.id.as_str();
            let value = argument(id);
            let values: Vec<&str> = value.iter().map(String::as_str).collect();
            let made = out.path().join("made").join(id);
            let to = made.display().to_string();
            let told = run("export", model, &["--out", &to], &values);
            let placed = out.path().join("placed").join(id);
            fs::create_dir_all(placed.parent().expect("a folder")).expect("a folder");
            match &case.outcome {
                Outcome::Built(_) => {
                    assert!(told.is_good, "{id}: {}", told.text);
                    let files = folder.map_or_else(|| made.clone(), |folder| made.join(folder));
                    fs::rename(files, &placed).expect("its files");
                }
                Outcome::Refused(why) => {
                    assert!(!told.is_good, "{id} is refused");
                    let (kind, _) = why.split_once(' ').expect("a kind");
                    let code = match kind {
                        "out-of-range" => "size_out_of_range",
                        "wrong-value" => "unreadable_size",
                        "bad-combination" => "refused",
                        other => panic!("{id}: {other}"),
                    };
                    let start = format!("error[{code}]: ");
                    let mut errors = told.text.lines().filter(|line| line.starts_with("error["));
                    let is_told = errors.next().is_some_and(|line| line.starts_with(&start));
                    // the first error is the reason, and nothing else is wrong
                    assert!(is_told && errors.next().is_none(), "{id}: {}", told.text);
                    fs::create_dir_all(&placed).expect("a folder");
                    let told = serde_json::json!({ "refused": code }).to_string();
                    fs::write(placed.join("outcome.json"), told).expect("a file");
                }
            }
        }
    };
    let workers = thread::available_parallelism().map_or(2, usize::from);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(work);
        }
    });

    let asked = AskedOfCases {
        files,
        angle: Limit::Most(0.001),
        reasons: Sameness::Any,
    };
    let placed = out.path().join("placed");
    let all = against(&frozen, &placed, None, is_here, &asked, &Limits::USUAL);
    let all = all.expect("an answer").cases;
    assert_eq!(all.len(), cases.len());
    for case in all {
        let agrees = matches!(case.verdict(), Verdict::Agree { .. });
        assert!(agrees, "{}: {case:#?}", case.id);
    }
}

/// A size as the reference writes it in the name of a case, for the command
fn argument(case: &str) -> Option<String> {
    // the frozen Blood reference signs were built with the old default text
    if case == "label" {
        return Some("text=BloodCAD".into());
    }
    let (name, value) = case.split_once('/')?.1.split_once('=')?;
    Some(match name {
        "fit" => {
            let (first, rest) = value.split_at(1);
            format!("fit=.{}{rest}", first.to_uppercase())
        }
        "turn" => format!("turn={value}deg"),
        "vents" | "label" => format!("{name}={value}"),
        _ => format!("{name}={value}mm"),
    })
}

fn font() -> Font {
    Font::parse(&fs::read(rust().join("../fonts/inter/Inter-Bold-subset.ttf")).expect("the font"))
        .expect("a font")
}

#[test]
fn the_bracket_agrees_with_the_reference() {
    agrees("examples", "bracket", Some("parts"), usual());
    assert!(refused_ends("bracket").is_empty());
}

#[test]
fn the_bracket_has_its_size_two_holes_and_a_flat_side_for_the_bed() {
    // both arms, the filled corner between them, and the bevel that is cut off
    Made::new("bracket", &[]).has(
        "size 40 50 30 within 0.001
         bodies 1
         tunnels 2
         hole d 4.5 along x at 22 15, 40 15 from 0 to 2.75
         hole d 4.5 to 9 along x at 22 15, 40 15 from 2.75 to 5
         cut z 0.01 area 40*5+45*5+36*(1-pi/4)-0.5 within 0.1
         bed min 40*5+45*5+36*(1-pi/4)-0.6",
    );
}

#[test]
fn the_crank_agrees_with_the_reference() {
    agrees("kits", "crank", None, usual());
    assert_eq!(refused_ends("crank"), ["rod=45mm"]);
}

/// How far the slider is from the middle of the crank
fn reach(turned: f64) -> f64 {
    let (sin, cos) = sin_cos_degrees(turned);
    15.0 * cos + (squared(50.0) - squared(15.0 * sin)).sqrt()
}

#[test]
fn the_crank_turns_all_the_way_around_and_nothing_collides() {
    let made = Made::new("crank", &[]);
    made.has(
        "gap all min 0
         gap base disc 0.2 within 0.01
         gap disc rod 0.2 within 0.01
         gap rod slider 0.2 within 0.01
         gap base slider 0.3 within 0.01",
    );

    // the slider goes back and forth by twice the throw
    assert_eq!([reach(0.0), reach(180.0)], [65.0, 35.0]);
    // the rod goes along with the pin of the crank, and leans so that its other end stays on the way of the slider
    let of_rod = |turned: f64| {
        let (sin, cos) = sin_cos_degrees(turned);
        let lean = asin(15.0 * sin / 50.0).to_degrees();
        ([15.0 * cos, 15.0 * sin], -lean)
    };
    for turned in [0.0, 37.0, 90.0, 180.0, 271.0] {
        let ([x, y], lean) = of_rod(turned);
        let (sin, cos) = sin_cos_degrees(lean);
        let end = [x + 50.0 * cos, y + 50.0 * sin];
        let off = hypot(end[0] - reach(turned), end[1]);
        assert!(off < 1e-9, "the rod is {off} mm beside the slider");
    }

    let at = |x: f64, y: f64| Point3::new(mm(x), mm(y), mm(0.0));
    let rod = |turn: Angle| {
        let ([x, y], lean) = of_rod(turn.in_degrees());
        let axis = Axis {
            through: at(15.0, 0.0),
            direction: Direction::Z,
        };
        Move::turn(degrees(lean), axis).then(Move::shift(at(x - 15.0, y)))
    };
    let slider = |turn: Angle| Move::shift(at(reach(turn.in_degrees()) - 65.0, 0.0));
    let turning = Motion::new(degrees(0.0), degrees(360.0))
        .and_then(|m| m.with_still("base", &made.solid("base")))
        .and_then(|m| m.with_moving("disc", &made.solid("disc"), &[Follow::around(Direction::Z)]))
        .and_then(|m| m.with_path("rod", &made.solid("rod"), rod))
        .and_then(|m| m.with_path("slider", &made.solid("slider"), slider))
        .expect("a movement");
    assert_eq!(turning.check(mm(0.15)), Ok(()));
    // the gaps are 0.2 mm, so more than that is not there
    assert!(turning.check(mm(0.25)).is_err());
    // all others lie loose on the base and on each other
    let rests = turning.check_rest(&["base"], Direction::Z, mm(0.05));
    assert_eq!(rests.expect("an even way").len(), 3);
}

#[test]
fn a_rod_that_is_too_short_for_the_crank_is_refused() {
    refused(
        "crank",
        &["rod=47.4mm"],
        "refused",
        "the rod needs 47.5mm or more",
    );
    let told = run("check", "crank", &[], &["rod=47.5mm"]);
    assert!(told.is_good, "{}", told.text);
}

#[test]
fn the_duct_agrees_with_the_reference() {
    agrees("kits", "duct", None, usual());
    let ends = [
        "hose=10mm",
        "hose=120mm",
        "width=200mm",
        "height=120mm",
        "turn=5deg",
        "bend=10mm",
    ];
    assert_eq!(refused_ends("duct"), ends);
}

#[test]
fn the_duct_has_an_even_wall_and_one_open_passage() {
    // the collar goes into a hose of 40 mm with 0.2 mm around it
    Made::new("duct", &[]).has(
        "bodies 1
         tunnels 1
         wall min 1.58
         wall 1.6 at 19 0 5 within 0.02
         cut z 5 area pi*(19.8*19.8-18.2*18.2) outlines 1 holes 1 within 0.5",
    );
    Made::new(
        "duct",
        &[
            "hose=63mm",
            "width=90mm",
            "height=30mm",
            "bend=80mm",
            "wall=2mm",
        ],
    )
    .has(
        "bodies 1
         tunnels 1
         wall min 1.98
         wall 2 at 30.3 0 5 within 0.02",
    );
}

#[test]
fn a_duct_that_cannot_be_made_says_what_to_change() {
    refused(
        "duct",
        &["bend=15mm"],
        "refused",
        "a duct this thick needs a larger bend",
    );
    refused(
        "duct",
        &["bend=15mm"],
        "refused",
        "the outline needs at least 19.8199 mm",
    );
    let steep = [
        "hose=30mm",
        "width=66mm",
        "height=15mm",
        "turn=15deg",
        "bend=27mm",
    ];
    refused(
        "duct",
        &steep,
        "refused",
        "the duct changes its shape too fast",
    );
}

#[test]
fn the_handle_agrees_with_the_reference() {
    // the reference joins the ovals within 0.03 mm only
    let coarse = Asked {
        surface: Limit::Most(0.03),
        pose: Limit::Most(0.005),
        ..usual()
    };
    agrees("kits", "handle", None, coarse);
    assert_eq!(refused_ends("handle"), ["depth=18mm", "reach=120mm"]);
}

#[test]
fn the_grip_has_its_sizes_and_loses_the_hole() {
    let [short, deep] = ["reach=45mm", "reach=55mm"].map(|reach| Made::new("handle", &[reach]));
    // the ovals are the widest places, but the belly bulges by a hair between them
    short.has("size 34 27 100 within 0.5\nbounds -17 -13.5 0 to 17 13.5 100 within 0.25");
    let volume = |made: &Made| made.solid("grip").volume().in_mm3();
    // 10 mm more of a hole of 6 mm
    let more = volume(&short) - volume(&deep);
    assert!((more - PI * 90.0).abs() < 1.0, "{more} mm3");
}

#[test]
fn a_hole_that_is_too_wide_or_too_deep_is_refused() {
    let slim = ["width=22mm", "depth=18mm"];
    for (value, words) in [
        ("tang=5.5mm", "would stay around the hole"),
        ("tang=12mm", "would stay around the hole"),
        ("reach=90mm", "the hole has to end below the round top"),
    ] {
        refused("handle", &[value, slim[0], slim[1]], "refused", words);
    }
}

#[test]
fn the_sensor_box_agrees_with_the_reference() {
    agrees("kits", "sensorbox", None, usual());
    assert!(refused_ends("sensorbox").is_empty());
}

#[test]
fn the_sensor_box_has_its_vents() {
    Made::new("sensorbox", &["vents=5"]).has("bodies 1\nsolid at 2 0 1\nair at 17.5 0 1");
}

#[test]
fn the_vase_agrees_with_the_reference() {
    // the reference turns its outline within 0.02 mm, and the language within 0.01 mm. So both may be 0.03 mm apart, and the
    // outside of the reference lies 0.007 mm farther in on average. That is about 105 mm3 of its wall for any relief, and up
    // to 0.6 % of a slim vase. By the formula of its curves the hollow of 60 x 100 mm has 42014 mm3, and it has 41992 here
    let coarse = Asked {
        surface: Limit::Most(0.03),
        bounds: Limit::Most(0.02),
        center: Limit::Most(0.02),
        pose: Limit::Most(0.02),
        volume: Limit::Most(0.6),
        ..usual()
    };
    agrees("kits", "vase", None, coarse);
    assert_eq!(refused_ends("vase"), ["height=60mm", "width=120mm"]);
}

/// How bright the picture of the vase is, from 0 to 1. The formula of the reference, apart from the one of the model
fn light(around: f64, up: f64) -> f64 {
    let wave = |times: f64, shift: f64| sin(TAU * times * around + shift);
    let edge = |inside: f64| {
        let t = (0.5 + inside / 0.03).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mix = |a: f64, b: f64, share: f64| a + (b - a) * share;
    let moon = edge(0.09 - hypot(1.2 * (around - 0.5), up - 0.75));
    let far = 0.42 + 0.07 * wave(3.0, 0.5) + 0.03 * wave(7.0, 2.0);
    let near = 0.24 + 0.06 * wave(2.0, 0.0) + 0.03 * wave(5.0, 1.0);
    let sky = mix(0.35 + 0.3 * (1.0 - up), 1.0, moon);
    mix(mix(sky, 0.25, edge(far - up)), 0.0, edge(near - up))
}

/// What a level cut through the belly of the vase has to measure, from the picture alone
fn belly_area([height, width, thin, relief]: [f64; 4]) -> f64 {
    // the way along the side up to the belly, and all of it, in short steps
    let line = [
        [0.7, 0.0],
        [0.8, 0.14],
        [1.0, 0.24],
        [1.0, 0.4],
        [1.0, 0.6],
        [0.62, 0.66],
        [0.62, 0.82],
        [0.62, 0.9],
        [0.7, 0.96],
        [0.76, 1.0],
    ]
    .map(|[x, z]| [x * width / 2.0, z * height]);
    let ways = [0, 3, 6].map(|first| {
        let place = |i: u32| {
            let t = f64::from(i) / 2000.0;
            let u = 1.0 - t;
            let shares = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            [0, 1].map(|axis| {
                (0..4)
                    .map(|k| shares[k] * line[first + k][axis])
                    .sum::<f64>()
            })
        };
        let step = |i: u32| {
            let [from, to] = [place(i), place(i + 1)];
            hypot(to[0] - from[0], to[1] - from[1])
        };
        (0..2000).map(step).sum::<f64>()
    });
    let border = 4.0;
    let up = (ways[0] - border) / (ways.iter().sum::<f64>() - 2.0 * border);
    let inside = width / 2.0 - thin - relief;
    let slices = (0..3600).map(|i| {
        let outside = width / 2.0 - relief * light((f64::from(i) + 0.5) / 3600.0, up);
        PI * (squared(outside) - squared(inside)) / 3600.0
    });
    slices.sum()
}

#[test]
fn the_picture_takes_its_depth_out_of_an_even_wall_and_leaves_the_vase_tight() {
    // as flat as they get, under the deepest picture, so it also shows that such a vase prints without supports
    let values = ["height=60mm", "width=50mm", "relief=3mm", "cell=2mm"];
    let made = Made::new("vase", &values);
    // at the belly the side stands upright, so a level cut shows the true thickness all the way around
    let belly = belly_area([60.0, 50.0, 0.8, 3.0]);
    // the border below the rim keeps the whole wall of 3.8 mm. It leans out there, by 0.06 of 25 mm over 0.04 of 60 mm, and a
    // level cut through a wall that leans is wider
    let rim = 19.0 - 3.8 * hypot(1.5, 2.4) / 2.4;
    made.has(&format!(
        "bodies 1
         tunnels 0
         wall min 0.77
         cut z 24 area {belly} outlines 1 holes 1 within 2%
         cut z 59.9 area pi*(19*19-{rim}*{rim}) outlines 1 holes 1 within 3%"
    ));
}

/// The places where a level cut meets the outside of the vase, as the way around from the seam behind it, from 0 to 1, and
/// the distance from the axis
fn around(file: &Path, height: f64) -> Vec<[f64; 2]> {
    let meshes = read_file(file, &Limits::USUAL).expect("the vase");
    let mut all = Vec::new();
    for corners in meshes[0].mesh.faces() {
        for (from, to) in [(0, 1), (1, 2), (2, 0)].map(|(i, k)| (corners[i], corners[k])) {
            if (from.z > height) == (to.z > height) {
                continue;
            }
            let share = (height - from.z) / (to.z - from.z);
            let on = |of: fn(&Point) -> f64| of(&from) + share * (of(&to) - of(&from));
            let [x, y] = [on(|p| p.x), on(|p| p.y)];
            all.push([(atan2(-x, y) / TAU).rem_euclid(1.0), hypot(x, y)]);
        }
    }
    all
}

#[test]
fn the_picture_closes_behind_the_vase() {
    let up_to = |i: u32| f64::from(i) / 50.0;
    // both sides of the seam are a hundredth of a step of the picture apart
    for up in (0..=50).map(up_to) {
        assert!((light(0.0001, up) - light(0.9999, up)).abs() < 0.02);
    }
    let made = Made::new("vase", &[]);
    // the outside is 30 mm from the axis at the belly, and the hollow under 27.5 mm
    let ring = around(&made.file("vase"), 40.0);
    let outside: Vec<_> = ring.into_iter().filter(|[_, far]| *far > 27.6).collect();
    let near_seam = |is_there: &dyn Fn(f64) -> bool| {
        let there = outside.iter().filter(|[way, _]| is_there(*way));
        let far: Vec<f64> = there.map(|[_, far]| *far).collect();
        assert!(far.len() > 1, "{} places", far.len());
        far.iter().sum::<f64>() / f64::from(u32::try_from(far.len()).expect("a few"))
    };
    let [before, behind] = [near_seam(&|way| way > 0.99), near_seam(&|way| way < 0.01)];
    assert!((before - behind).abs() < 0.1, "{before} and {behind} mm");
}

#[test]
fn a_vase_that_is_too_flat_to_print_is_refused() {
    let words = "Take at least 1.2 times the width";
    refused("vase", &["height=60mm", "width=60mm"], "refused", words);
}

#[test]
fn the_knob_agrees_with_the_reference() {
    agrees("examples", "knob", Some("parts"), usual());
    assert!(refused_ends("knob").is_empty());
}

#[test]
fn the_knob_is_one_body_with_a_grip_a_name_and_a_hole_for_the_shaft() {
    let made = Made::new("knob", &[]);
    made.has("bodies 1\ntunnels 0");
    // the letters stand out at the front, and the back keeps its radius
    let bounds = made.solid("knob").bounds();
    let [low, high] = [bounds.low(), bounds.high()];
    for (found, wanted, slack) in [
        (low.y, -18.6, 0.01),
        (high.y, 18.0, 0.02),
        (low.z, 0.0, 1e-9),
        (high.z, 26.0, 1e-9),
    ] {
        assert!(
            (found.in_mm() - wanted).abs() <= slack,
            "{found:?} for {wanted}"
        );
    }
    let hole = PI * squared(3.1);
    let plain = PI * squared(18.0) * 26.0 - 14.0 * hole;
    // the grip takes 0.4 mm of a band of 13 mm on average, and the flat of the shaft gives a little back
    let grip = TAU * 18.0 * 13.0 * 0.4;
    let volume = made.solid("knob").volume().in_mm3();
    assert!((volume - plain + grip).abs() < 0.2 * grip, "{volume} mm3");
}

#[test]
fn names_that_do_not_fit_the_knob_are_refused() {
    for size in ["size=3mm", "size=16mm"] {
        refused(
            "knob",
            &[size],
            "size_out_of_range",
            "is outside of its range",
        );
    }
    refused(
        "knob",
        &["size=5mm", "name=a@e%"],
        "unprintable",
        "a stroke is too thin",
    );
    refused("knob", &["size=13mm", "name=|"], "off_face", "no surface");
    refused(
        "knob",
        &["size=13mm", "name=VOLUMEVOLUMEVOL"],
        "overlaps_itself",
        "all the way around",
    );
    refused(
        "knob",
        &["name="],
        "size_out_of_range",
        "is outside of its range",
    );
}

#[test]
fn the_signs_agree_with_the_reference() {
    // each sign alone, as the assembled ones lie beside each other
    agrees("examples", "label", Some("parts"), usual());
    assert!(refused_ends("label").is_empty());
}

#[test]
fn both_signs_are_whole_and_sized_by_their_text() {
    let letters = font().draw("FERUS", mm(10.0)).expect("letters");
    let bounds = letters.bounds();
    let [wide, high] = [bounds.width(), bounds.height()].map(|size| size.in_mm() + 6.0);
    let made = Made::new("label", &[]);
    made.has(&format!(
        "part label-raised
         size {wide} {high} 3.2 within 0.001
         part label-engraved
         size {wide} {high} 2.4 within 0.001
         part label-raised, label-engraved
         bodies 1
         tunnels 0
         gap label-raised label-engraved 5"
    ));
    // the letters add and remove the same volume
    let plate = 2.4 * (wide * high - (4.0 - PI) * 4.0);
    let relief = 0.8 * letters.area().in_mm2();
    for (part, wanted) in [
        ("label-raised", plate + relief),
        ("label-engraved", plate - relief),
    ] {
        let volume = made.solid(part).volume().in_mm3();
        assert!(
            (volume - wanted).abs() < 0.1,
            "{part}: {volume} for {wanted}"
        );
    }
}

#[test]
fn a_nozzle_draws_letters_from_a_size_on() {
    let read = |text: &str, size: f64| {
        let letters = font().draw(text, mm(size)).expect("letters");
        let found = Nozzle::STANDARD.legibility(&letters).expect("an answer");
        [found.strokes_hold, found.gaps_hold]
    };
    // the bar of I is 305 of 2048 units wide, which is 0.5 mm at a size of 3.36
    assert_eq!(
        [read("I", 3.3), read("I", 3.4)],
        [[false, true], [true, true]]
    );
    // the gap between two of them is 270 units, which is 0.45 mm at a size of 3.41
    assert_eq!(
        [read("II", 3.36), read("II", 3.8)],
        [[true, false], [true, true]]
    );
    assert_eq!(
        [read("FERUS", 10.0), read("FERUS", 3.0)],
        [[true, true], [false, false]]
    );
}

/// A printer with a bed for the longest sign
const LARGE: &str = r#"{"format": "kit-printer", "version": 1, "bed_mm": {"width": 420, "depth": 420, "height": 420}}"#;

#[test]
fn signs_that_a_nozzle_cannot_draw_or_a_bed_cannot_hold_are_refused() {
    for size in ["size=2mm", "size=100mm"] {
        refused(
            "label",
            &[size],
            "size_out_of_range",
            "is outside of its range",
        );
    }
    refused(
        "label",
        &["size=9mm", "text=\u{c5}"],
        "unprintable",
        "a gap or a hole fills up",
    );
    // about 480 mm long
    let long = ["size=50mm", "text=FerusCADFerusCAD"];
    refused(
        "label",
        &long,
        "refused",
        "the sign would be longer than 400mm",
    );
    // about 300 mm long, which the model allows and the usual bed of 256 mm does not
    let told = run("check", "label", &[], &["size=50mm", "text=FerusCADFe"]);
    assert!(
        !told.is_good && told.text.contains("fails bed:label-raised: "),
        "{}",
        told.text
    );
    let out = TempDir::new().expect("a folder");
    let large = out.path().join("large.json");
    fs::write(&large, LARGE).expect("a file");
    let printer = large.display().to_string();
    let made = Made::with(
        "label",
        &["--printer", &printer],
        &["size=50mm", "text=FerusCADFe"],
    );
    made.has("part label-raised, label-engraved\nbodies 1\ntunnels 0");
}

/// What the model that measures says about a file
fn measured(file: &Path, values: &[&str]) -> Told {
    let file = format!("file={}", file.display());
    run(
        "check",
        "measure",
        &[],
        &[&[file.as_str()][..], values].concat(),
    )
}

/// Builds a small model into the file of its one part, `part`
fn built(out: &TempDir, solid: &str) -> PathBuf {
    let model = out.path().join("part.fcad");
    let text = format!(
        "//! A part to measure\n\nfn build() -> Result<Design> {{\n    let solid = {solid}\n    design(parts: [part(\"part\", solid)?])\n}}\n"
    );
    fs::write(&model, text).expect("a file");
    let files = out.path().join("files");
    let made = Command::new(env!("CARGO_BIN_EXE_feruscad"))
        .args(["export", "--out"])
        .args([&files, &model])
        .output()
        .expect("the command runs");
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stdout)
    );
    files.join("assembled/part.stl")
}

#[test]
fn a_file_gives_its_size_and_volume() {
    // walls of 2 and 3 mm around a slot of 5 mm
    let slotted = "box(width: 10mm, depth: 20mm, height: 8mm, center: (5mm, 10mm, 4mm))?
        .cut(box(width: 5mm, depth: 30mm, height: 8mm, center: (4.5mm, 10mm, 7mm))?)?";
    let out = TempDir::new().expect("a folder");
    let told = measured(&built(&out, slotted), &[]);
    for words in [
        "bounds.size() = (10mm, 20mm, 8mm)",
        "bounds.low() = (0mm, 0mm, 0mm)",
        "bounds.high() = (10mm, 20mm, 8mm)",
        "solid.volume() = 1100mm3",
    ] {
        assert!(
            told.is_good && told.text.contains(words),
            "{words}: {}",
            told.text
        );
    }
    assert!(!told.text.contains("told(face)"), "{}", told.text);

    // the usual file goes in and comes out again
    let given = solid(&rust().join("models/ladder/given/machine.stl"));
    let part = Made::new("measure", &[]).solid("part");
    let off = (part.volume() - given.volume()).in_mm3().abs();
    assert!(off < 0.01, "{off} mm3");
}

#[test]
fn a_file_that_is_no_part_is_refused() {
    let out = TempDir::new().expect("a folder");
    let no_file = out.path().join("d.stl");
    let told = measured(&no_file, &[]);
    assert!(
        !told.is_good && told.text.contains("error[missing_file]"),
        "{}",
        told.text
    );
    let broken = out.path().join("c.stl");
    fs::write(&broken, [1, 2, 3]).expect("a file");
    let told = measured(&broken, &[]);
    assert!(
        !told.is_good && told.text.contains("error["),
        "{}",
        told.text
    );
    // a part with a side left out
    let cube = "box(width: 9mm, depth: 9mm, height: 9mm, center: (0mm, 0mm, 0mm))?";
    let whole = fs::read(built(&out, cube)).expect("a file");
    let mut open = whole[..whole.len() - 50].to_vec();
    open[80] -= 1;
    fs::write(&broken, open).expect("a file");
    let told = measured(&broken, &[]);
    assert!(
        !told.is_good && told.text.contains("error["),
        "{}",
        told.text
    );
}

#[test]
fn faces_are_listed_with_what_a_finder_would_ask_for() {
    // a plate of 20 x 20 x 5 mm with one rounded edge, and a hole of 4 mm with a cone of 90 degrees
    let out = TempDir::new().expect("a folder");
    let plate = "box(width: 20mm, depth: 20mm, height: 5mm, center: (10mm, 10mm, 2.5mm))?
        .fillet(edges().at((0mm, 0mm, 2.5mm)), radius: 3mm)?
        .drill(at: (10mm, 10mm, 5mm), way: -Z, radius: 2mm, head: .Countersink(4mm, 90deg))?";
    let told = measured(&built(&out, plate), &["list_faces=true"]);
    assert!(told.is_good, "{}", told.text);
    let faces = told
        .text
        .lines()
        .filter(|line| line.contains("told(face) = "));
    // six flat sides and three round faces
    assert_eq!(faces.count(), 9, "{}", told.text);
    for words in [
        "flat, faces (0, -1, 0), middle (11.5mm, 0mm, 2.5mm), 85mm2",
        "outer round, radius 3mm, axis through (3mm, 3mm, ",
        "hole or inner round, radius 2mm, axis through (10mm, 10mm, ",
        "hollow cone, 45deg between axis and side, tip (10mm, 10mm, 1mm), opens along (0, 0, 1), ",
    ] {
        assert!(told.text.contains(words), "{words}: {}", told.text);
    }
}

#[test]
fn the_calibration_plate_agrees_with_the_reference() {
    agrees("kits", "calibration", None, usual());
    assert!(refused_ends("calibration").is_empty());
}

#[test]
fn every_slot_hole_and_foot_has_the_size_that_its_number_says() {
    // a bed that the gauge nearly fills, and a first layer that is higher than usual
    let folder = TempDir::new().expect("a folder");
    let printer = folder.path().join("small.json");
    let profile = r#"{
        "format": "kit-printer", "version": 1,
        "bed_mm": { "width": 120, "depth": 120, "height": 100 },
        "first_layer": { "height_mm": 0.3 }
    }"#;
    fs::write(&printer, profile).expect("a file");
    let printer = printer.display().to_string();

    // a hole through 5 mm that opens by 0.6 mm on each side below, for the area of a wide one
    let opened = |area: &dyn Fn(f64) -> f64, wide: f64| {
        area(wide) * 4.4 + 0.2 * (area(wide) + 4.0 * area(wide + 0.6) + area(wide + 1.2)) / 2.0
    };
    let round = |x: f64| PI / 4.0 * x * x;
    for rod in [3.0, 5.0, 8.0] {
        let made = Made::with(
            "calibration",
            &["--printer", &printer],
            &[&format!("rod={rod}mm")],
        );
        let volume = |part: &str| made.solid(part).volume().in_mm3();
        let slots = (0..14).map(|i| opened(&squared, 7.8 + 0.1 * f64::from(i)));
        let holes = (0..14).map(|i| opened(&round, rod + 0.05 * f64::from(i)));
        // -10 -5 0 5 ... 55 and 0 5 ... 65 have 123 and 131 strokes of 1.2 x 0.6 x 0.6 mm
        let strokes = 254.0 * 0.432;
        let gauge = 88.0 * 66.0 * 5.0 - slots.sum::<f64>() - holes.sum::<f64>() - strokes;
        // facets leave a little more material around the round holes
        let more = volume("gauge") - gauge;
        assert!(more > 0.0 && more < 16.0, "{rod}: {more}");
        let key = 14.0 * 14.0 * 5.0 + 8.0 * 8.0 * 13.0;
        assert!((volume("key") - key).abs() < 0.01);
        // a step as high as the first layer, and the strokes of 0 5 10 15 20 25 30
        for (i, strokes) in [6.0, 5.0, 8.0, 7.0, 11.0, 10.0, 11.0]
            .into_iter()
            .enumerate()
        {
            let side = 8.0 - 0.1 * i as f64;
            let foot = 640.0 - 0.3 * (64.0 - side * side) - strokes * 0.432;
            let name = format!("foot-{}", 5 * i);
            let off = volume(&name) - foot;
            assert!(off.abs() < 0.01, "{rod} {name}: {off}");
        }
    }
}
