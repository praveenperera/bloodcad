//! Frozen results: what they keep, what they find in a folder of another engine, and which files they refuse

use std::collections::BTreeMap;
use std::fs::write;
use std::path::Path;
use std::process::Command;

use feruscad_check::Limits;
use feruscad_compare::{
    AskedOfCases, Built, Case, CaseAnswers, Checksum, Facts, Finding, Frozen, FrozenError, Held,
    Limit, Named, Outcome, Quantity, Reference, Said, Sameness, Value, Verdict, What, Within,
    against,
};
use tempfile::TempDir;

use crate::made::{Shape, block, close, folder, plate, stl};

fn within(path: &str) -> Within {
    Within::try_from(path.to_owned()).expect("it stays inside")
}

fn asked() -> AskedOfCases {
    AskedOfCases {
        files: close(),
        angle: Limit::Most(0.001),
        reasons: Sameness::Any,
    }
}

fn saying(said: &Said) -> Vec<u8> {
    serde_json::to_vec(said).expect("it can be written")
}

fn named(name: &str, is: Quantity) -> Named {
    Named {
        name: name.to_owned(),
        is,
    }
}

fn measures() -> Vec<Named> {
    vec![
        named("weight", Quantity::Volume(100.0)),
        named("way", Quantity::Length(5.0)),
        named("lean", Quantity::Angle(30.0)),
        named("end", Quantity::Point(vec![1.0, 2.0, 3.0])),
        named("teeth", Quantity::Count(12)),
        named("is-shut", Quantity::Flag(true)),
        named("order", Quantity::Text("a b".to_owned())),
    ]
}

/// Three cases of a set called `set`: a plate with a hole, a list of measures, and one that is refused
fn files(part: &Shape, measures: Vec<Named>, refused: &Said) -> TempDir {
    folder(&[
        ("set/plate/plate.stl", stl(part)),
        (
            "set/area/measures/outcome.json",
            saying(&Said::Built(measures)),
        ),
        ("set/area/refused/outcome.json", saying(refused)),
    ])
}

fn no() -> Said {
    Said::Refused("too thin".to_owned())
}

fn good() -> TempDir {
    files(&plate([5.0, 5.0], 8.0, 3.0), measures(), &no())
}

fn frozen(root: &Path) -> Frozen {
    let reference = Reference {
        commit: "c".to_owned(),
        compiler: "b".to_owned(),
        node: None,
        inputs: BTreeMap::new(),
    };
    let built = |id: &str, facts: Option<&str>| {
        let own = root.join("set").join(id);
        let mut built = Built::of(&own, id, &Limits::USUAL).expect("the case can be measured");
        built.facts = facts
            .map(|f| Facts::of(f.to_owned(), &own, &Limits::USUAL).expect("the list can be read"));
        Outcome::Built(built)
    };
    let case = |id: &str, outcome| Case {
        id: within(id),
        about: None,
        made_by: "make".to_owned(),
        outcome,
    };
    let facts = "size 40 20 3\nvolume 2208 within 0.01%\n";
    Frozen::new(
        within("set"),
        reference,
        vec![
            case("plate", built("plate", Some(facts))),
            case("area/refused", Outcome::Refused("too thin".to_owned())),
            case("area/measures", built("area/measures", None)),
        ],
    )
}

fn judged(set: &Frozen, other: &Path, files: Option<&Path>) -> CaseAnswers {
    against(
        set,
        &other.join("set"),
        files,
        |_| true,
        &asked(),
        &Limits::USUAL,
    )
    .expect("it can be compared")
}

/// All that fails or is undecided, with its case
fn wrong(all: &CaseAnswers) -> Vec<(&str, What, &str)> {
    let mut out = Vec::new();
    for c in &all.cases {
        for f in c.groups.iter().flat_map(|g| &g.findings) {
            if matches!(f.held, Held::Fails | Held::Undecided(_)) {
                out.push((c.id.as_str(), f.what, f.key.as_deref().unwrap_or("")));
            }
        }
    }
    out
}

