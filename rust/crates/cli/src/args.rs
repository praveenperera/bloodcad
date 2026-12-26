//! What a caller writes

use std::path::PathBuf;

use clap::error::ErrorKind;
use clap::{Args as ClapArgs, CommandFactory, Parser, Subcommand, ValueEnum, value_parser};
use feruscad::{BedMargin, LayoutPolicy, Length};
use feruscad_lang::Limits;

/// Checked models for a 3D printer, from text files that end in .fcad
#[derive(Parser)]
#[command(name = "feruscad", version)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Check a model, build it, and look at everything that it has to hold
    Check(CheckArgs),
    /// The same, and write files for a slicer if all of it holds
    Export(ExportArgs),
    /// Do everything before a print: all checks, the ends of the ranges, and OrcaSlicer without a network. Only then write the files
    Ready(ReadyArgs),
    /// Say what a model takes: each size with its default, its range and what it is for
    List(ListArgs),
    /// Format models in place
    Fmt {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Only tell which ones would change
        #[arg(long)]
        check: bool,
        #[arg(long)]
        json: bool,
    },
    /// Say what a code in an error means, with an example. Without a code, list all of them
    Explain {
        code: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Say what is in a STEP file, such as one of a motor: bodies with their sizes, holes and shafts
    Listing {
        file: PathBuf,
        /// More about the body with this name
        body: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Measure the parts of an STL, 3MF, OBJ, GLB or STEP file: size, volume, thinnest wall and narrowest gap, and between two parts how far
    /// apart they are
    Measure(MeasureArgs),
    /// Look something up: a task in a few words, a call, an error, or a section of the guide. Without a topic, say what there is
    Guide(GuideArgs),
    /// Start a model from a box with a lid
    New(NewArgs),
    /// Write the files of a plate that measures a printer. What it shows goes into printer.json
    Calibrate(CalibrateArgs),
    /// Print the notices of others whose work is in this program, as their licences want
    Notices {
        #[arg(long)]
        json: bool,
    },
    /// List what a model can call: all of it, what works on a type such as Solid, or what has a word in it
    Calls {
        word: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

impl Command {
    /// What is wrong with options that do not go together
    pub fn conflict(&self) -> Option<clap::Error> {
        let (name, layout) = match self {
            Self::Export(own) => ("export", own.layout),
            Self::Ready(own) => ("ready", own.layout),
            _ => return None,
        };
        let message = layout.policy().err()?;
        let mut whole = Args::command();
        whole.build();
        let command = whole.find_subcommand_mut(name)?;
        Some(command.error(ErrorKind::ArgumentConflict, message))
    }

    /// The files that it works on, by the names of the caller
    pub fn files(&self) -> Vec<PathBuf> {
        match self {
            Self::Check(own) => vec![own.model.file.clone()],
            Self::Export(own) => vec![own.model.file.clone()],
            Self::Ready(own) => vec![own.model.file.clone()],
            Self::List(own) => vec![own.file.clone()],
            Self::Fmt { files, .. } => files.clone(),
            Self::Listing { file, .. } => vec![file.clone()],
            Self::Measure(own) => own.files.clone(),
            Self::New(_)
            | Self::Calibrate(_)
            | Self::Guide(_)
            | Self::Notices { .. }
            | Self::Explain { .. }
            | Self::Calls { .. } => Vec::new(),
        }
    }

    pub fn is_json(&self) -> bool {
        match self {
            Self::Check(own) => own.model.json,
            Self::Export(own) => own.model.json,
            Self::Ready(own) => own.model.json,
            Self::List(own) => own.json,
            Self::Measure(own) => own.json,
            Self::Guide(own) => own.json,
            Self::New(own) => own.json,
            Self::Calibrate(own) => own.json,
            Self::Fmt { json, .. }
            | Self::Explain { json, .. }
            | Self::Notices { json }
            | Self::Listing { json, .. }
            | Self::Calls { json, .. } => *json,
        }
    }
}

#[derive(ClapArgs)]
pub struct ListArgs {
    /// The model, a file that ends in .fcad
    pub file: PathBuf,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct MeasureArgs {
    /// One file, or two. Of two parts take the ones that lie where they go, from the folder `assembled`
    #[arg(required = true, num_args = 1..=2, value_name = "FILE")]
    pub files: Vec<PathBuf>,
    /// Also list holes, slots, pockets, bosses, rounds and chamfers
    #[arg(long)]
    pub features: bool,
    /// Also list each face with its place, direction, radius or angle
    #[arg(long)]
    pub faces: bool,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct GuideArgs {
    /// Such as: round edges, extrude, too_thin or faces.md#names. Loose words are one topic, and each name or quoted text is one of its own
    #[arg(value_name = "WORDS")]
    pub words: Vec<String>,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct NewArgs {
    /// The name of the part, such as cable-clip. It makes cable-clip.fcad
    pub name: PathBuf,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct CalibrateArgs {
    /// The diameter of a drill bit or a metal rod, as a caliper reads it, such as rod=4.98mm. Without it, 5 mm
    #[arg(value_name = "NAME=VALUE", value_parser = size)]
    pub sizes: Vec<(String, String)>,
    /// A profile with the bed and the first layer of the printer. No other is used, as the plate is there to find one out
    #[arg(long, value_name = "FILE")]
    pub printer: Option<PathBuf>,
    /// The folder of its files. Without it, out/calibration
    #[arg(long, value_name = "FOLDER")]
    pub out: Option<PathBuf>,
    /// Lay the parts out as for the first export
    #[arg(long)]
    pub anew: bool,
    /// The seconds that the build may take, and after it its checks, from 1 to 3600
    #[arg(long, value_name = "N", default_value_t = usual_seconds(), value_parser = value_parser!(u64).range(1..=MOST_SECONDS))]
    pub seconds: u64,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

/// The most seconds that a caller can give a build. A hint of the SDK names them too
pub const MOST_SECONDS: u64 = 3600;

fn usual_seconds() -> u64 {
    Limits::default().time.as_secs()
}

/// A model with the sizes to build it in
#[derive(ClapArgs)]
pub struct ModelArgs {
    /// The model, a file that ends in .fcad
    pub file: PathBuf,
    /// Sizes that differ from the model, such as width=80mm
    #[arg(value_name = "NAME=VALUE", value_parser = size)]
    pub sizes: Vec<(String, String)>,
    /// A JSON file with sizes, as in {"sizes": {"width": "80mm"}}. Those on the command line win
    #[arg(long = "file", value_name = "VALUES.json")]
    pub values: Option<PathBuf>,
    /// Only this one of the variants in VALUES.json. Without it, each of them, in a folder of its own
    #[arg(long, value_name = "NAME", requires = "values")]
    pub variant: Option<String>,
    /// The profile of a measured printer. Without it, printer.json beside the model is used if there is one
    #[arg(long, value_name = "FILE")]
    pub printer: Option<PathBuf>,
    /// Keep this many millimeters free along each edge of the bed, such as 15. It takes the place of the margin in the profile
    #[arg(long, value_name = "MM", value_parser = bed_margin)]
    pub bed_margin: Option<BedMargin>,
    /// Go on without the answer of this name, such as printing:lid. The report shows it
    #[arg(long, value_name = "ID")]
    pub except: Vec<String>,
    /// The folder of its files. Without it, out/ and the name of the model. `export` writes there, and `check` says when files there
    /// are older than the model
    #[arg(long, value_name = "FOLDER")]
    pub out: Option<PathBuf>,
    /// The seconds that one build may take, and after it its checks, from 1 to 3600
    #[arg(long, value_name = "N", default_value_t = usual_seconds(), value_parser = value_parser!(u64).range(1..=MOST_SECONDS))]
    pub seconds: u64,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct CheckArgs {
    #[command(flatten)]
    pub model: ModelArgs,
    /// Also build it with each size at both ends of its range, and then with pairs of them. A size that the model itself refuses there is
    /// no failure
    #[arg(long)]
    pub ends: bool,
    /// The most builds of sizes that stand at an end together. Without it, 40
    #[arg(long, value_name = "N", requires = "ends")]
    pub builds: Option<usize>,
}

#[derive(ClapArgs)]
pub struct ExportArgs {
    #[command(flatten)]
    pub model: ModelArgs,
    #[command(flatten)]
    pub layout: LayoutArgs,
    /// Also write the finished object into this STEP file, for a CAD program: every part where it goes, with its name and color. It
    /// replaces a file that is there
    #[arg(long, value_name = "FILE", value_parser = step_file)]
    pub step: Option<PathBuf>,
}

/// How the files go on from those of an export before
#[derive(ClapArgs, Clone, Copy, Default)]
pub struct LayoutArgs {
    /// What happens to the places that the parts have in the files before, by which projects of OrcaSlicer know them. Without it, `preserve`
    #[arg(long, value_enum, value_name = "POLICY")]
    layout: Option<Layout>,
    /// The same as `--layout regenerate`: lay the parts out as for the first export, and remove the files of parts that are gone
    #[arg(long)]
    anew: bool,
}

/// The words of a caller for a [`LayoutPolicy`]
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Layout {
    /// Every part stays where it is, or at least on its plate
    Preserve,
    /// All parts are laid out again. Each keeps its place in the list and its settings of the slicer
    Repack,
    /// As for the first export, for files that no project of OrcaSlicer uses
    Regenerate,
}

impl LayoutArgs {
    /// The layout of a first export
    pub fn anew(anew: bool) -> Self {
        Self { layout: None, anew }
    }

    /// Fails with a message when the two options say different things
    pub fn policy(self) -> Result<LayoutPolicy, String> {
        let policy = match self.layout {
            None if self.anew => LayoutPolicy::Regenerate,
            None | Some(Layout::Preserve) => LayoutPolicy::Preserve,
            Some(Layout::Repack) => LayoutPolicy::RepackKeepingIdentity,
            Some(Layout::Regenerate) => LayoutPolicy::Regenerate,
        };
        if self.anew && policy != LayoutPolicy::Regenerate {
            return Err(format!(
                "'--anew' cannot be used with '--layout {policy}', as it stands for '--layout regenerate'"
            ));
        }
        Ok(policy)
    }
}

#[derive(ClapArgs)]
pub struct ReadyArgs {
    #[command(flatten)]
    pub model: ModelArgs,
    #[command(flatten)]
    pub layout: LayoutArgs,
    /// The walls that OrcaSlicer prints for the grams and the time, from 1 to 50
    #[arg(long, value_name = "N", default_value_t = 2, value_parser = value_parser!(u8).range(1..=50), conflicts_with = "no_slicer")]
    pub walls: u8,
    /// Do without OrcaSlicer, which runs in Docker. The answer is then never that the part is ready
    #[arg(long)]
    pub no_slicer: bool,
    /// Do not try the sizes at the ends of their ranges
    #[arg(long)]
    pub no_ends: bool,
    /// The most builds of sizes that stand at an end together. Without it, 40
    #[arg(long, value_name = "N", conflicts_with = "no_ends")]
    pub builds: Option<usize>,
}

/// A file for a STEP export. Any other ending may be a slip, and the file of that name would be lost
fn step_file(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text);
    let ending = path.extension().unwrap_or_default().to_ascii_lowercase();
    if ending == "step" || ending == "stp" {
        Ok(path)
    } else {
        Err("a STEP file ends in .step or .stp".into())
    }
}

/// A margin for all four edges, in millimeters
fn bed_margin(text: &str) -> Result<BedMargin, String> {
    let number = text.strip_suffix("mm").unwrap_or(text).trim_end();
    let by: f64 = number
        .parse()
        .map_err(|_| "a margin is a number of millimeters, such as 15")?;
    BedMargin::uniform(Length::mm(by)).map_err(|fault| fault.reason.clone())
}

fn size(text: &str) -> Result<(String, String), String> {
    match text.split_once('=') {
        Some((name, value)) if !name.is_empty() => Ok((name.into(), value.into())),
        _ => Err("a size is written NAME=VALUE, such as width=80mm".into()),
    }
}
