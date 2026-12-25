//! Results of the reference that were measured once and are kept, so that others can be compared without running it
//!
//! A case keeps the measures of each body, some places on its surface, what a slicer reads from the 3MF files, the faces of
//! the STEP files, what was measured by name, and the checksums of all files. The files themselves are too large to keep

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, read_to_string};
use std::path::{Path, PathBuf};

use feruscad_check::{
    Bounds, Judged, Limits, Mesh, Model, Point, ReadError, read_parts, read_project,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::files::{Format, OUTCOME, Problem, listed, step_file};
use crate::project::Told;
use crate::shape::{Inside, Measured};
use crate::step::StepModel;

const FORMAT: &str = "bloodcad-reference";
const FERUS_FORMAT: &str = "feruscad-reference";
const VERSION: u32 = 1;

/// A set of some hundred parts takes less than two million bytes
const MOST_BYTES: u64 = 1 << 26;

/// How many places are kept of each surface, of both kinds
const CORNERS: usize = 32;
const MIDDLES: usize = 32;

/// A set of cases with the reference that made them
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frozen {
    format: String,
    version: u32,
    /// Its name, which is also the folder of its files
    pub set: Within,
    /// What made it
    pub reference: Reference,
    /// The cases, sorted by their names
    pub cases: Vec<Case>,
}

/// The programs that made a set
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    /// The commit of the BloodCAD repository
    pub commit: String,
    /// The version of the Blood compiler
    pub compiler: String,
    /// The version of Node.js, if programs that need it took part
    pub node: Option<String>,
    /// The checksums of files that the programs read and that are not in the commit
    pub inputs: BTreeMap<String, Checksum>,
}

/// One result of the reference
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Its name, which is also the folder of its files in the set
    pub id: Within,
    /// What it is, if its name does not say it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    /// The command that made it, from the root of the repository
    pub made_by: String,
    /// What came out
    pub outcome: Outcome,
}

/// What came out of a case
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    /// It was refused, for this reason
    Refused(String),
    /// It was built
    Built(Built),
}

/// Everything that a case built
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Built {
    /// Measures that the program itself gives, by name
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Named>,
    /// The parts at their places in the finished object
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    /// The 3MF files by their paths
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<Within, Told>,
    /// The STEP files by their paths
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub steps: BTreeMap<Within, StepModel>,
    /// A list for `feruscad-check facts`, and what the reference does not keep of it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<Facts>,
    /// What other checkers said about it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<Checked>,
    /// All files with their checksums
    pub files: BTreeMap<Within, Checksum>,
}

/// A list of facts with what the reference made of it. The reference has parts that miss a line of their own request, and
/// such a line cannot be asked of another engine as if it held
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Facts {
    /// The lines
    pub list: String,
    /// Those that do not hold for the reference, in the words of `Judged::missed`
    pub missed: Vec<String>,
}

impl Facts {
    /// Measures the list on the files of a folder. A list with a line that nobody can tell is no reference
    pub fn of(list: String, folder: &Path, limits: &Limits) -> Result<Self, String> {
        let judged = measured(&list, folder, limits)?;
        if !judged.untold.is_empty() {
            return Err(format!("not told: {}", judged.untold.join("; ")));
        }
        Ok(Self {
            list,
            missed: judged.missed,
        })
    }
}

/// What a list of facts finds in a folder
pub(crate) fn measured(list: &str, folder: &Path, limits: &Limits) -> Result<Judged, String> {
    let model = Model::load(folder, limits).map_err(|e| e.to_string())?;
    model.measure(list).map_err(|e| e.to_string())
}

/// What a checker of the reference said about a case. It is kept for reading, and for whoever runs that checker again
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checked {
    /// The checker
    pub by: String,
    /// How many of its facts hold
    pub holds: usize,
    /// Those that do not, which some cases are there for
    pub fails: Vec<String>,
}

/// A part with its bodies
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// Its name
    pub name: String,
    /// Its bodies
    pub bodies: Vec<Body>,
}

/// A body with its measures and some places on its surface
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// Its name, which is that of the part when there is only one
    pub name: String,
    /// What the judge finds
    pub shape: Measured,
    /// Corners and middles of its triangles that are far from each other, in mm
    pub places: Vec<[f64; 3]>,
}

/// A measure with its name
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    /// Its name
    pub name: String,
    /// What it is
    pub is: Quantity,
}

/// A measure whose kind says which limit it is judged by
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Quantity {
    /// In mm3
    Volume(f64),
    /// In mm2
    Area(f64),
    /// In mm
    Length(f64),
    /// In mm
    Distance(f64),
    /// In degrees
    Angle(f64),
    /// The lowest and the highest corner, in mm
    Bounds(Vec<f64>),
    /// A place in mm, or a direction of length 1
    Point(Vec<f64>),
    /// How many
    Count(i64),
    /// Yes or no
    Flag(bool),
    /// Words
    Text(String),
}

