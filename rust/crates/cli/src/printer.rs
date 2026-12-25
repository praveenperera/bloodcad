//! Which printer a model is built for

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use feruscad::Printer;
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::Answer;
use crate::file::read;
use crate::show::failure;

/// The profile that is used without a word of the caller, if it lies beside the model
pub const FILE: &str = "printer.json";

/// The printer of a run
pub struct Chosen {
    pub printer: Printer,
    from: Origin,
}

/// What a printer is wanted for
pub enum For<'a> {
    /// A model in this folder
    Model(&'a Path),
    /// The plate that measures it
    Plate,
}

/// Who chose a printer
enum Origin {
    /// The caller names its profile
    Caller(PathBuf),
    /// Its profile lies beside the model
    Beside(PathBuf),
    /// There is no profile, so all values are defaults
    Defaults,
    /// The part is there to find a profile out, so nobody looked for one and all values are defaults
    ToMeasure,
}

impl Chosen {
    /// The printer that the caller names, or that of the folder of the model, or one that nobody has measured
    ///
    /// A profile that is there and cannot be used is an error. With the defaults in its place, parts would fit another printer
    pub fn new(named: Option<&Path>, wanted: &For<'_>, json: bool) -> Result<Self, Answer> {
        let from = match (named, wanted) {
            (Some(path), _) => Origin::Caller(path.into()),
            (None, For::Plate) => Origin::ToMeasure,
            (None, For::Model(folder)) => {
                let path = folder.join(FILE);
                // also a link that leads nowhere is meant to be a profile
                match path.symlink_metadata() {
                    Err(error) if error.kind() == ErrorKind::NotFound => Origin::Defaults,
                    _ => Origin::Beside(path),
                }
            }
        };
        let (path, hint) = match &from {
            Origin::Defaults | Origin::ToMeasure => {
                return Ok(Self {
                    printer: Printer::unmeasured(),
                    from,
                });
            }
            Origin::Caller(path) => (
                path,
                "name the JSON file of a printer, or leave out --printer",
            ),
            Origin::Beside(path) => (
                path,
                "it lies beside the model, so it is used by itself. Put it right, or name another one with --printer",
            ),
        };
        let printer =
            profile(path).map_err(|message| failure(Code::BadProfile, &message, hint, json))?;
        Ok(Self { printer, from })
    }

    /// One line for a person
    pub fn text(&self) -> String {
        let name = self
            .printer
            .name()
            .map(|own| format!(" {own:?}"))
            .unwrap_or_default();
        match &self.from {
            Origin::Caller(path) => format!("printer{name} from {}", path.display()),
            Origin::Beside(path) => {
                format!(
                    "printer{name} from {}, which lies beside the model",
                    path.display()
                )
            }
            Origin::Defaults => {
                format!("printer with defaults, as no {FILE} lies beside the model")
            }
            Origin::ToMeasure => {
                "printer with defaults, as this plate is there to measure it".into()
            }
        }
    }

    pub fn json(&self) -> Json {
        let (chosen, path) = match &self.from {
            Origin::Caller(path) => ("by_caller", Some(path)),
            Origin::Beside(path) => ("beside_model", Some(path)),
            Origin::Defaults | Origin::ToMeasure => ("defaults", None),
        };
        Json::Object(vec![
            ("chosen", chosen.into()),
            (
                "file",
                Json::text_or_null(path.map(|own| own.display().to_string())),
            ),
            ("name", Json::text_or_null(self.printer.name())),
        ])
    }
}

/// Reads a profile, or says what is wrong with it
pub fn profile(path: &Path) -> Result<Printer, String> {
    let name = path.display();
    let bytes = read(path).map_err(|error| format!("{name} cannot be read: {error}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{name} is no text in UTF-8"))?;
    Printer::parse(&text).map_err(|fault| format!("{name}: {}: {}", fault.subject, fault.reason))
}
