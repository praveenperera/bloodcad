//! OrcaSlicer in a container without a network, with settings of its own
//!
//! It gets a copy of the file and gives its results into a folder that goes away. It never sees the projects, the settings or the
//! accounts of the person who runs this

use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use bloodcad::Bed;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

/// The version of OrcaSlicer in the image
const VERSION: &str = "2.5.4";
/// What the image is made of. It has no file from here, so no folder goes along
const DOCKERFILE: &str = include_str!("Dockerfile");
/// What a slicing takes at most, as a check does
const MOST_TIME: Duration = Duration::from_secs(120);
/// What the download and the build of the image take at most
const MOST_BUILD_TIME: Duration = Duration::from_secs(1800);
/// What the container takes at most, as a check does
const MOST_MEMORY: &str = "4000000000";
/// How often to look whether a program came to its end
const PAUSE: Duration = Duration::from_millis(20);
/// The most lines of a program that are worth reading
const MOST_LINES: usize = 6;

/// Why there is no sliced file
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// OrcaSlicer did not look at the file, so nothing is known about it
    NotDone(String),
    /// OrcaSlicer does not slice this file
    Refused(String),
}

/// An image with OrcaSlicer that is there
pub struct Orca {
    image: String,
}

/// How a file is sliced
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    /// With so many walls and 15% infill, as most people print
    Usual { walls: u8 },
    /// Every place of a body gets a line, so what stays empty was left out. "Classic" walls and these widths are what most profiles
    /// for a nozzle of 0.4 mm use
    Solid { filaments: u32 },
}

/// What OrcaSlicer tells about a file that it sliced
pub struct Sliced {
    folder: PathBuf,
    /// One for each plate
    pub plates: Vec<PlateTold>,
    pub warnings: Vec<String>,
}

/// What a plate takes
#[derive(Clone, Debug, PartialEq)]
pub struct PlateTold {
    pub grams: f64,
    pub layers: u64,
    /// With the slow speeds that OrcaSlicer takes without a profile of a printer
    pub time: Duration,
    /// The volume of supports and rafts, in mm3
    pub support: f64,
}

/// The file `result.json`
#[derive(Deserialize)]
struct ResultFile {
    return_code: i64,
    #[serde(default)]
    error_string: String,
    #[serde(default)]
    warnings: Vec<Warning>,
}

#[derive(Deserialize)]
struct Warning {
    text: String,
}

/// The file `plate_1.statistics.json`
#[derive(Deserialize)]
struct Statistics {
    summary: Summary,
}

#[derive(Deserialize)]
struct Summary {
    time: f64,
    weight: f64,
    layer_count: u64,
    features: std::collections::BTreeMap<String, Feature>,
}

#[derive(Deserialize)]
struct Feature {
    volume: f64,
}

impl Orca {
    /// Finds the image, or builds it. The first time downloads about 500 MB
    pub fn open() -> Result<Self, Trouble> {
        let hash = Sha256::digest(DOCKERFILE);
        let mut short = String::new();
        for byte in &hash[..6] {
            let _ = write!(short, "{byte:02x}");
        }
        // the tag follows the recipe, so a change to it builds a new image
        let image = format!("bloodcad-orca:{VERSION}-{short}");
        let server = docker(&["version", "--format", "{{.Server.Version}}"]);
        let server = run(server, None, MOST_TIME).map_err(|own| match own {
            Stopped::NotThere => Trouble::NotDone(
                "OrcaSlicer runs in Docker, which is not here. Install it, or leave this step out with --no-slicer".into(),
            ),
            other => other.not_done("Docker"),
        })?;
        if !server.is_good {
            return Err(Trouble::NotDone(format!(
                "Docker does not answer: {}",
                server.last_words()
            )));
        }
        let known = docker(&["image", "inspect", "--format", "{{.Id}}", &image]);
        let known = run(known, None, MOST_TIME).map_err(|own| own.not_done("Docker"))?;
        if known.is_good {
            return Ok(Self { image });
        }
        eprintln!("building the image with OrcaSlicer, which downloads about 500 MB");
        let built = docker(&["build", "--quiet", "--tag", &image, "-"]);
        let built = run(built, Some(DOCKERFILE), MOST_BUILD_TIME)
            .map_err(|own| own.not_done("the build of the image with OrcaSlicer"))?;
        if built.is_good {
            Ok(Self { image })
        } else {
            Err(Trouble::NotDone(format!(
                "the image with OrcaSlicer could not be built: {}",
                built.last_words()
            )))
        }
    }

