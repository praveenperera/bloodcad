//! The files of the models against those of the same models as Rust programs, and against the numbers of the reference in Blood

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use bloodcad::{Exceptions, File, Printer};
use bloodcad_models::{Channel, Funnel, Inputs, Model, Nameplate, Screw, Starter};
use serde::Deserialize;
use tempfile::TempDir;

/// Volumes agree to this share
const VOLUME: f64 = 1e-6;

/// A part as the reference measured it
#[derive(Debug)]
struct Expected<'a> {
    name: &'a str,
    plate: usize,
    size: [f64; 3],
    bodies: Vec<(&'a str, f64)>,
}

/// A model with some sizes. One that the reference refuses has no parts
#[derive(Debug, Default)]
struct Case<'a> {
    holds: bool,
    parts: Vec<Expected<'a>>,
}

/// The cases of the reference by their sizes, for one model
fn cases<'a>(table: &'a str, model: &str) -> BTreeMap<Vec<&'a str>, Case<'a>> {
    let mut cases: BTreeMap<Vec<&str>, Case<'_>> = BTreeMap::new();
    for line in table.lines().filter(|line| !line.starts_with('#')) {
        let row: Vec<&str> = line.split('\t').collect();
        let mut words = row[0].split(' ');
        if words.next() != Some(model) {
            continue;
        }
        let number = |text: &str| text.parse::<f64>().expect("a number");
        let own = cases.entry(words.collect()).or_default();
        own.holds = row[1] == "passed";
        if let [_, _, name, plate, x, y, z, bodies] = row[..] {
            let body = |text| {
                let (name, volume) = str::split_once(text, '=').expect("a body");
                (name, number(volume))
            };
            own.parts.push(Expected {
                name,
                plate: plate.parse().expect("a plate"),
                size: [x, y, z].map(number),
                bodies: bodies.split(' ').map(body).collect(),
            });
        }
    }
    cases
}

#[derive(Deserialize)]
struct Report {
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Part {
    id: String,
    plate: usize,
    size_mm: [f64; 3],
    bodies: Vec<Body>,
}

#[derive(Deserialize)]
struct Body {
    id: String,
    volume_mm3: f64,
}

/// Exports a model by the command. Gives what it prints if it writes no files
fn exported(model: &str, sizes: &[&str], folder: &Path) -> Result<(), String> {
    let models = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models");
    let output = Command::new(env!("CARGO_BIN_EXE_bloodcad"))
        .args(["export", &format!("{models}/{model}.bcad"), "--out"])
        .arg(folder)
        .args(sizes)
        .output()
        .expect("the command runs");
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8(output.stdout).expect("text"))
    }
}

/// The files of the same model as a Rust program
fn programmed<M: Model>(sizes: &[&str]) -> Option<Vec<File>> {
    let inputs = Inputs::parse(sizes).expect("the sizes can be read");
    let design = M::design(inputs, &Printer::unmeasured()).ok()?;
    let verified = design.verify(&Exceptions::none()).ok()?;
    Some(verified.files().expect("a design that holds has files"))
}

/// The report has the sizes in the words of each language, and the list of files has the digest of the report
fn is_same_in_both(path: &str) -> bool {
    path != "report.json"
}

fn files_below(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files_below(&path, found);
        } else {
            found.push(path);
        }
    }
}

/// Whether the design holds
fn compare_with_program<M: Model>(sizes: &[&str], folder: &Path) -> bool {
    let case = format!("{} {}", M::NAME, sizes.join(" "));
    let program = programmed::<M>(sizes);
    let own = exported(M::NAME, sizes, folder);
    let Some(files) = program else {
        assert!(own.is_err(), "{case}: only the program refuses it");
        return false;
    };
    if let Err(text) = own {
        panic!("{case}: only the language refuses it\n{text}");
    }
    for file in &files {
        let made = fs::read(folder.join(file.path()));
        let made = made.unwrap_or_else(|error| panic!("{case}: {}: {error}", file.path()));
        assert!(
            !is_same_in_both(file.path()) || made == file.bytes(),
            "{case}: {} is another one",
            file.path()
        );
    }
    let mut found = Vec::new();
    files_below(folder, &mut found);
    // the list of files that the export keeps for itself is no file of the design
    assert_eq!(found.len(), files.len() + 1, "{case}: {found:?}");
    true
}