/// What the file [`OUTCOME`] in the folder of a case says
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Said {
    /// The case was refused, for this reason
    Refused(String),
    /// It was built, and these are its measures
    Built(Vec<Named>),
}

/// The size of a file and the SHA-256 of its bytes
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checksum {
    /// Its size
    pub bytes: u64,
    /// 64 hexadecimal digits
    pub sha256: String,
}

/// A path that stays inside of a folder, with `/` between its parts
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Within(String);

/// A path that could lead somewhere else
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("\"{0}\" is no path inside of a folder")]
pub struct Outside(String);

impl TryFrom<String> for Within {
    type Error = Outside;

    fn try_from(path: String) -> Result<Self, Outside> {
        let is_plain = |name: &str| {
            !matches!(name, "" | "." | "..") && !name.contains(['\\', '\0']) && !name.contains(':')
        };
        if path.split('/').all(is_plain) {
            Ok(Self(path))
        } else {
            Err(Outside(path))
        }
    }
}

impl From<Within> for String {
    fn from(path: Within) -> Self {
        path.0
    }
}

impl Within {
    /// The path as text
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The path below a folder
    pub fn below(&self, folder: &Path) -> PathBuf {
        folder.join(&self.0)
    }
}

/// Why frozen results cannot be read or made
#[derive(Debug, thiserror::Error)]
pub enum FrozenError {
    /// A file cannot be read or written
    #[error("{}: {source}", path.display())]
    Io {
        /// The file
        path: PathBuf,
        /// What the system says
        source: std::io::Error,
    },
    /// The file is no set of this version
    #[error("{}: {why}", path.display())]
    Broken {
        /// The file
        path: PathBuf,
        /// What is wrong
        why: String,
    },
    /// A folder cannot be looked through
    #[error(transparent)]
    Folder(#[from] Problem),
    /// A file of a case is not what its name says
    #[error("{case}: {why}")]
    Case {
        /// The case
        case: String,
        /// What is wrong
        why: String,
    },
}

impl FrozenError {
    pub(crate) fn io(path: &Path) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.to_owned();
        move |source| Self::Io { path, source }
    }
}

impl Frozen {
    /// A set from its cases, which are sorted
    pub fn new(set: Within, reference: Reference, mut cases: Vec<Case>) -> Self {
        cases.sort_by(|a, b| a.id.cmp(&b.id));
        Self {
            format: FORMAT.to_owned(),
            version: VERSION,
            set,
            reference,
            cases,
        }
    }

    /// Reads a set. Names that come twice, paths that lead out of it and other versions are refused
    pub fn read(path: &Path) -> Result<Self, FrozenError> {
        let broken = |why: String| FrozenError::Broken {
            path: path.to_owned(),
            why,
        };
        let size = path.metadata().map_err(FrozenError::io(path))?.len();
        if size > MOST_BYTES {
            return Err(broken(format!("it has more than {MOST_BYTES} bytes")));
        }
        let text = read_to_string(path).map_err(FrozenError::io(path))?;
        let out: Self = serde_json::from_str(&text).map_err(|e| broken(e.to_string()))?;
        let valid_format = out.format == FORMAT || out.format == FERUS_FORMAT;
        if !valid_format || out.version != VERSION {
            return Err(broken(format!(
                "it is no {FORMAT} or {FERUS_FORMAT} of version {VERSION}"
            )));
        }
        let ids: BTreeSet<&Within> = out.cases.iter().map(|c| &c.id).collect();
        if ids.len() != out.cases.len() || ids.is_empty() {
            return Err(broken("it has no cases, or two of one name".to_owned()));
        }
        Ok(out)
    }

    /// The text of the set, with a line for each case, so that a change shows which case it is in
    pub fn text(&self) -> Result<String, serde_json::Error> {
        let mut out = format!(
            "{{\n\"format\": {},\n\"version\": {},\n\"set\": {},\n\"reference\": {},\n\"cases\": [",
            serde_json::to_string(&self.format)?,
            self.version,
            serde_json::to_string(&self.set)?,
            serde_json::to_string(&self.reference)?,
        );
        for (i, case) in self.cases.iter().enumerate() {
            out += if i == 0 { "\n" } else { ",\n" };
            out += &serde_json::to_string(case)?;
        }
        Ok(out + "\n]\n}\n")
    }
}

impl Checksum {
    /// Reads a file and adds it up
    pub fn of(path: &Path) -> std::io::Result<Self> {
        let mut sum = Sha256::new();
        let bytes = std::io::copy(&mut File::open(path)?, &mut sum)?;
        Ok(Self {
            bytes,
            sha256: sum.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        })
    }
}

impl Said {
    /// Reads what a case says about itself, if it says anything
    pub fn read(folder: &Path) -> Result<Option<Self>, FrozenError> {
        let path = folder.join(OUTCOME);
        let text = match read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(FrozenError::io(&path)(e)),
        };
        let said = serde_json::from_str(&text).map_err(|e| FrozenError::Broken {
            path,
            why: e.to_string(),
        })?;
        Ok(Some(said))
    }
}

