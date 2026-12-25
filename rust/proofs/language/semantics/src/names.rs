//! The names of the answers in a report. An exception goes by them, so no two answers may share one

use std::collections::BTreeMap;
use std::path::PathBuf;

use bloodcad::{Exceptions, Report};
use bloodcad_lang::source::Source;
use color_eyre::eyre::{Result, bail};

use crate::cases::{outcome, read_all};

/// The names that more than one answer has, with how many have each
fn shared(report: &Report) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for answer in &report.answers {
        *counts.entry(answer.id()).or_default() += 1;
    }
    counts.into_iter().filter(|&(_, count)| count > 1).collect()
}

/// Looks at the report of each model. Returns how many of them have a shared name
pub fn run(files: &[PathBuf]) -> Result<usize> {
    let mut bad = 0;
    let mut reports = 0;
    for case in read_all(files)? {
        let source = Source::new(case.name.clone(), case.text);
        let Some(design) = outcome(&source, &case.sizes, case.limits).design else {
            continue;
        };
        reports += 1;
        let shared = match design.verify(&Exceptions::none()) {
            Ok(verified) => shared(verified.report()),
            Err(refused) => shared(&refused.report),
        };
        bad += usize::from(!shared.is_empty());
        for (name, count) in shared {
            println!("{}: {count} answers are called {name}", case.name);
        }
    }
    if reports == 0 {
        bail!("no model in these files makes a design");
    }
    println!("{reports} reports, {bad} with a shared name");
    Ok(bad)
}
