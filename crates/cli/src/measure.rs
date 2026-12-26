//! How large the parts in a file are, how thin their walls and gaps get, and how two of them stand to each other

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use feruscad::{
    Area, Budget, Face, Fault, FaultCode, FileUnit, Length, MeshFile, Point3, Solid, StepFile,
    Surface, Volume,
};
use feruscad_kernel::{Closest, Interference, Span, Taper, Thinnest};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use feruscad_lang::{Limits, without_noise};

use crate::args::MeasureArgs;
use crate::file::read;
use crate::show::{failure, failure_of, file_hint, line, point};
use crate::{Answer, End};

/// Where round surfaces meet, their facets can leave ledges smaller than this, in mm². No printer makes them
const LEDGE: f64 = 0.01;

/// The formats that name their unit nowhere
const WITHOUT_UNIT: [&str; 2] = ["stl", "obj"];

/// A solid of a file with what was measured
struct Measured {
    file: PathBuf,
    /// Its name in the file. Only some formats have one
    name: String,
    solid: Solid,
    thinnest: Thinnest,
    gap: Option<Span>,
    /// What it has by its shape, if somebody asked
    features: Option<Vec<String>>,
    faces: Option<Faces>,
}

/// The faces of a solid that a printer can make
struct Faces {
    all: Vec<Face>,
    /// How many smaller ones are left out
    ledges: usize,
}

pub fn measure(args: &MeasureArgs) -> Answer {
    // a file comes from elsewhere, so it gets no more than a model does
    let limits = Limits::default();
    let budget = Budget::new().time(limits.time).triangles(limits.triangles);
    let mut parts = Vec::new();
    for path in &args.files {
        let bytes = match read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                let message = format!("{} cannot be read: {error}", path.display());
                let hint = "name an STL, 3MF, OBJ, GLB or STEP file";
                return failure(Code::MissingFile, &message, hint, args.json);
            }
        };
        match budget.run(|| measured(path, &bytes, args)) {
            Ok(more) => parts.extend(more),
            Err(fault) => return unmeasured(&fault, path, args.json),
        }
    }
    let between = match &parts[..] {
        [first, second] => match budget.run(|| between(&first.solid, &second.solid)) {
            Ok(found) => Between::Measured(found),
            Err(fault) => return unmeasured(&fault, &second.file, args.json),
        },
        // whoever names two files wants to know it
        more if args.files.len() > 1 => Between::TooMany(more.len()),
        _ => Between::NotAsked,
    };
    let text = if args.json {
        line(vec![
            ("ok", Json::Bool(true)),
            (
                "parts",
                Json::List(parts.iter().map(Measured::to_json).collect()),
            ),
            ("between", between.to_json()),
        ])
    } else {
        let mut out = String::new();
        for part in &parts {
            part.text(&mut out);
        }
        between.text(&mut out);
        out
    };
    Answer {
        text,
        end: End::Done,
    }
}

/// What is known about how two parts stand to each other
enum Between {
    /// The caller named one file, which has no two parts
    NotAsked,
    Measured(Interference),
    /// The files have so many parts that nobody can tell which two are meant
    TooMany(usize),
}

impl Between {
    fn text(&self, out: &mut String) {
        match *self {
            Self::NotAsked => {}
            Self::Measured(found) => between_text(out, found),
            Self::TooMany(parts) => {
                let _ = writeln!(out, "distance: not known, as {}", too_many(parts));
            }
        }
    }

    fn to_json(&self) -> Json {
        match *self {
            Self::NotAsked => Json::Null,
            Self::Measured(found) => between_json(found),
            Self::TooMany(parts) => Json::Object(vec![
                ("state", "unknown".into()),
                ("distance_mm", Json::Null),
                ("reason", too_many(parts).into()),
            ]),
        }
    }
}

fn too_many(parts: usize) -> String {
    format!(
        "it goes between two parts and these files have {parts}. Name two files with one part each, such as those in the folder `assembled` of an export"
    )
}

fn unmeasured(fault: &Fault, path: &Path, json: bool) -> Answer {
    let usual = "it takes STL, 3MF, OBJ, GLB and STEP files whose parts are closed";
    let hint = file_hint(fault, usual);
    let message = format!("{}: {fault}", path.display());
    failure_of(fault.code.as_str(), &message, &hint, json)
}

/// Why nothing is known about the walls of a solid
pub fn walls_stopped() -> Fault {
    let reason = "it has so many triangles that measuring its walls took too long";
    Fault::new(FaultCode::OverBudget, "thinnest wall", reason)
}

fn measured(path: &Path, bytes: &[u8], args: &MeasureArgs) -> Result<Vec<Measured>, Fault> {
    let measure = |(name, solid): (String, Solid)| {
        let kernel = solid.kernel();
        Ok(Measured {
            file: path.into(),
            name,
            thinnest: kernel
                .thinnest(Taper::STANDARD)
                .map_err(|_| walls_stopped())?,
            gap: kernel
                .narrowest_gap(Taper::STANDARD)
                .map_err(|_| walls_stopped())?,
            features: match args.features {
                true => Some(solid.features()?.iter().map(ToString::to_string).collect()),
                false => None,
            },
            faces: match args.faces {
                true => Some(Faces::of(&solid)?),
                false => None,
            },
            solid,
        })
    };
    solids(path, bytes)?.into_iter().map(measure).collect()
}