#[test]
fn the_reference_agrees_with_its_own_results() {
    let own = good();
    let set = frozen(own.path());
    let ids: Vec<&str> = set.cases.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["area/measures", "area/refused", "plate"]);
    // it survives being written down
    let path = own.path().join("set.json");
    write(&path, set.text().expect("it has a text")).expect("it can be written");
    let set = Frozen::read(&path).expect("it was just written");
    let kept = judged(&set, own.path(), None);
    assert_eq!(wrong(&kept), []);
    assert!(
        matches!(kept.verdict(), Verdict::Agree { holds, .. } if holds >= 20),
        "{kept}"
    );
    // the way back needs the files, and nobody can take it for one that holds
    let back = |all: &CaseAnswers| -> Vec<Held> {
        let all = all
            .cases
            .iter()
            .flat_map(|c| &c.groups)
            .flat_map(|g| &g.findings);
        all.filter(|f| f.what == What::SurfaceBack)
            .map(|f| f.held.clone())
            .collect()
    };
    assert_eq!(back(&kept), [Held::NotJudged]);
    assert!(
        kept.to_string()
            .ends_with("3 of 3 cases agree. Not judged: bytes, reason, surface back"),
        "{kept}"
    );
    let full = judged(&set, own.path(), Some(own.path()));
    assert_eq!((wrong(&full), back(&full)), (vec![], vec![Held::Holds]));
}

#[test]
fn a_moved_hole_shows_at_the_kept_places() {
    let (own, set) = (good(), frozen(good().path()));
    let other = files(&plate([5.05, 5.0], 8.0, 3.0), measures(), &no());
    assert_eq!(
        wrong(&judged(&set, other.path(), None)),
        [
            ("plate", What::Center, ""),
            ("plate", What::SurfaceThere, "")
        ]
    );
    let both = [
        ("plate", What::Center, ""),
        ("plate", What::SurfaceThere, ""),
        ("plate", What::SurfaceBack, ""),
    ];
    assert_eq!(wrong(&judged(&set, other.path(), Some(own.path()))), both);
    // a wider hole changes the volume, and the list of facts says it too
    let other = files(&plate([5.0, 5.0], 8.1, 3.0), measures(), &no());
    let all = judged(&set, other.path(), None);
    let whats: Vec<What> = wrong(&all).iter().map(|w| w.1).collect();
    assert_eq!(
        whats,
        [
            What::Facts,
            What::Center,
            What::Volume,
            What::Area,
            What::SurfaceThere
        ]
    );
    // and no hole at all
    let other = files(&block([0.0; 3], [40.0, 20.0, 3.0]), measures(), &no());
    let whats: Vec<What> = wrong(&judged(&set, other.path(), None))
        .iter()
        .map(|w| w.1)
        .collect();
    assert!(whats.contains(&What::Tunnels), "{whats:?}");
}

#[test]
fn every_measure_is_judged_by_its_own_kind() {
    let set = frozen(good().path());
    let part = plate([5.0, 5.0], 8.0, 3.0);
    let changes = [
        (0, Quantity::Volume(100.02), Quantity::Volume(100.005)),
        (1, Quantity::Length(5.002), Quantity::Length(5.0005)),
        (2, Quantity::Angle(30.002), Quantity::Angle(30.0005)),
        (
            3,
            Quantity::Point(vec![1.0, 2.0, 3.002]),
            Quantity::Point(vec![1.0, 2.0005, 3.0]),
        ),
        (4, Quantity::Count(13), Quantity::Count(12)),
        (5, Quantity::Flag(false), Quantity::Flag(true)),
        (
            6,
            Quantity::Text("b a".to_owned()),
            Quantity::Text("a b".to_owned()),
        ),
        // another kind is no measure to compare with, even of the same size
        (1, Quantity::Angle(5.0), Quantity::Length(5.0)),
        (
            3,
            Quantity::Point(vec![1.0, 2.0]),
            Quantity::Point(vec![1.0, 2.0, 3.0]),
        ),
    ];
    for (at, bad, near) in changes {
        let with = |is: Quantity| {
            let mut all = measures();
            all[at].is = is;
            files(&part, all, &no())
        };
        let name = measures()[at].name.clone();
        let other = with(bad);
        assert_eq!(
            wrong(&judged(&set, other.path(), None)),
            [("area/measures", What::Value, name.as_str())]
        );
        assert_eq!(wrong(&judged(&set, with(near).path(), None)), []);
    }
    // a measure that is missing, or that nobody asked for
    let mut less = measures();
    less.remove(4);
    let other = files(&part, less, &no());
    assert_eq!(
        wrong(&judged(&set, other.path(), None)),
        [("area/measures", What::There, "teeth")]
    );
}

