//! Two files or two folders: which parts, plates and files belong together

use std::collections::BTreeMap;
use std::fs::{File, read_dir, symlink_metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use feruscad_check::{Limits, Part, ReadError, read_parts, read_project};
use rayon::prelude::*;

use crate::asked::{Asked, Sameness};
use crate::finding::{Comparison, Finding, Group, Held, Subject, Value, What};
use crate::paired::{Pair, alone, paired};
use crate::step::{StepError, StepModel};
use crate::{project, shape, steps};

/// The file in the folder of a case that says what is not in the other ones
pub const OUTCOME: &str = "outcome.json";

/// An export has some dozens of files
const MOST_FILES: usize = 100_000;

/// Folders in folders
const DEEPEST: usize = 32;

/// Why two paths cannot be compared at all. A file that cannot be read is no such reason but a finding
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// The path is not there, or not for us
    #[error("{path}: {source}")]
    Io {
        /// The path
        path: PathBuf,
        /// What the system says
        source: io::Error,
    },
    /// One is a file and the other one a folder
    #[error("one of them is a file and the other one a folder")]
    Kinds,
    /// Two files of different formats, or of none that can be compared
    #[error("both have to be .stl files, both .3mf files, both .step files, or both folders")]
    Formats,
    /// A link could lead anywhere, even to the other side
    #[error("{0} is a link, and only what is in the folder itself is compared")]
    Link(PathBuf),
    /// Far more than an export
    #[error("{0} has more than {MOST_FILES} files, or folders deeper than {DEEPEST}")]
    TooMany(PathBuf),
}

/// What is wrong with a file inside of a folder
#[derive(Debug, thiserror::Error)]
pub(crate) enum Unreadable {
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error(transparent)]
    Step(#[from] StepError),
    #[error("it has more than the {0} bytes that are read")]
    TooLarge(u64),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Stl,
    ThreeMf,
    Step,
}

impl Format {
    pub(crate) fn of(path: &Path) -> Option<Self> {
        let ending = path.extension()?.to_str()?.to_ascii_lowercase();
        match ending.as_str() {
            "stl" => Some(Self::Stl),
            "3mf" => Some(Self::ThreeMf),
            "step" | "stp" => Some(Self::Step),
            _ => None,
        }
    }
}