/// The solids of a file with their names
fn solids(path: &Path, bytes: &[u8]) -> Result<Vec<(String, Solid)>, Fault> {
    let file = match ending(path).as_str() {
        "stl" => MeshFile::stl(bytes, FileUnit::Millimeter)?,
        "obj" => MeshFile::obj(bytes, FileUnit::Millimeter)?,
        "3mf" => MeshFile::threemf(bytes)?,
        "glb" => MeshFile::glb(bytes)?,
        "step" | "stp" => {
            let file = StepFile::read(bytes)?;
            // each body once, however often the file puts it somewhere
            let bodies = file.bodies();
            return bodies
                .map(|own| Ok((own.name().into(), own.solid()?)))
                .collect();
        }
        _ => {
            let reason = "its name does not end in .stl, .3mf, .obj, .glb or .step";
            return Err(Fault::new(FaultCode::BadFile, "file", reason));
        }
    };
    let mut out = Vec::new();
    for part in file.parts() {
        out.extend(
            part.solids()?
                .into_iter()
                .map(|own| (part.name().to_string(), own)),
        );
    }
    if out.is_empty() {
        let reason = "it has no part that prints";
        return Err(Fault::new(FaultCode::BadFile, "file", reason));
    }
    Ok(out)
}

fn ending(path: &Path) -> String {
    let ending = path.extension().unwrap_or_default();
    ending.to_string_lossy().to_ascii_lowercase()
}

impl Faces {
    fn of(solid: &Solid) -> Result<Self, Fault> {
        let mut all = solid.topology()?.faces();
        let before = all.len();
        all.retain(|own| own.area().in_mm2() >= LEDGE);
        Ok(Self {
            ledges: before - all.len(),
            all,
        })
    }
}

impl Measured {
    fn text(&self, out: &mut String) {
        let file = self.file.display();
        let _ = match self.name.as_str() {
            "" => writeln!(out, "{file}"),
            name => writeln!(out, "{file} {name}"),
        };
        if WITHOUT_UNIT.contains(&ending(&self.file).as_str()) {
            out.push_str("  read in mm, as the format names no unit\n");
        }
        let bounds = self.solid.bounds();
        let _ = writeln!(
            out,
            "  size: {}, from {} to {}\n  volume: {}",
            place(bounds.size()),
            place(bounds.low()),
            place(bounds.high()),
            volume(self.solid.volume())
        );
        let _ = writeln!(out, "  thinnest wall: {}", span(self.thinnest.wall));
        if let Some(edge) = self.thinnest.edge {
            let _ = writeln!(out, "  a sharp edge at {}", place(edge.from.into()));
        }
        let _ = writeln!(out, "  narrowest gap: {}", span(self.gap));
        if let Some(features) = &self.features {
            out.push_str(if features.is_empty() {
                "  no features\n"
            } else {
                "  features:\n"
            });
            for own in features {
                let _ = writeln!(out, "    {}", without_noise(own));
            }
        }
        if let Some(faces) = &self.faces {
            out.push_str("  faces:\n");
            for own in &faces.all {
                let _ = writeln!(out, "    {}, {}", face(own), area(own.area()));
            }
            if faces.ledges > 0 {
                let _ = writeln!(
                    out,
                    "    and {} below {LEDGE}mm2, between the facets of round ones",
                    faces.ledges
                );
            }
        }
    }

    fn to_json(&self) -> Json {
        let bounds = self.solid.bounds();
        let features = self.features.as_ref().map(|all| {
            let texts = all.iter().map(|own| without_noise(own).into());
            Json::List(texts.collect())
        });
        let faces = self.faces.as_ref().map(|faces| {
            let row = |own: &Face| {
                Json::Object(vec![
                    ("text", face(own).into()),
                    ("center_mm", point(own.center())),
                    ("area_mm2", Json::Number(own.area().in_mm2())),
                ])
            };
            Json::List(faces.all.iter().map(row).collect())
        });
        let ledges = self.faces.as_ref().map(|own| Json::from(own.ledges));
        Json::Object(vec![
            ("file", self.file.display().to_string().into()),
            ("name", self.name.as_str().into()),
            ("size_mm", point(bounds.size())),
            ("low_mm", point(bounds.low())),
            ("high_mm", point(bounds.high())),
            ("volume_mm3", Json::Number(self.solid.volume().in_mm3())),
            ("thinnest_wall", span_json(self.thinnest.wall)),
            ("sharp_edge", span_json(self.thinnest.edge)),
            ("narrowest_gap", span_json(self.gap)),
            ("features", features.unwrap_or(Json::Null)),
            ("faces", faces.unwrap_or(Json::Null)),
            ("smaller_faces", ledges.unwrap_or(Json::Null)),
        ])
    }
}

