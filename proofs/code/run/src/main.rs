//! Runs the proofs about the code, and plants faults that they have to find
//!
//! `proofs/code/README.md` says what is proven and what is not

mod copy;
mod faults;
mod kani;
mod stamps;
mod tools;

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
    /// Proves with Kani what holds for the code itself, one crate after the other
    Kani {
        /// Only proofs with one of these in their names
        names: Vec<String>,
    },
    /// Proves with Verus what holds for the models
    Verus {
        /// Only these models
        names: Vec<String>,
    },
    /// Plants faults in a copy of the code, one at a time, and tells whether each is found
    Faults {
        /// What looks for them
        looker: faults::Looker,
        /// Only faults with one of these in their names
        names: Vec<String>,
    },
    /// Tells which functions have changed since somebody last compared them with their models
    Stamps {
        /// Records them as they are now, after such a look
        #[arg(long)]
        write: bool,
    },
}

/// The folder of the whole workspace
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("this package lies three folders deep")
        .into()
}

/// Whether nothing is asked for by name, or this one is
fn is_wanted(name: &str, names: &[String]) -> bool {
    names.is_empty() || names.iter().any(|n| name.contains(n.as_str()))
}

fn main() -> Result<()> {
    color_eyre::install()?;
    let root = root();
    let bad = match Arguments::parse().what {
        What::Kani { names } => kani::run(&root, &names)?,
        What::Verus { names } => tools::prove_models(&root, &names)?,
        What::Faults { looker, names } => faults::run(&root, looker, &names)?,
        What::Stamps { write } => stamps::run(&root, write)?,
    };
    if bad > 0 {
        bail!("{bad} did not come out as they should");
    }
    Ok(())
}