/// Holds a model that is a Rust program too against that program and the reference
fn compare<M: Model>(most: f64) {
    compare_with_reference(M::NAME, most, |sizes, folder| {
        // the program asks for a gap also where the parts are pressed together, so it has no such box
        if sizes.contains(&"fit=press") {
            exported(M::NAME, sizes, folder).is_ok()
        } else {
            compare_with_program::<M>(sizes, folder)
        }
    });
}

/// `most` is how many mm a size may be off. The reference prints six places, and files hold points in single precision.
/// `export` writes the files into a folder and says whether the design holds
fn compare_with_reference(model: &str, most: f64, export: impl Fn(&[&str], &Path) -> bool) {
    let cases = cases(include_str!("reference.tsv"), model);
    assert!(cases.len() >= 5, "{} cases of {model}", cases.len());
    for (sizes, case) in cases {
        let folder = TempDir::new().expect("a folder");
        let name = format!("{model} {}", sizes.join(" "));
        let holds = export(&sizes, folder.path());
        assert_eq!(holds, case.holds, "{name}");
        if !case.holds {
            continue;
        }
        let report = fs::read(folder.path().join("report.json")).expect("a report");
        let report: Report = serde_json::from_slice(&report).expect("a report");
        assert_eq!(report.parts.len(), case.parts.len(), "{name}");
        for (part, expected) in report.parts.iter().zip(&case.parts) {
            assert_eq!(
                (&*part.id, part.plate),
                (expected.name, expected.plate),
                "{name}"
            );
            for (found, wanted) in part.size_mm.iter().zip(expected.size) {
                assert!(
                    (found - wanted).abs() <= most,
                    "{name}, {}: {found} mm, not {wanted}",
                    part.id
                );
            }
            assert_eq!(part.bodies.len(), expected.bodies.len(), "{name}");
            for (body, (id, volume)) in part.bodies.iter().zip(&expected.bodies) {
                assert_eq!(body.id, *id, "{name}");
                assert!(
                    (body.volume_mm3 / volume - 1.0).abs() <= VOLUME,
                    "{name}, {id}: {} mm3, not {volume}",
                    body.volume_mm3
                );
            }
        }
    }
}

#[test]
fn the_starter_is_the_one_of_the_reference() {
    // one step of a number in single precision, for points up to 64 mm away from the origin
    compare::<Starter>(4e-6);
}

#[test]
fn the_nameplate_is_the_one_of_the_reference() {
    compare::<Nameplate>(2e-6);
}

#[test]
fn the_channel_is_the_one_of_the_reference() {
    // one step of a number in single precision, for the points about 900 mm away from the origin
    compare::<Channel>(6.2e-5);
}

#[test]
fn the_bassinet_is_the_one_of_the_reference() {
    // one step of a number in single precision, for the points up to 128 mm away from the origin
    compare_with_reference("bassinet", 7.7e-6, |sizes, folder| {
        exported("bassinet", sizes, folder).is_ok()
    });
}

/// Random numbers that are the same in every run
struct Chance(u64);

impl Chance {
    /// A number below another one, by splitmix64
    fn below(&mut self, end: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % end
    }

    fn one_of(&mut self, all: &[&str]) -> String {
        all[self.below(all.len() as u64) as usize].into()
    }

    /// A value in steps of a tenth of its unit
    fn between(&mut self, low: u64, high: u64, unit: &str) -> String {
        let tenths = low * 10 + self.below((high - low) * 10 + 1);
        format!("{}.{}{unit}", tenths / 10, tenths % 10)
    }
}

