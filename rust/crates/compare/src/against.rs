//! Compares the folders of another engine with frozen results

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use bloodcad_check::{Judged, Limits, Mesh, Point, read_parts, read_project};
use rayon::prelude::*;
use serde::Serialize;

use crate::asked::{Asked, Limit, Sameness};
use crate::files::{Format, Problem, compare, has_shapes, listed, matters, step_file};
use crate::finding::{
    Apart, Comparison, Finding, Group, Held, Subject, Unit, Value, Verdict, What,
};
use crate::frozen::{
    Built, Case, Checksum, Frozen, FrozenError, Named, Outcome, Quantity, Said, measured,
};
use crate::paired::{Pair, alone, paired};
use crate::project::{self, Told};
use crate::shape::{self, Measured};
use crate::steps;

/// What is judged about cases beside their files
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct AskedOfCases {
    /// What is judged about files, and about measures in mm, mm2 and mm3
    pub files: Asked,
    /// The largest difference of a measured angle, in degrees
    pub angle: Limit,
    /// The words with which a case is refused. That both refuse it is judged always
    pub reasons: Sameness,
}

/// The answer about one case
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CaseAnswer {
    /// The case
    pub id: String,
    /// What was found
    pub groups: Vec<Group>,
}

/// The answers about all cases
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CaseAnswers {
    /// What was asked for
    pub asked: AskedOfCases,
    /// The cases, in the order of the set
    pub cases: Vec<CaseAnswer>,
}

impl CaseAnswer {
    /// What came out of all findings about the case
    pub fn verdict(&self) -> Verdict {
        Verdict::of(self.groups.iter().flat_map(|g| &g.findings))
    }
}

impl CaseAnswers {
    /// What came out of all cases together
    pub fn verdict(&self) -> Verdict {
        let groups = self.cases.iter().flat_map(|c| &c.groups);
        Verdict::of(groups.flat_map(|g| &g.findings))
    }
}

/// Compares `folder`, which has a folder for each case, with the cases of a set for which `is_chosen` says yes
///
/// `files` is the folder with the files of the reference, if they were made again. Their checksums have to be right, and
/// then both surfaces are compared all over and both ways. Without them only the places that were kept can be compared
pub fn against(
    frozen: &Frozen,
    folder: &Path,
    files: Option<&Path>,
    is_chosen: impl Fn(&str) -> bool,
    asked: &AskedOfCases,
    limits: &Limits,
) -> Result<CaseAnswers, FrozenError> {
    let chosen: Vec<&Case> = frozen
        .cases
        .iter()
        .filter(|c| is_chosen(c.id.as_str()))
        .collect();
    let cases = chosen.into_par_iter().map(|case| {
        let own = files.map(|f| case.id.below(&frozen.set.below(f)));
        if let (Some(own), Outcome::Built(built)) = (&own, &case.outcome) {
            are_right(case, built, own)?;
        }
        Ok(CaseAnswer {
            id: case.id.as_str().to_owned(),
            groups: one(case, &case.id.below(folder), own.as_deref(), asked, limits),
        })
    });
    Ok(CaseAnswers {
        asked: *asked,
        cases: cases.collect::<Result<_, FrozenError>>()?,
    })
}

/// Files of the reference that somebody changed would decide what is right
fn are_right(case: &Case, built: &Built, folder: &Path) -> Result<(), FrozenError> {
    let wrong = |why| FrozenError::Case {
        case: case.id.as_str().to_owned(),
        why,
    };
    let there = listed(folder)?;
    let strange = there
        .keys()
        .find(|&k| !built.files.keys().any(|own| own.as_str() == k));
    if let Some(name) = strange {
        return Err(wrong(format!("the reference has no {name}")));
    }
    for (name, sum) in &built.files {
        let path = name.below(folder);
        if Checksum::of(&path).map_err(FrozenError::io(&path))? != *sum {
            let name = name.as_str();
            return Err(wrong(format!("{name} is not the file of the reference")));
        }
    }
    Ok(())
}