    /// Opens a file at the places that it gives, slices every plate and leaves the results in a new folder
    pub fn slice(
        &self,
        file: &Path,
        bed: Bed,
        fill: Fill,
        folder: &Path,
    ) -> Result<Sliced, Trouble> {
        let failed = |error: std::io::Error| {
            Trouble::NotDone(format!("a file for OrcaSlicer cannot be written: {error}"))
        };
        let (given, out) = (folder.join("in"), folder.join("out"));
        fs::create_dir_all(&given).map_err(failed)?;
        fs::create_dir_all(&out).map_err(failed)?;
        fs::copy(file, given.join("parts.3mf")).map_err(failed)?;
        let mut spools = Vec::new();
        let settings = [
            ("machine.json".to_string(), machine(bed)),
            ("process.json".to_string(), fill.settings()),
        ];
        let filaments = match fill {
            Fill::Usual { .. } => 0,
            Fill::Solid { filaments } => filaments,
        };
        let filaments = (1..=filaments).map(|slot| {
            let name = format!("filament-{slot}.json");
            spools.push(format!("/in/{name}"));
            (name, filament(slot))
        });
        for (name, own) in settings.into_iter().chain(filaments) {
            fs::write(given.join(name), own.to_string()).map_err(failed)?;
        }
        // a run that takes too long is ended by this name
        let name = format!("bloodcad-{}-{}", std::process::id(), unique(folder));
        let mount = |path: &Path, to: &str| -> Result<String, Trouble> {
            let path = path.canonicalize().map_err(failed)?;
            Ok(format!("type=bind,source={},target={to}", path.display()))
        };
        let given = format!("{},readonly", mount(&given, "/in")?);
        let results = mount(&out, "/out")?;
        // the first process of a container ignores signals that it does not handle, so --init puts one above it that passes them on
        let mut command = docker(&["run", "--rm", "--init", "--name", &name]);
        command.args(["--network", "none", "--cap-drop", "ALL"]);
        command.args(["--security-opt", "no-new-privileges", "--read-only"]);
        command.args(["--tmpfs", "/tmp", "--memory", MOST_MEMORY]);
        if let Some(owner) = owner(&out) {
            command.args(["--user", &owner]);
        }
        command.args(["--mount", &given, "--mount", &results, &self.image]);
        command.args(["/orca/AppRun", "--load-settings"]);
        command.arg("/in/machine.json;/in/process.json");
        if !spools.is_empty() {
            command.args(["--load-filaments", &spools.join(";")]);
        }
        // the command line otherwise lays the parts out anew
        command.args(["--arrange", "0", "--slice", "0", "--outputdir", "/out"]);
        command.args(["--export-statistics", "--export-3mf", "out.3mf"]);
        command.arg("/in/parts.3mf");
        let ran = match run(command, None, MOST_TIME) {
            Ok(ran) => ran,
            Err(stopped) => {
                // the client is gone, and its container is not
                let _ = run(docker(&["kill", &name]), None, MOST_TIME);
                return Err(stopped.not_done("OrcaSlicer"));
            }
        };
        // these are of Docker itself
        if matches!(ran.code, Some(125..=127)) {
            return Err(Trouble::NotDone(format!(
                "OrcaSlicer could not be started: {}",
                ran.last_words()
            )));
        }
        Sliced::read(&out, &ran)
    }
}

impl Fill {
    fn settings(self) -> Value {
        let (walls, infill) = match self {
            Self::Usual { walls } => (walls, "15%"),
            Self::Solid { .. } => (2, "100%"),
        };
        let mut own = json!({
            "type": "process", "name": "check", "from": "User", "instantiation": "true", "version": "2.5.4.0",
            "compatible_printers": ["check printer"], "layer_height": "0.2", "wall_loops": walls.to_string(),
            "sparse_infill_density": infill, "skirt_loops": "0", "brim_type": "no_brim",
        });
        if let Self::Solid { .. } = self {
            for (key, value) in [
                ("sparse_infill_pattern", "zig-zag"),
                ("wall_generator", "classic"),
                ("detect_thin_wall", "0"),
                ("line_width", "0.42"),
                ("outer_wall_line_width", "0.42"),
                ("inner_wall_line_width", "0.45"),
                ("sparse_infill_line_width", "0.45"),
                ("internal_solid_infill_line_width", "0.42"),
                ("top_surface_line_width", "0.42"),
                ("initial_layer_line_width", "0.5"),
            ] {
                own[key] = value.into();
            }
        }
        own
    }
}