/// Holds a model against its program at sizes that nobody chose. BLOODCAD_COMPARE_SIZES sets how many, and BLOODCAD_COMPARE_FIRST
/// where they begin
fn compare_at_random<M: Model>(sizes: impl Fn(&mut Chance) -> Vec<String>) {
    let given = |name: &str| {
        env::var(name)
            .ok()
            .map(|own| own.parse::<u64>().expect("a number"))
    };
    let first = given("BLOODCAD_COMPARE_FIRST").unwrap_or(0);
    let count = given("BLOODCAD_COMPARE_SIZES").unwrap_or(6);
    let mut held = 0;
    for seed in first..first + count {
        let sizes = sizes(&mut Chance(seed));
        let sizes: Vec<&str> = sizes.iter().map(String::as_str).collect();
        let folder = TempDir::new().expect("a folder");
        held += u64::from(compare_with_program::<M>(&sizes, folder.path()));
    }
    println!("{}: {held} of {count} hold", M::NAME);
    assert!(held > 0, "{}: no sizes hold", M::NAME);
}

#[test]
fn a_starter_of_any_size_has_the_files_of_its_program() {
    compare_at_random::<Starter>(|chance| {
        vec![
            format!("width={}", chance.between(20, 250, "mm")),
            format!("depth={}", chance.between(20, 125, "mm")),
            format!("height={}", chance.between(10, 200, "mm")),
            format!("wall={}", chance.between(1, 5, "mm")),
            format!("fit={}", chance.one_of(&["snug", "sliding", "loose"])),
        ]
    });
}

#[test]
fn a_nameplate_of_any_size_has_the_files_of_its_program() {
    compare_at_random::<Nameplate>(|chance| {
        let texts = [
            "Workshop",
            "Øl & Vin",
            "a",
            "B8 gj",
            "3.5 mm?",
            "i",
            "AVA To",
        ];
        vec![
            format!("text={}", chance.one_of(&texts)),
            format!(
                "lettering={}",
                chance.one_of(&["raised", "engraved", "inlaid"])
            ),
            format!("size={}", chance.between(8, 40, "mm")),
            format!(
                "relief={}",
                chance.one_of(&["0.4mm", "0.8mm", "1.3mm", "1.6mm"])
            ),
        ]
    });
}

#[test]
fn a_channel_of_any_size_has_the_files_of_its_program() {
    compare_at_random::<Channel>(|chance| {
        vec![
            format!("radius={}", chance.between(200, 900, "mm")),
            format!("turn={}", chance.between(20, 90, "deg")),
            format!("width={}", chance.between(40, 120, "mm")),
            format!("height={}", chance.between(15, 80, "mm")),
            format!("floor={}", chance.between(2, 20, "mm")),
            format!("wall={}", chance.between(2, 10, "mm")),
            format!("tails={}", chance.one_of(&["on", "off"])),
        ]
    });
}

#[test]
fn a_funnel_of_any_size_has_the_files_of_its_program() {
    compare_at_random::<Funnel>(|chance| {
        vec![
            format!("width={}", chance.between(40, 160, "mm")),
            format!("spout={}", chance.between(10, 30, "mm")),
            format!("neck={}", chance.between(5, 60, "mm")),
            format!(
                "wall={}",
                chance.one_of(&["1.2mm", "1.6mm", "2.5mm", "3mm"])
            ),
        ]
    });
}

#[test]
fn a_screw_of_any_size_has_the_files_of_its_program() {
    compare_at_random::<Screw>(|chance| {
        vec![
            format!("diameter={}", chance.between(8, 20, "mm")),
            format!(
                "pitch={}",
                chance.one_of(&["1.5mm", "1.75mm", "2mm", "3mm"])
            ),
            format!("length={}", chance.between(25, 100, "mm")),
            format!("clearance={}", chance.one_of(&["0.3mm", "0.4mm", "0.8mm"])),
        ]
    });
}