#[test]
fn what_was_refused_has_to_be_refused() {
    let set = frozen(good().path());
    let part = plate([5.0, 5.0], 8.0, 3.0);
    let other = files(&part, measures(), &Said::Built(Vec::new()));
    let all = judged(&set, other.path(), None);
    // a refusal of the reference may be its own fault, so this is neither a difference nor agreement
    assert_eq!(wrong(&all), []);
    let Verdict::Unproven { unproven: 1, .. } = all.verdict() else {
        panic!("{all}")
    };
    assert!(
        all.to_string()
            .contains("2 of 3 cases agree, and 1 are built where the reference refuses"),
        "{all}"
    );
    // something else that is wrong is not hidden by it
    write(other.path().join("set/plate/outcome.json"), saying(&no())).expect("it can be written");
    let all = judged(&set, other.path(), None);
    assert_eq!(wrong(&all), [("plate", What::Outcome, "")]);
    assert!(
        matches!(
            all.verdict(),
            Verdict::Differ {
                fails: 1,
                unproven: 1,
                ..
            }
        ),
        "{all}"
    );
    // other words are fine unless somebody asks for the same ones
    let other = files(&part, measures(), &Said::Refused("no".to_owned()));
    assert_eq!(wrong(&judged(&set, other.path(), None)), []);
    let strict = AskedOfCases {
        reasons: Sameness::Same,
        ..asked()
    };
    let folder = other.path().join("set");
    let all = against(&set, &folder, None, |_| true, &strict, &Limits::USUAL)
        .expect("it can be compared");
    assert_eq!(wrong(&all), [("area/refused", What::Reason, "")]);
    // and what was built has to be built, and to be there at all
    write(folder.join("plate/outcome.json"), saying(&no())).expect("it can be written");
    std::fs::remove_dir_all(folder.join("area")).expect("it is there");
    let want = [
        ("area/measures", What::There, ""),
        ("area/refused", What::There, ""),
        ("plate", What::Outcome, ""),
    ];
    assert_eq!(wrong(&judged(&set, other.path(), None)), want);
}

#[test]
fn what_only_the_other_engine_builds_has_to_be_sound() {
    let set = frozen(good().path());
    let other = good();
    let own = other.path().join("set/area/refused");
    std::fs::remove_file(own.join("outcome.json")).expect("it is there");
    // nothing was written at all, which is not a part
    let all = judged(&set, other.path(), None);
    assert_eq!(wrong(&all), [("area/refused", What::There, "")]);
    let cube = block([0.0; 3], [10.0; 3]);
    write(own.join("cube.stl"), stl(&cube)).expect("it can be written");
    let all = judged(&set, other.path(), None);
    assert_eq!(wrong(&all), []);
    assert!(
        matches!(all.verdict(), Verdict::Unproven { unproven: 1, .. }),
        "{all}"
    );
    let volumes: Vec<&Finding> = all
        .cases
        .iter()
        .filter(|c| c.id == "area/refused")
        .flat_map(|c| &c.groups)
        .flat_map(|g| &g.findings)
        .filter(|f| f.what == What::Volume)
        .collect();
    let [volume] = volumes[..] else {
        panic!("{volumes:?}")
    };
    assert_eq!(volume.held, Held::Told);
    assert_eq!(volume.sides, Some([Value::Missing, Value::Number(1000.0)]));
    // a part with a hole in its surface is wrong, whoever is right about the refusal
    write(own.join("cube.stl"), stl(&cube[1..].to_vec())).expect("it can be written");
    let all = judged(&set, other.path(), None);
    assert_eq!(wrong(&all), [("area/refused", What::Sound, "")]);
    write(own.join("cube.stl"), "solid").expect("it can be written");
    let all = judged(&set, other.path(), None);
    assert_eq!(wrong(&all), [("area/refused", What::Readable, "")]);
}

