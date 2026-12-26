//! The parts of docs/ladder.md, scored by the open test of the reference, which knows no geometry engine

use std::collections::BTreeMap;
use std::fs::read_to_string;
use std::path::Path;

use serde::Deserialize;

use super::{Made, MakeError, Maker, Planned, Result, parsed};
use crate::frozen::{Checked, FrozenError};

#[derive(Deserialize)]
struct Score {
    results: Vec<Scored>,
}

#[derive(Deserialize)]
struct Scored {
    part: String,
    level: u32,
    facts: usize,
    is: String,
    held: usize,
}

pub(super) fn make(maker: &Maker, folder: &Path) -> Result<Made> {
    let program = maker.built("ladder")?;
    let words = folder.to_string_lossy().into_owned();
    maker.run(&program, std::slice::from_ref(&words), &maker.blood)?;
    // it ends well only when every part is right
    let test = ["verify/ladder/score.ts", &words, "--json"].map(String::from);
    let score = maker.run("node", &test, &maker.blood)?;
    let score: Score = parsed("the score of the ladder", &score.stdout)?;
    let mut cases = Vec::new();
    for s in score.results {
        if s.is != "right" || s.held != s.facts {
            return Err(MakeError::Strange(s.part, format!("it is {}", s.is)));
        }
        let list = maker
            .blood
            .join(format!("verify/ladder/lines/{}.txt", s.part));
        let facts = match list.is_file() {
            true => Some(read_to_string(&list).map_err(FrozenError::io(&list))?),
            false => None,
        };
        cases.push(Planned {
            about: Some(format!("level {}", s.level)),
            facts,
            checked: Some(Checked {
                by: "verify/ladder/score.ts".to_owned(),
                holds: s.held,
                fails: Vec::new(),
            }),
            ..Planned::new(s.part.clone(), format!("build/ladder FOLDER {}", s.part))?
        });
    }
    Ok(Made {
        cases,
        inputs: BTreeMap::new(),
        has_node: true,
    })
}