/// Compares two files, or two folders with the files of an export
///
/// Parts, plates and files belong together when they have one name. Only two single STL files may have different ones
pub fn compare(
    first: &Path,
    second: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Result<Comparison, Problem> {
    let groups = match (is_folder(first)?, is_folder(second)?) {
        (true, true) => folders(first, second, asked, limits)?,
        (false, false) => files(first, second, asked, limits)?,
        _ => return Err(Problem::Kinds),
    };
    Ok(Comparison {
        asked: *asked,
        groups,
    })
}

fn is_folder(path: &Path) -> Result<bool, Problem> {
    let found = std::fs::metadata(path);
    found.map(|m| m.is_dir()).map_err(|source| Problem::Io {
        path: path.to_owned(),
        source,
    })
}

fn files(
    first: &Path,
    second: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Result<Vec<Group>, Problem> {
    let format = Format::of(first).ok_or(Problem::Formats)?;
    if Format::of(second) != Some(format) {
        return Err(Problem::Formats);
    }
    let name = first.file_name().unwrap_or_default().to_string_lossy();
    let mut out = match format {
        Format::Stl => {
            let mut both = [read_parts(first, limits), read_parts(second, limits)];
            // two files side by side cannot have one name in one folder
            let stem = first.file_stem().unwrap_or_default().to_string_lossy();
            for part in both.iter_mut().flatten().flatten() {
                part.name = stem.clone().into_owned();
                for (body, _) in &mut part.bodies {
                    part.name.clone_into(body);
                }
            }
            let [a, b] = both;
            parts(a, b, asked)
        }
        Format::ThreeMf | Format::Step => described(format, &name, first, second, asked, limits),
    };
    out.push(Group {
        about: Subject::Files,
        findings: vec![bytes(&name, first, second, asked.bytes)],
    });
    Ok(out)
}

fn folders(
    first: &Path,
    second: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Result<Vec<Group>, Problem> {
    let (a, b) = (listed(first)?, listed(second)?);
    let mut out = if has_shapes(&a) || has_shapes(&b) {
        let (a, b) = rayon::join(|| read_parts(first, limits), || read_parts(second, limits));
        parts(a, b, asked)
    } else {
        Vec::new()
    };
    let mut names: Vec<&String> = a.keys().chain(b.keys()).collect();
    names.sort();
    names.dedup();
    let mut bare = Vec::new();
    for name in names {
        let (here, there) = (a.get(name), b.get(name));
        let format = here.or(there).and_then(|p| Format::of(p));
        match (here, there) {
            (Some(here), Some(there)) => {
                if let Some(format @ (Format::ThreeMf | Format::Step)) = format {
                    out.extend(described(format, name, here, there, asked, limits));
                }
                bare.push(bytes(name, here, there, asked.bytes));
            }
            _ => {
                let has = |side: Option<&PathBuf>| match side {
                    Some(_) => Value::Text("there".to_owned()),
                    None => Value::Missing,
                };
                let finding =
                    Finding::same(What::There, has(here), has(there), matters(format, asked));
                bare.push(finding.with_key(name.as_str()));
            }
        }
    }
    out.push(Group {
        about: Subject::Files,
        findings: bare,
    });
    Ok(out)
}

/// Whether a file that is on one side only is a fault. One for the slicer or for a CAD program matters to whoever asks
/// about its contents
pub(crate) fn matters(format: Option<Format>, asked: &Asked) -> Sameness {
    match format {
        Some(Format::ThreeMf) if asked.settings == Sameness::Same => Sameness::Same,
        Some(Format::Step) if asked.faces == Sameness::Same => Sameness::Same,
        _ => asked.bytes,
    }
}

/// Whether there is anything with triangles
pub(crate) fn has_shapes(files: &BTreeMap<String, PathBuf>) -> bool {
    let is_shape = |p: &PathBuf| matches!(Format::of(p), Some(Format::Stl | Format::ThreeMf));
    files.values().any(is_shape)
}

/// All files of a folder and the folders in it, by their paths from there. What a case says about itself is none of them
pub(crate) fn listed(root: &Path) -> Result<BTreeMap<String, PathBuf>, Problem> {
    let mut out = BTreeMap::new();
    let mut left = vec![(root.to_owned(), String::new(), 0)];
    while let Some((folder, before, depth)) = left.pop() {
        let io = |source| Problem::Io {
            path: folder.clone(),
            source,
        };
        for entry in read_dir(&folder).map_err(io)? {
            let entry = entry.map_err(io)?;
            let (path, name) = (entry.path(), entry.file_name());
            let name = format!("{before}{}", name.to_string_lossy());
            let kind = symlink_metadata(&path).map_err(io)?;
            if kind.is_symlink() {
                return Err(Problem::Link(path));
            }
            if out.len() + left.len() >= MOST_FILES || depth >= DEEPEST {
                return Err(Problem::TooMany(root.to_owned()));
            }
            if kind.is_dir() {
                left.push((path, format!("{name}/"), depth + 1));
            } else if name != OUTCOME {
                out.insert(name, path);
            }
        }
    }
    Ok(out)
}

/// Whether both sides can be read. One finding tells it for both, and it is judged always
fn readable<T, E: std::fmt::Display>(
    a: Result<T, E>,
    b: Result<T, E>,
) -> Result<(T, T), Box<Finding>> {
    let told = |r: &Result<T, E>| {
        Value::Text(match r {
            Ok(_) => "read".to_owned(),
            Err(why) => why.to_string(),
        })
    };
    let finding = Finding::same(What::Readable, told(&a), told(&b), Sameness::Same);
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        // two files with the same trouble are no two files that agree
        _ => Err(Box::new(Finding {
            held: Held::Fails,
            ..finding
        })),
    }
}

fn parts(
    a: Result<Vec<Part>, ReadError>,
    b: Result<Vec<Part>, ReadError>,
    asked: &Asked,
) -> Vec<Group> {
    let whole = |finding| Group {
        about: Subject::Parts,
        findings: vec![finding],
    };
    let (a, b) = match readable(a, b) {
        Ok(both) => both,
        Err(finding) => return vec![whole(*finding)],
    };
    let count = |of: &[Part]| Value::Count(of.len() as u64);
    let number = Finding::same(What::There, count(&a), count(&b), Sameness::Same);
    let mut out = vec![whole(number)];
    let mut pairs = Vec::new();
    for (part, pair) in paired(&a, &b, |p| &p.name, |p| &p.name) {
        let about = |body: String| Subject::Body {
            part: part.clone(),
            body,
        };
        let Pair::Both(i, k) = pair else {
            pairs.push((about(part.clone()), Err(pair)));
            continue;
        };
        let (a, b) = (&a[i].bodies, &b[k].bodies);
        for (body, pair) in paired(a, b, |(name, _)| name, |(name, _)| name) {
            let two = match pair {
                Pair::Both(i, k) => Ok([&a[i].1, &b[k].1]),
                _ => Err(pair),
            };
            pairs.push((about(body), two));
        }
    }
    let done = pairs.into_par_iter().map(|(about, two)| {
        let findings = match two {
            Ok([a, b]) => shape::compare(a, b, asked),
            // a part that is not there agrees with nothing, whatever the caller asked for
            Err(pair) => vec![alone(pair, Sameness::Same)],
        };
        Group { about, findings }
    });
    out.extend(done.collect::<Vec<_>>());
    out
}

/// Reads a STEP file of at most as many bytes as the limit says
pub(crate) fn step_file(path: &Path, limits: &Limits) -> Result<StepModel, Unreadable> {
    let mut data = Vec::new();
    // a pipe or a file that grows tells no length beforehand
    let most = limits.bytes.saturating_add(1);
    File::open(path)?.take(most).read_to_end(&mut data)?;
    if data.len() as u64 > limits.bytes {
        return Err(Unreadable::TooLarge(limits.bytes));
    }
    Ok(StepModel::read(&data)?)
}

/// Files that describe more than shapes
fn described(
    format: Format,
    name: &str,
    first: &Path,
    second: &Path,
    asked: &Asked,
    limits: &Limits,
) -> Vec<Group> {
    let file = name.to_owned();
    if format == Format::Step {
        let (a, b) = rayon::join(|| step_file(first, limits), || step_file(second, limits));
        return match readable(a, b) {
            Ok((a, b)) => steps::compare(name, &a, &b, asked),
            Err(finding) => vec![Group {
                about: Subject::Step { file },
                findings: vec![*finding],
            }],
        };
    }
    let (a, b) = rayon::join(
        || read_project(first, limits),
        || read_project(second, limits),
    );
    match readable(a, b) {
        Ok((a, b)) => project::compare(name, &a, &b, asked),
        Err(finding) => vec![Group {
            about: Subject::Project { file },
            findings: vec![*finding],
        }],
    }
}

/// Whether two files have the same bytes, which is told even when it does not matter
fn bytes(name: &str, first: &Path, second: &Path, asked: Sameness) -> Finding {
    let size = |p: &Path| match p.metadata() {
        Ok(m) => format!("{} bytes", m.len()),
        Err(why) => why.to_string(),
    };
    let is_same = same_bytes(first, second);
    let other = match &is_same {
        Ok(true) => "the same bytes".to_owned(),
        Ok(false) => format!("{}, not the same", size(second)),
        Err(why) => why.to_string(),
    };
    let sides = [Value::Text(size(first)), Value::Text(other)];
    let held = match (is_same, asked) {
        (_, Sameness::Any) => Held::NotJudged,
        (Ok(true), Sameness::Same) => Held::Holds,
        (Ok(false), Sameness::Same) => Held::Fails,
        (Err(why), Sameness::Same) => Held::Undecided(why.to_string()),
    };
    let [first, second] = sides;
    let finding = Finding::same(What::Bytes, first, second, asked);
    Finding { held, ..finding }.with_key(name)
}

fn same_bytes(first: &Path, second: &Path) -> io::Result<bool> {
    let (mut a, mut b) = (File::open(first)?, File::open(second)?);
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut one, mut other) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = a.read(&mut one)?;
        if n == 0 {
            return Ok(b.read(&mut other)? == 0);
        }
        match b.read_exact(&mut other[..n]) {
            Ok(()) if one[..n] == other[..n] => {}
            Ok(()) => return Ok(false),
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            Err(e) => return Err(e),
        }
    }
}