#[test]
fn the_status_tells_a_part_that_needs_another_proof() {
    let own = good();
    let path = own.path().join("set.json");
    let text = frozen(own.path()).text().expect("it has a text");
    write(&path, text).expect("it can be written");
    let limits = "--surface 0.02 --precision 0.001 --bounds 0.01 --center 0.01 --volume 0.1 --area 0.1 --pose 0.01 \
                  --settings same --faces same --bytes any --angle 0.001 --reasons any --json";
    let ended = |folder: &Path| {
        let out = Command::new(env!("CARGO_BIN_EXE_feruscad-compare"))
            .arg("frozen")
            .args([&path, &folder.join("set")])
            .args(limits.split_whitespace())
            .output()
            .expect("it can be run");
        let told: serde_json::Value = serde_json::from_slice(&out.stdout).expect("it is JSON");
        (out.status.code(), told["verdict"]["is"].clone())
    };
    assert_eq!(ended(own.path()), (Some(0), "agree".into()));
    let part = plate([5.0, 5.0], 8.0, 3.0);
    let more = files(&part, measures(), &Said::Built(Vec::new()));
    assert_eq!(ended(more.path()), (Some(3), "unproven".into()));
    let moved = plate([5.05, 5.0], 8.0, 3.0);
    let both = files(&moved, measures(), &Said::Built(Vec::new()));
    assert_eq!(ended(both.path()), (Some(1), "differ".into()));
}

#[test]
fn a_broken_file_is_a_finding_about_its_case() {
    let own = good();
    let set = frozen(own.path());
    let other = good();
    write(other.path().join("set/plate/plate.stl"), "solid").expect("it can be written");
    write(
        other.path().join("set/area/refused/outcome.json"),
        "{\"refused\":1}",
    )
    .expect("it can be written");
    let all = judged(&set, other.path(), None);
    let mut whats: Vec<(&str, What)> = wrong(&all).iter().map(|w| (w.0, w.1)).collect();
    whats.dedup();
    assert_eq!(
        whats,
        [
            ("area/refused", What::Readable),
            ("plate", What::Facts),
            ("plate", What::Readable)
        ]
    );
    // the files of the reference decide what is right, so a changed one stops all
    write(
        own.path().join("set/plate/plate.stl"),
        stl(&plate([5.0, 5.0], 8.1, 3.0)),
    )
    .expect("it can be written");
    let why = against(
        &set,
        &other.path().join("set"),
        Some(own.path()),
        |_| true,
        &asked(),
        &Limits::USUAL,
    );
    let Err(FrozenError::Case { case, why }) = why else {
        panic!("{why:?}")
    };
    assert_eq!(
        (case.as_str(), why.as_str()),
        ("plate", "plate.stl is not the file of the reference")
    );
}

#[test]
fn a_set_that_leads_outside_or_is_no_set_is_refused() {
    let own = good();
    let text = frozen(own.path()).text().expect("it has a text");
    let path = own.path().join("set.json");
    let read = |text: &str| {
        write(&path, text).expect("it can be written");
        Frozen::read(&path).map_err(|e| e.to_string())
    };
    assert!(read(&text).is_ok());
    // both frozen Blood reference and FerusCAD reference format headers are accepted
    let ferus_text = text.replacen(
        "\"format\": \"bloodcad-reference\"",
        "\"format\": \"feruscad-reference\"",
        1,
    );
    assert!(read(&ferus_text).is_ok());
    let cases = [
        ("\"id\":\"plate\"", "\"id\":\"../plate\"", "no path inside"),
        ("\"id\":\"plate\"", "\"id\":\"/plate\"", "no path inside"),
        ("\"plate.stl\":", "\"a/../../plate.stl\":", "no path inside"),
        (
            "\"id\":\"plate\"",
            "\"id\":\"area/refused\"",
            "two of one name",
        ),
        (
            "\"format\": \"bloodcad-reference\"",
            "\"format\": \"other-reference\"",
            "no bloodcad-reference or feruscad-reference of version 1",
        ),
        (
            "\"version\": 1",
            "\"version\": 2",
            "no bloodcad-reference or feruscad-reference of version 1",
        ),
        ("\"solids\":1,", "", "missing field `solids`"),
        (
            "\"solids\":1,",
            "\"solids\":1,\"more\":1,",
            "unknown field `more`",
        ),
    ];
    for (from, to, want) in cases {
        assert!(text.contains(from), "{from}");
        let why = read(&text.replacen(from, to, 1)).expect_err("it is wrong");
        assert!(why.contains(want), "{to}: {why}");
    }
    assert!(Checksum::of(&own.path().join("no")).is_err());
}

