//! Two 3MF files, as a slicer reads them

use std::collections::BTreeMap;

use feruscad_check::{Body, Bounds, Item, Material, Plate, Point, Project, Settings};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::asked::{Asked, Sameness};
use crate::finding::{Finding, Group, Subject, Value, What};
use crate::paired::{Pair, alone, paired, settings};
use crate::shape::{self, Measured};

/// All that a slicer reads from a 3MF file, with the measures of its bodies in place of their triangles
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Told {
    /// What the file says about itself
    pub metadata: Settings,
    /// Its plates
    pub plates: Vec<ToldPlate>,
    /// The parts in the order of the build
    pub items: Vec<ToldItem>,
}

/// A plate
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToldPlate {
    /// Its number, its name and what else it has
    pub settings: Settings,
    /// The names of the parts on it, sorted, as their order means nothing to a slicer
    pub parts: Vec<String>,
    /// How many more it names that are not there
    pub missing: usize,
}

/// A part on the bed
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToldItem {
    /// Its name
    pub name: String,
    /// What the slicer is told about it
    pub settings: Settings,
    /// The box around it where it lies
    pub bounds: Bounds,
    /// Its bodies
    pub bodies: Vec<ToldBody>,
}

/// A body of a part
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToldBody {
    /// Its name
    pub name: String,
    /// Whether it is material or support
    pub kind: String,
    /// What the slicer is told about it alone
    pub settings: Settings,
    /// Its material with the color
    pub material: Option<String>,
    /// The painted area in mm2 by the brush strokes
    pub painted: BTreeMap<String, f64>,
    /// The area in mm2 with a material of its own
    pub colored: BTreeMap<String, f64>,
    /// Its shape where it lies
    pub shape: Measured,
}

impl Told {
    /// Measures all bodies of a project
    pub fn of(project: &Project) -> Self {
        let plate = |p: &Plate| {
            let name = |&i: &usize| project.items[i].name.clone();
            let mut parts: Vec<String> = p.items.iter().map(name).collect();
            parts.sort_unstable();
            ToldPlate {
                settings: p.settings.clone(),
                parts,
                missing: p.missing,
            }
        };
        let item = |i: &Item| ToldItem {
            name: i.name.clone(),
            settings: i.settings.clone(),
            bounds: around(i),
            bodies: i.bodies.par_iter().map(ToldBody::of).collect(),
        };
        Self {
            metadata: project.metadata.clone(),
            plates: project.plates.iter().map(plate).collect(),
            items: project.items.iter().map(item).collect(),
        }
    }
}

impl ToldBody {
    fn of(b: &Body) -> Self {
        let called = |m: &Material| format!("{} {}", m.name, m.color);
        let mut colored = BTreeMap::new();
        for (m, area) in &b.colored {
            *colored.entry(called(m)).or_default() += area;
        }
        Self {
            name: b.name.clone(),
            kind: b.kind.clone(),
            settings: b.settings.clone(),
            material: b.material.as_ref().map(called),
            painted: b.painted.clone(),
            colored,
            shape: Measured::of(&b.mesh),
        }
    }
}

/// Compares all that a slicer reads from two files of the same name
pub(crate) fn compare(file: &str, first: &Project, second: &Project, asked: &Asked) -> Vec<Group> {
    let (a, b) = rayon::join(|| Told::of(first), || Told::of(second));
    // where a part lies is one question and its shape another one, so the move is taken off
    let surfaces = |[item, body]: [usize; 2], [other, own]: [usize; 2], shift: Point| {
        let (a, b) = (
            &first.items[item].bodies[body].mesh,
            &second.items[other].bodies[own].mesh,
        );
        if shift == Point::ORIGIN {
            return shape::surfaces(a, b, shape::is_same(a, b), asked).to_vec();
        }
        shape::surfaces(a, &b.shifted(shift * -1.0), false, asked).to_vec()
    };
    told(file, &a, &b, asked, surfaces)
}

