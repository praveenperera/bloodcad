//! Runs the proofs about clear parts and free movements, and plants mistakes that they have to find
//!
//! `proofs/geometry/clearance/README.md` says what is proven and what is not

mod faults;
mod stamps;
mod verus;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use color_eyre::eyre::{Result, bail};

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(about)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Proves what holds for the models
    Prove {
        /// Only models with one of these in their names
        names: Vec<String>,
    },
    /// Plants mistakes in copies of the models, one at a time, and tells whether each is found
    Faults {
        /// Only mistakes and models with one of these in their names
        names: Vec<String>,
    },
    /// Tells which functions have changed since somebody last compared them with their models
    Stamps {
        /// Records them as they are now, after such a look
        #[arg(long)]
        write: bool,
    },
}

/// The folder of these proofs
fn home() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("this package lies in the folder of the proofs")
        .into()
}

/// Whether nothing is asked for by name, or this one is
fn is_wanted(name: &str, names: &[String]) -> bool {
    names.is_empty() || names.iter().any(|n| name.contains(n.as_str()))
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let home = home();
    let bad = match Arguments::parse().what {
        What::Prove { names } => verus::prove(&home.join("verus"), &names)?,
        What::Faults { names } => faults::run(&home.join("verus"), &names)?,
        What::Stamps { write } => stamps::run(&home, write)?,
    };
    if bad > 0 {
        bail!("{bad} did not come out as they should");
    }
    Ok(())
}
