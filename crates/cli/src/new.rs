//! A new model that somebody turns into their own

use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use feruscad::{FaultCode, Name};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::args::NewArgs;
use crate::crash::will_write;
use crate::show::{failure, failure_of, line};
use crate::{Answer, End};

/// A box with a lid, which the tests of the language build too
pub const STARTER: &str = include_str!("../../../models/starter.fcad");

/// How a model is called
const ENDING: &str = "fcad";

pub fn new(args: &NewArgs) -> Answer {
    let Some(path) = path_of(&args.name) else {
        let message = format!(
            "{:?} is no name for a model",
            args.name.display().to_string()
        );
        let hint = "its files are named after it, so it has lowercase letters, digits and single dashes, and starts with a letter, such as cable-clip";
        return failure_of(FaultCode::BadName.as_str(), &message, hint, args.json);
    };
    let shown = path.display().to_string();
    if let Err(error) = write(&path) {
        let (message, hint) = match error.kind() {
            ErrorKind::AlreadyExists => (
                format!("{shown} is there already, and it stays as it is"),
                "take another name",
            ),
            _ => (
                format!("{shown} cannot be written: {error}"),
                "name a file in a folder that is there",
            ),
        };
        return failure(Code::UnwritableFile, &message, hint, args.json);
    }
    let text = if args.json {
        line(vec![
            ("ok", Json::Bool(true)),
            ("file", shown.into()),
            ("problems", Json::List(Vec::new())),
        ])
    } else {
        format!(
            "wrote {shown}, a box with a lid. Turn it into your own part, and look at it with\n  feruscad check {shown}\n"
        )
    };
    Answer {
        text,
        end: End::Done,
    }
}

/// The file of a model by its name, with or without the ending
fn path_of(name: &Path) -> Option<PathBuf> {
    let stem = match name.extension() {
        Some(ending) if ending == ENDING => name.file_stem()?,
        Some(_) => return None,
        None => name.file_name()?,
    };
    Name::new(stem.to_str()?).ok()?;
    Some(name.with_extension(ENDING))
}

/// Writes the model, unless something of this name is there. What stops halfway leaves nothing behind
fn write(path: &Path) -> std::io::Result<()> {
    will_write(path, STARTER.as_bytes());
    let mut file = File::create_new(path)?;
    file.write_all(STARTER.as_bytes()).inspect_err(|_| {
        let _ = fs::remove_file(path);
    })
}
