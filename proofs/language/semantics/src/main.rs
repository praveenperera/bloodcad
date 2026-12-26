//! Holds the checker of the language to its promises, with programs that run on the real thing
//!
//! `proofs/language/semantics/README.md` says what is proven and what is not

mod cases;
mod core;
mod designs;
mod faults;
mod looks;
mod names;
mod random;
mod ranges;
mod stamps;
mod stops;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};
use color_eyre::eyre::Result;

use crate::core::Model;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[derive(Parser)]
#[command(about)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

/// Which random cases to look at
#[derive(Args, Clone, Copy)]
struct Seeds {
    /// The first one
    #[arg(long, default_value_t = 1)]
    from: u64,
    /// How many of them
    #[arg(long, default_value_t = 200)]
    count: u64,
}

impl Seeds {
    fn all(self) -> std::ops::Range<u64> {
        self.from..self.from + self.count
    }
}

#[derive(Subcommand)]
enum What {
    /// Runs the models in files of cases and compares what comes of them with what each case says
    Cases {
        /// Files of cases, or folders of them
        files: Vec<PathBuf>,
        /// Runs the case of this name alone
        #[arg(long)]
        only: Option<String>,
        /// Shows what comes of each case, and compares nothing
        #[arg(long)]
        show: bool,
        /// How often to run each case. All runs have to agree
        #[arg(long, default_value_t = 1)]
        times: usize,
    },
    /// Makes designs with random requirements, and compares report, exceptions and files with what they have to be
    Designs {
        #[command(flatten)]
        seeds: Seeds,
        /// Shows the models, too
        #[arg(long)]
        show: bool,
    },
    /// Looks for answers of one report that share a name
    Names {
        /// Models, files of cases, or folders of them
        files: Vec<PathBuf>,
    },
    /// Ends the build and the checks of models after many lengths of time. Each end has to say so, without a panic
    Stops {
        /// Models, files of cases, or folders of them
        files: Vec<PathBuf>,
        /// How many different times
        #[arg(long, default_value_t = 200)]
        count: u32,
        /// Seconds that each build and each check gets for all of its runs
        #[arg(long, default_value_t = 20)]
        seconds: u64,
    },
    /// Formats models with random spaces and comments
    Looks {
        /// Models, or files of cases
        files: Vec<PathBuf>,
        #[command(flatten)]
        seeds: Seeds,
    },
    /// Gives inputs values at the ends of random ranges and beside them
    Ranges {
        #[command(flatten)]
        seeds: Seeds,
    },
    /// Checks all proofs in Lean and what they rest on
    Prove,
    /// Writes programs with Lean, and runs them on the real checker and the real machine
    Agree {
        #[command(flatten)]
        seeds: Seeds,
        /// The steps that each program has, or else a random number that many do not get by with
        #[arg(long)]
        steps: Option<u64>,
        /// Programs about the marks of failures in the place of the ones about the core
        #[arg(long, conflicts_with = "steps")]
        marks: bool,
        /// Only prints the programs
        #[arg(long)]
        print: bool,
    },
    /// Tells which functions have changed since somebody compared them with their model
    Stamps {
        /// Takes all of them as compared
        #[arg(long)]
        write: bool,
    },
    /// Plants mistakes that have to be found
    Faults {
        #[command(subcommand)]
        place: Place,
    },
}

#[derive(Subcommand)]
enum Place {
    /// In the proofs
    Proofs,
    /// Builds a copy of the code with all of its mistakes, which takes 7 GB
    Build,
    /// In the code, after `build`
    Code,
}

fn main() -> Result<ExitCode> {
    color_eyre::install()?;
    let bad = match Arguments::parse().what {
        What::Cases {
            files,
            only,
            show,
            times,
        } => cases::run_files(&files, only.as_deref(), show, times)?,
        What::Designs { seeds, show } => designs::run(seeds.all(), show)?,
        What::Names { files } => names::run(&files)?,
        What::Stops {
            files,
            count,
            seconds,
        } => stops::run(&files, count, Duration::from_secs(seconds))?,
        What::Looks { files, seeds } => looks::run(&files, seeds.all())?,
        What::Ranges { seeds } => ranges::run(seeds.all())?,
        What::Prove => core::prove()?,
        What::Agree {
            seeds,
            steps,
            marks,
            print,
        } => {
            let model = if marks {
                Model::Marks
            } else {
                Model::Core { steps }
            };
            if print {
                print!("{}", core::programs(seeds, model)?);
                0
            } else {
                core::agree(seeds, model)?
            }
        }
        What::Stamps { write } => stamps::run(write)?,
        What::Faults { place } => match place {
            Place::Proofs => faults::proofs()?,
            Place::Build => faults::build()?,
            Place::Code => faults::code()?,
        },
    };
    if bad == 0 {
        return Ok(ExitCode::SUCCESS);
    }
    println!("{bad} do not hold");
    Ok(ExitCode::FAILURE)
}