fn between(first: &Solid, second: &Solid) -> Result<Interference, Fault> {
    let found = first.kernel().interference(second.kernel(), 0.0);
    found.map_err(|error| {
        Fault::new(
            FaultCode::Undecided,
            "distance",
            format!("nobody can tell how the two parts stand to each other: {error}"),
        )
    })
}

/// How two parts stand to each other. A distance alone does not tell, since a part inside of another one has one too
fn between_text(out: &mut String, found: Interference) {
    let apart = |own: Closest| {
        format!(
            "{} from {} to {}",
            length(own.distance),
            place(own.first.into()),
            place(own.second.into())
        )
    };
    let _ = match found {
        Interference::Clear(own) | Interference::Tight(own) => {
            writeln!(out, "distance: {}", apart(own))
        }
        Interference::Touching(at) => {
            writeln!(out, "distance: 0mm, they touch at {}", place(at.into()))
        }
        Interference::Overlapping(shared) => {
            let shared = volume(Volume::mm3(shared));
            writeln!(out, "distance: none, they share {shared} of material")
        }
        Interference::Unknown(own) => writeln!(
            out,
            "distance: not known. Their surfaces are {}, and nothing tells whether one part lies inside of the other",
            apart(own)
        ),
    };
}

fn between_json(found: Interference) -> Json {
    let apart = |state: &'static str, own: Closest| {
        vec![
            ("state", state.into()),
            ("distance_mm", Json::Number(own.distance)),
            ("first_mm", point(own.first.into())),
            ("second_mm", point(own.second.into())),
        ]
    };
    Json::Object(match found {
        Interference::Clear(own) | Interference::Tight(own) => apart("apart", own),
        Interference::Touching(at) => {
            let at = at.into();
            vec![
                ("state", "touching".into()),
                ("distance_mm", Json::Number(0.0)),
                ("first_mm", point(at)),
                ("second_mm", point(at)),
            ]
        }
        Interference::Overlapping(shared) => vec![
            ("state", "overlapping".into()),
            ("shared_mm3", Json::Number(shared)),
        ],
        Interference::Unknown(own) => apart("unknown", own),
    })
}

/// A length with up to four digits behind the point, as a file rounds its points to about 0.00001 mm
fn length(mm: f64) -> String {
    without_noise(&Length::mm(rounded(mm)).to_string())
}

fn area(own: Area) -> String {
    Area::mm2(rounded(own.in_mm2())).to_string()
}

fn volume(own: Volume) -> String {
    Volume::mm3(rounded(own.in_mm3())).to_string()
}

/// To four digits, and never the negative zero
pub fn rounded(own: f64) -> f64 {
    (own * 1e4).round() / 1e4 + 0.0
}

fn place(at: Point3) -> String {
    let [x, y, z] = [at.x, at.y, at.z].map(|own| rounded(own.in_mm()));
    format!("({x}, {y}, {z}) mm")
}

pub fn span(own: Option<Span>) -> String {
    match own {
        None => "none, as no two faces lie across from each other".into(),
        Some(own) => format!(
            "{} from {} to {}",
            length(own.size),
            place(own.from.into()),
            place(own.to.into())
        ),
    }
}

pub fn span_json(own: Option<Span>) -> Json {
    own.map_or(Json::Null, |own| {
        Json::Object(vec![
            ("size_mm", Json::Number(own.size)),
            ("from_mm", point(own.from.into())),
            ("to_mm", point(own.to.into())),
        ])
    })
}

/// A face with what a description of it would ask for
fn face(own: &Face) -> String {
    let side = |hollow: bool, inner: &'static str, outer: &'static str| {
        if hollow { inner } else { outer }
    };
    let around = |axis: feruscad::Axis| {
        format!(
            "axis through {} along {}",
            place(axis.through),
            axis.direction
        )
    };
    match own.surface() {
        Surface::Flat(plane) => {
            format!(
                "flat, faces {}, middle {}",
                plane.normal(),
                place(own.center())
            )
        }
        Surface::Cylinder {
            axis,
            radius,
            hollow,
        } => format!(
            "{}, radius {}, {}",
            side(hollow, "hole or inner round", "outer round"),
            length(radius.in_mm()),
            around(axis)
        ),
        Surface::Cone {
            axis,
            half_angle,
            hollow,
        } => format!(
            "{}, {}deg between axis and side, tip {}, opens along {}",
            side(hollow, "hollow cone", "cone"),
            rounded(half_angle.in_degrees()),
            place(axis.through),
            axis.direction
        ),
        Surface::Sphere {
            center,
            radius,
            hollow,
        } => format!(
            "{}, radius {}, around {}",
            side(hollow, "hollow ball", "ball"),
            length(radius.in_mm()),
            place(center)
        ),
        Surface::Torus {
            axis,
            ring,
            tube,
            hollow,
        } => format!(
            "{}, radius {}, tube {}, {}",
            side(hollow, "hollow ring", "ring"),
            length(ring.in_mm()),
            length(tube.in_mm()),
            around(axis)
        ),
        Surface::Turned { axis } => {
            format!(
                "curve turned around {}, middle {}",
                around(axis),
                place(own.center())
            )
        }
        Surface::Free => format!("curved, middle {}", place(own.center())),
    }
}
