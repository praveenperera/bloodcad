//! `bloodcad-compare`, which compares two exports of the same models

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use bloodcad_check::Limits;
use bloodcad_compare::{Asked, Comparison, Limit, Outcome, Sameness, Spacing, compare};
use clap::Parser;
use mimalloc::MiMalloc;
use serde::Serialize;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// Compares two exports of the same models part by part, such as those of two engines
///
/// Both are folders of an export, or both are .stl, .3mf or .step files. Every limit has to be given, and `any` measures
/// without a verdict. Always judged: that the parts and bodies are the same ones, that every file can be read, that both
/// surfaces are sound, and that they have as many solids, hollows and tunnels.
///
/// The exit status is 0 when all that was judged holds, 1 when something does not or could not be decided, and 2 when
/// nothing was compared.
#[derive(Parser)]
#[command(name = "bloodcad-compare", version)]
struct Arguments {
    /// The export to compare with, such as that of the reference
    first: PathBuf,
    /// The export to judge
    second: PathBuf,
    /// Largest distance between the surfaces in either direction, in mm, or `any`
    #[arg(long, value_name = "MM")]
    surface: Limit,
    /// How far apart the places are at which that distance is measured, in mm
    #[arg(long, value_name = "MM")]
    spacing: Spacing,
    /// Largest move of a side of the box around a body, in mm, or `any`
    #[arg(long, value_name = "MM")]
    bounds: Limit,
    /// Largest change of the volume, in percent, or `any`
    #[arg(long, value_name = "PERCENT")]
    volume: Limit,
    /// Largest change of the area of surfaces and of painted faces, in percent, or `any`
    #[arg(long, value_name = "PERCENT")]
    area: Limit,
    /// Largest move of a part on its plate in 3MF files, in mm, or `any`
    #[arg(long, value_name = "MM")]
    pose: Limit,
    /// What a slicer reads from 3MF files besides shapes: `same` or `any`
    #[arg(long, value_name = "same|any")]
    settings: Sameness,
    /// Faces, names and colors in STEP files: `same` or `any`
    #[arg(long, value_name = "same|any")]
    faces: Sameness,
    /// The bytes of all files, and which files there are: `same` or `any`
    #[arg(long, value_name = "same|any")]
    bytes: Sameness,
    /// Prints JSON
    #[arg(long)]
    json: bool,
}

/// The JSON of an answer
#[derive(Serialize)]
struct Told<'a> {
    format: &'static str,
    version: u32,
    outcome: Outcome,
    #[serde(flatten)]
    comparison: &'a Comparison,
}

fn main() -> ExitCode {
    let a = Arguments::parse();
    let asked = Asked {
        surface: a.surface,
        spacing: a.spacing,
        bounds: a.bounds,
        volume: a.volume,
        area: a.area,
        pose: a.pose,
        settings: a.settings,
        faces: a.faces,
        bytes: a.bytes,
    };
    let comparison = match compare(&a.first, &a.second, &asked, &Limits::USUAL) {
        Ok(c) => c,
        Err(why) => {
            eprintln!("nothing was compared: {why}");
            return ExitCode::from(2);
        }
    };
    let outcome = comparison.outcome();
    let text = if a.json {
        let told = Told {
            format: "bloodcad-comparison",
            version: 1,
            outcome,
            comparison: &comparison,
        };
        serde_json::to_string_pretty(&told).map_err(io::Error::from)
    } else {
        Ok(comparison.to_string())
    };
    match text.and_then(|text| writeln!(io::stdout().lock(), "{text}")) {
        Ok(()) => match outcome {
            Outcome::Agree { .. } => ExitCode::SUCCESS,
            Outcome::Differ { .. } => ExitCode::from(1),
            Outcome::NothingToCompare => ExitCode::from(2),
        },
        // nobody has read an answer that could not be written
        Err(why) => {
            eprintln!("the answer could not be written: {why}");
            ExitCode::from(2)
        }
    }
}
