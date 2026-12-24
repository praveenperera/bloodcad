//! The answers to the public everyday requests with which the reference tests its own checker, right ones and wrong ones
//!
//! They are made with another geometry kernel. They are here as parts whose verdict is known, to try a checker or a
//! language model on, and not as results of the reference engine

use std::collections::BTreeMap;
use std::fs::{copy, create_dir_all, read_dir, read_to_string, remove_dir_all};
use std::path::Path;

use serde::Deserialize;

use super::{Made, MakeError, Maker, Planned, Result, each, parsed};
use crate::frozen::{Checked, Checksum, FrozenError};

/// What the checker says about an answer
#[derive(Deserialize)]
struct Report {
    facts: Vec<Fact>,
}

#[derive(Deserialize)]
struct Fact {
    id: String,
    ok: bool,
}

/// An answer, by the line that the test prints about it
struct Answer {
    request: String,
    /// The name of its folder
    folder: String,
    /// What is wrong with it or special about it
    what: Option<String>,
}

pub(super) fn make(maker: &Maker, folder: &Path) -> Result<Made> {
    let made = maker.blood.join("out/everyday");
    if made.exists() {
        return Err(MakeError::NotEmpty(made));
    }
    // the requests themselves, so that a changed one shows
    let asked = maker.files.join("requests");
    if asked.exists() {
        return Err(MakeError::NotEmpty(asked));
    }
    let words = asked.to_string_lossy().into_owned();
    let write = ["verify/everyday/requests.ts".to_owned(), words];
    maker.run("node", &write, &maker.blood)?;
    let mut inputs = BTreeMap::new();
    for entry in read_dir(&asked).map_err(FrozenError::io(&asked))? {
        let path = entry.map_err(FrozenError::io(&asked))?.path();
        let id = path.file_name().unwrap_or_default().to_string_lossy();
        let request = path.join("request.txt");
        let sum = Checksum::of(&request).map_err(FrozenError::io(&request))?;
        inputs.insert(format!("requests/{id}/request.txt"), sum);
    }
    // it ends well only when every answer is judged rightly
    let test = maker.run(
        "node",
        &["verify/everyday/test.ts".to_owned()],
        &maker.blood,
    )?;
    let said = String::from_utf8_lossy(&test.stdout).into_owned();
    let answers: Vec<Answer> = said.lines().filter_map(Answer::from_line).collect();
    let requests: std::collections::BTreeSet<&str> =
        answers.iter().map(|a| a.request.as_str()).collect();
    if requests.len() != inputs.len() {
        let why = format!(
            "{} of {} requests have answers",
            requests.len(),
            inputs.len()
        );
        return Err(MakeError::Strange(
            "the test of the everyday requests".to_owned(),
            why,
        ));
    }
    let cases = each(&answers, |a| {
        let from = made.join(&a.folder);
        let words = from.to_string_lossy().into_owned();
        let check = [
            "verify/everyday/check.ts",
            &a.request,
            &words,
            "--no-slice",
            "--json",
        ];
        // the status only says whether all facts hold, and wrong answers are here to fail some
        let out = maker.tried("node", &check.map(String::from), &maker.blood)?;
        let report: Report = parsed(&a.folder, &out.stdout)?;
        copied(&from, &folder.join(&a.folder))?;
        let wrong = report.facts.iter().filter(|f| !f.ok);
        let made_by = format!("node verify/everyday/test.ts {}", a.request);
        Ok(Planned {
            about: Some(match &a.what {
                None => format!("a good answer to {}", a.request),
                Some(what) => format!("an answer to {}: {what}", a.request),
            }),
            checked: Some(Checked {
                by: format!("verify/everyday/check.ts {} --no-slice", a.request),
                holds: report.facts.iter().filter(|f| f.ok).count(),
                fails: wrong.map(|f| f.id.clone()).collect(),
            }),
            ..Planned::new(a.folder.clone(), made_by)?
        })
    })?;
    // the next run has to make them again
    remove_dir_all(&made).map_err(FrozenError::io(&made))?;
    Ok(Made {
        cases,
        inputs,
        has_node: true,
    })
}

impl Answer {
    /// Reads `ok   battery-box, tight (2.1 s): what is wrong with it`
    fn from_line(line: &str) -> Option<Self> {
        let line = line.strip_prefix("ok ")?.trim_start();
        let (name, rest) = line.split_once(" (")?;
        let what = rest.split_once("): ").map(|(_, what)| what.to_owned());
        let (request, folder) = match name.split_once(", ") {
            Some((request, version)) => (request, format!("{request}-{version}")),
            None => (name, name.to_owned()),
        };
        Some(Self {
            request: request.to_owned(),
            folder,
            what,
        })
    }
}

/// Copies the files of a folder that has no folders in it
fn copied(from: &Path, to: &Path) -> Result<()> {
    create_dir_all(to).map_err(FrozenError::io(to))?;
    for entry in read_dir(from).map_err(FrozenError::io(from))? {
        let path = entry.map_err(FrozenError::io(from))?.path();
        let name = path.file_name().unwrap_or_default();
        copy(&path, to.join(name)).map_err(FrozenError::io(&path))?;
    }
    if read_to_string(to.join("places.txt")).is_err() {
        let why = "it says not where its pieces go".to_owned();
        return Err(MakeError::Strange(to.to_string_lossy().into_owned(), why));
    }
    Ok(())
}
