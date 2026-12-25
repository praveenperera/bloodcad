//! WarpSpec as a command, with its answers as types

use std::path::Path;
use std::process::Command;

use color_eyre::eyre::{Result, WrapErr, bail, eyre};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The version that all of this was checked with
const VERSION: &str = "0.4.0";

/// What `warpspec check` found
pub(crate) enum Found {
    /// Every state within the bounds was looked at, and all properties hold
    Holds(Size),
    /// A property that does not hold
    Broken { property: String, size: Size },
}

/// How much was looked at
#[derive(Clone, Copy, Deserialize)]
pub(crate) struct Size {
    #[serde(rename = "distinct")]
    pub(crate) states: u64,
    pub(crate) depth: u64,
}

/// What `warpspec conform` found
pub(crate) enum Compared {
    /// So many lines, each of which the model can do
    Same(usize),
    /// The first line that the model cannot do, with its action
    Other(String),
}

#[derive(Deserialize)]
struct RawCheck {
    version: String,
    exit_code: i32,
    stats: Option<Size>,
    compiled_bfs: Option<Size>,
    stopped_bfs: Option<Size>,
    violation: Option<RawViolation>,
    error: Option<RawError>,
}

#[derive(Deserialize)]
struct RawViolation {
    property: Option<String>,
}

#[derive(Deserialize)]
struct RawError {
    message: String,
}

#[derive(Deserialize)]
struct RawConform {
    version: String,
    verdict: String,
    exit_code: i32,
    observations: Option<usize>,
    mismatch: Option<RawMismatch>,
    violation: Option<serde_json::Value>,
    error: Option<RawError>,
}

#[derive(Deserialize)]
struct RawMismatch {
    line: usize,
    expected: Option<RawExpected>,
}

#[derive(Deserialize)]
struct RawExpected {
    action: Option<String>,
}

fn answer<T: DeserializeOwned>(command: &mut Command) -> Result<T> {
    let made = command.output().wrap_err("warpspec does not run")?;
    serde_json::from_slice(&made.stdout).map_err(|e| {
        let said = String::from_utf8_lossy(&made.stderr);
        eyre!("warpspec gave no answer that can be read ({e}): {said}")
    })
}

fn check_version(version: &str) -> Result<()> {
    if version != VERSION {
        bail!("this is warpspec {version}, and the models are for {VERSION}");
    }
    Ok(())
}

/// Looks at every state within the bounds of a configuration
pub(crate) fn check(spec: &Path, cfg: &Path) -> Result<Found> {
    let mut command = Command::new("warpspec");
    command.arg("check").args([spec, cfg]).args([
        "--cpu",
        "--threads",
        "2",
        "--auto-ram",
        "2G",
        "--quiet",
        "--json",
    ]);
    let raw: RawCheck = answer(&mut command)?;
    check_version(&raw.version)?;
    let size = raw.stats.or(raw.compiled_bfs).or(raw.stopped_bfs);
    let size = size.unwrap_or(Size {
        states: 0,
        depth: 0,
    });
    match (raw.exit_code, raw.violation, raw.error) {
        (0, None, None) => Ok(Found::Holds(size)),
        (
            _,
            Some(RawViolation {
                property: Some(property),
            }),
            None,
        ) => Ok(Found::Broken { property, size }),
        (code, _, error) => {
            let reason = error.map_or_else(|| "no reason".into(), |e| e.message);
            bail!(
                "warpspec stopped with {code} at {}: {reason}",
                cfg.display()
            )
        }
    }
}

/// Looks for the steps of a real run in a model. It never takes a GPU, and knows no option for one
pub(crate) fn conform(spec: &Path, cfg: &Path, log: &Path, hidden: usize) -> Result<Compared> {
    let mut command = Command::new("warpspec");
    command.arg("conform").args([spec, cfg, log]);
    command.args(["--hidden", &hidden.to_string(), "--json"]);
    let raw: RawConform = answer(&mut command)?;
    check_version(&raw.version)?;
    match (raw.exit_code, raw.mismatch, raw.violation, raw.error) {
        (0, None, None, None) if raw.verdict == "conforms" => {
            Ok(Compared::Same(raw.observations.unwrap_or(0)))
        }
        (_, Some(at), _, None) => {
            let action = at.expected.and_then(|e| e.action);
            let action = action.unwrap_or_else(|| "a step without a name".into());
            Ok(Compared::Other(format!("line {}, {action}", at.line)))
        }
        (_, None, Some(broken), None) => Ok(Compared::Other(format!("it breaks {broken}"))),
        (code, _, _, error) => {
            let reason = error.map_or(raw.verdict, |e| e.message);
            bail!(
                "warpspec stopped with {code} at {}: {reason}",
                log.display()
            )
        }
    }
}
