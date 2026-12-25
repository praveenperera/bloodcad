//! `feruscad-compare`, which compares exports with each other and with frozen results of the reference

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use feruscad_check::Limits;
use feruscad_compare::{
    Asked, AskedOfCases, CaseAnswers, Comparison, Frozen, FrozenError, Limit, MakeError, Maker,
    PictureProblem, Precision, Problem, Sameness, Set, Verdict, against, compare, compare_pictures,
};
use mimalloc::MiMalloc;
use serde::Serialize;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

/// Compares exports with each other and with frozen results of the reference
///
/// Every limit has to be given, and `any` measures without a verdict. The exit status is 0 when all that was judged holds,
/// 1 when something does not or could not be decided, and 2 when nothing was compared
#[derive(Parser)]
#[command(name = "feruscad-compare", version)]
struct Arguments {
    #[command(subcommand)]
    what: What,
}

#[derive(Subcommand)]
enum What {
    /// Compares two exports of the same models part by part
    ///
    /// Both are folders of an export, or both are .stl, .3mf or .step files. Always judged: that the parts and bodies are
    /// the same ones, that every file can be read, that both surfaces are sound, and that they have as many solids, hollows
    /// and tunnels
    Exports {
        /// The export to compare with, such as that of the reference
        first: PathBuf,
        /// The export to judge
        second: PathBuf,
        #[command(flatten)]
        asked: AskedFor,
        /// Prints JSON
        #[arg(long)]
        json: bool,
    },
    /// Compares a folder with frozen results of the reference
    ///
    /// The folder has a folder for each case, with the files of that case. Always judged: that cases are built or refused as
    /// they were, where one that only the reference refuses needs another proof and ends with status 3, what `exports` always judges, counts, words and lists of facts
    Frozen {
        /// The file with the frozen results, such as reference/ladder.json
        set: PathBuf,
        /// The folder to judge
        folder: PathBuf,
        /// Only this case, or with a / at the end all cases that begin like this. It can be given more than once
        #[arg(long = "case", value_name = "NAME")]
        cases: Vec<String>,
        /// The folder with the files of the reference, as `make` writes it. With it, surfaces are compared all over and both
        /// ways, and without it only at the places that were kept
        #[arg(long)]
        files: Option<PathBuf>,
        #[command(flatten)]
        asked: AskedFor,
        /// Largest difference of a measured angle, in degrees, or `any`
        #[arg(long, value_name = "DEGREES")]
        angle: Limit,
        /// The words with which a case is refused: `same` or `any`
        #[arg(long, value_name = "same|any")]
        reasons: Sameness,
        /// Prints JSON
        #[arg(long)]
        json: bool,
    },
    /// Compares two PNG files pixel by pixel, or all of two folders by their names
    Pictures {
        /// The picture or the folder to compare with
        first: PathBuf,
        /// The picture or the folder to judge
        second: PathBuf,
        /// Most pixels of a picture that may differ, or `any`
        #[arg(long, value_name = "COUNT")]
        pixels: Limit,
        /// Prints JSON
        #[arg(long)]
        json: bool,
    },
    /// Makes the files of the reference again by running it, and compares them with the frozen results or writes new ones
    ///
    /// It needs a checkout of BloodCAD in Blood without changes, Blood itself, and Node.js with the packages of verify/
    Make {
        /// The checkout
        #[arg(long)]
        blood: PathBuf,
        /// The folder for the files, some hundred MB. The folder of a set has to be empty
        #[arg(long)]
        files: PathBuf,
        /// The folder with the frozen results
        #[arg(long)]
        frozen: PathBuf,
        /// Only this set. It can be given more than once
        #[arg(long = "set", value_name = "NAME", value_parser = set)]
        sets: Vec<Set>,
        /// Writes the results in place of the old ones, and does not compare them
        #[arg(long)]
        write: bool,
    },
}

#[derive(Args)]
struct AskedFor {
    /// Largest distance between the surfaces in either direction, in mm, or `any`
    #[arg(long, value_name = "MM")]
    surface: Limit,
    /// How exactly that distance is found where it is above the limit, in mm
    #[arg(long, value_name = "MM")]
    precision: Precision,
    /// Largest move of a side of the box around a body, and difference of other measures in mm, or `any`
    #[arg(long, value_name = "MM")]
    bounds: Limit,
    /// Largest move of the middle of the volume of a body, in mm, or `any`
    #[arg(long, value_name = "MM")]
    center: Limit,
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
}

impl From<AskedFor> for Asked {
    fn from(a: AskedFor) -> Self {
        Self {
            surface: a.surface,
            precision: a.precision,
            bounds: a.bounds,
            center: a.center,
            volume: a.volume,
            area: a.area,
            pose: a.pose,
            settings: a.settings,
            faces: a.faces,
            bytes: a.bytes,
        }
    }
}

fn set(name: &str) -> Result<Set, String> {
    let found = Set::ALL.into_iter().find(|s| s.name() == name);
    let names: Vec<&str> = Set::ALL.iter().map(|s| s.name()).collect();
    found.ok_or_else(|| format!("the sets are {}", names.join(", ")))
}

/// The JSON of an answer
#[derive(Serialize)]
struct Told<'a, T> {
    format: &'static str,
    version: u32,
    verdict: Verdict,
    #[serde(flatten)]
    all: &'a T,
}

