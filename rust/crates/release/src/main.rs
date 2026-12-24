//! The program that `release/pack.sh` calls. No user needs it

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use bloodcad_release::{
    Fault, Packages, Release, VERSION, check_licences, check_version, write_papers,
};
use clap::{Parser, Subcommand};

/// The papers of a release. Runs in the folder of the workspace
#[derive(Parser)]
#[command(name = env!("CARGO_PKG_NAME"), version)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Look at the licence of every dependency, on any system
    Licences,
    /// Print the version, if the text of the release and the tag have the same one
    Version {
        /// The tag, such as v0.1.0. An empty one is none
        #[arg(long, default_value = "")]
        tag: String,
    },
    /// Write the licences, the notices and the short README that go along with the programs
    Papers {
        /// The system that the programs are for, such as x86_64-unknown-linux-musl
        #[arg(long)]
        target: String,
        /// A package that has a program
        #[arg(long = "package", required = true, value_name = "NAME")]
        packages: Vec<String>,
        /// What the short README says in place of {NAME}
        #[arg(long = "value", value_name = "NAME=VALUE", value_parser = value)]
        values: Vec<(String, String)>,
        /// The folder for them
        folder: PathBuf,
    },
}

fn value(text: &str) -> Result<(String, String), String> {
    let (name, value) = text
        .split_once('=')
        .ok_or("a value is written NAME=VALUE")?;
    Ok((name.to_owned(), value.to_owned()))
}

fn main() -> ExitCode {
    match run(Arguments::parse().what) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(fault) => {
            eprintln!("{}: {fault}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

fn run(what: What) -> Result<String, Fault> {
    let here = Path::new(".");
    match what {
        What::Licences => {
            let count = check_licences(&Packages::of(here, None)?)?;
            Ok(format!(
                "{count} dependencies, each with an allowed licence"
            ))
        }
        What::Version { tag } => {
            let tag = (!tag.is_empty()).then_some(tag.as_str());
            check_version(VERSION, tag, Path::new("release/notes.md"))?;
            Ok(VERSION.to_owned())
        }
        What::Papers {
            target,
            packages,
            values,
            folder,
        } => {
            // those that only build or test are looked at for every system, and the texts are for this one
            check_licences(&Packages::of(here, None)?)?;
            let known = Packages::of(here, Some(&target))?;
            let release = Release {
                target,
                packages,
                values: values.into_iter().collect(),
            };
            write_papers(&known, &release, &folder)
        }
    }
}
