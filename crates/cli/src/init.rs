//! A folder for models, with the profile of a printer

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use feruscad::Printer;
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;
use feruscad_lang::nearest::nearest;

use crate::args::InitArgs;
use crate::file::{create, read, replace};
use crate::list::shell_word;
use crate::new::STARTER;
use crate::presets::{FIRST_LAYER, NOZZLE, PRESETS, Preset, is_untouched, unknown};
use crate::printer::{FILE, profile};
use crate::show::{failure, line};
use crate::{Answer, End};

/// The model of a folder that has none
const MODEL: &str = "starter.fcad";

/// What happened to a file
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Written,
    /// It was as this command had left it, for another printer
    Replaced,
    /// Somebody has it already
    Kept,
    /// The caller does without it
    LeftOut,
}

impl State {
    fn name(self) -> &'static str {
        match self {
            Self::Written => "written",
            Self::Replaced => "replaced",
            Self::Kept => "kept",
            Self::LeftOut => "left_out",
        }
    }
}

pub fn init(args: &InitArgs) -> Answer {
    if args.list {
        return list(args.json);
    }
    set_up(args).unwrap_or_else(|refusal| refusal)
}

/// All printers that `--printer` takes
fn list(json: bool) -> Answer {
    let text = if json {
        let presets = PRESETS.iter().map(|own| {
            let [width, depth, height] = own.bed.map(|mm| usize::from(mm).into());
            Json::Object(vec![
                ("preset", own.id.into()),
                ("name", own.name.into()),
                (
                    "bed_mm",
                    Json::Object(vec![("width", width), ("depth", depth), ("height", height)]),
                ),
                ("nozzle_mm", Json::Number(NOZZLE)),
                ("first_layer_mm", Json::Number(FIRST_LAYER)),
                ("note", Json::text_or_null(own.note)),
            ])
        });
        line(vec![
            ("ok", Json::Bool(true)),
            ("presets", Json::List(presets.collect())),
            ("problems", Json::List(Vec::new())),
        ])
    } else {
        let mut out = String::new();
        for own in &PRESETS {
            let [width, depth, height] = own.bed;
            let bed = format!("{width} x {depth} x {height} mm");
            let _ = write!(out, "{:<15} {:<20} {bed}", own.id, own.name);
            let _ = match own.note {
                Some(note) => writeln!(out, ", {note}"),
                None => writeln!(out),
            };
        }
        let _ = writeln!(
            out,
            "\nAll have a nozzle of {NOZZLE} mm and a first layer of {FIRST_LAYER} mm. Take one with\n  feruscad init --printer {}",
            PRESETS[0].id
        );
        out
    };
    Answer {
        text,
        end: End::Done,
    }
}

fn set_up(args: &InitArgs) -> Result<Answer, Answer> {
    let preset = args.printer.as_deref().map(|own| preset(own, args.json));
    let preset = preset.transpose()?;
    let text = preset.map_or_else(|| unknown().to_string(), Preset::profile);
    let folder = &args.folder;
    // a file in the folder where the caller is needs no folder before it
    let within = if folder == Path::new(".") {
        Path::new("")
    } else {
        folder
    };
    let printer = within.join(FILE);
    let unwritten = |path: &Path, error: &io::Error| {
        let message = format!("{} cannot be written: {error}", path.display());
        let hint = "name a folder that you can write to";
        failure(Code::UnwritableFile, &message, hint, args.json)
    };

    fs::create_dir_all(folder).map_err(|error| unwritten(folder, &error))?;
    // before anything is written, so that a folder is set up whole or not at all
    let first = if args.printer_only {
        None
    } else {
        let first = first_model(folder);
        first.map_err(|error| unwritten(folder, &error))?
    };
    let there = read(&printer).ok();
    let there = there.and_then(|own| String::from_utf8(own).ok());
    let is_same = there.as_ref() == Some(&text);
    let state = match printer.symlink_metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => State::Written,
        _ if !is_same && preset.is_some() && there.is_some_and(|own| is_untouched(&own)) => {
            State::Replaced
        }
        _ => State::Kept,
    };
    match state {
        State::Written => create(&printer, &text),
        State::Replaced => replace(&printer, text.as_bytes()),
        State::Kept | State::LeftOut => Ok(()),
    }
    .map_err(|error| unwritten(&printer, &error))?;
    let used = profile(&printer).map_err(|message| {
        let hint = "it is there already, so it stays as it is. Put it right, or take it away and run this again";
        failure(Code::BadProfile, &message, hint, args.json)
    })?;

    let starter = within.join(MODEL);
    let model = match first {
        _ if args.printer_only => (State::LeftOut, None),
        Some(there) => (State::Kept, Some(within.join(there))),
        None => {
            create(&starter, STARTER).map_err(|error| unwritten(&starter, &error))?;
            (State::Written, Some(starter))
        }
    };
    let done = Ready {
        printer: (state, printer),
        used,
        wanted: preset,
        preset: preset.filter(|_| is_same || state != State::Kept),
        model,
    };
    Ok(Answer {
        text: if args.json {
            done.json(folder)
        } else {
            done.text()
        },
        end: End::Done,
    })
}

