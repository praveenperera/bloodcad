//! A finished part to look at, from its model to the files of an export

use std::fmt::Write as _;
use std::fs;
use std::io::{self, IsTerminal as _};
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::time::Instant;

use feruscad::{Design, Tally};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::args::{DemoArgs, ExportArgs, ModelArgs, usual_seconds};
use crate::file::{create, read};
use crate::list::shell_word;
use crate::model::{Files, Judged, Results, Session, results_of};
use crate::show::{Command, failure, in_ms, line, ms};
use crate::{Answer, End};

/// The part, which the tests of the language build too
const CLAMP: &str = include_str!("../../../models/clamp.fcad");
const NAME: &str = "clamp";
/// The page that shows it in a browser
const VIEWER: &str = "viewer.html";

pub fn demo(args: &DemoArgs) -> Answer {
    make(args).unwrap_or_else(|refusal| refusal)
}

fn make(args: &DemoArgs) -> Result<Answer, Answer> {
    let start = Instant::now();
    let json = args.json;
    let folder = folder(args.to.as_deref()).map_err(|(path, error)| {
        let message = format!("{} cannot be made: {error}", path.display());
        let hint = "name a folder that you can write to with --to";
        failure(Code::UnwritableFile, &message, hint, json)
    })?;
    let model = folder.join(NAME).with_extension("fcad");
    write_model(&model, json)?;

    let out = folder.join("out").join(NAME);
    let export = ExportArgs {
        model: ModelArgs {
            file: model.clone(),
            sizes: Vec::new(),
            values: None,
            variant: None,
            printer: None,
            except: Vec::new(),
            out: Some(out.clone()),
            seconds: usual_seconds(),
            json,
        },
        anew: false,
        step: Some(folder.join(NAME).with_extension("step")),
    };
    let session = Session::open(&export.model)?;
    let (results, end) = results_of(&session, &export)?;
    // a profile beside the model can have a bed that is too small, which the usual answer tells
    let shown = match &results {
        Results::One(done) if end == End::Done => match (&done.build.judged, &done.written) {
            (Judged::Verified(verified), Some(written)) => written
                .result
                .as_ref()
                .ok()
                .map(|files| (verified.design(), verified.report().tally(), files)),
            _ => None,
        },
        _ => None,
    };
    let Some((design, tally, files)) = shown else {
        return Err(session.answer(results, Command::Export, json, end));
    };
    let viewer = out.join(VIEWER);
    // an export goes on without a page that it cannot write, and says so in a note
    let viewer = viewer.is_file().then_some(viewer);
    let is_opened = match &viewer {
        Some(viewer) if !args.no_open && !json && has_screen() => open(viewer),
        _ => false,
    };
    let shown = Shown {
        model: &model,
        out: &out,
        viewer: viewer.as_deref(),
        is_opened,
        design,
        tally,
        files,
        session: &session,
        start,
    };
    Ok(Answer {
        text: if json { shown.json() } else { shown.text() },
        end: End::Done,
    })
}

/// The folder of the caller, or a new one that stays when the program ends
fn folder(named: Option<&Path>) -> Result<PathBuf, (PathBuf, io::Error)> {
    match named {
        Some(path) => fs::create_dir_all(path)
            .map(|()| path.to_path_buf())
            .map_err(|error| (path.to_path_buf(), error)),
        None => tempfile::Builder::new()
            .prefix("feruscad-demo-")
            .tempdir()
            .map(tempfile::TempDir::keep)
            .map_err(|error| (std::env::temp_dir(), error)),
    }
}

/// Writes the model. One that somebody made another part of stays theirs
fn write_model(path: &Path, json: bool) -> Result<(), Answer> {
    let shown = path.display().to_string();
    match create(path, CLAMP) {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => {
            let message = format!("{shown} cannot be written: {error}");
            let hint = "name a folder that you can write to with --to";
            return Err(failure(Code::UnwritableFile, &message, hint, json));
        }
    }
    if read(path).is_ok_and(|own| own == CLAMP.as_bytes()) {
        return Ok(());
    }
    let message = format!("{shown} is there already and is another model, so it stays as it is");
    let hint = format!(
        "name another folder with --to, or build that model with `feruscad export {}`",
        shell_word(&shown)
    );
    Err(failure(Code::UnwritableFile, &message, &hint, json))
}

