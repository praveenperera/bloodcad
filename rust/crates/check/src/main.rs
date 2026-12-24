//! `bloodcad-check`, which judges finished files

use std::ffi::OsString;
use std::io::{Read, stdin};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::{fs::File, io};

use bloodcad_check::{
    Answer, BadFacts, Deviation, Fault, InsideOut, Limits, Mesh, Model, NamedMesh, Point,
    ReadError, Report, SAME, TooFine, Unchecked, check_parts, fixed, kinds, overlapping, read_file,
};
use mimalloc::MiMalloc;

#[global_allocator]
static ALLOCATOR: MiMalloc = MiMalloc;

const USAGE: &str = "usage: bloodcad-check FILE                               is it closed, without crossings, folds and walls of no thickness
       bloodcad-check A B LIMIT_MM [SPACING_MM]         do two surfaces agree within a limit
       bloodcad-check over A B [LIMIT_MM [SPACING_MM]]  the same, after a turn and a move that lay A over B
       bloodcad-check parts FOLDER                      the same for a folder with parts.json, and do parts overlap
       bloodcad-check facts PART FACTS.txt              does a part have what a list of facts says
       bloodcad-check facts --kinds                     all kinds of facts, as a table
Files are STL in either form or 3MF. The exit status is 0 when all is well, 1 when something is wrong, could not be
read or was not checked, and 2 for a wrong command line";

/// What the command line asks for
enum Command {
    Help,
    HelpOnFacts,
    File(PathBuf),
    Compare {
        a: PathBuf,
        b: PathBuf,
        limits: Agreement,
    },
    Over {
        a: PathBuf,
        b: PathBuf,
        limits: Agreement,
    },
    Parts(PathBuf),
    Kinds,
    Facts {
        part: PathBuf,
        list: List,
    },
}

/// Where a list of facts comes from
enum List {
    StandardInput,
    File(PathBuf),
}

/// How close two surfaces have to be, and how close to each other the places are that tell it
struct Agreement {
    limit: f64,
    spacing: f64,
}

impl Agreement {
    fn parse(limit: Option<&str>, spacing: Option<&str>, usual: f64) -> Option<Self> {
        // words such as `inf` are numbers for Rust. Places without end between them would measure the corners only
        let number = |t: &str| t.parse().ok().filter(|x: &f64| x.is_finite());
        let limit = limit.map_or(Some(f64::INFINITY), number)?;
        let spacing = spacing.map_or(Some(usual), number)?;
        (limit >= 0.0 && spacing >= 0.05).then_some(Self { limit, spacing })
    }

    fn holds(&self, there: &Deviation, back: &Deviation) -> bool {
        there.largest <= self.limit && back.largest <= self.limit
    }
}

