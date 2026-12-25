//! A folder to make parts in: the profile of a printer, and a model to begin with

use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use feruscad::{Fit, Printer};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use feruscad_lang::nearest::nearest;

use crate::args::InitArgs;
use crate::file::create;
use crate::list::shell_word;
use crate::new::STARTER;
use crate::printer::{FILE, profile};
use crate::show::{failure, line};
use crate::{Answer, End};

/// What the maker of a printer says about it. Nothing here was measured on one
struct Preset {
    name: &'static str,
    /// What reports call it
    printer: &'static str,
    /// Width, depth and height in mm
    bed: [f64; 3],
    /// What the size leaves out
    note: Option<&'static str>,
}

/// The nozzle that all of them come with, in mm
const NOZZLE: f64 = 0.4;
/// The first layer that slicers take for it, in mm. It is a setting, and no size that comes out of a print
const FIRST_LAYER: f64 = 0.2;

const PRESETS: [Preset; 10] = [
    Preset::new("bambu-a1", "Bambu Lab A1", [256.0, 256.0, 256.0]),
    Preset::new("bambu-a1-mini", "Bambu Lab A1 mini", [180.0, 180.0, 180.0]),
    Preset::new("bambu-p1s", "Bambu Lab P1S", [256.0, 256.0, 256.0]),
    Preset::new("bambu-x1c", "Bambu Lab X1 Carbon", [256.0, 256.0, 256.0]),
    Preset {
        note: Some(
            "this is what both nozzles reach. One alone reaches farther, so change bed_mm for that",
        ),
        ..Preset::new("bambu-h2d", "Bambu Lab H2D", [300.0, 320.0, 325.0])
    },
    Preset::new("prusa-mk4", "Prusa MK4", [250.0, 210.0, 220.0]),
    Preset::new("prusa-core-one", "Prusa CORE One", [250.0, 220.0, 270.0]),
    Preset::new("prusa-mini", "Prusa MINI", [180.0, 180.0, 180.0]),
    Preset {
        note: Some(
            "this is the smallest of its three sizes. For one of 300 or 350 mm, change bed_mm",
        ),
        ..Preset::new("voron-2.4", "Voron 2.4", [250.0, 250.0, 220.0])
    },
    Preset::new("ender-3", "Creality Ender-3", [220.0, 220.0, 250.0]),
];

impl Preset {
    const fn new(name: &'static str, printer: &'static str, bed: [f64; 3]) -> Self {
        Self {
            name,
            printer,
            bed,
            note: None,
        }
    }

    fn bed_text(&self) -> String {
        let [width, depth, height] = self.bed;
        format!("{width} x {depth} x {height} mm")
    }

    /// The profile. It leaves out fits and allowances, as a value that stands in one counts as measured
    fn profile(&self) -> String {
        let [width, depth, height] = self.bed;
        let name = format!("{}, {NOZZLE} mm nozzle", self.printer);
        format!(
            r#"{{
  "format": "kit-printer",
  "version": 1,
  "name": "{name}",
  "bed_mm": {{ "width": {width}, "depth": {depth}, "height": {height} }},
  "first_layer": {{ "height_mm": {FIRST_LAYER} }}
}}
"#
        )
    }

    fn json(&self) -> Json {
        Json::Object(vec![
            ("preset", self.name.into()),
            ("printer", self.printer.into()),
            ("bed_mm", bed_json(self.bed)),
            ("nozzle_mm", Json::Number(NOZZLE)),
            ("first_layer_height_mm", Json::Number(FIRST_LAYER)),
            ("note", Json::text_or_null(self.note)),
        ])
    }
}

/// The profile of a printer that nobody named. All of its values are defaults
const UNKNOWN: &str = r#"{
  "format": "kit-printer",
  "version": 1,
  "name": "my printer"
}
"#;

/// The model of a folder that has none
const MODEL: &str = "starter.fcad";

pub fn init(args: &InitArgs) -> Answer {
    if args.list {
        return listed(args.json);
    }
    let preset = match args.printer.as_deref().map(preset_of).transpose() {
        Ok(preset) => preset,
        Err((message, hint)) => return failure(Code::BadCommand, &message, &hint, args.json),
    };
    let made = Made::in_folder(args, preset);
    made.map_or_else(
        |(path, error)| {
            let message = format!("{} cannot be written: {error}", path.display());
            let hint = "name a folder that you can write to";
            failure(Code::UnwritableFile, &message, hint, args.json)
        },
        |made| Answer {
            text: if args.json { made.json() } else { made.text() },
            end: End::Done,
        },
    )
}

fn preset_of(name: &str) -> Result<&'static Preset, (String, String)> {
    PRESETS.iter().find(|own| own.name == name).ok_or_else(|| {
        let names = || PRESETS.iter().map(|own| own.name);
        let all = names().collect::<Vec<_>>().join(", ");
        let near = nearest(name, names());
        let near = near.map_or(String::new(), |own| format!("write --printer {own}. "));
        (
            format!("there is no printer preset {name:?}"),
            format!(
                "{near}The presets are {all}. For any other printer leave out --printer, and put the size of its bed into {FILE}"
            ),
        )
    })
}