fn one(
    case: &Case,
    folder: &Path,
    own: Option<&Path>,
    asked: &AskedOfCases,
    limits: &Limits,
) -> Vec<Group> {
    let whole = |findings| Group {
        about: Subject::Case,
        findings,
    };
    let text = |t: &str| Value::Text(t.to_owned());
    if !folder.is_dir() {
        let lost = Finding::same(What::There, text("there"), Value::Missing, Sameness::Same);
        return vec![whole(vec![lost])];
    }
    let said = match Said::read(folder) {
        Ok(said) => said,
        Err(why) => {
            let why = text(&why.to_string());
            let unread = Finding::same(What::Readable, text("read"), why, Sameness::Same);
            return vec![whole(vec![unread])];
        }
    };
    let (built, said) = match (&case.outcome, said) {
        (Outcome::Refused(why), Some(Said::Refused(other))) => {
            let refused = text("refused");
            let both = Finding::same(What::Outcome, refused.clone(), refused, Sameness::Same);
            let reason = Finding::same(What::Reason, text(why), text(&other), asked.reasons);
            return vec![whole(vec![both, reason])];
        }
        (Outcome::Refused(why), said) => {
            return only_second(why, said.is_some(), folder, limits).unwrap_or_else(|why| {
                let why = text(&why.to_string());
                let unread = Finding::same(What::Readable, text("read"), why, Sameness::Same);
                vec![whole(vec![unread])]
            });
        }
        (Outcome::Built(_), Some(Said::Refused(why))) => {
            let second = text(&format!("refused: {why}"));
            let wrong = Finding::same(What::Outcome, text("built"), second, Sameness::Same);
            return vec![whole(vec![wrong])];
        }
        (Outcome::Built(built), said) => (built, said),
    };
    let own_values = match said {
        Some(Said::Built(values)) => values,
        _ => Vec::new(),
    };
    let both = Finding::same(What::Outcome, text("built"), text("built"), Sameness::Same);
    let mut findings = vec![both];
    findings.extend(values(&built.values, &own_values, asked));
    findings.extend(facts(built, folder, limits));
    let mut out = vec![whole(findings)];
    let all = match own {
        Some(own) => compare(own, folder, &asked.files, limits).map(|c: Comparison| c.groups),
        None => kept(built, folder, &asked.files, limits),
    };
    match all {
        Ok(groups) => out.extend(groups),
        Err(why) => out[0].findings.push(Finding::same(
            What::Readable,
            text("read"),
            text(&why.to_string()),
            Sameness::Same,
        )),
    }
    out
}

/// A case that the reference refuses and the other engine builds. The refusal may be a fault of the reference, so only what
/// is wrong with the bodies by themselves counts against them
fn only_second(
    why: &str,
    has_outcome: bool,
    folder: &Path,
    limits: &Limits,
) -> Result<Vec<Group>, Problem> {
    let there = listed(folder)?;
    let first = Value::Text(format!("refused: {why}"));
    // a folder in which nothing was written is no part that was built
    let whole = if there.is_empty() && !has_outcome {
        Finding::same(What::There, first, Value::Missing, Sameness::Same)
    } else {
        Finding::unproven(What::Outcome, first, Value::Text("built".to_owned()))
    };
    let mut out = vec![Group {
        about: Subject::Case,
        findings: vec![whole],
    }];
    if has_shapes(&there) {
        let parts = match read_parts(folder, limits) {
            Ok(parts) => parts,
            Err(why) => {
                let first = Value::Text("read".to_owned());
                let why = Value::Text(why.to_string());
                let unread = Finding::same(What::Readable, first, why, Sameness::Same);
                out[0].findings.push(unread);
                return Ok(out);
            }
        };
        for part in parts {
            for (body, mesh) in &part.bodies {
                out.push(Group {
                    about: Subject::Body {
                        part: part.name.clone(),
                        body: body.clone(),
                    },
                    findings: shape::only_second(&Measured::of(mesh)),
                });
            }
        }
    }
    Ok(out)
}

/// Measures that both programs give by name
fn values(first: &[Named], second: &[Named], asked: &AskedOfCases) -> Vec<Finding> {
    let finding = |name: String, pair| {
        let finding = match pair {
            Pair::Both(i, k) => value(&first[i].is, &second[k].is, asked),
            _ => alone(pair, Sameness::Same),
        };
        finding.with_key(name)
    };
    paired(first, second, |v| &v.name, |v| &v.name)
        .into_iter()
        .map(|(name, pair)| finding(name, pair))
        .collect()
}

fn value(a: &Quantity, b: &Quantity, asked: &AskedOfCases) -> Finding {
    let mm = asked.files.bounds;
    let near = |a: f64, b: f64, unit, limit| {
        let apart = Apart {
            unit,
            ..Apart::millimeters((a - b).abs())
        };
        let sides = Some([Value::Number(a), Value::Number(b)]);
        Finding::near(What::Value, sides, apart, limit)
    };
    let told = |list: &[f64]| {
        let list: Vec<String> = list.iter().map(ToString::to_string).collect();
        Value::Text(list.join(", "))
    };
    match (a, b) {
        (Quantity::Volume(a), Quantity::Volume(b)) => {
            shape::share(What::Value, *a, *b, asked.files.volume)
        }
        (Quantity::Area(a), Quantity::Area(b)) => {
            shape::share(What::Value, *a, *b, asked.files.area)
        }
        (Quantity::Length(a), Quantity::Length(b))
        | (Quantity::Distance(a), Quantity::Distance(b)) => near(*a, *b, Unit::Millimeters, mm),
        (Quantity::Angle(a), Quantity::Angle(b)) => near(*a, *b, Unit::Degrees, asked.angle),
        (Quantity::Bounds(a), Quantity::Bounds(b)) | (Quantity::Point(a), Quantity::Point(b))
            if a.len() == b.len() =>
        {
            let far = |most: f64, (a, b): (&f64, &f64)| most.max((a - b).abs());
            let by = a.iter().zip(b).fold(0.0, far);
            let sides = Some([told(a), told(b)]);
            Finding::near(What::Value, sides, Apart::millimeters(by), mm)
        }
        _ => Finding::same(
            What::Value,
            Value::Text(plain(a)),
            Value::Text(plain(b)),
            Sameness::Same,
        ),
    }
}

