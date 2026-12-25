//! A picture of a model for a quick look, before or beside its checks

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use clap::ValueEnum as _;
use feruscad::{Direction, Fault, FaultCode, Look, LookFrom, Looked, Plane, mm};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::args::{Axis, CutAt, LookArgs, ModelArgs, Seen};
use crate::file::put;
use crate::list::shell_word;
use crate::model::{Drawn, Session};
use crate::show::{
    corner, failure, fault_json, fault_text, line, log_json, outcome_text, point, problems_json,
};
use crate::{Answer, End};

/// Where a picture goes that nobody named, which is beside the folders of exports
const FOLDER: &str = "out";

pub fn look(args: &LookArgs) -> Answer {
    draw(args).unwrap_or_else(|refusal| refusal)
}

fn draw(args: &LookArgs) -> Result<Answer, Answer> {
    let session = Session::open(&ModelArgs {
        sizes: args.sizes.clone(),
        values: args.values.clone(),
        variant: args.variant.clone(),
        printer: args.printer.clone(),
        seconds: args.seconds,
        ..ModelArgs::of(args.file.clone(), args.json)
    })?;
    let wanted = Look {
        from: args.view.from(),
        cut: args.cut.map(CutAt::plane),
        explode: args.explode,
        hide: args.hide.clone(),
    };
    let drawn = session.look(&wanted, args.json)?;
    let looked = match &drawn.looked {
        Ok(looked) => looked,
        Err(fault) => return Ok(refused(&drawn, fault, args.json)),
    };
    let path = write(args, &looked.png)?;
    let text = if args.json {
        json(args, &drawn, looked, &path)
    } else {
        text(args, &drawn, looked, &path)
    };
    Ok(Answer {
        text,
        end: End::Done,
    })
}

/// Writes the picture where the caller wants it
fn write(args: &LookArgs, png: &[u8]) -> Result<PathBuf, Answer> {
    let (path, made) = match &args.out {
        Some(path) => (path.clone(), Ok(())),
        None => {
            let mut name = args.file.file_stem().unwrap_or_default().to_os_string();
            if let Some(variant) = &args.variant {
                name.push(format!("-{variant}"));
            }
            name.push("-look.png");
            (Path::new(FOLDER).join(name), fs::create_dir_all(FOLDER))
        }
    };
    made.and_then(|()| put(&path, png)).map_err(|error| {
        let message = format!("{} cannot be written: {error}", path.display());
        let hint = "name a file in a folder that is there with --out";
        failure(Code::UnwritableFile, &message, hint, args.json)
    })?;
    Ok(path)
}

/// There is a design, and no picture of it. A name or a place that it does not have is a slip of the caller
fn refused(drawn: &Drawn<'_>, fault: &Fault, json: bool) -> Answer {
    let is_slip = matches!(
        fault.code,
        FaultCode::UnknownPart | FaultCode::BadOptions | FaultCode::NothingLeft
    );
    let text = if json {
        let mut problems = problems_json(drawn.source, &drawn.outcome);
        problems.push(fault_json(fault));
        line(vec![
            ("ok", Json::Bool(false)),
            ("file", drawn.source.name().into()),
            ("problems", Json::List(problems)),
        ])
    } else {
        let mut out = String::new();
        outcome_text(&mut out, drawn.source, &drawn.outcome);
        fault_text(&mut out, fault);
        out
    };
    Answer {
        text,
        end: if is_slip { End::Failed } else { End::Refused },
    }
}

fn text(args: &LookArgs, drawn: &Drawn<'_>, looked: &Looked, path: &Path) -> String {
    let mut out = format!("{}\n", drawn.printer.text());
    outcome_text(&mut out, drawn.source, &drawn.outcome);
    for part in &looked.parts {
        let (low, high) = (part.bounds.low(), part.bounds.high());
        let _ = writeln!(
            out,
            "shows {}: {} to {}",
            part.name,
            corner(low),
            corner(high)
        );
    }
    for name in &looked.hidden {
        let _ = writeln!(out, "hides {name}");
    }
    for note in &looked.notes {
        let _ = writeln!(out, "note: {note}");
    }
    let mut how = format!("view {}", args.view.name());
    if let Some(cut) = args.cut {
        let _ = write!(how, ", cut at {} = {}", cut.axis.name(), cut.mm);
    }
    if args.explode > 0.0 {
        let _ = write!(how, ", parts {} of the way apart", args.explode);
    }
    let _ = writeln!(
        out,
        "wrote {}, {} x {} pixels: {how}\nA picture checks nothing. Look at the numbers with\n  feruscad check {}",
        path.display(),
        looked.width,
        looked.height,
        shell_word(drawn.source.name())
    );
    out
}

fn json(args: &LookArgs, drawn: &Drawn<'_>, looked: &Looked, path: &Path) -> String {
    let list = |all: Vec<Json>| Json::List(all);
    let parts = looked.parts.iter().map(|part| {
        Json::Object(vec![
            ("name", part.name.as_str().into()),
            ("low_mm", point(part.bounds.low())),
            ("high_mm", point(part.bounds.high())),
        ])
    });
    let cut = args.cut.map(|cut| {
        Json::Object(vec![
            ("axis", cut.axis.name().into()),
            ("at_mm", Json::Number(cut.mm)),
        ])
    });
    let hidden = looked.hidden.iter().map(|own| own.as_str().into());
    let notes = looked.notes.iter().map(|own| own.as_str().into());
    line(vec![
        ("ok", Json::Bool(true)),
        ("file", drawn.source.name().into()),
        ("printer", drawn.printer.json()),
        ("picture", path.display().to_string().into()),
        ("width", looked.width.into()),
        ("height", looked.height.into()),
        ("view", args.view.name().into()),
        ("cut", cut.unwrap_or(Json::Null)),
        ("explode", Json::Number(args.explode)),
        ("parts", list(parts.collect())),
        ("hidden", list(hidden.collect())),
        ("notes", list(notes.collect())),
        (
            "problems",
            list(problems_json(drawn.source, &drawn.outcome)),
        ),
        ("log", log_json(drawn.source, &drawn.outcome)),
    ])
}

impl Seen {
    fn from(self) -> LookFrom {
        match self {
            Self::Front => LookFrom::Front,
            Self::Back => LookFrom::Back,
            Self::Left => LookFrom::Left,
            Self::Right => LookFrom::Right,
            Self::Top => LookFrom::Top,
            Self::Bottom => LookFrom::Bottom,
            Self::Iso => LookFrom::Corner,
            Self::Sheet => LookFrom::Everywhere,
        }
    }

    /// As a caller writes it
    fn name(self) -> String {
        let value = self.to_possible_value().expect("no view is left out");
        value.get_name().to_string()
    }
}

impl CutAt {
    fn plane(self) -> Plane {
        let mut at = [0.0; 3];
        at[self.axis as usize] = self.mm;
        let [x, y, z] = at.map(mm);
        let toward = match self.axis {
            Axis::X => Direction::X,
            Axis::Y => Direction::Y,
            Axis::Z => Direction::Z,
        };
        Plane::facing((x, y, z), toward).expect("a place in reach")
    }
}

impl Axis {
    fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
}