#[test]
fn a_fact_that_the_reference_misses_is_not_asked_of_others() {
    let list = |f: &mut Frozen, text: &str, own: &Path| {
        let case = f.cases.iter_mut().find(|c| c.id.as_str() == "plate");
        let Some(Outcome::Built(built)) = case.map(|c| &mut c.outcome) else {
            panic!("the plate is built");
        };
        let facts = Facts::of(
            text.to_owned(),
            &own.join("set").join("plate"),
            &Limits::USUAL,
        );
        built.facts = Some(facts.expect("the list can be read"));
        built.facts.as_ref().map_or(0, |f| f.missed.len())
    };
    let own = good();
    let mut set = frozen(own.path());
    // the hole of the reference is 8 mm wide
    assert_eq!(
        list(&mut set, "size 40 20 3\nhole d 8.4 at 5 5\n", own.path()),
        1
    );
    let facts =
        |other: &Path| wrong(&judged(&set, other, None)).contains(&("plate", What::Facts, ""));
    assert!(!facts(own.path()));
    // the other one keeps what the reference misses, and then misses what the reference keeps
    let better = files(&plate([5.0, 5.0], 8.4, 3.0), measures(), &no());
    assert!(!facts(better.path()));
    let thinner = files(&plate([5.0, 5.0], 8.0, 2.8), measures(), &no());
    assert!(facts(thinner.path()));
}

#[test]
fn numbers_are_read_as_they_were_written() {
    let own = good();
    let mut set = frozen(own.path());
    let values = (1..2000_i32).map(|k| 47.690_139_5 / f64::from(k));
    let values: Vec<Named> = values
        .map(|v| named("weight", Quantity::Volume(v)))
        .collect();
    let mut built = Built::default();
    built.values.extend(values);
    set.cases[0].outcome = Outcome::Built(built);
    let path = own.path().join("set.json");
    std::fs::write(&path, set.text().expect("it can be written")).expect("the folder is there");
    let read = Frozen::read(&path).expect("it was just written");
    assert_eq!(read.cases[0], set.cases[0]);
}

#[test]
fn a_file_for_the_slicer_that_only_the_other_engine_wrote_is_found_with_and_without_the_files() {
    let (own, other) = (good(), good());
    let set = frozen(own.path());
    for name in ["extra.3mf", "extra.step"] {
        write(other.path().join("set/plate").join(name), "").expect("the folder is there");
    }
    let extra = [
        ("plate", What::There, "extra.3mf"),
        ("plate", What::There, "extra.step"),
    ];
    for files in [None, Some(own.path())] {
        let found = judged(&set, other.path(), files);
        let there: Vec<_> = found
            .cases
            .iter()
            .flat_map(|c| {
                c.groups
                    .iter()
                    .flat_map(|g| &g.findings)
                    .map(move |f| (c.id.as_str(), f))
            })
            .filter(|(_, f)| f.what == What::There && f.held == Held::Fails)
            .map(|(id, f)| (id, f.what, f.key.as_deref().unwrap_or_default()))
            .collect();
        assert_eq!(there, extra, "with the files: {}", files.is_some());
    }
}

#[test]
fn a_viewer_file_in_the_other_engine_does_not_break_agreement() {
    let (own, other) = (good(), good());
    let set = frozen(own.path());
    write(
        other.path().join("set/plate/viewer.html"),
        "<!DOCTYPE html><html></html>",
    )
    .expect("the folder is there");
    for files in [None, Some(own.path())] {
        let found = judged(&set, other.path(), files);
        assert_eq!(wrong(&found), [], "with the files: {}", files.is_some());
        assert!(matches!(found.verdict(), Verdict::Agree { .. }), "{found}");
    }
}