/// A measure that has to be the same one
fn plain(q: &Quantity) -> String {
    match q {
        Quantity::Count(n) => n.to_string(),
        Quantity::Flag(is) => is.to_string(),
        Quantity::Text(t) => t.clone(),
        // kinds that do not go together show themselves whole
        other => format!("{other:?}"),
    }
}

/// The list of facts of the reference, asked of a folder
fn facts(built: &Built, folder: &Path, limits: &Limits) -> Option<Finding> {
    let own = built.facts.as_ref()?;
    Some(match measured(&own.list, folder, limits) {
        Ok(judged) => facts_held(&own.missed, &judged),
        Err(why) => Finding::settled(What::Facts, all_but(&own.missed), Value::Text(why), false),
    })
}

fn all_but(missed: &[String]) -> Value {
    Value::Text(match missed {
        [] => "all hold".to_owned(),
        all => format!("not {}", all.join("; ")),
    })
}

/// The facts of the reference have to hold here too. One that only the reference misses is no fault, and one that nobody can
/// tell is no proof
fn facts_held(own: &[String], judged: &Judged) -> Finding {
    let new = |all: &[String]| -> Vec<String> {
        all.iter().filter(|m| !own.contains(m)).cloned().collect()
    };
    let (missed, untold) = (new(&judged.missed), new(&judged.untold));
    let settled = Finding::settled(
        What::Facts,
        all_but(own),
        all_but(&judged.missed),
        missed.is_empty(),
    );
    if missed.is_empty() && !untold.is_empty() {
        let why = format!("nobody can tell {}", untold.join("; "));
        Finding {
            held: Held::Undecided(why),
            ..settled
        }
    } else {
        settled
    }
}

