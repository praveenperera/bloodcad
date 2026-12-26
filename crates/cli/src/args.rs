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
    #[command(group(clap::ArgGroup::new("range_mode").args(["ends", "all_sizes"])))]
    Check(CheckArgs),
    /// Run the tests declared beside a model
    Test(TestArgs),
    /// The same, and write files for a slicer if all of it holds
    Export(ExportArgs),
    /// Do everything before a print: all checks, the ends of the ranges, and OrcaSlicer without a network. Only then write the files
    Ready(ReadyArgs),
    /// Draw a picture of a model, from any side, cut open or with its parts apart. It looks at nothing that `check` does
    Look(LookArgs),
    /// Search declared input ranges for the best design found that passes verification
    Optimize(OptimizeArgs),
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
    /// Set a folder up for a printer: its profile, and a first model if there is none yet
    Init(InitArgs),
    /// Write a clamp for a tube, check it, export it and open its viewer, to see what comes out
    Demo(DemoArgs),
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
    /// The files that it works on, by the names of the caller
    pub fn files(&self) -> Vec<PathBuf> {
        match self {
            Self::Check(own) => vec![own.model.file.clone()],
            Self::Test(own) => vec![own.file.clone()],
            Self::Export(own) => vec![own.model.file.clone()],
            Self::Ready(own) => vec![own.model.file.clone()],
            Self::Look(own) => vec![own.file.clone()],
            Self::Optimize(own) => vec![own.file.clone()],
            Self::List(own) => vec![own.file.clone()],
            Self::Fmt { files, .. } => files.clone(),
            Self::Listing { file, .. } => vec![file.clone()],
            Self::Measure(own) => own.files.clone(),
            Self::New(_)
            | Self::Init(_)
            | Self::Demo(_)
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
            Self::Test(own) => own.json,
            Self::Export(own) => own.model.json,
            Self::Ready(own) => own.model.json,
            Self::Look(own) => own.json,
            Self::Optimize(own) => own.json,
            Self::List(own) => own.json,
            Self::Measure(own) => own.json,
            Self::Guide(own) => own.json,
            Self::New(own) => own.json,
            Self::Init(own) => own.json,
            Self::Demo(own) => own.json,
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
pub struct TestArgs {
    /// The model, a file that ends in .fcad
    pub file: PathBuf,
    /// Only test names containing this text
    #[arg(long, value_name = "TEXT")]
    pub filter: Option<String>,
    /// The profile to use in place of printer.json beside the model
    #[arg(long, value_name = "FILE")]
    pub printer: Option<PathBuf>,
    /// The time allowed per test, from 1 to 3600 seconds
    #[arg(long, value_name = "N", default_value_t = usual_seconds(), value_parser = value_parser!(u64).range(1..=MOST_SECONDS))]
    pub seconds: u64,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Goal {
    Volume,
    Mass,
    Cost,
    Height,
    PrintTime,
}

#[derive(ClapArgs)]
pub struct OptimizeArgs {
    /// The model, a file that ends in .fcad
    pub file: PathBuf,
    /// Fix an input during the search, such as width=80mm
    #[arg(value_name = "NAME=VALUE", value_parser = size)]
    pub sizes: Vec<(String, String)>,
    /// Metric to minimize
    #[arg(long, value_enum)]
    pub goal: Goal,
    /// Try six cardinal print orientations as well as the modeled one
    #[arg(long, conflicts_with = "orientation")]
    pub orientations: bool,
    /// Use only this print orientation, for example to replay a candidate
    #[arg(long, value_parser = ["modeled", "x-up", "x-down", "y-up", "y-down", "z-up", "z-down"])]
    pub orientation: Option<String>,
    /// Maximum builds including the baseline
    #[arg(long, default_value = "64", value_parser = value_parser!(u32).range(1..))]
    pub evaluations: u32,
    /// Time limit for the whole search
    #[arg(long, default_value = "30", value_parser = value_parser!(u64).range(0..=MOST_SECONDS))]
    pub seconds: u64,
    /// Printer profile. Defaults to printer.json beside the model when present
    #[arg(long, value_name = "FILE")]
    pub printer: Option<PathBuf>,
    /// Uniform filament density for rough mass and cost
    #[arg(long, value_name = "G_PER_CM3", default_value = "1.24")]
    pub density: f64,
    /// Material price per kilogram, required for the cost objective
    #[arg(long, value_name = "PRICE", required_if_eq("goal", "cost"))]
    pub price_per_kg: Option<f64>,
    /// Require evidence of strength for a named constraint. Strength verification is unavailable
    #[arg(long, value_name = "NAME")]
    pub strength: Vec<String>,
    /// Print one JSON object with every attempted candidate
    #[arg(long)]
    pub json: bool,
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
pub struct InitArgs {
    /// The folder of your models. It is made if it is not there
    #[arg(value_name = "FOLDER", default_value = ".")]
    pub folder: PathBuf,
    /// The printer, such as bambu-p1s. Without it, the profile has a name and nothing else, and all values are defaults
    #[arg(long, value_name = "PRESET")]
    pub printer: Option<String>,
    /// Write no model
    #[arg(long)]
    pub printer_only: bool,
    /// List the printers and write nothing
    #[arg(long, conflicts_with_all = ["printer", "printer_only", "folder"])]
    pub list: bool,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

#[derive(ClapArgs)]
pub struct DemoArgs {
    /// The folder of its files, which is made if it is not there. Without it, a new one for temporary files
    #[arg(long, value_name = "FOLDER")]
    pub to: Option<PathBuf>,
    /// Do not open the viewer in a browser. Without a screen or a terminal nothing opens anyway
    #[arg(long)]
    pub no_open: bool,
    /// Print one JSON object, and open nothing
    #[arg(long)]
    pub json: bool,
}

impl ModelArgs {
    /// A model with its own sizes and nothing else chosen
    pub fn of(file: PathBuf, json: bool) -> Self {
        Self {
            file,
            sizes: Vec::new(),
            values: None,
            variant: None,
            printer: None,
            bed_margin: None,
            except: Vec::new(),
            out: None,
            seconds: usual_seconds(),
            json,
        }
    }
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
    /// Require independently verified motion clearance certificates. With --json, include the proofs
    #[arg(long)]
    pub certify_motion: bool,
    /// Also build it with each size at both ends of its range, and then with pairs of them. A size that the model itself refuses there is
    /// no failure
    #[arg(long)]
    pub ends: bool,
    /// Also list the holes, slots, pockets and bosses of each part with their sizes, and its thinnest wall
    #[arg(long)]
    pub features: bool,
    /// Check all declared ranges. The time limit then applies to the whole search
    #[arg(long, visible_alias = "ranges", conflicts_with_all = ["ends", "sizes", "values", "except", "out", "certificate", "certify_motion", "features"])]
    pub all_sizes: bool,
    /// Most builds at the ends (default 40) or across all sizes (default 256)
    #[arg(long, value_name = "N", requires = "range_mode")]
    pub builds: Option<usize>,
    /// Also write a certificate into this JSON file: proofs for the gaps, the contacts and that no parts overlap, which
    /// `feruscad-check certificate` proves again from the files of an export. It replaces a file that is there
    #[arg(long, value_name = "FILE", value_parser = json_file)]
    pub certificate: Option<PathBuf>,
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
    /// Also write a certificate into this JSON file: proofs for the gaps, the contacts and that no parts overlap, which
    /// `feruscad-check certificate` proves again from the files of an export. It replaces a file that is there
    #[arg(long, value_name = "FILE", value_parser = json_file)]
    pub certificate: Option<PathBuf>,
    /// Write only `viewer.html` and `report.json`, for a quick look while a design still changes. There are no files for a slicer and
    /// no pictures, and places in the files of an earlier export do not count
    #[arg(long, conflicts_with_all = ["anew", "layout", "step", "certificate"])]
    pub viewer_only: bool,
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
    pub fn policy(self, command: &str, json: bool) -> Result<LayoutPolicy, crate::Answer> {
        let policy = match self.layout {
            None if self.anew => LayoutPolicy::Regenerate,
            None | Some(Layout::Preserve) => LayoutPolicy::Preserve,
            Some(Layout::Repack) => LayoutPolicy::RepackKeepingIdentity,
            Some(Layout::Regenerate) => LayoutPolicy::Regenerate,
        };
        if self.anew && policy != LayoutPolicy::Regenerate {
            let message = format!(
                "'--anew' cannot be used with '--layout {policy}', as it stands for '--layout regenerate'"
            );
            let mut whole = Args::command();
            whole.build();
            let command = whole
                .find_subcommand_mut(command)
                .expect("a layout command");
            let error = command.error(ErrorKind::ArgumentConflict, message);
            if json {
                return Err(crate::misused(&error));
            }
            error.exit();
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

#[derive(ClapArgs)]
pub struct LookArgs {
    /// The model, a file that ends in .fcad
    pub file: PathBuf,
    /// Sizes that differ from the model, such as width=80mm
    #[arg(value_name = "NAME=VALUE", value_parser = size)]
    pub sizes: Vec<(String, String)>,
    /// Where to look from. A sheet has six views
    #[arg(long, value_enum, default_value_t = Seen::Sheet)]
    pub view: Seen,
    /// Cut all parts open at a place on an axis, such as z=12 or z=12mm. The half before the viewer goes away
    #[arg(long, value_name = "AXIS=MM", value_parser = cut)]
    pub cut: Option<CutAt>,
    /// Move the parts away from each other: 0 leaves them in place, and 1 is as far as they go
    #[arg(long, value_name = "RATIO", default_value_t = 0.0, value_parser = ratio)]
    pub explode: f64,
    /// Leave out the part of this name. Write it again for each part
    #[arg(long, value_name = "PART")]
    pub hide: Vec<String>,
    /// The picture, a file that ends in .png. Without it, out/ and the name of the model with -look.png. It replaces a file that is
    /// there
    #[arg(long, value_name = "FILE", value_parser = png_file)]
    pub out: Option<PathBuf>,
    /// A JSON file with sizes, as in {"sizes": {"width": "80mm"}}. Those on the command line win
    #[arg(long = "file", value_name = "VALUES.json")]
    pub values: Option<PathBuf>,
    /// The one of the variants in VALUES.json to draw
    #[arg(long, value_name = "NAME", requires = "values")]
    pub variant: Option<String>,
    /// The profile of a measured printer. Without it, printer.json beside the model is used if there is one
    #[arg(long, value_name = "FILE")]
    pub printer: Option<PathBuf>,
    /// The seconds that the build may take, and after it the picture, from 1 to 3600
    #[arg(long, value_name = "N", default_value_t = usual_seconds(), value_parser = value_parser!(u64).range(1..=MOST_SECONDS))]
    pub seconds: u64,
    /// Print one JSON object
    #[arg(long)]
    pub json: bool,
}

/// Where a picture looks from
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Seen {
    /// From -y
    Front,
    /// From +y
    Back,
    /// From -x
    Left,
    /// From +x
    Right,
    /// From +z
    Top,
    /// From -z
    Bottom,
    /// From above, over the corner between the front and the right side
    Iso,
    /// Six views on one picture
    Sheet,
}

/// Where a picture cuts the parts open
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutAt {
    pub axis: Axis,
    pub mm: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

fn cut(text: &str) -> Result<CutAt, String> {
    let wrong = || "a cut is written AXIS=MM, such as x=0, y=-3.5 or z=12mm".to_string();
    let text = text.to_ascii_lowercase();
    let (axis, place) = text.split_once('=').ok_or_else(wrong)?;
    let axis = match axis {
        "x" => Axis::X,
        "y" => Axis::Y,
        "z" => Axis::Z,
        _ => return Err(wrong()),
    };
    let place = place.strip_suffix("mm").unwrap_or(place);
    // nothing is farther out than a kilometer
    let mm = place.parse().ok().filter(|own: &f64| own.abs() <= 1e6);
    Ok(CutAt {
        axis,
        mm: mm.ok_or_else(wrong)?,
    })
}

fn ratio(text: &str) -> Result<f64, String> {
    let ratio = text.parse().ok();
    let ratio = ratio.filter(|own| (0.0..=1.0).contains(own));
    ratio.ok_or_else(|| "it is a number from 0 to 1, such as 0.5".into())
}

/// A file for a picture. Any other ending may be a slip, and the file of that name would be lost
fn png_file(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text);
    if path
        .extension()
        .is_some_and(|own| own.eq_ignore_ascii_case("png"))
    {
        Ok(path)
    } else {
        Err("a picture ends in .png".into())
    }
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

/// A file for a certificate, with the same care
fn json_file(text: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text);
    if path
        .extension()
        .is_some_and(|own| own.eq_ignore_ascii_case("json"))
    {
        Ok(path)
    } else {
        Err("a certificate ends in .json".into())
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