/// What came of a file
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Written,
    /// It was there before, so it stays as it is
    Kept,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Kept => "kept",
        }
    }
}

/// A folder that is ready for parts
struct Made {
    preset: Option<&'static Preset>,
    profile: (PathBuf, State),
    /// What the profile says now, or why nobody can read it. One that stays may be of any kind
    printer: Result<Printer, String>,
    /// The starter, or a model that was there before. None if the caller wants only a profile
    model: Option<(PathBuf, State)>,
}

impl Made {
    fn in_folder(
        args: &InitArgs,
        preset: Option<&'static Preset>,
    ) -> Result<Self, (PathBuf, io::Error)> {
        let folder = args.folder.clone().unwrap_or_default();
        let at = |path: &Path| {
            let path = path.to_path_buf();
            move |error| (path, error)
        };
        if !folder.as_os_str().is_empty() {
            fs::create_dir_all(&folder).map_err(at(&folder))?;
        }
        let path = folder.join(FILE);
        let text = preset.map_or_else(|| UNKNOWN.to_string(), Preset::profile);
        let state = write_new(&path, &text).map_err(at(&path))?;
        let printer = profile(&path);
        let model = if args.printer_only {
            None
        } else {
            Some(match model_in(&folder).map_err(at(&folder))? {
                Some(path) => (path, State::Kept),
                None => {
                    let path = folder.join(MODEL);
                    let state = write_new(&path, STARTER).map_err(at(&path))?;
                    (path, state)
                }
            })
        };
        Ok(Self {
            preset,
            profile: (path, state),
            printer,
            model,
        })
    }

    fn files(&self) -> impl Iterator<Item = &(PathBuf, State)> {
        [&self.profile].into_iter().chain(&self.model)
    }

    /// What somebody has to know who does not look into the profile
    fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        let (path, state) = &self.profile;
        let shown = path.display();
        if let (State::Kept, Some(preset)) = (state, self.preset) {
            // the same command twice leaves nothing to say
            let is_same =
                Printer::parse(&preset.profile()).ok().as_ref() == self.printer.as_ref().ok();
            if !is_same {
                notes.push(format!(
                    "{shown} was there already, so it does not have the preset {}. For that one, move the file away and run this again",
                    preset.name
                ));
            }
        } else if let Some(note) = self.preset.and_then(|own| own.note) {
            notes.push(note.into());
        }
        match &self.printer {
            Ok(printer) => {
                if self.preset.is_none() && *state == State::Written {
                    notes.push(format!(
                        "no printer was named, so all sizes in {shown} are defaults. `feruscad init --list` has the printers with a preset"
                    ));
                }
                let open = printer.defaults();
                if !open.is_empty() {
                    // a profile that was there may have some of them
                    let what = if unmeasured().iter().all(|own| open.contains(own)) {
                        format!(
                            "nobody has measured the clearances of this printer, so careful defaults stand in for them: {}",
                            clearances(printer)
                        )
                    } else {
                        format!(
                            "nobody has measured {}, so they are defaults",
                            open.join(", ")
                        )
                    };
                    notes.push(format!(
                        "{what}. Before a fit matters, measure your printer with `feruscad calibrate --printer {}`",
                        shell_word(&shown.to_string())
                    ));
                }
            }
            Err(why) => notes.push(format!(
                "{why}. No model beside it can be built until you put it right"
            )),
        }
        notes
    }

    fn text(&self) -> String {
        let mut out = String::new();
        for (path, state) in self.files() {
            let path = path.display();
            let _ = match state {
                State::Written => writeln!(out, "wrote {path}"),
                State::Kept => writeln!(out, "kept {path}, which was there already"),
            };
        }
        if let Ok(printer) = &self.printer {
            let bed = printer.bed();
            let [width, depth, height] =
                [bed.width, bed.depth, bed.height].map(feruscad::Length::in_mm);
            let name = printer.name().unwrap_or("without a name");
            let layer = printer.first_layer().in_mm();
            let _ = writeln!(
                out,
                "printer {name}: bed {width} x {depth} x {height} mm, first layer {layer} mm"
            );
        }
        for note in self.notes() {
            let _ = writeln!(out, "note {note}");
        }
        if let Some((path, _)) = &self.model {
            let path = shell_word(&path.display().to_string());
            let _ = writeln!(out, "next: feruscad check {path}");
        }
        out
    }

    fn json(&self) -> String {
        let files = self.files().map(|(path, state)| {
            Json::Object(vec![
                ("file", path.display().to_string().into()),
                ("state", state.name().into()),
            ])
        });
        let printer = self.printer.as_ref().map_or(Json::Null, |own| {
            let bed = own.bed();
            let bed = [bed.width, bed.depth, bed.height].map(feruscad::Length::in_mm);
            Json::Object(vec![
                ("name", Json::text_or_null(own.name())),
                ("bed_mm", bed_json(bed)),
                (
                    "first_layer_height_mm",
                    Json::Number(own.first_layer().in_mm()),
                ),
                ("unmeasured", texts(own.defaults())),
            ])
        });
        line(vec![
            ("ok", Json::Bool(true)),
            (
                "preset",
                Json::text_or_null(self.preset.map(|own| own.name)),
            ),
            ("printer", printer),
            ("files", Json::List(files.collect())),
            (
                "model",
                Json::text_or_null(
                    self.model
                        .as_ref()
                        .map(|(path, _)| path.display().to_string()),
                ),
            ),
            ("notes", texts(self.notes())),
            ("problems", Json::List(Vec::new())),
        ])
    }
}