/// A printer of our own instead of the ones that OrcaSlicer ships. No skirt or brim, so parts may fill the bed
fn machine(bed: Bed) -> Value {
    let [width, depth, height] = [bed.width, bed.depth, bed.height].map(|own| own.in_mm());
    json!({
        "type": "machine", "name": "check printer", "from": "User", "instantiation": "true", "version": "2.5.4.0",
        "printer_technology": "FFF", "printable_height": height.to_string(), "nozzle_diameter": ["0.4"],
        "printable_area": ["0x0", format!("{width}x0"), format!("{width}x{depth}"), format!("0x{depth}")],
        "use_relative_e_distances": "0",
    })
}

fn filament(slot: u32) -> Value {
    json!({
        "type": "filament", "name": format!("check {slot}"), "from": "User", "instantiation": "true", "version": "2.5.4.0",
        "filament_type": ["PLA"], "filament_diameter": ["1.75"], "compatible_printers": ["check printer"],
    })
}

impl Sliced {
    /// Reads what a run left. A plate without all of its files is an error
    fn read(folder: &Path, ran: &Ran) -> Result<Self, Trouble> {
        let refused =
            |why: String| Trouble::Refused(format!("OrcaSlicer does not slice it: {why}"));
        let text = |name: &str| {
            fs::read_to_string(folder.join(name)).map_err(|error| format!("{name}: {error}"))
        };
        let result = text("result.json")
            .and_then(|own| serde_json::from_str(&own).map_err(|error| error.to_string()));
        // it writes this for a file that it refuses too. Without it the run was ended from outside, such as for its memory, or broke
        // down, and neither says anything about the file
        let result: ResultFile = result.map_err(|error| {
            let words = ran.last_words();
            Trouble::NotDone(format!(
                "OrcaSlicer came to its end without a result, with {}: {words} ({error})",
                ran.code_text()
            ))
        })?;
        if result.return_code != 0 {
            let why = result.error_string.trim();
            return Err(refused(if why.is_empty() {
                format!("code {}, {}", result.return_code, ran.last_words())
            } else {
                why.into()
            }));
        }
        if !ran.is_good {
            return Err(Trouble::NotDone(format!(
                "OrcaSlicer broke off behind its result, with {}: {}",
                ran.code_text(),
                ran.last_words()
            )));
        }
        let project = Self {
            folder: folder.into(),
            plates: Vec::new(),
            warnings: result.warnings.into_iter().map(|own| own.text).collect(),
        };
        let mut plates = Vec::new();
        while folder.join(gcode_name(plates.len())).exists() {
            let name = format!("plate_{}.statistics.json", plates.len() + 1);
            let own = text(&name).and_then(|own| {
                serde_json::from_str::<Statistics>(&own).map_err(|error| format!("{name}: {error}"))
            });
            let own = own.map_err(refused)?.summary;
            let is_support = |name: &str| name.starts_with("Support");
            let supports = own.features.iter().filter(|(name, _)| is_support(name));
            plates.push(PlateTold {
                grams: own.weight,
                layers: own.layer_count,
                time: Duration::try_from_secs_f64(own.time)
                    .map_err(|error| refused(format!("{name}: {error}")))?,
                // a sum of nothing is -0, which would be told as one
                support: 0.0 + supports.map(|(_, own)| own.volume).sum::<f64>(),
            });
        }
        if plates.is_empty() {
            return Err(refused("it gives no G-code".into()));
        }
        Ok(Self { plates, ..project })
    }

    /// The project as OrcaSlicer opened it
    pub fn project(&self) -> PathBuf {
        self.folder.join("out.3mf")
    }

    /// What the printer would do for a plate, by its number from 0
    pub fn gcode(&self, plate: usize) -> Result<String, String> {
        let name = gcode_name(plate);
        fs::read_to_string(self.folder.join(&name)).map_err(|error| format!("{name}: {error}"))
    }
}

fn gcode_name(plate: usize) -> String {
    format!("plate_{}.gcode", plate + 1)
}

