//! The models that make a kit of files, with their sizes at both ends of each range and beyond

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::{Made, MakeError, Maker, Planned, Result, each, parsed, tell};
use crate::frozen::{Checked, Said};

const MODELS: [&str; 12] = [
    "bassinet",
    "batterybox",
    "calibration",
    "cardbox",
    "channel",
    "crank",
    "duct",
    "handle",
    "nameplate",
    "sensorbox",
    "starter",
    "vase",
];

#[derive(Deserialize)]
struct Sizes {
    dimensions: Vec<Size>,
}

#[derive(Deserialize)]
struct Size {
    name: String,
    unit: String,
    default: serde_json::Value,
    min: Option<f64>,
    max: Option<f64>,
    options: Vec<String>,
}

#[derive(Deserialize)]
struct Report {
    result: String,
    #[serde(default)]
    problems: Option<Vec<Problem>>,
    #[serde(default)]
    variants: Option<Vec<Variant>>,
}

#[derive(Deserialize)]
struct Problem {
    kind: String,
    subject: String,
    reason: String,
}

#[derive(Deserialize)]
struct Variant {
    checks: Vec<Check>,
}

#[derive(Deserialize)]
struct Check {
    check: String,
    outcome: String,
    parts: Vec<String>,
    measured: Option<f64>,
    unit: Option<String>,
}

pub(super) fn make(maker: &Maker, folder: &Path) -> Result<Made> {
    let mut left = Vec::new();
    for model in MODELS {
        let program = maker.built(model)?;
        let list = maker.run(
            &program,
            &["list", "--json"].map(String::from),
            &maker.blood,
        )?;
        let sizes: Sizes = parsed(&format!("the sizes of {model}"), &list.stdout)?;
        left.push((model, program.clone(), None));
        for size in &sizes.dimensions {
            for value in size.values(model)? {
                left.push((
                    model,
                    program.clone(),
                    Some(format!("{}={value}", size.name)),
                ));
            }
        }
    }
    let cases = each(&left, |(model, program, size)| {
        let id = format!("{model}/{}", size.as_deref().unwrap_or("usual"));
        export(maker, folder, id, model, program, size.as_deref())
    })?;
    Ok(Made {
        cases,
        inputs: BTreeMap::new(),
        has_node: false,
    })
}

impl Size {
    /// Other values than the usual one: both ends, one beyond them, and every other choice
    fn values(&self, model: &str) -> Result<Vec<String>> {
        let strange =
            |why: &str| MakeError::Strange(format!("{model} {}", self.name), why.to_owned());
        let usual = match &self.default {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.as_f64().map_or(String::new(), |x| x.to_string()),
            serde_json::Value::Bool(is) => if *is { "on" } else { "off" }.to_owned(),
            _ => return Err(strange("its usual value is none")),
        };
        let mut out: Vec<String> = match (self.unit.as_str(), self.min, self.max) {
            ("text", Some(min), Some(max)) => {
                // the letters of the usual text go on, so that the text has round and straight ones
                let text = |n: f64| usual.chars().cycle().take(n as usize).collect();
                vec![text(min), text(max), text(max + 1.0)]
            }
            ("switch", ..) => vec!["on".to_owned(), "off".to_owned(), "maybe".to_owned()],
            (_, Some(min), Some(max)) => [min, max, max + 1.0].map(|x| x.to_string()).to_vec(),
            _ if !self.options.is_empty() => {
                let none = std::iter::once("none".to_owned());
                self.options.iter().cloned().chain(none).collect()
            }
            _ => return Err(strange("it has neither a range nor choices")),
        };
        out.retain(|v| *v != usual);
        Ok(out)
    }
}

fn export(
    maker: &Maker,
    folder: &Path,
    id: String,
    model: &str,
    program: &str,
    size: Option<&str>,
) -> Result<Planned> {
    let own = folder.join(&id);
    let words = own.to_string_lossy().into_owned();
    let mut arguments: Vec<String> = ["export", "--json", "--out", &words]
        .map(String::from)
        .to_vec();
    arguments.extend(size.map(str::to_owned));
    let out = maker.tried(program, &arguments, &maker.blood)?;
    let report: Report = parsed(&id, &out.stdout)?;
    let made_by = format!("build/{model} export --out FOLDER {}", size.unwrap_or(""));
    let planned = Planned::new(id.clone(), made_by.trim_end().to_owned())?;
    match (out.status.success(), report.result.as_str()) {
        (true, "passed") => {}
        (false, "refused" | "failed") => {
            let problems = report.problems.unwrap_or_default();
            if problems.is_empty() {
                return Err(MakeError::Strange(
                    id,
                    "it is refused without a reason".to_owned(),
                ));
            }
            let told = |p: &Problem| format!("{} {}: {}", p.kind, p.subject, p.reason);
            let why: Vec<String> = problems.iter().map(told).collect();
            tell(&own, &Said::Refused(why.join("; ")))?;
            return Ok(planned);
        }
        (_, result) => return Err(MakeError::Strange(id, format!("{}, {result}", out.status))),
    }
    let checks: Vec<Check> = report
        .variants
        .unwrap_or_default()
        .into_iter()
        .flat_map(|v| v.checks)
        .collect();
    let has_passed = |c: &&Check| c.outcome == "passed";
    let told = |c: &Check| {
        let size = match (c.measured, &c.unit) {
            (Some(x), Some(unit)) => format!(", {x} {unit}"),
            _ => String::new(),
        };
        format!("{} {} {}{size}", c.outcome, c.check, c.parts.join(" and "))
    };
    Ok(Planned {
        checked: Some(Checked {
            by: "the export itself".to_owned(),
            holds: checks.iter().filter(has_passed).count(),
            fails: checks.iter().filter(|c| !has_passed(c)).map(told).collect(),
        }),
        ..planned
    })
}
