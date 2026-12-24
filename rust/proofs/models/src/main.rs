//! Checks the models of BloodCAD with WarpSpec, and compares them with real runs
//!
//! See the README beside it. It needs `warpspec` 0.4.0 in the path, and no part of BloodCAD needs it

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use color_eyre::eyre::{Result, eyre};

mod faults;
mod logs;
mod models;
mod pool;
mod warpspec;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Checks the models of `BloodCAD`, and compares them with real runs
#[derive(Parser)]
struct Args {
    #[command(subcommand)]
    work: Work,
    /// How many of them run at once. Each takes two threads and up to 2 GB
    #[arg(long, global = true, default_value_t = 1)]
    jobs: usize,
    /// Only those whose name has all of these words
    #[arg(long, global = true, value_delimiter = ',')]
    only: Vec<String>,
}

#[derive(Subcommand)]
enum Work {
    /// Checks each configuration, also those where WarpSpec has to find something
    Check,
    /// Runs the tests that write down each step of the real code, and compares the steps with the models
    Logs,
    /// Puts mistakes into a copy of the real code, and expects that the comparison finds each
    Faults,
}

fn main() -> Result<ExitCode> {
    color_eyre::install()?;
    let args = Args::parse();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let only = Only(args.only);
    // another run would clear the lists that this one reads
    fs::create_dir_all(here.join("target"))?;
    let lock = fs::File::create(here.join("target/in-use"))?;
    lock.try_lock()
        .map_err(|e| eyre!("another run works in this folder: {e}"))?;
    let is_good = match args.work {
        Work::Check => models::check(here, &only, args.jobs)?,
        Work::Logs => logs::compare_all(here, &only, args.jobs)?,
        Work::Faults => faults::find_all(here, &only, args.jobs)?,
    };
    Ok(if is_good {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// The words of `--only`
struct Only(Vec<String>);

impl Only {
    fn has(&self, name: &str) -> bool {
        self.0.iter().all(|word| name.contains(word))
    }
}

/// Where the tool puts what it makes
fn made(here: &Path, name: &str) -> Result<PathBuf> {
    let folder = here.join("target").join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::create_dir_all(&folder)?;
    Ok(folder)
}
