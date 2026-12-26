//! Which printer a model is built for

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use feruscad::{BedMargin, Printer};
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
    /// Whether the margin of the bed is from the command line
    is_margin_given: bool,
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
    /// The printer of [`Self::of`], with the margin of the caller in place of its own
    pub fn new(
        named: Option<&Path>,
        margin: Option<BedMargin>,
        wanted: &For<'_>,
        json: bool,
    ) -> Result<Self, Answer> {
        let found = Self::of(named, wanted, json)?;
        let Some(margin) = margin else {
            return Ok(found);
        };
        let printer = found.printer.with_bed_margin(margin).map_err(|fault| {
            let hint = "give a smaller --bed-margin, or leave it out";
            failure(Code::BadProfile, &fault.reason, hint, json)
        })?;
        Ok(Self {
            printer,
            is_margin_given: true,
            ..found
        })
    }

    /// The printer that the caller names, or that of the folder of the model, or one that nobody has measured
    ///
    /// A profile that is there and cannot be used is an error. With the defaults in its place, parts would fit another printer
    fn of(named: Option<&Path>, wanted: &For<'_>, json: bool) -> Result<Self, Answer> {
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
                    is_margin_given: false,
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
        Ok(Self {
            printer,
            from,
            is_margin_given: false,
        })
    }

    /// One line for a person
    pub fn text(&self) -> String {
        let name = self
            .printer
            .name()
            .map(|own| format!(" {own:?}"))
            .unwrap_or_default();
        let from = match &self.from {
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
        };
        let margin = self.printer.bed_margin();
        if margin.is_zero() && !self.is_margin_given {
            return from;
        }
        let by = if self.is_margin_given {
            " by --bed-margin"
        } else {
            ""
        };
        format!("{from}. The bed keeps {margin} free{by}")
    }

    fn margin_json(&self) -> Json {
        let margin = self.printer.bed_margin();
        let from = if self.is_margin_given {
            "by_caller"
        } else if self.printer.has_own_bed_margin() {
            "profile"
        } else {
            "none"
        };
        Json::Object(vec![
            ("chosen", from.into()),
            ("left_mm", Json::Number(margin.left().in_mm())),
            ("right_mm", Json::Number(margin.right().in_mm())),
            ("front_mm", Json::Number(margin.front().in_mm())),
            ("back_mm", Json::Number(margin.back().in_mm())),
        ])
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
            ("bed_margin", self.margin_json()),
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
