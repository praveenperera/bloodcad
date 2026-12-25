//! The cases of verify/cases, which build one thing with one operation, measure it, or are refused

use std::fs::{create_dir_all, read, read_dir};
use std::path::Path;

use serde::Deserialize;

use super::{Made, MakeError, Maker, Planned, Result, parsed, tell, tell_values};
use crate::frozen::{Checksum, FrozenError, Named, Quantity, Said};

/// An enum value as the reference writes it, which gives its content the name `0`
#[derive(Deserialize)]
struct Of<T> {
    #[serde(rename = "0")]
    it: T,
}

#[derive(Deserialize)]
enum Measured {
    Volume(Of<f64>),
    Area(Of<f64>),
    Length(Of<f64>),
    Distance(Of<f64>),
    Angle(Of<f64>),
    Bounds(Of<Vec<f64>>),
    Point(Of<Vec<f64>>),
    Count(Of<i64>),
    Flag(Of<bool>),
    Text(Of<String>),
}

#[derive(Deserialize)]
struct Value {
    name: String,
    is: Measured,
}

/// What the kernel of the reference says about its own solid. It is not kept, as the judge measures the files
#[derive(Deserialize)]
struct Part {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
enum Outcome {
    Built {
        values: Vec<Value>,
        #[expect(dead_code, reason = "the judge measures the files instead")]
        parts: Vec<Part>,
        files: Vec<String>,
    },
    Refused(Of<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    name: String,
    outcome: Outcome,
}

pub(super) fn make(maker: &Maker, folder: &Path) -> Result<Made> {
    let foreign = maker.files.join("foreign");
    create_dir_all(&foreign).map_err(FrozenError::io(&foreign))?;
    let verify = maker.blood.join("verify");
    let words = |p: &Path| p.to_string_lossy().into_owned();
    maker.run("node", &["foreign.ts".to_owned(), words(&foreign)], &verify)?;
    let mut inputs = std::collections::BTreeMap::new();
    for entry in read_dir(&foreign).map_err(FrozenError::io(&foreign))? {
        let path = entry.map_err(FrozenError::io(&foreign))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let sum = Checksum::of(&path).map_err(FrozenError::io(&path))?;
        inputs.insert(format!("foreign/{name}"), sum);
    }
    let program = maker.built("cases")?;
    maker.run(&program, &[words(folder), words(&foreign)], &maker.blood)?;
    let mut cases = Vec::new();
    for entry in read_dir(folder).map_err(FrozenError::io(folder))? {
        let home = entry.map_err(FrozenError::io(folder))?.path();
        let area = home
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let list = home.join("cases.json");
        let text = read(&list).map_err(FrozenError::io(&list))?;
        for r in parsed::<Vec<Record>>(&words(&list), &text)? {
            let id = format!("{area}/{}", r.name);
            let own = home.join(&r.name);
            match r.outcome {
                Outcome::Refused(why) => tell(&own, &Said::Refused(why.it))?,
                Outcome::Built { values, files, .. } => {
                    if let Some(lost) = files.iter().find(|f| !own.join(f).is_file()) {
                        return Err(MakeError::Strange(id, format!("it has no {lost}")));
                    }
                    tell_values(&own, values.into_iter().map(named).collect())?;
                }
            }
            cases.push(Planned::new(id, "build/cases FOLDER FOREIGN".to_owned())?);
        }
    }
    Ok(Made {
        cases,
        inputs,
        has_node: true,
    })
}

fn named(v: Value) -> Named {
    Named {
        name: v.name,
        is: match v.is {
            Measured::Volume(x) => Quantity::Volume(x.it),
            Measured::Area(x) => Quantity::Area(x.it),
            Measured::Length(x) => Quantity::Length(x.it),
            Measured::Distance(x) => Quantity::Distance(x.it),
            Measured::Angle(x) => Quantity::Angle(x.it),
            Measured::Bounds(x) => Quantity::Bounds(x.it),
            Measured::Point(x) => Quantity::Point(x.it),
            Measured::Count(x) => Quantity::Count(x.it),
            Measured::Flag(x) => Quantity::Flag(x.it),
            Measured::Text(x) => Quantity::Text(x.it),
        },
    }
}
