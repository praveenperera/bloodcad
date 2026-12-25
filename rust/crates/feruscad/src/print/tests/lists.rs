//! Lists of steps for WarpSpec, which compares them with the models in `proofs/models`

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// How many folders are in one list, so that no list takes long to compare
const IN_LIST: usize = 100;

/// The model counts the folders up to this number, and starts again
const ROUNDS: usize = 20;

thread_local! {
    /// How many folders this test has added to its lists, by the kind of list
    static KEPT: RefCell<BTreeMap<&'static str, usize>> = const { RefCell::new(BTreeMap::new()) };
}

/// The folder for the lists, if somebody asked for them
pub(super) fn wanted() -> Option<PathBuf> {
    std::env::var_os("FERUSCAD_STEP_LOGS").map(PathBuf::from)
}

/// Adds what happened in one folder to a list of this test, if somebody asked for it
pub(super) fn keep(kind: &'static str, mut lines: Vec<Value>) {
    let Some(folder) = wanted() else {
        return;
    };
    let round = KEPT.with_borrow_mut(|kept| {
        let count = kept.entry(kind).or_default();
        *count += 1;
        *count - 1
    });
    let test = std::thread::current();
    let test = test
        .name()
        .and_then(|name| name.rsplit(':').next())
        .unwrap();
    let path = Path::new(&folder).join(format!("{kind}-{test}-{}.jsonl", round / IN_LIST));
    let round = round % IN_LIST;
    lines[0]["state"]["round"] = (round % ROUNDS).into();
    if round > 0 {
        lines[0]["action"] = "Again".into();
    }
    let mut file = fs::OpenOptions::new();
    let file = if round > 0 {
        file.append(true)
    } else {
        file.write(true).create(true).truncate(true)
    };
    let mut file = file.open(path).unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}