#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error("nothing was compared: {0}")]
    Exports(#[from] Problem),
    #[error("nothing was compared: {0}")]
    Pictures(#[from] PictureProblem),
    #[error("nothing was compared: {0}")]
    Frozen(#[from] FrozenError),
    #[error("the reference was not made: {0}")]
    Make(#[from] MakeError),
    #[error("the set has no case {0}")]
    NoCase(String),
    #[error("the answer could not be written: {0}")]
    Write(#[from] io::Error),
}

/// Whoever reads only the first lines and leaves, such as `head`, still gets the status of the whole answer, and a long run
/// goes on to its end
struct Output<W>(W);

impl<W: Write> Write for Output<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self.0.write(bytes) {
            Err(why) if why.kind() == io::ErrorKind::BrokenPipe => Ok(bytes.len()),
            other => other,
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self.0.flush() {
            Err(why) if why.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            other => other,
        }
    }
}

fn main() -> ExitCode {
    match run(Arguments::parse().what) {
        Ok(Verdict::Agree { .. }) => ExitCode::SUCCESS,
        Ok(Verdict::Differ { .. }) => ExitCode::from(1),
        Ok(Verdict::NothingToCompare) => ExitCode::from(2),
        Ok(Verdict::Unproven { .. }) => ExitCode::from(3),
        Err(why) => {
            // nobody can be told that a complaint has no reader
            let _ = writeln!(io::stderr(), "{why}");
            ExitCode::from(2)
        }
    }
}

fn run(what: What) -> Result<Verdict, Failure> {
    match what {
        What::Exports {
            first,
            second,
            asked,
            json,
        } => {
            let all: Comparison = compare(&first, &second, &asked.into(), &Limits::USUAL)?;
            let verdict = all.verdict();
            tell("feruscad-comparison", verdict, &all, json)
        }
        What::Frozen {
            set,
            folder,
            cases,
            files,
            asked,
            angle,
            reasons,
            json,
        } => {
            let frozen = Frozen::read(&set)?;
            let is_in = |id: &str, chosen: &str| {
                id == chosen || (chosen.ends_with('/') && id.starts_with(chosen))
            };
            let lost = |c: &&String| !frozen.cases.iter().any(|f| is_in(f.id.as_str(), c));
            if let Some(lost) = cases.iter().find(lost) {
                return Err(Failure::NoCase(lost.clone()));
            }
            let asked = AskedOfCases {
                files: asked.into(),
                angle,
                reasons,
            };
            let is_chosen = |id: &str| cases.is_empty() || cases.iter().any(|c| is_in(id, c));
            let all: CaseAnswers = against(
                &frozen,
                &folder,
                files.as_deref(),
                is_chosen,
                &asked,
                &Limits::USUAL,
            )?;
            tell("feruscad-frozen-comparison", all.verdict(), &all, json)
        }
        What::Pictures {
            first,
            second,
            pixels,
            json,
        } => {
            let all = compare_pictures(&first, &second, pixels)?;
            tell("feruscad-picture-comparison", all.verdict(), &all, json)
        }
        What::Make {
            blood,
            files,
            frozen,
            sets,
            write,
        } => make(&Maker::new(&blood, &files)?, &frozen, &sets, write),
    }
}

/// Makes the sets one after another. With `write` there is nothing to compare, and to have written them all is what was
/// asked for
fn make(
    maker: &Maker,
    frozen: &std::path::Path,
    sets: &[Set],
    write: bool,
) -> Result<Verdict, Failure> {
    let sets = if sets.is_empty() { &Set::ALL } else { sets };
    let (mut holds, mut fails) = (0, 0);
    let mut out = Output(io::stdout().lock());
    for &set in sets {
        let path = frozen.join(format!("{}.json", set.name()));
        // a set that cannot be read would only show after the long run
        let old = (!write).then(|| Frozen::read(&path)).transpose()?;
        let new = maker.make(set, &Limits::USUAL)?;
        let Some(old) = old else {
            std::fs::write(&path, new.text().map_err(io::Error::from)?)?;
            writeln!(out, "wrote {} cases to {}", new.cases.len(), path.display())?;
            holds += new.cases.len();
            continue;
        };
        if old.reference != new.reference {
            writeln!(
                out,
                "{}: made by {:?} and not by {:?}",
                set.name(),
                new.reference,
                old.reference
            )?;
            fails += 1;
        }
        let same = |c: &&feruscad_compare::Case| old.cases.contains(c);
        let lost = old
            .cases
            .iter()
            .filter(|c| !new.cases.iter().any(|n| n.id == c.id));
        let changed = new.cases.iter().filter(|c| !same(c));
        for id in changed.chain(lost).map(|c| c.id.as_str()) {
            writeln!(out, "{}: {id} is not what it was", set.name())?;
            fails += 1;
        }
        let count = new.cases.iter().filter(same).count();
        writeln!(
            out,
            "{}: {count} of {} cases are as they were",
            set.name(),
            old.cases.len()
        )?;
        holds += count;
    }
    Ok(match (holds, fails) {
        (_, 1..) => Verdict::Differ {
            holds,
            fails,
            undecided: 0,
            unproven: 0,
            not_judged: 0,
        },
        (0, 0) => Verdict::NothingToCompare,
        _ => Verdict::Agree {
            holds,
            not_judged: 0,
        },
    })
}

fn tell<T: Serialize + std::fmt::Display>(
    format: &'static str,
    verdict: Verdict,
    all: &T,
    json: bool,
) -> Result<Verdict, Failure> {
    let text = if json {
        let told = Told {
            format,
            version: 1,
            verdict,
            all,
        };
        serde_json::to_string_pretty(&told).map_err(io::Error::from)?
    } else {
        all.to_string()
    };
    let mut out = Output(io::stdout().lock());
    writeln!(out, "{text}")?;
    out.flush()?;
    Ok(verdict)
}
