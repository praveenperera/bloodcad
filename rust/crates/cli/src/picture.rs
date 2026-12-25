//! One picture of a model for a quick look, without its checks and without a browser

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use feruscad::{Direction, FaultCode, LookOptions, Looked, Name, Plane, Point3, mm};
use feruscad_lang::diagnostic::Code;
use feruscad_lang::json::Json;

use crate::args::{AxisArg, CutArg, LookArgs, ModelArgs};
use crate::file::put_bytes;
use crate::list::shell_word;
use crate::model::Session;
use crate::show::{Command, failure, fault_json, fault_text, in_ms, line, log_json, log_text, ms};
use crate::{Answer, End};

pub fn look(args: &LookArgs) -> Answer {
    look_at(args).unwrap_or_else(|refusal| refusal)
}

fn look_at(args: &LookArgs) -> Result<Answer, Answer> {
    let json = args.json;
    let model = ModelArgs {
        file: args.file.clone(),
        sizes: args.sizes.clone(),
        values: args.values.clone(),
        variant: args.variant.clone(),
        printer: args.printer.clone(),
        except: Vec::new(),
        out: None,
        seconds: args.seconds,
        json,
    };
    let session = Session::open(&model)?;
    session.only_one("look", json)?;
    let refuse = |results| session.answer(results, Command::Check, json, End::Refused);
    if let Some(results) = session.no_sizes() {
        return Err(refuse(results));
    }
    let (design, outcome) = session
        .design_alone(&session.runs()[0])
        .map_err(|no_design| refuse(*no_design))?;

    let start = Instant::now();
    let looked = session.budget().run(|| {
        design.look(&LookOptions {
            side: args.view.side(),
            cut: args.cut.map(plane).transpose()?,
            explode: args.explode,
            hide: args.hide.clone(),
        })
    });
    let time = start.elapsed();
    let source = session.source();
    let problems = &outcome.checked.problems;
    let looked = match looked {
        Ok(looked) => looked,
        Err(fault) => {
            // an option that does not go with the model is no fault of the model
            let end = match fault.code {
                FaultCode::UnknownPart | FaultCode::OutOfRange | FaultCode::BadOptions => {
                    End::Failed
                }
                _ => End::Refused,
            };
            let text = if json {
                line(vec![
                    ("ok", Json::Bool(false)),
                    ("file", source.name().into()),
                    ("problems", Json::List(vec![fault_json(&fault)])),
                ])
            } else {
                let mut out = String::new();
                fault_text(&mut out, &fault);
                out
            };
            return Err(Answer { text, end });
        }
    };

    let path = args.out.clone().unwrap_or_else(|| usual_path(&args.file));
    let shown = path.display().to_string();
    write(&path, &looked.png).map_err(|error| {
        let message = format!("{shown} cannot be written: {error}");
        let hint = "name another file with --out";
        failure(Code::UnwritableFile, &message, hint, json)
    })?;

    let text = if json {
        line(vec![
            ("ok", Json::Bool(true)),
            ("file", source.name().into()),
            ("printer", session.printer().json()),
            ("picture", shown.into()),
            ("width", looked.width.into()),
            ("height", looked.height.into()),
            ("view", args.view.name().into()),
            ("views", texts(looked.views)),
            ("cut", args.cut.map_or(Json::Null, cut_json)),
            ("explode", Json::Number(args.explode)),
            ("parts", texts(names(&looked.parts))),
            ("hidden", texts(names(&looked.hidden))),
            ("notes", texts(looked.notes)),
            (
                "problems",
                Json::List(problems.iter().map(|own| own.to_json(source)).collect()),
            ),
            ("log", log_json(source, &outcome.log)),
            ("build_ms", in_ms(outcome.run_time)),
            ("draw_ms", in_ms(time)),
        ])
    } else {
        let mut out = format!("{}\n", session.printer().text());
        log_text(&mut out, source, &outcome.log);
        for problem in problems {
            let _ = writeln!(out, "{}", problem.render(source));
        }
        looked_text(&mut out, &shown, &looked);
        let _ = writeln!(
            out,
            "ok, built in {}, drawn in {}. No check ran, and `feruscad check {}` runs them",
            ms(outcome.run_time),
            ms(time),
            shell_word(source.name())
        );
        out
    };
    Ok(Answer {
        text,
        end: End::Done,
    })
}

fn looked_text(out: &mut String, shown: &str, looked: &Looked) {
    let Looked { width, height, .. } = looked;
    let _ = writeln!(out, "wrote {shown}, {width} x {height} pixels");
    for view in &looked.views {
        let _ = writeln!(out, "view {view}");
    }
    let _ = writeln!(out, "parts {}", names(&looked.parts).join(", "));
    if !looked.hidden.is_empty() {
        let _ = writeln!(out, "hidden {}", names(&looked.hidden).join(", "));
    }
    for note in &looked.notes {
        let _ = writeln!(out, "note: {note}");
    }
}

fn names(all: &[Name]) -> Vec<String> {
    all.iter().map(ToString::to_string).collect()
}

fn texts(all: Vec<String>) -> Json {
    Json::List(all.into_iter().map(Json::from).collect())
}

fn cut_json(cut: CutArg) -> Json {
    Json::Object(vec![
        ("axis", cut.axis.name().into()),
        ("at_mm", Json::Number(cut.at)),
    ])
}

/// The plane of a cut, which faces the side that a sheet takes away: right, front or top
fn plane(cut: CutArg) -> feruscad::Result<Plane> {
    let [x, y, z] = AxisArg::ALL.map(|own| mm(if own == cut.axis { cut.at } else { 0.0 }));
    let normal = match cut.axis {
        AxisArg::X => Direction::X,
        AxisArg::Y => -Direction::Y,
        AxisArg::Z => Direction::Z,
    };
    Plane::facing(Point3::new(x, y, z), normal)
}

/// Beside the folder of an export and not in it, as that one holds only what an export wrote
fn usual_path(model: &Path) -> PathBuf {
    let stem = model.file_stem().unwrap_or_default().to_string_lossy();
    Path::new("out").join(format!("{stem}-look.png"))
}

fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent().filter(|own| !own.as_os_str().is_empty()) {
        fs::create_dir_all(folder)?;
    }
    put_bytes(path, bytes)
}