fn preset(id: &str, json: bool) -> Result<&'static Preset, Answer> {
    Preset::named(id).ok_or_else(|| {
        let ids: Vec<&str> = PRESETS.iter().map(|own| own.id).collect();
        // half a name means a printer that starts with it, however close another one is
        let near = ids
            .iter()
            .copied()
            .find(|own| !id.is_empty() && own.starts_with(id));
        let near = near.or_else(|| nearest(id, ids.iter().copied()));
        let near = near.map_or(String::new(), |own| format!("write --printer {own}. "));
        let hint = format!(
            "{near}The printers are {}. For any other one leave --printer out, and write its bed into {FILE}",
            ids.join(", ")
        );
        let message = format!("there is no printer {id:?}");
        failure(Code::BadCommand, &message, &hint, json)
    })
}

/// A model that is in a folder already, the first by its name
fn first_model(folder: &Path) -> io::Result<Option<PathBuf>> {
    let mut all = Vec::new();
    for entry in folder.read_dir()? {
        let entry = entry?;
        let name = PathBuf::from(entry.file_name());
        if name.extension().is_some_and(|own| own == "fcad") && entry.path().is_file() {
            all.push(name);
        }
    }
    Ok(all.into_iter().min())
}

/// A folder that is set up
struct Ready {
    printer: (State, PathBuf),
    /// The printer as a model in the folder gets it
    used: Printer,
    /// The one that the caller named
    wanted: Option<&'static Preset>,
    /// The same, unless another profile is there and stays
    preset: Option<&'static Preset>,
    model: (State, Option<PathBuf>),
}

impl Ready {
    fn text(&self) -> String {
        let (state, path) = &self.printer;
        let path = path.display().to_string();
        let name = self.used.name().unwrap_or("a printer without a name");
        let bed = self.used.bed();
        let bed = format!("{} x {} x {}", bed.width, bed.depth, bed.height);
        let mut out = match state {
            State::Written => format!("wrote {path}: {name}, bed {bed}\n"),
            State::Replaced => {
                format!("replaced {path}, which nobody had changed: {name}, bed {bed}\n")
            }
            State::Kept | State::LeftOut => {
                format!("{path} is there already, and it stays as it is: {name}, bed {bed}\n")
            }
        };
        if let (Some(wanted), None) = (self.wanted, self.preset) {
            let _ = writeln!(
                out,
                "  it is not that of {}. Take it away and run this again to get that one",
                wanted.id
            );
        }
        if let Some(note) = self.preset.and_then(|own| own.note) {
            let _ = writeln!(out, "  the bed is {note}");
        }
        match &self.model {
            (State::Written, Some(model)) => {
                let _ = writeln!(out, "wrote {}, a box with a lid", model.display());
            }
            (_, Some(model)) => {
                let _ = writeln!(out, "{} is there, so no model was added", model.display());
            }
            (_, None) => {}
        }
        // the plate cannot tell what a printer is set to or has room for
        let is_known = |own: &String| own.starts_with("bed_mm") || own.ends_with("height_mm");
        let (known, measured): (Vec<_>, Vec<_>) =
            self.used.defaults().into_iter().partition(is_known);
        if !known.is_empty() {
            let _ = writeln!(
                out,
                "These are defaults. Write those of your printer into {path}: {}",
                known.join(", ")
            );
        }
        if !measured.is_empty() {
            let _ = writeln!(
                out,
                "These are defaults, as nobody has measured them on your printer: {}. Measure them with the plate of\n  {}",
                measured.join(", "),
                self.calibrate()
            );
        }
        if let Some(check) = self.check() {
            let _ = writeln!(out, "Look at the model with\n  {check}");
        }
        out
    }

    fn json(&self, folder: &Path) -> String {
        let (state, path) = &self.printer;
        let path_json = |own: &Path| Json::from(own.display().to_string());
        let bed = self.used.bed();
        let mm = |own: feruscad::Length| Json::Number(own.in_mm());
        let defaults = self.used.defaults().into_iter().map(Json::from);
        let (model_state, model) = &self.model;
        let next = [Some(self.calibrate()), self.check()];
        line(vec![
            ("ok", Json::Bool(true)),
            ("folder", path_json(folder)),
            (
                "printer",
                Json::Object(vec![
                    ("file", path_json(path)),
                    ("state", state.name().into()),
                    ("preset", Json::text_or_null(self.preset.map(|own| own.id))),
                    ("name", Json::text_or_null(self.used.name())),
                    (
                        "bed_mm",
                        Json::Object(vec![
                            ("width", mm(bed.width)),
                            ("depth", mm(bed.depth)),
                            ("height", mm(bed.height)),
                        ]),
                    ),
                    ("unmeasured", Json::List(defaults.collect())),
                ]),
            ),
            (
                "model",
                Json::Object(vec![
                    ("file", model.as_deref().map_or(Json::Null, path_json)),
                    ("state", model_state.name().into()),
                ]),
            ),
            (
                "next",
                Json::List(next.into_iter().flatten().map(Json::from).collect()),
            ),
            ("problems", Json::List(Vec::new())),
        ])
    }

    /// The plate has to fit on this bed too, and it takes no profile by itself
    fn calibrate(&self) -> String {
        let printer = shell_word(&self.printer.1.display().to_string());
        format!("feruscad calibrate --printer {printer}")
    }

    fn check(&self) -> Option<String> {
        let model = self.model.1.as_ref()?.display().to_string();
        Some(format!("feruscad check {}", shell_word(&model)))
    }
}