/// Whether somebody sits before this, so that a browser is of use
fn has_screen() -> bool {
    let is_set = |name: &str| std::env::var_os(name).is_some_and(|own| !own.is_empty());
    let has_display = !cfg!(all(unix, not(target_os = "macos")))
        || is_set("DISPLAY")
        || is_set("WAYLAND_DISPLAY");
    io::stdout().is_terminal() && !is_set("CI") && !is_set("SSH_CONNECTION") && has_display
}

/// Hands a file to the browser of the system, and does not wait for it
fn open(path: &Path) -> bool {
    let mut opener = if cfg!(target_os = "macos") {
        process::Command::new("open")
    } else if cfg!(windows) {
        process::Command::new("explorer")
    } else {
        process::Command::new("xdg-open")
    };
    // `explorer` takes no path with the slashes of others
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let quiet = opener
        .arg(plain_path(&path))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    quiet.spawn().is_ok()
}

/// The path without the start that only the system itself reads, as `canonicalize` gives it on Windows
fn plain_path(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .map_or_else(|| path.to_path_buf(), PathBuf::from)
}

/// All that a demo has to tell
struct Shown<'a> {
    model: &'a Path,
    out: &'a Path,
    viewer: Option<&'a Path>,
    is_opened: bool,
    design: &'a Design,
    tally: Tally,
    files: &'a Files,
    session: &'a Session,
    start: Instant,
}

impl Shown<'_> {
    fn parts(&self) -> Vec<String> {
        let parts = self.design.parts().iter();
        parts.map(|own| own.name().to_string()).collect()
    }

    fn step(&self) -> Option<String> {
        let step = self.files.step.as_ref()?;
        Some(step.path.display().to_string())
    }

    fn text(&self) -> String {
        let mut out = String::new();
        let model = self.model.display().to_string();
        let folder = self.out.display();
        let parts = self.parts();
        let Tally {
            holds, warnings, ..
        } = self.tally;
        let _ = writeln!(out, "{}", self.session.printer().text());
        let _ = writeln!(
            out,
            "model   {model}, a pipe clamp of {} parts: {}",
            parts.len(),
            parts.join(", ")
        );
        let _ = writeln!(out, "checks  {holds} hold, {warnings} warn, 0 fail");
        let _ = writeln!(
            out,
            "files   {folder}, with 3MF, STL and pictures: {} files",
            self.files.export.files.len()
        );
        if let Some(step) = self.step() {
            let _ = writeln!(out, "step    {step}, for a CAD program");
        }
        for note in &self.files.export.notes {
            let _ = writeln!(out, "note    {note}");
        }
        if let Some(viewer) = self.viewer {
            let what = if self.is_opened {
                "which opens in your browser"
            } else {
                "to open in any browser"
            };
            let _ = writeln!(out, "viewer  {}, {what}", viewer.display());
        }
        let _ = writeln!(
            out,
            "\nok, in {}. Change a size and look again:\n  feruscad export {} pipe=32mm --out {}",
            ms(self.start.elapsed()),
            shell_word(&model),
            shell_word(&folder.to_string())
        );
        out
    }

    fn json(&self) -> String {
        let texts = |all: Vec<String>| Json::List(all.into_iter().map(Json::from).collect());
        let export = &self.files.export;
        let files = export.files.iter().map(|own| own.display().to_string());
        line(vec![
            ("ok", Json::Bool(true)),
            ("file", self.model.display().to_string().into()),
            ("printer", self.session.printer().json()),
            ("parts", texts(self.parts())),
            (
                "counts",
                Json::Object(vec![
                    ("holds", self.tally.holds.into()),
                    ("warnings", self.tally.warnings.into()),
                    ("excepted", self.tally.excepted.into()),
                    ("open", self.tally.open.into()),
                ]),
            ),
            ("folder", self.out.display().to_string().into()),
            ("files", texts(files.collect())),
            ("step", Json::text_or_null(self.step())),
            (
                "viewer",
                Json::text_or_null(self.viewer.map(|own| own.display().to_string())),
            ),
            ("opened", Json::Bool(self.is_opened)),
            ("total_ms", in_ms(self.start.elapsed())),
            ("notes", texts(export.notes.clone())),
            ("problems", Json::List(Vec::new())),
        ])
    }
}
