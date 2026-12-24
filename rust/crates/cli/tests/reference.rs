//! The models against the numbers that the reference in Blood gives for the same sizes

use std::collections::BTreeMap;
use std::process::Command;

/// Sizes agree to this many mm. The reference prints six places
const SIZE: f64 = 2e-6;
/// Volumes agree to this share
const VOLUME: f64 = 1e-6;

/// A part as the reference measured it
#[derive(Debug)]
struct Part<'a> {
    name: &'a str,
    size: [f64; 3],
    bodies: Vec<(&'a str, f64)>,
}

/// Whether the design holds, with its parts. A case without parts gives no design at all
type Case<'a> = (&'a str, Vec<Part<'a>>);

fn cases(table: &str) -> BTreeMap<&str, Case<'_>> {
    let mut cases: BTreeMap<&str, Case<'_>> = BTreeMap::new();
    for line in table.lines().filter(|line| !line.starts_with('#')) {
        let row: Vec<&str> = line.split('\t').collect();
        let number = |text: &str| text.parse::<f64>().expect("a number");
        let own = cases.entry(row[0]).or_insert((row[1], Vec::new()));
        if let [_, _, name, _, x, y, z, bodies] = row[..] {
            let body = |text| {
                let (name, volume) = str::split_once(text, '=').expect("a body");
                (name, number(volume))
            };
            own.1.push(Part {
                name,
                size: [x, y, z].map(number),
                bodies: bodies.split(' ').map(body).collect(),
            });
        }
    }
    cases
}

/// The value of a field behind a place in a text of JSON
fn after<'a>(json: &'a str, field: &str) -> &'a str {
    let key = format!("\"{field}\":");
    let start = json
        .find(&key)
        .unwrap_or_else(|| panic!("no {field} in {json}"))
        + key.len();
    &json[start..]
}

fn point(json: &str) -> [f64; 3] {
    let inside = &json[1..json.find(']').expect("its end")];
    let parts: Vec<f64> = inside
        .split(',')
        .map(|own| own.parse().expect("a number"))
        .collect();
    parts.try_into().expect("three numbers")
}

/// How much of a design there is to compare
#[derive(Clone, Copy, PartialEq)]
enum Compared {
    /// Only the shapes, as the engine cannot judge all requirements yet. None of them may fail
    Shapes,
    /// The shapes, and whether the design holds
    All,
}

fn compare(model: &str, compared: Compared) {
    let table = include_str!("reference.tsv");
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../models");
    let mut count = 0;
    for (case, (result, parts)) in cases(table) {
        let mut words = case.split(' ');
        if words.next() != Some(model) {
            continue;
        }
        count += 1;
        let output = Command::new(env!("CARGO_BIN_EXE_bloodcad"))
            .args(["check", "--json", &format!("{folder}/{model}.bcad")])
            .args(words)
            .output()
            .expect("the command runs");
        let json = String::from_utf8(output.stdout).expect("text");
        let is_open = json.contains("\"verdict\":\"not_supported\"");
        if compared == Compared::Shapes && result == "passed" && is_open {
            assert!(!json.contains("\"verdict\":\"fails\""), "{case}\n{json}");
        } else {
            assert_eq!(
                output.status.success(),
                result == "passed",
                "{case}\n{json}"
            );
        }
        if parts.is_empty() {
            assert!(
                json.contains("\"parts\":[]"),
                "{case} gives a design\n{json}"
            );
            continue;
        }
        let made = after(&json, "parts");
        for part in &parts {
            let own = &made[made
                .find(&format!("{{\"name\":\"{}\",\"bodies\"", part.name))
                .unwrap_or_else(|| panic!("{case} has no part {}\n{json}", part.name))..];
            let mut low = [f64::INFINITY; 3];
            let mut high = [f64::NEG_INFINITY; 3];
            for (name, volume) in &part.bodies {
                let own = &own[own
                    .find(&format!("{{\"name\":\"{name}\",\"filament\""))
                    .unwrap_or_else(|| panic!("{case} has no body {name}\n{json}"))..];
                let found = after(own, "volume_mm3");
                let found: f64 = found[..found.find(',').expect("its end")]
                    .parse()
                    .expect("a number");
                assert!(
                    (found / volume - 1.0).abs() <= VOLUME,
                    "{case}, {name}: {found} mm3, not {volume}"
                );
                for (at, value) in point(after(own, "low_mm")).into_iter().enumerate() {
                    low[at] = low[at].min(value);
                }
                for (at, value) in point(after(own, "high_mm")).into_iter().enumerate() {
                    high[at] = high[at].max(value);
                }
            }
            for at in 0..3 {
                let found = high[at] - low[at];
                assert!(
                    (found - part.size[at]).abs() <= SIZE,
                    "{case}, {}: axis {at} is {found} mm, not {}",
                    part.name,
                    part.size[at]
                );
            }
        }
    }
    assert!(count >= 5, "{count} cases of {model}");
}

#[test]
fn the_starter_has_the_shape_of_the_reference() {
    compare("starter", Compared::Shapes);
}

#[test]
#[ignore = "waits for the fit check and the printing checks of the engine"]
fn the_starter_is_the_one_of_the_reference() {
    compare("starter", Compared::All);
}

#[test]
#[ignore = "waits for text and the printing checks of the engine"]
fn the_nameplate_is_the_one_of_the_reference() {
    compare("nameplate", Compared::All);
}

#[test]
#[ignore = "waits for split parts and the printing checks of the engine"]
fn the_channel_is_the_one_of_the_reference() {
    compare("channel", Compared::All);
}
