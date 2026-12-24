//! The configurations of the models, whose names say what has to come out

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use color_eyre::eyre::{Result, WrapErr, bail, eyre};

use crate::warpspec::{Found, check as run};
use crate::{Only, pool};

/// The folders of the models, each with the module that is checked
const MODELS: [(&str, &str); 7] = [
    ("budget", "Budget.tla"),
    ("save", "Save.tla"),
    ("look", "Look.tla"),
    ("replace", "Replace.tla"),
    ("order", "Order.tla"),
    ("there", "There.tla"),
    ("folder", "Folder.tla"),
];

/// What has to come out of a configuration
enum Expected {
    Holds,
    /// WarpSpec has to break this property: a mistake that was put in, a limit that is known, a
    /// counterexample in the code as it is, or a situation that has to be possible
    Breaks(String),
}

struct Config {
    name: String,
    spec: PathBuf,
    cfg: PathBuf,
    expected: Expected,
}

impl Config {
    fn read(name: &str, spec: &str, cfg: PathBuf) -> Result<Option<Self>> {
        let stem = cfg.file_stem().and_then(|s| s.to_str());
        let stem = stem.ok_or_else(|| eyre!("{} has no name", cfg.display()))?;
        let expected = match stem.split('_').next() {
            // these are for the steps of real runs
            Some("conform") => return Ok(None),
            Some("holds") => Expected::Holds,
            Some("fault" | "found" | "limit" | "reach") => {
                let text = fs::read_to_string(&cfg)?;
                let last = text.split_whitespace().last();
                Expected::Breaks(last.unwrap_or_default().into())
            }
            _ => bail!("the name of {} does not say what comes out", cfg.display()),
        };
        Ok(Some(Self {
            name: format!("{name}/{stem}"),
            spec: cfg.with_file_name(spec),
            cfg,
            expected,
        }))
    }
}

/// Checks every configuration, and says whether each came out as its name says
pub(crate) fn check(here: &Path, only: &Only, jobs: usize) -> Result<bool> {
    let mut all = Vec::new();
    for (name, spec) in MODELS {
        let folder = here.join(name);
        let there = fs::read_dir(&folder).wrap_err_with(|| folder.display().to_string())?;
        for file in there {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "cfg") {
                all.extend(Config::read(name, spec, path)?);
            }
        }
    }
    all.retain(|config| only.has(&config.name));
    all.sort_by(|a, b| a.name.cmp(&b.name));
    let count = all.len();
    let mut good = 0;
    // one that gives no answer is wrong, and the others still run
    let work = |config: Config| {
        let name = config.name.clone();
        look(config).unwrap_or_else(|e| (false, format!("WRONG {name} gives no answer: {e}")))
    };
    pool::each(all, jobs, work, |(is_good, line)| {
        good += usize::from(is_good);
        println!("{line}");
    });
    println!("{good} of {count} came out as they should");
    Ok(good == count && count > 0)
}

fn look(config: Config) -> Result<(bool, String)> {
    let start = Instant::now();
    let found = run(&config.spec, &config.cfg)?;
    let (is_good, size, words) = match (&config.expected, found) {
        (Expected::Holds, Found::Holds(size)) => (true, size, "holds".into()),
        (Expected::Holds, Found::Broken { property, size }) => {
            (false, size, format!("breaks {property}, and has to hold"))
        }
        (Expected::Breaks(_), Found::Holds(size)) => {
            (false, size, "holds, and has to break".into())
        }
        (Expected::Breaks(wanted), Found::Broken { property, size }) => {
            let is_good = *wanted == property;
            let other = if is_good {
                String::new()
            } else {
                format!(", not {wanted}")
            };
            (is_good, size, format!("breaks {property}{other}"))
        }
    };
    let mark = if is_good { "ok   " } else { "WRONG" };
    let line = format!(
        "{mark} {:<34} {words}, {} states, depth {}, {:.0} s",
        config.name,
        size.states,
        size.depth,
        start.elapsed().as_secs_f64()
    );
    Ok((is_good, line))
}
