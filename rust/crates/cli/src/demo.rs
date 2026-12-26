//! A finished example for somebody who has no model yet

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, ErrorKind, IsTerminal as _};
use std::path::{Path, PathBuf};
use std::process::{Command as Program, Stdio};

use feruscad::Verified;
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::args::{DemoArgs, ModelArgs};
use crate::file::{create, read};
use crate::list::shell_word;
use crate::model::{Done, Files, Judged, Scope, Session, Wanted};
use crate::show::{
    Command, corner, counts_json, failure, in_ms, line, ms, pieces_json, with_warnings,
};
use crate::{Answer, End};

/// A clamp for a tube, which the tests of the language build too
pub const MODEL: &str = include_str!(env!("DEMO"));

/// What its files are called
const NAME: &str = "tube-clamp";

/// The viewer among the files of an export
const VIEWER: &str = "viewer.html";

pub fn demo(args: &DemoArgs) -> Answer {
    make(args).unwrap_or_else(|refusal| refusal)
}

fn make(args: &DemoArgs) -> Result<Answer, Answer> {
    let unwritten = |what: &str, error: &io::Error| {
        let message = format!("{what} cannot be written: {error}");
        let hint = "name a folder that you can write to with --to";
        failure(Code::UnwritableFile, &message, hint, args.json)
    };
    let folder = match &args.to {
        Some(folder) => fs::create_dir_all(folder).map(|()| folder.clone()),
        // nobody else has it, and it stays when the program ends
        None => tempfile::Builder::new()
            .prefix("feruscad-demo-")
            .tempdir()
            .map(tempfile::TempDir::keep),
    };
    let folder = folder.map_err(|error| {
        let folder = args.to.clone().unwrap_or_else(env::temp_dir);
        unwritten(&folder.display().to_string(), &error)
    })?;
    let file = folder.join(NAME).with_extension("fcad");
    let shown = file.display().to_string();
    match create(&file, MODEL) {
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {
            // that of an earlier demo is as good as a new one
            if !read(&file).is_ok_and(|there| there == MODEL.as_bytes()) {
                let message = format!("{shown} is there already, and it stays as it is");
                let hint = "take another folder with --to";
                return Err(failure(Code::UnwritableFile, &message, hint, args.json));
            }
        }
        done => done.map_err(|error| unwritten(&shown, &error))?,
    }

    let session = Session::open(&ModelArgs {
        out: Some(folder.join("out").join(NAME)),
        ..ModelArgs::of(file.clone(), args.json)
    })?;
    let step = folder.join(NAME).with_extension("step");
    let (all, end) = session.export(&Wanted {
        scope: Scope::Export(feruscad::LayoutPolicy::Preserve),
        step: Some(&step),
    });
    let Some(made) = Made::of(&folder, &file, &all) else {
        // a printer.json in the folder can have a bed that is too small
        return Ok(session.answer(session.results(all), Command::Export, args.json, end));
    };
    let is_opened = !args.no_open && !args.json && has_screen() && open(&made.viewer);
    Ok(Answer {
        text: if args.json {
            made.json(is_opened)
        } else {
            made.text(is_opened)
        },
        end: End::Done,
    })
}

/// A demo with all of its files
struct Made<'a> {
    folder: &'a Path,
    model: &'a Path,
    viewer: PathBuf,
    done: &'a Done<'a>,
    verified: &'a Verified,
    files: &'a Files,
}

impl<'a> Made<'a> {
    /// Nothing if a check does not hold or a file was not written
    fn of(folder: &'a Path, model: &'a Path, all: &'a [Done<'a>]) -> Option<Self> {
        let [done] = all else {
            return None;
        };
        let Judged::Verified(verified) = &done.build.judged else {
            return None;
        };
        let written = done.written.as_ref()?;
        Some(Self {
            folder,
            model,
            viewer: written.folder.join(VIEWER),
            done,
            verified,
            files: written.result.as_ref().ok()?,
        })
    }

    fn out(&self) -> &Path {
        &self.done.run.out
    }

    fn text(&self, is_opened: bool) -> String {
        let model = self.model.display().to_string();
        let mut out = format!(
            "wrote {model}, a clamp of two halves for a tube, with {} sizes to change\n",
            self.done.build.outcome.checked.inputs.len()
        );
        for piece in self.verified.pieces() {
            let _ = writeln!(out, "  {}: size {}", piece.name, corner(piece.size));
        }
        let report = self.verified.report();
        let _ = writeln!(
            out,
            "all {} checks hold{}. Built in {}, verified in {}",
            report.answers.len(),
            with_warnings(report.tally().warnings),
            ms(self.done.build.outcome.run_time),
            ms(self.done.build.verify_time)
        );
        let _ = writeln!(
            out,
            "wrote {} files for a slicer into {}",
            self.files.export.files.len(),
            self.out().display()
        );
        if let Some(step) = &self.files.step {
            let _ = writeln!(out, "wrote {} for a CAD program", step.path.display());
        }
        let _ = writeln!(
            out,
            "{} {}\n  #cut=y:0 or #explode=0.5 behind its address shows the inside",
            if is_opened { "opened" } else { "viewer" },
            self.viewer.display()
        );
        let _ = writeln!(
            out,
            "Change a size with\n  feruscad check {} tube=32mm",
            shell_word(&model)
        );
        out
    }

    fn json(&self, is_opened: bool) -> String {
        let path = |own: &Path| Json::from(own.display().to_string());
        let files = self.files.export.files.iter();
        let step = self.files.step.as_ref();
        line(vec![
            ("ok", Json::Bool(true)),
            ("folder", path(self.folder)),
            ("model", path(self.model)),
            ("viewer", path(&self.viewer)),
            ("opened", Json::Bool(is_opened)),
            ("out", path(self.out())),
            ("files", Json::List(files.map(|own| path(own)).collect())),
            ("step", step.map_or(Json::Null, |own| path(&own.path))),
            ("pieces", pieces_json(self.verified.pieces())),
            ("counts", counts_json(self.verified.report())),
            ("build_ms", in_ms(self.done.build.outcome.run_time)),
            ("verify_ms", in_ms(self.done.build.verify_time)),
            ("problems", Json::List(Vec::new())),
        ])
    }
}

/// Whether somebody sits in front of a screen of this machine
fn has_screen() -> bool {
    let is_set = |name: &str| env::var_os(name).is_some_and(|own| !own.is_empty());
    can_open_viewer(io::stdout().is_terminal(), is_set)
}

fn can_open_viewer(is_terminal: bool, is_set: impl Fn(&str) -> bool) -> bool {
    let has_display = !cfg!(all(unix, not(target_os = "macos")))
        || is_set("DISPLAY")
        || is_set("WAYLAND_DISPLAY");
    let is_remote = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
        .into_iter()
        .any(&is_set);
    is_terminal && has_display && !is_set("CI") && !is_remote
}

/// Hands a file to the browser of the system, without waiting for it
fn open(file: &Path) -> bool {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    // some of them take no path from the folder where the caller is
    let file = std::path::absolute(file).unwrap_or_else(|_| file.into());
    Program::new(program)
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::can_open_viewer;

    #[test]
    fn only_a_local_terminal_opens_the_viewer() {
        assert!(can_open_viewer(true, |name| name == "DISPLAY"));
        assert!(!can_open_viewer(false, |name| name == "DISPLAY"));
        for remote in ["CI", "SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"] {
            assert!(
                !can_open_viewer(true, |name| name == "DISPLAY" || name == remote),
                "{remote}"
            );
        }
    }
}
