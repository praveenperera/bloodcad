//! Two 3MF files, as a slicer reads them

use std::collections::BTreeMap;

use bloodcad_check::{Body, Bounds, Item, Material, Plate, Point, Project};

use crate::asked::Asked;
use crate::finding::{Finding, Group, Subject, Value, What};
use crate::paired::{Pair, alone, paired, settings};
use crate::shape;

/// Compares all that a slicer reads from two files of the same name
pub(crate) fn compare(file: &str, first: &Project, second: &Project, asked: &Asked) -> Vec<Group> {
    let mut whole = settings(&first.metadata, &second.metadata, asked.settings);
    whole.push(Finding::same(
        What::OnPlate,
        Value::Count(first.plates.len() as u64),
        Value::Count(second.plates.len() as u64),
        asked.settings,
    ));
    for (i, (a, b)) in first.plates.iter().zip(&second.plates).enumerate() {
        let key = |f: Finding| {
            let own = f.key.clone().map_or(String::new(), |k| format!(" {k}"));
            f.with_key(format!("plate {}{own}", i + 1))
        };
        whole.extend(
            settings(&a.settings, &b.settings, asked.settings)
                .into_iter()
                .map(key),
        );
        let parts = |p: &Plate, of: &Project| Value::Text(on_plate(p, &of.items));
        whole.push(key(Finding::same(
            What::OnPlate,
            parts(a, first),
            parts(b, second),
            asked.settings,
        )));
    }
    let mut out = vec![Group {
        about: Subject::Project {
            file: file.to_owned(),
        },
        findings: whole,
    }];
    for (part, pair) in paired(&first.items, &second.items, |i| &i.name) {
        let about = Subject::Item {
            file: file.to_owned(),
            part: part.clone(),
        };
        let Pair::Both(a, b) = pair else {
            out.push(Group {
                about,
                findings: vec![alone(&pair, asked.settings)],
            });
            continue;
        };
        out.extend(items(file, &part, a, b, asked));
    }
    out
}

/// The names of the parts on a plate, sorted, as their order means nothing to a slicer
fn on_plate(plate: &Plate, items: &[Item]) -> String {
    let mut names: Vec<&str> = plate
        .items
        .iter()
        .map(|&i| items[i].name.as_str())
        .collect();
    names.sort_unstable();
    let names = names.join(", ");
    match plate.missing {
        0 => names,
        n => format!("{names} and {n} that are not there"),
    }
}

fn items(file: &str, part: &str, a: &Item, b: &Item, asked: &Asked) -> Vec<Group> {
    let (from, to) = (around(a), around(b));
    let mut own = settings(&a.settings, &b.settings, asked.settings);
    own.push(shape::bounds(What::Pose, from, to, asked.pose));
    let mut out = vec![Group {
        about: Subject::Item {
            file: file.to_owned(),
            part: part.to_owned(),
        },
        findings: own,
    }];
    // where a part lies is one question and its shape another one, so the move is taken off
    let shift = middle(to) - middle(from);
    let shift = (shift != Point::ORIGIN).then_some(shift);
    for (body, pair) in paired(&a.bodies, &b.bodies, |b| &b.name) {
        let findings = match pair {
            Pair::Both(a, b) => bodies(a, b, shift, asked),
            _ => vec![alone(&pair, asked.settings)],
        };
        out.push(Group {
            about: Subject::ItemBody {
                file: file.to_owned(),
                part: part.to_owned(),
                body,
            },
            findings,
        });
    }
    out
}

fn bodies(a: &Body, b: &Body, shift: Option<Point>, asked: &Asked) -> Vec<Finding> {
    let text = |t: &str| Value::Text(t.to_owned());
    let mut out = settings(&a.settings, &b.settings, asked.settings);
    out.push(Finding::same(
        What::Kind,
        text(&a.kind),
        text(&b.kind),
        asked.settings,
    ));
    let material = |m: &Option<Material>| match m {
        Some(m) => Value::Text(called(m)),
        None => Value::Missing,
    };
    out.push(Finding::same(
        What::Material,
        material(&a.material),
        material(&b.material),
        asked.settings,
    ));
    out.extend(areas(What::Painted, &a.painted, &b.painted, asked, |k| {
        k.clone()
    }));
    out.extend(areas(What::Colored, &a.colored, &b.colored, asked, called));
    out.extend(shape::compare(&a.mesh, &b.mesh, shift, asked));
    out
}

fn called(m: &Material) -> String {
    format!("{} {}", m.name, m.color)
}

/// Areas by what they are painted with
fn areas<K: Ord>(
    what: What,
    first: &BTreeMap<K, f64>,
    second: &BTreeMap<K, f64>,
    asked: &Asked,
    told: impl Fn(&K) -> String,
) -> Vec<Finding> {
    let mut keys: Vec<&K> = first.keys().chain(second.keys()).collect();
    keys.sort();
    keys.dedup();
    let area = |of: &BTreeMap<K, f64>, k| of.get(k).copied().unwrap_or(0.0);
    keys.into_iter()
        .map(|k| shape::share(what, area(first, k), area(second, k), asked.area).with_key(told(k)))
        .collect()
}

/// The box around all bodies of a part
fn around(item: &Item) -> Bounds {
    let mut boxes = item.bodies.iter().map(|b| b.mesh.bounds());
    // the reader gives no part without a body
    let first = boxes.next().unwrap_or(Bounds {
        low: Point::ORIGIN,
        high: Point::ORIGIN,
    });
    boxes.fold(first, |all, b| Bounds {
        low: Point::new(
            all.low.x.min(b.low.x),
            all.low.y.min(b.low.y),
            all.low.z.min(b.low.z),
        ),
        high: Point::new(
            all.high.x.max(b.high.x),
            all.high.y.max(b.high.y),
            all.high.z.max(b.high.z),
        ),
    })
}

fn middle(b: Bounds) -> Point {
    (b.low + b.high) * 0.5
}