/// Compares with what was kept, without the files of the reference
fn kept(
    built: &Built,
    folder: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Result<Vec<Group>, Problem> {
    let there = listed(folder)?;
    let mut out = parts(built, &there, folder, asked, limits);
    let unread = |about, why: String| Group {
        about,
        findings: vec![Finding::same(
            What::Readable,
            Value::Text("read".to_owned()),
            Value::Text(why),
            Sameness::Same,
        )],
    };
    let mut files = Vec::new();
    for (name, own) in &built.files {
        let (name, path) = (name.as_str(), there.get(name.as_str()));
        let format = Format::of(Path::new(name));
        let first = Value::Text(format!("{} bytes", own.bytes));
        let finding = match path.map(|p| Checksum::of(p)) {
            Some(Ok(sum)) => {
                let second = if sum == *own {
                    "the same bytes".to_owned()
                } else {
                    format!("{} bytes, not the same", sum.bytes)
                };
                let finding = Finding::same(What::Bytes, first, Value::Text(second), asked.bytes);
                match (asked.bytes, sum == *own) {
                    (Sameness::Same, true) => Finding {
                        held: Held::Holds,
                        ..finding
                    },
                    _ => finding,
                }
            }
            Some(Err(why)) => {
                let why = Value::Text(why.to_string());
                Finding::same(What::Readable, first, why, Sameness::Same)
            }
            None => {
                let asked = matters(format, asked);
                Finding::same(What::There, first, Value::Missing, asked)
            }
        };
        files.push(finding.with_key(name));
    }
    for name in there.keys() {
        if !built.files.keys().any(|own| own.as_str() == name) {
            let there = Value::Text("there".to_owned());
            let matters = matters(Format::of(Path::new(name.as_str())), asked);
            let finding = Finding::same(What::There, Value::Missing, there, matters);
            files.push(finding.with_key(name.as_str()));
        }
    }
    for (name, told) in &built.projects {
        let Some(path) = there.get(name.as_str()) else {
            continue;
        };
        let file = name.as_str().to_owned();
        match read_project(path, limits) {
            Ok(other) => {
                let none = |_, _, _| Vec::new();
                let other = Told::of(&other);
                out.extend(project::told(name.as_str(), told, &other, asked, none));
            }
            Err(why) => out.push(unread(Subject::Project { file }, why.to_string())),
        }
    }
    for (name, model) in &built.steps {
        let Some(path) = there.get(name.as_str()) else {
            continue;
        };
        let file = name.as_str().to_owned();
        match step_file(path, limits) {
            Ok(other) => out.extend(steps::compare(name.as_str(), model, &other, asked)),
            Err(why) => out.push(unread(Subject::Step { file }, why.to_string())),
        }
    }
    out.push(Group {
        about: Subject::Files,
        findings: files,
    });
    Ok(out)
}

fn parts(
    built: &Built,
    there: &BTreeMap<String, PathBuf>,
    folder: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Vec<Group> {
    let whole = |finding| Group {
        about: Subject::Parts,
        findings: vec![finding],
    };
    let count = |n: usize| Value::Count(n as u64);
    if !has_shapes(there) {
        if built.parts.is_empty() {
            return Vec::new();
        }
        let lost = Finding::same(
            What::There,
            count(built.parts.len()),
            count(0),
            Sameness::Same,
        );
        return vec![whole(lost)];
    }
    let others = match read_parts(folder, limits) {
        Ok(parts) => parts,
        Err(why) => {
            let (first, second) = (Value::Text("read".to_owned()), why.to_string());
            let second = Value::Text(second);
            return vec![whole(Finding::same(
                What::Readable,
                first,
                second,
                Sameness::Same,
            ))];
        }
    };
    let number = Finding::same(
        What::There,
        count(built.parts.len()),
        count(others.len()),
        Sameness::Same,
    );
    let mut out = vec![whole(number)];
    for (part, pair) in paired(&built.parts, &others, |p| &p.name, |p| &p.name) {
        let about = |body: String| Subject::Body {
            part: part.clone(),
            body,
        };
        let Pair::Both(i, k) = pair else {
            out.push(Group {
                about: about(part.clone()),
                findings: vec![alone(pair, Sameness::Same)],
            });
            continue;
        };
        let (own, other) = (&built.parts[i].bodies, &others[k].bodies);
        for (body, pair) in paired(own, other, |b| &b.name, |(name, _)| name) {
            let findings = match pair {
                Pair::Both(i, k) => {
                    let (own, mesh) = (&own[i], &other[k].1);
                    let mut all =
                        shape::measured(&own.shape, &Measured::of(mesh), Point::ORIGIN, asked);
                    all.extend(surfaces(&own.places, mesh, asked));
                    all
                }
                _ => vec![alone(pair, Sameness::Same)],
            };
            out.push(Group {
                about: about(body),
                findings,
            });
        }
    }
    out
}

/// The way from the kept places to the other surface. The way back would need the whole surface of the reference
fn surfaces(places: &[[f64; 3]], mesh: &Mesh, asked: &Asked) -> [Finding; 2] {
    let places: Vec<Point> = places
        .iter()
        .map(|&[x, y, z]| Point::new(x, y, z))
        .collect();
    let far = mesh.distances(&places);
    let most = (0..far.len()).fold(0, |best, i| if far[i] > far[best] { i } else { best });
    let there = match (far.get(most), places.get(most)) {
        (Some(&by), Some(&at)) => Finding::near(
            What::SurfaceThere,
            None,
            Apart {
                at: Some(at),
                places: Some(far.len() as u64),
                ..Apart::millimeters(by)
            },
            asked.surface,
        ),
        _ => Finding::undecided(
            What::SurfaceThere,
            None,
            "the reference kept no places".to_owned(),
            asked.surface,
        ),
    };
    let back = Finding {
        held: Held::NotJudged,
        sides: None,
        ..Finding::told(What::SurfaceBack, Value::Missing, Value::Missing)
    };
    [
        there,
        back.with_key("only the files of the reference can tell"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fact_that_nobody_can_tell_is_undecided_unless_the_reference_misses_it() {
        let words = |all: &[&str]| all.iter().map(|&w| w.to_owned()).collect::<Vec<_>>();
        let held = |own: &[&str], missed: &[&str], untold: &[&str]| {
            let judged = Judged {
                told: String::new(),
                count: 3,
                missed: words(missed),
                untold: words(untold),
            };
            facts_held(&words(own), &judged).held
        };
        assert_eq!(held(&["1 a"], &["1 a"], &[]), Held::Holds);
        assert_eq!(held(&["1 a"], &[], &["1 a"]), Held::Holds);
        assert_eq!(held(&["1 a"], &["2 b"], &["3 c"]), Held::Fails);
        let why = "nobody can tell 3 c".to_owned();
        assert_eq!(held(&["1 a"], &["1 a"], &["3 c"]), Held::Undecided(why));
    }
}