/// The clearances that a design gets from this printer
fn clearances(printer: &Printer) -> String {
    let fits = Fit::ALL.map(|fit| format!("{fit} {} mm", printer.gap(fit).in_mm()));
    let hole = printer.hole(feruscad::mm(0.0)).in_mm();
    let spread = printer.first_layer_spread().in_mm();
    format!(
        "{} on each side, {hole} mm across a round hole, and {spread} mm for a first layer that spreads",
        fits.join(", ")
    )
}

fn bed_json([width, depth, height]: [f64; 3]) -> Json {
    Json::Object(vec![
        ("width", Json::Number(width)),
        ("depth", Json::Number(depth)),
        ("height", Json::Number(height)),
    ])
}

fn texts(all: Vec<String>) -> Json {
    Json::List(all.into_iter().map(Json::from).collect())
}

/// What every preset leaves open, as a run with it says too
fn unmeasured() -> Vec<String> {
    Printer::parse(&PRESETS[0].profile()).map_or(Vec::new(), |own| own.defaults())
}

fn listed(json: bool) -> Answer {
    let text = if json {
        line(vec![
            ("ok", Json::Bool(true)),
            (
                "presets",
                Json::List(PRESETS.iter().map(Preset::json).collect()),
            ),
            ("unmeasured", texts(unmeasured())),
            ("problems", Json::List(Vec::new())),
        ])
    } else {
        let mut out = String::new();
        for own in &PRESETS {
            let _ = writeln!(
                out,
                "{:<15} {:<20} bed {}",
                own.name,
                own.printer,
                own.bed_text()
            );
        }
        out.push('\n');
        for own in &PRESETS {
            if let Some(note) = own.note {
                let _ = writeln!(out, "{}: {note}", own.name);
            }
        }
        let _ = writeln!(
            out,
            "Each has a {NOZZLE} mm nozzle and a first layer of {FIRST_LAYER} mm. The beds are those that the makers name. No preset has a measured fit:\n`feruscad calibrate` writes the plate that finds out those of your own printer\nnext: feruscad init --printer {}",
            PRESETS[0].name
        );
        out
    };
    Answer {
        text,
        end: End::Done,
    }
}

/// The first model of a folder by its name. Older ones end in .bcad
fn model_in(folder: &Path) -> io::Result<Option<PathBuf>> {
    // the folder where the command runs has no name
    let own = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let mut first: Option<PathBuf> = None;
    for entry in own.read_dir()? {
        let name = PathBuf::from(entry?.file_name());
        let is_model = name
            .extension()
            .is_some_and(|end| end == "fcad" || end == "bcad");
        if is_model && first.as_ref().is_none_or(|own| name < *own) {
            first = Some(name);
        }
    }
    Ok(first.map(|name| folder.join(name)))
}

/// Writes a file unless something of this name is there
fn write_new(path: &Path, text: &str) -> io::Result<State> {
    match create(path, text) {
        Ok(()) => Ok(State::Written),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(State::Kept),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_preset_is_a_profile_whose_clearances_nobody_has_measured() {
        for own in &PRESETS {
            let printer = Printer::parse(&own.profile()).unwrap();
            let bed = printer.bed();
            let bed = [bed.width, bed.depth, bed.height].map(feruscad::Length::in_mm);
            assert_eq!(bed, own.bed, "{}", own.name);
            let name = format!("{}, 0.4 mm nozzle", own.printer);
            assert_eq!(printer.name(), Some(name.as_str()));
            // a value in a profile counts as measured, so none of these may stand in one
            assert_eq!(
                printer.defaults(),
                [
                    "fits_mm.press",
                    "fits_mm.snug",
                    "fits_mm.sliding",
                    "fits_mm.loose",
                    "hole_allowance_mm",
                    "first_layer.relief_mm"
                ]
            );
            let usual = Printer::unmeasured();
            assert!(Fit::ALL.iter().all(|&f| printer.gap(f) == usual.gap(f)));
        }
        let unknown = Printer::parse(UNKNOWN).unwrap();
        assert_eq!(unknown.defaults(), Printer::unmeasured().defaults());
    }
}
