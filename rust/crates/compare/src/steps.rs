//! Two STEP files

use std::collections::BTreeMap;

use crate::asked::Asked;
use crate::finding::{Finding, Group, Subject, Value, What};
use crate::paired::{Pair, alone, paired};
use crate::shape;
use crate::step::{Solid, StepModel};

/// Compares the names, solids and faces of two files of the same name
pub(crate) fn compare(
    file: &str,
    first: &StepModel,
    second: &StepModel,
    asked: &Asked,
) -> Vec<Group> {
    let text = |t: &str| Value::Text(t.to_owned());
    let finding = |what, a, b| Finding::same(what, a, b, asked.faces);
    let count = |n: usize| Value::Count(n as u64);
    let mut out = vec![Group {
        about: Subject::Step {
            file: file.to_owned(),
        },
        findings: vec![
            finding(
                What::LengthUnit,
                text(&first.length_unit),
                text(&second.length_unit),
            ),
            finding(
                What::There,
                text(&first.products.join(", ")),
                text(&second.products.join(", ")),
            )
            .with_key("products"),
            finding(What::There, count(first.placed), count(second.placed))
                .with_key("places in assemblies"),
        ],
    }];
    for (solid, pair) in paired(&first.solids, &second.solids, |s| &s.name, |s| &s.name) {
        let findings = match pair {
            Pair::Both(i, k) => solids(&first.solids[i], &second.solids[k], asked),
            _ => vec![alone(pair, asked.faces)],
        };
        out.push(Group {
            about: Subject::StepSolid {
                file: file.to_owned(),
                solid,
            },
            findings,
        });
    }
    out
}

fn solids(a: &Solid, b: &Solid, asked: &Asked) -> Vec<Finding> {
    let hollows = |s: &Solid| Value::Count(s.hollows as u64);
    let mut out = vec![Finding::same(
        What::Hollows,
        hollows(a),
        hollows(b),
        asked.faces,
    )];
    out.extend(counts(What::Faces, &a.faces, &b.faces, asked));
    out.extend(counts(What::Colors, &a.colors, &b.colors, asked));
    out.push(match (a.corners, b.corners) {
        (Some(a), Some(b)) => shape::bounds(What::Bounds, a, b, asked.bounds),
        (None, None) => Finding::told(What::Bounds, Value::Missing, Value::Missing),
        (one, other) => {
            let value = |b: Option<_>| {
                b.map_or(Value::Missing, |b: bloodcad_check::Bounds| {
                    Value::Box([b.low, b.high])
                })
            };
            let why = "only one of them has corners".to_owned();
            Finding::undecided(
                What::Bounds,
                Some([value(one), value(other)]),
                why,
                asked.bounds,
            )
        }
    });
    out
}

fn counts(
    what: What,
    first: &BTreeMap<String, u64>,
    second: &BTreeMap<String, u64>,
    asked: &Asked,
) -> Vec<Finding> {
    let mut keys: Vec<&String> = first.keys().chain(second.keys()).collect();
    keys.sort();
    keys.dedup();
    let count = |of: &BTreeMap<String, u64>, k| Value::Count(of.get(k).copied().unwrap_or(0));
    keys.into_iter()
        .map(|k| {
            Finding::same(what, count(first, k), count(second, k), asked.faces).with_key(k.as_str())
        })
        .collect()
}