/// Why the command line cannot be understood, as the usage to show
struct Misused(&'static str);

impl Command {
    fn parse(args: &[OsString]) -> Result<Self, Misused> {
        if args.first().is_some_and(|a| a == "facts") {
            return Self::parse_facts(&args[1..]).ok_or(Misused(FACTS_USAGE));
        }
        Self::parse_files(args).ok_or(Misused(USAGE))
    }

    fn parse_facts(args: &[OsString]) -> Option<Self> {
        match args {
            [one] if one == "--kinds" => Some(Self::Kinds),
            [one] if one == "--help" => Some(Self::HelpOnFacts),
            [part, list] if !part.as_encoded_bytes().starts_with(b"--") => {
                let list = if list == "-" {
                    List::StandardInput
                } else {
                    List::File(list.into())
                };
                Some(Self::Facts {
                    part: part.into(),
                    list,
                })
            }
            _ => None,
        }
    }

    fn parse_files(args: &[OsString]) -> Option<Self> {
        if args.iter().any(|a| a == "--help") {
            return Some(Self::Help);
        }
        // a name of a file may be anything, all other arguments are text
        let text = |a: &OsString| a.to_str().map(str::to_owned);
        let words: Vec<Option<String>> = args.iter().map(text).collect();
        let word = |i: usize| words.get(i).and_then(|w| w.as_deref());
        let path = |i: usize| PathBuf::from(&args[i]);
        match args.len() {
            1 => Some(Self::File(path(0))),
            2 if word(0) == Some("parts") => Some(Self::Parts(path(1))),
            3..=5 if word(0) == Some("over") => Some(Self::Over {
                a: path(1),
                b: path(2),
                limits: Agreement::parse(word(3), word(4), 1.0)?,
            }),
            3 | 4 => {
                word(2)?;
                Some(Self::Compare {
                    a: path(0),
                    b: path(1),
                    limits: Agreement::parse(word(2), word(3), 2.0)?,
                })
            }
            _ => None,
        }
    }
}

const FACTS_USAGE: &str = "usage: bloodcad-check facts PART FACTS.txt

PART is an STL file, a 3MF file, or a folder: the one that `kit` writes, or one with an STL file for
each part. FACTS.txt has one fact on each line, and - reads them from standard input. Sizes are in mm
and degrees, and # starts a comment. `bloodcad-check facts --kinds` prints all kinds of lines.

For example:
    within 0.05
    bounds 0 0 0 to 60 40 20
    bodies 1
    solid at 30 20 from 0 to 3
    hole d 4.4 at +-20 0 from 0 to 3 through

The exit status is 0 when all facts hold, 1 when one does not, and 2 when nothing was measured";

/// The most bytes that a list of facts may have
const MOST_TEXT: u64 = 16 << 20;

/// Why there is no verdict about a file
#[derive(Debug, thiserror::Error)]
enum Failure {
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error(transparent)]
    TooFine(#[from] TooFine),
    #[error("{} holds {count} meshes, and only one can be compared", path.display())]
    Several { path: PathBuf, count: usize },
    #[error(transparent)]
    NotMeasured(#[from] NotMeasured),
}

/// Why no fact was measured
#[derive(Debug, thiserror::Error)]
enum NotMeasured {
    #[error("check: {0}")]
    Part(#[from] ReadError),
    #[error("check: cannot read {}", .0.display())]
    Io(PathBuf),
    #[error("check: {} has more than {MOST_TEXT} bytes, the most that is read", .0.display())]
    TooLong(PathBuf),
    #[error("check: {} is not a text file", .0.display())]
    NotText(PathBuf),
    #[error("{0}\n\nnothing was measured")]
    Facts(#[from] BadFacts),
}

/// The exit status for a wrong command line, and when nothing was measured
const NOTHING_DONE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let command = match Command::parse(&args) {
        Ok(command) => command,
        Err(Misused(usage)) => {
            eprintln!("{usage}");
            return ExitCode::from(NOTHING_DONE);
        }
    };
    match run(&command) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(Failure::NotMeasured(why)) => {
            eprintln!("{why}");
            ExitCode::from(NOTHING_DONE)
        }
        Err(why) => {
            eprintln!("check: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Whether a part has all that a list of facts says
fn measure(part: &Path, list: &List) -> Result<bool, NotMeasured> {
    let text = match list {
        List::StandardInput => read_text(stdin().lock(), Path::new("-"))?,
        List::File(path) => read_text(
            File::open(path).map_err(|_| NotMeasured::Io(path.clone()))?,
            path,
        )?,
    };
    let judged = Model::load(part, &Limits::USUAL)?.measure(&text)?;
    print!("{}", judged.told);
    Ok(judged.holds())
}

fn read_text(from: impl io::Read, path: &Path) -> Result<String, NotMeasured> {
    let mut bytes = Vec::new();
    from.take(MOST_TEXT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| NotMeasured::Io(path.to_owned()))?;
    if bytes.len() as u64 > MOST_TEXT {
        return Err(NotMeasured::TooLong(path.to_owned()));
    }
    String::from_utf8(bytes).map_err(|_| NotMeasured::NotText(path.to_owned()))
}

/// Whether all is well
fn run(command: &Command) -> Result<bool, Failure> {
    match command {
        Command::Help => {
            println!("{USAGE}");
            Ok(true)
        }
        Command::HelpOnFacts => {
            println!("{FACTS_USAGE}");
            Ok(true)
        }
        Command::Kinds => {
            print!("{}", kinds());
            Ok(true)
        }
        Command::Facts { part, list } => Ok(measure(part, list)?),
        Command::File(path) => Ok(judge(&read_file(path, &Limits::USUAL)?)),
        Command::Compare { a, b, limits } => {
            let (a, b) = (single(a)?, single(b)?);
            let (there, back) = (
                a.deviation(&b, limits.spacing)?,
                b.deviation(&a, limits.spacing)?,
            );
            println!(
                "{}\n{}",
                told("first to second", &there),
                told("second to first", &back)
            );
            Ok(limits.holds(&there, &back))
        }
        Command::Over { a, b, limits } => {
            let found = single(a)?.laid_over(&single(b)?, limits.spacing)?;
            let (first, second) = (100.0 * found.shares.0, 100.0 * found.shares.1);
            println!("the first part is {}", found.lay);
            println!(
                "{} % of the first surface and {} % of the second are within {SAME:.2} mm of the other one",
                fixed(first, 1),
                fixed(second, 1)
            );
            if first.min(second) < 50.0 {
                println!(
                    "little of them is the same. Either the part has changed all over, or it is turned by more than quarter \
                     turns, which are all that was tried"
                );
            }
            println!(
                "{}\n{}",
                told("first to second", &found.there),
                told("second to first", &found.back)
            );
            Ok(limits.holds(&found.there, &found.back))
        }
        Command::Parts(folder) => {
            let report = check_parts(folder, &Limits::USUAL)?;
            for note in &report.notes {
                println!("{note}");
            }
            for fault in &report.faults {
                println!("fault: {fault}");
            }
            if report.is_sound() {
                println!("no faults found");
            }
            Ok(report.is_sound())
        }
    }
}

/// The only mesh of a file
fn single(path: &Path) -> Result<Mesh, Failure> {
    let mut all = read_file(path, &Limits::USUAL)?;
    match (all.pop(), all.len()) {
        (Some(one), 0) => Ok(one.mesh),
        (_, more) => Err(Failure::Several {
            path: path.to_owned(),
            count: more + 1,
        }),
    }
}

fn spot(p: Point, digits: usize) -> String {
    format!(
        "{}, {}, {}",
        fixed(p.x, digits),
        fixed(p.y, digits),
        fixed(p.z, digits)
    )
}

fn told(name: &str, d: &Deviation) -> String {
    let (mean, largest) = (fixed(d.mean, 5), fixed(d.largest, 5));
    format!(
        "{name}: {} points, mean {mean} mm, largest {largest} mm at {}",
        d.samples,
        spot(d.at, 2)
    )
}

/// Says what there is in a file, and whether each mesh is clean and none shares material with another one
fn judge(all: &[NamedMesh]) -> bool {
    let mut is_well = true;
    for m in all {
        let report = m.mesh.report();
        if all.len() > 1 {
            print!("{}: ", m.name);
        }
        describe(&m.mesh, &report);
        is_well &= report.is_clean();
    }
    for (i, j) in overlapping(all) {
        println!("{} and {} share material", all[i].name, all[j].name);
        is_well = false;
    }
    is_well
}

fn describe(mesh: &Mesh, r: &Report) {
    let size = r.bounds.size();
    let crossing = counted(&r.crossing, |p| p.count);
    let (folded, skins) = (counted(&r.folded, |&n| n), counted(&r.skins, |p| p.count));
    println!(
        "{} triangles, {} parts, euler {}, {} x {} x {} mm, {} mm3, {} bad edges, {} flat, {crossing} crossing, \
         {folded} folded, {skins} without thickness",
        r.triangles,
        r.parts,
        r.euler,
        fixed(size.x, 4),
        fixed(size.y, 4),
        fixed(size.z, 4),
        fixed(r.sum, 2),
        counted(&r.edges, |&n| n),
        counted(&r.flat, |&n| n),
    );
    // the list of pairs below ends after a few, which may all be crossings
    if let Some(p) = r.skins.found() {
        println!(
            "the widest wall without thickness is around {}",
            spot(p.at, 3)
        );
    }
    if r.crossing.found().is_some() || r.folded.found().is_some() || r.skins.found().is_some() {
        print!("{}", mesh.explain(4));
    }
    // the reference shows these two only as a minus before the volume, or not at all
    match r.inside_out {
        Answer::Found(InsideOut::Whole) => {
            println!("inside out: the triangles face inward, so the material is outside");
        }
        Answer::Found(InsideOut::Pieces(n)) => println!(
            "inside out: {n} of the closed surfaces face inward with no material around them"
        ),
        Answer::Passed if r.hollows > 0 => println!("note: sealed hollows inside: {}", r.hollows),
        Answer::Passed | Answer::NotChecked(_) => {}
    }
    if let Some(shared) = r.faults().iter().find(|f| matches!(f, Fault::Shared(_))) {
        println!("overlapping: {shared}");
    }
    match r.unchecked() {
        Some(why @ Unchecked::Open) => println!(
            "not all was checked: {why}, so it was not looked for crossings that run along edges"
        ),
        Some(why) => println!("not all was checked: {why}"),
        None => {}
    }
}

/// How many there are. An open surface has none of the crossings that can be told without an inside
fn counted<F>(answer: &Answer<F>, count: impl Fn(&F) -> u64) -> String {
    match answer {
        Answer::Passed | Answer::NotChecked(Unchecked::Open) => "0".to_owned(),
        Answer::Found(f) => count(f).to_string(),
        Answer::NotChecked(Unchecked::TooMuchContact | Unchecked::Sides) => "unchecked".to_owned(),
    }
}