/// The last name of a folder, which nobody else has at the same time
fn unique(folder: &Path) -> String {
    let name = folder.as_os_str().to_string_lossy();
    let hash = Sha256::digest(name.as_bytes());
    let mut out = String::new();
    for byte in &hash[..6] {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Who owns a folder, so that the container writes files that this program can take away again
#[cfg(unix)]
fn owner(folder: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    let own = folder.metadata().ok()?;
    Some(format!("{}:{}", own.uid(), own.gid()))
}

/// Docker maps the owner by itself here
#[cfg(not(unix))]
fn owner(_folder: &Path) -> Option<String> {
    None
}

fn docker(arguments: &[&str]) -> Command {
    let mut command = Command::new("docker");
    command.args(arguments);
    command
}

/// What a program that came to its end leaves
struct Ran {
    is_good: bool,
    code: Option<i32>,
    said: String,
}

/// Why a program did not come to its end
enum Stopped {
    NotThere,
    TooLong(Duration),
    Failed(std::io::Error),
}

impl Stopped {
    fn not_done(self, what: &str) -> Trouble {
        Trouble::NotDone(match self {
            Self::NotThere => format!("{what} is not here"),
            Self::TooLong(time) => {
                format!("{what} came to no end in {} s", time.as_secs())
            }
            Self::Failed(error) => format!("{what} could not be run: {error}"),
        })
    }
}

impl Ran {
    fn code_text(&self) -> String {
        match self.code {
            // a container that takes more memory than it may is ended with this one
            Some(137) => "exit code 137, as when it needs more than 4 GB".into(),
            Some(code) => format!("exit code {code}"),
            None => "no exit code".into(),
        }
    }

    /// The end of what it said, as a cause stands there
    fn last_words(&self) -> String {
        let lines = self.said.lines().map(str::trim);
        // each run says this, as there is no desktop in the container
        let lines = lines.filter(|own| !own.is_empty() && !own.contains("XDG_RUNTIME_DIR"));
        let lines: Vec<&str> = lines.collect();
        let first = lines.len().saturating_sub(MOST_LINES);
        if lines.is_empty() {
            "it says no reason".into()
        } else {
            lines[first..].join("; ")
        }
    }
}

/// Runs a program to its end, or ends it when it takes too long
fn run(mut command: Command, input: Option<&str>, most: Duration) -> Result<Ran, Stopped> {
    let started = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child: Child = started.map_err(|error| match error.kind() {
        ErrorKind::NotFound => Stopped::NotThere,
        _ => Stopped::Failed(error),
    })?;
    if let (Some(text), Some(mut to)) = (input, child.stdin.take()) {
        // a program that does not want all of it says so by its exit code
        let _ = to.write_all(text.as_bytes());
    }
    // both are read while the program runs, as it would wait for ever behind a full pipe
    let [out, errors] = [
        child.stdout.take().map(|own| read_all(Box::new(own))),
        child.stderr.take().map(|own| read_all(Box::new(own))),
    ];
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < most => thread::sleep(PAUSE),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Stopped::TooLong(most));
            }
            Err(error) => return Err(Stopped::Failed(error)),
        }
    };
    let said = [out, errors].into_iter().flatten();
    let said: Vec<String> = said.map(|own| own.join().unwrap_or_default()).collect();
    Ok(Ran {
        is_good: status.success(),
        code: status.code(),
        said: said.join("\n"),
    })
}

fn read_all(mut from: Box<dyn std::io::Read + Send>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = from.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{Ran, Sliced, Trouble};

    fn ran(code: i32) -> Ran {
        Ran {
            is_good: code == 0,
            code: Some(code),
            said: "starting\nreading the file".into(),
        }
    }

    /// What a run is taken for that left this result and ended with this code
    fn trouble(result: Option<&str>, code: i32) -> Trouble {
        let folder = tempfile::tempdir().expect("a folder");
        if let Some(text) = result {
            fs::write(folder.path().join("result.json"), text).expect("a file");
        }
        match Sliced::read(folder.path(), &ran(code)) {
            Ok(_) => panic!("{result:?} with {code} is a sliced file"),
            Err(own) => own,
        }
    }

    #[test]
    fn only_a_result_of_the_slicer_speaks_against_the_file() {
        // killed for its memory, broken down, and gone without a word
        for (result, code) in [
            (None, 137),
            (None, 139),
            (None, 0),
            (Some("{\"return_"), 137),
            (Some(r#"{"return_code": 0}"#), 143),
        ] {
            let own = trouble(result, code);
            assert!(
                matches!(&own, Trouble::NotDone(why) if why.contains("reading the file")),
                "{result:?} {code}: {own:?}"
            );
        }
        // its own codes are below zero, so a system tells -100 as 156
        let own = trouble(
            Some(r#"{"return_code": -100, "error_string": "Some objects are outside"}"#),
            156,
        );
        let why = "OrcaSlicer does not slice it: Some objects are outside";
        assert_eq!(own, Trouble::Refused(why.into()));
        let own = trouble(Some(r#"{"return_code": -100}"#), 156);
        let why = "OrcaSlicer does not slice it: code -100, starting; reading the file";
        assert_eq!(own, Trouble::Refused(why.into()));
        // it slices, and there is no plate
        let own = trouble(Some(r#"{"return_code": 0}"#), 0);
        assert!(matches!(own, Trouble::Refused(_)), "{own:?}");
    }
}