/// Compares what is told about two files. `surfaces` measures two bodies, given by the places of their parts and their own
/// ones, after a move is taken off the second one
pub(crate) fn told(
    file: &str,
    a: &Told,
    b: &Told,
    asked: &Asked,
    surfaces: impl Fn([usize; 2], [usize; 2], Point) -> Vec<Finding>,
) -> Vec<Group> {
    let mut whole = metadata_settings(&a.metadata, &b.metadata, asked.settings);
    let count = |t: &Told| Value::Count(t.plates.len() as u64);
    let plates = Finding::same(What::OnPlate, count(a), count(b), asked.settings);
    whole.push(plates.with_key("number of plates"));
    for (i, (a, b)) in a.plates.iter().zip(&b.plates).enumerate() {
        let key = |f: Finding| {
            let own = f.key.as_ref().map_or(String::new(), |k| format!(" {k}"));
            f.with_key(format!("plate {}{own}", i + 1))
        };
        let own = settings(&a.settings, &b.settings, asked.settings);
        whole.extend(own.into_iter().map(key));
        let parts = |p: &ToldPlate| {
            let names = p.parts.join(", ");
            Value::Text(match p.missing {
                0 => names,
                n => format!("{names} and {n} that are not there"),
            })
        };
        let parts = Finding::same(What::OnPlate, parts(a), parts(b), asked.settings);
        whole.push(key(parts));
    }
    let mut out = vec![Group {
        about: Subject::Project {
            file: file.to_owned(),
        },
        findings: whole,
    }];
    for (part, pair) in paired(&a.items, &b.items, |i| &i.name, |i| &i.name) {
        let about = Subject::Item {
            file: file.to_owned(),
            part: part.clone(),
        };
        let Pair::Both(i, k) = pair else {
            out.push(Group {
                about,
                findings: vec![alone(pair, Sameness::Same)],
            });
            // whoever is right, a body that cannot be printed is wrong
            if let Pair::Second(k) = pair {
                for own in &b.items[k].bodies {
                    out.push(Group {
                        about: Subject::ItemBody {
                            file: file.to_owned(),
                            part: part.clone(),
                            body: own.name.clone(),
                        },
                        findings: shape::only_second(&own.shape),
                    });
                }
            }
            continue;
        };
        let (a, b) = (&a.items[i], &b.items[k]);
        let mut own = settings(&a.settings, &b.settings, asked.settings);
        own.push(shape::bounds(What::Pose, a.bounds, b.bounds, asked.pose));
        out.push(Group {
            about,
            findings: own,
        });
        let shift = middle(b.bounds) - middle(a.bounds);
        for (body, pair) in paired(&a.bodies, &b.bodies, |b| &b.name, |b| &b.name) {
            let findings = match pair {
                Pair::Both(m, n) => {
                    let mut own = bodies(&a.bodies[m], &b.bodies[n], shift, asked);
                    own.extend(surfaces([i, m], [k, n], shift));
                    own
                }
                Pair::First(_) => vec![alone(pair, Sameness::Same)],
                Pair::Second(n) => {
                    let mut own = vec![alone(pair, Sameness::Same)];
                    own.extend(shape::only_second(&b.bodies[n].shape));
                    own
                }
            };
            out.push(Group {
                about: Subject::ItemBody {
                    file: file.to_owned(),
                    part: part.clone(),
                    body,
                },
                findings,
            });
        }
    }
    out
}

fn bodies(a: &ToldBody, b: &ToldBody, shift: Point, asked: &Asked) -> Vec<Finding> {
    let mut out = settings(&a.settings, &b.settings, asked.settings);
    let kind = |b: &ToldBody| Value::Text(b.kind.clone());
    let kinds = Finding::same(What::Kind, kind(a), kind(b), asked.settings);
    let material = |b: &ToldBody| match &b.material {
        Some(m) => Value::Text(m.clone()),
        None => Value::Missing,
    };
    let materials = Finding::same(What::Material, material(a), material(b), asked.settings);
    out.extend([kinds, materials]);
    out.extend(areas(What::Painted, &a.painted, &b.painted, asked));
    out.extend(areas(What::Colored, &a.colored, &b.colored, asked));
    out.extend(shape::measured(&a.shape, &b.shape, shift, asked));
    out
}

/// Areas by what they are painted with
fn areas(
    what: What,
    first: &BTreeMap<String, f64>,
    second: &BTreeMap<String, f64>,
    asked: &Asked,
) -> Vec<Finding> {
    let mut keys: Vec<&String> = first.keys().chain(second.keys()).collect();
    keys.sort();
    keys.dedup();
    let area = |of: &BTreeMap<String, f64>, k: &String| of.get(k).copied().unwrap_or(0.0);
    let finding = |k: &String| shape::share(what, area(first, k), area(second, k), asked.area);
    keys.into_iter()
        .map(|k| finding(k).with_key(k.as_str()))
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

/// Compares 3MF document metadata, treating the Blood reference `Application` tag `"BloodCAD"` as
/// equivalent to `"FerusCAD"` when comparing a frozen Blood reference against FerusCAD exports
fn metadata_settings(first: &Settings, second: &Settings, asked: Sameness) -> Vec<Finding> {
    let is_renamed_app = first.get("Application").map(String::as_str) == Some("BloodCAD")
        && second.get("Application").map(String::as_str) == Some("FerusCAD");
    if !is_renamed_app {
        return settings(first, second, asked);
    }
    let mut normalized = first.clone();
    normalized.insert("Application".to_owned(), "FerusCAD".to_owned());
    settings(&normalized, second, asked)
}