impl Built {
    /// Measures everything in the folder of a case
    pub fn of(folder: &Path, id: &str, limits: &Limits) -> Result<Self, FrozenError> {
        let wrong = |why: String| FrozenError::Case {
            case: id.to_owned(),
            why,
        };
        let within =
            |name: &str| Within::try_from(name.to_owned()).map_err(|e| wrong(e.to_string()));
        let unread = |e: ReadError| wrong(e.to_string());
        let mut out = Self {
            values: match Said::read(folder)? {
                Some(Said::Built(values)) => values,
                Some(Said::Refused(why)) => return Err(wrong(format!("it was refused: {why}"))),
                None => Vec::new(),
            },
            ..Self::default()
        };
        let all = listed(folder)?;
        let has = |format| all.values().any(|p| Format::of(p) == Some(format));
        if has(Format::Stl) || has(Format::ThreeMf) {
            let parts = read_parts(folder, limits).map_err(unread)?;
            out.parts = parts
                .into_par_iter()
                .map(|p| Part {
                    name: p.name,
                    bodies: p
                        .bodies
                        .into_iter()
                        .map(|(name, mesh)| Body::of(name, &mesh))
                        .collect(),
                })
                .collect();
        }
        for (name, path) in &all {
            out.files.insert(
                within(name)?,
                Checksum::of(path).map_err(FrozenError::io(path))?,
            );
            match Format::of(path) {
                Some(Format::ThreeMf) => {
                    let told = Told::of(&read_project(path, limits).map_err(unread)?);
                    out.projects.insert(within(name)?, tidy_project(told));
                }
                Some(Format::Step) => {
                    let step =
                        step_file(path, limits).map_err(|e| wrong(format!("{name}: {e}")))?;
                    out.steps.insert(within(name)?, step);
                }
                Some(Format::Stl) | None => {}
            }
        }
        Ok(out)
    }
}

impl Body {
    fn of(name: String, mesh: &Mesh) -> Self {
        Self {
            name,
            shape: tidy_shape(Measured::of(mesh)),
            places: places(mesh),
        }
    }
}

/// Corners and middles of triangles, each far from the others of its kind. A corner of a hole that moved can lie on the
/// surface still, where the middle of a wall does not
fn places(mesh: &Mesh) -> Vec<[f64; 3]> {
    let corners: Vec<Point> = mesh.faces().flatten().collect();
    let middle = |[a, b, c]: [Point; 3]| (a + b + c) * (1.0 / 3.0);
    let middles: Vec<Point> = mesh.faces().map(middle).collect();
    let mut out = spread(corners, CORNERS);
    out.extend(spread(middles, MIDDLES));
    out.iter().map(|p| [p.x, p.y, p.z].map(short)).collect()
}

/// At most so many of the places. Each next one is the farthest from all before it, so they reach every end first
fn spread(mut all: Vec<Point>, most: usize) -> Vec<Point> {
    let key = |p: &Point| [p.x, p.y, p.z];
    all.sort_by(|a, b| key(a).partial_cmp(&key(b)).unwrap_or(Ordering::Equal));
    all.dedup();
    let far2 = |a: Point, b: Point| {
        let d = a - b;
        d.x * d.x + d.y * d.y + d.z * d.z
    };
    let mut nearest = vec![f64::INFINITY; all.len()];
    let (mut out, mut next) = (Vec::with_capacity(most), 0);
    while out.len() < most.min(all.len()) {
        let own = all[next];
        out.push(own);
        let near = nearest.par_iter_mut().zip(&all);
        near.for_each(|(near, &p)| *near = near.min(far2(p, own)));
        next = (0..all.len()).fold(
            0,
            |best, i| if nearest[i] > nearest[best] { i } else { best },
        );
    }
    out
}

/// The shortest number that is the same one in 32 bits, as files have no more
fn short(x: f64) -> f64 {
    (x as f32).to_string().parse().unwrap_or(x)
}

/// Nine digits, which is more than files of 32-bit numbers can tell
fn nine(x: f64) -> f64 {
    format!("{x:.8e}").parse().unwrap_or(x)
}

fn tidy_box(b: Bounds) -> Bounds {
    let point = |p: Point| Point::new(short(p.x), short(p.y), short(p.z));
    Bounds {
        low: point(b.low),
        high: point(b.high),
    }
}

fn tidy_shape(m: Measured) -> Measured {
    Measured {
        bounds: tidy_box(m.bounds),
        area: nine(m.area),
        inside: m.inside.map(|i| Inside {
            volume: nine(i.volume),
            center: Point::new(nine(i.center.x), nine(i.center.y), nine(i.center.z)),
            ..i
        }),
        ..m
    }
}

fn tidy_project(mut told: Told) -> Told {
    for item in &mut told.items {
        item.bounds = tidy_box(item.bounds);
        for body in &mut item.bodies {
            body.shape = tidy_shape(body.shape.clone());
            for area in body.painted.values_mut().chain(body.colored.values_mut()) {
                *area = nine(*area);
            }
        }
    }
    told
}
