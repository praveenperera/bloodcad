//! Everything before a print: all checks, the files as another program reads them, the ends of the ranges, and OrcaSlicer

mod cover;
mod gcode;
mod orca;
mod same;

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::panic::resume_unwind;
use std::path::Path;
use std::thread;

use feruscad::{Bed, File, PrintedPiece, Verified};
use feruscad_check::{Limits, check_parts, read_project};
use feruscad_lang::json::Json;

use self::orca::{Fill, Orca, PlateTold, Sliced, Trouble};
use crate::args::ReadyArgs;
use crate::certificate::Certified;
use crate::ends::MOST_BUILDS;
use crate::model::{
    Build, Done, EndsTried, Judged, ReadyFiles, Run, Scope, Session, Wanted, Written, make_all,
    write_all,
};
use crate::new::STARTER;
use crate::show::{Command, counted};
use crate::{Answer, End};

/// What was found out about the files of a design, before any was written
pub struct Checked {
    /// The file for OrcaSlicer, in the folder of the export
    pub project: String,
    /// What another program finds in the files of the parts
    files: Looked,
    slicing: Slicing,
    /// Files that somebody changed while this ran, so that the checks were about something else
    changed: Vec<String>,
    /// The model is still the one that `feruscad new` writes
    is_starter: bool,
}

/// Whether another program saw the files of the parts
enum Looked {
    /// It could not get them, so nobody knows
    NotDone(String),
    Done(FilesTold),
}

#[derive(Default)]
struct FilesTold {
    notes: Vec<String>,
    faults: Vec<String>,
}

/// What OrcaSlicer says
enum Slicing {
    /// The caller does without
    LeftOut,
    /// It did not look, so nobody knows
    NotDone(String),
    /// It does not open or slice the file
    Refused(String),
    Done(Look),
}

/// What came of a file that OrcaSlicer sliced
struct Look {
    walls: u8,
    plates: Vec<PlateTold>,
    /// Parts that are not as the file has them, and places that no plastic covers
    problems: Vec<String>,
    hanging: Vec<Hanging>,
    notes: Vec<String>,
}

/// A part that OrcaSlicer would print in the air
struct Hanging {
    part: String,
    what: String,
    /// The model says itself whether the part gets supports
    is_settled: bool,
}

/// What passed checks allow
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    /// It can be printed
    Ready,
    /// Nobody turned the starter into a part yet
    Starter,
    /// OrcaSlicer did not see it, as the caller asked
    NotSliced,
}

impl Checked {
    /// Nothing, unless every single check passed
    pub fn pass(&self) -> Option<Pass> {
        if self.is_refused() || !self.changed.is_empty() {
            return None;
        }
        match (&self.files, &self.slicing) {
            (Looked::NotDone(_), _) | (_, Slicing::NotDone(_) | Slicing::Refused(_)) => None,
            (_, Slicing::LeftOut) => Some(Pass::NotSliced),
            (_, Slicing::Done(_)) if self.is_starter => Some(Pass::Starter),
            (_, Slicing::Done(_)) => Some(Pass::Ready),
        }
    }

    /// Whether somebody looked and found the design at fault. A look that nobody could take says nothing about it
    fn is_refused(&self) -> bool {
        let has_faults = matches!(&self.files, Looked::Done(own) if !own.faults.is_empty());
        has_faults
            || match &self.slicing {
                Slicing::LeftOut | Slicing::NotDone(_) => false,
                Slicing::Refused(_) => true,
                Slicing::Done(own) => !own.is_good(),
            }
    }

    pub fn text(&self, out: &mut String) {
        let lines = |out: &mut String, start: &str, all: &[String]| {
            for own in all {
                let _ = writeln!(out, "{start}{own}");
            }
        };
        match &self.files {
            Looked::NotDone(why) => {
                let _ = writeln!(out, "FAIL nobody looked at the files of the parts: {why}");
            }
            Looked::Done(own) if own.faults.is_empty() => {
                out.push_str("ok   the files of the parts, as another program reads them\n");
            }
            Looked::Done(own) => lines(out, "FAIL files: ", &own.faults),
        }
        match &self.slicing {
            Slicing::LeftOut => {
                out.push_str(
                    "note OrcaSlicer was left out, so nobody knows whether it slices this\n",
                );
            }
            Slicing::NotDone(why) => {
                let _ = writeln!(out, "FAIL slicing was not done: {why}");
            }
            Slicing::Refused(why) => {
                let _ = writeln!(out, "FAIL {why}");
            }
            Slicing::Done(own) => own.text(out),
        }
        for file in &self.changed {
            let _ = writeln!(out, "FAIL {file} changed while this ran. Run it again");
        }
    }

    pub fn json(&self, pass: Option<Pass>) -> Json {
        let texts =
            |all: &[String]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
        let verdict = match pass {
            Some(Pass::Ready) => "ready",
            Some(Pass::Starter) => "still_the_starter",
            Some(Pass::NotSliced) => "not_sliced",
            None => "not_ready",
        };
        let (state, why, look) = match &self.slicing {
            Slicing::LeftOut => ("left_out", None, None),
            Slicing::NotDone(why) => ("not_done", Some(why.as_str()), None),
            Slicing::Refused(why) => ("refused", Some(why.as_str()), None),
            Slicing::Done(own) => ("done", None, Some(own)),
        };
        let (unread, faults, notes) = match &self.files {
            Looked::NotDone(why) => (Some(why.as_str()), &[][..], &[][..]),
            Looked::Done(own) => (None, &own.faults[..], &own.notes[..]),
        };
        let mut slicer = vec![("state", state.into()), ("reason", Json::text_or_null(why))];
        slicer.extend(match look {
            Some(own) => own.fields(),
            None => Look::no_fields(),
        });
        Json::Object(vec![
            ("verdict", verdict.into()),
            ("project", self.project.as_str().into()),
            ("unread", Json::text_or_null(unread)),
            ("faults", texts(faults)),
            ("notes", texts(notes)),
            ("slicer", Json::Object(slicer)),
            ("changed", texts(&self.changed)),
        ])
    }
}

impl Pass {
    pub fn text(self, project: &Path) -> String {
        let project = project.display();
        match self {
            Self::Ready => format!("READY: open {project} in OrcaSlicer"),
            Self::Starter => format!(
                "ALL CHECKS PASSED for a trial, as this is still the box of the starter. To look at it, open {project} in OrcaSlicer"
            ),
            Self::NotSliced => format!(
                "NOT OPENED IN ORCASLICER, all else passed. To look at it, open {project} there"
            ),
        }
    }
}

impl Look {
    fn is_good(&self) -> bool {
        self.problems.is_empty() && self.open().next().is_none()
    }

    /// Parts that hang in the air without a word of the model about it
    fn open(&self) -> impl Iterator<Item = &Hanging> {
        self.hanging.iter().filter(|own| !own.is_settled)
    }

    fn text(&self, out: &mut String) {
        if self.is_good() {
            out.push_str(
                "ok   OrcaSlicer opens and slices it, with every part whole and in its place\n",
            );
        }
        for own in &self.problems {
            let _ = writeln!(out, "FAIL OrcaSlicer: {own}");
        }
        for Hanging { part, what, .. } in self.open() {
            let _ = writeln!(
                out,
                "FAIL {part} would print in the air, as OrcaSlicer finds {what}\n  hint: give its `part(..)` in the model `supports: .Everywhere`, or lay it another way. If it prints well without them, say so with how far it may hang out, as in `supports: .Off, most_reach: 5mm`"
            );
        }
        let walls = self.walls;
        for (at, own) in self.plates.iter().enumerate() {
            let minutes = (own.time.as_secs_f64() / 60.0).round() as u64;
            let _ = writeln!(
                out,
                "plate {}: {:.1} g of PLA in {} {}, {} h {} min at slow made-up speeds, with {walls} {} and 15% infill",
                at + 1,
                own.grams,
                own.layers,
                counted(own.layers as usize, "layer", "layers"),
                minutes / 60,
                minutes % 60,
                counted(usize::from(walls), "wall", "walls"),
            );
        }
        for own in &self.notes {
            let _ = writeln!(out, "note {own}");
        }
    }

    fn no_fields() -> Vec<(&'static str, Json)> {
        let names = ["plates", "problems", "in_the_air", "notes"];
        let none = names.map(|own| (own, Json::List(Vec::new())));
        [("walls", Json::Null)].into_iter().chain(none).collect()
    }

    fn fields(&self) -> Vec<(&'static str, Json)> {
        let texts =
            |all: &[String]| Json::List(all.iter().map(|own| own.as_str().into()).collect());
        let plates = self.plates.iter().map(|own| {
            Json::Object(vec![
                ("grams", Json::Number(own.grams)),
                ("layers", Json::Number(own.layers as f64)),
                ("seconds", Json::Number(own.time.as_secs_f64())),
                ("support_mm3", Json::Number(own.support)),
            ])
        });
        let hanging = self.hanging.iter().map(|own| {
            Json::Object(vec![
                ("part", own.part.as_str().into()),
                ("text", own.what.as_str().into()),
                ("is_settled", Json::Bool(own.is_settled)),
            ])
        });
        vec![
            ("walls", Json::Number(f64::from(self.walls))),
            ("plates", Json::List(plates.collect())),
            ("problems", texts(&self.problems)),
            ("in_the_air", Json::List(hanging.collect())),
            ("notes", texts(&self.notes)),
        ]
    }
}

pub fn ready(args: &ReadyArgs) -> Answer {
    ready_all(args).unwrap_or_else(|answer| answer)
}

fn ready_all(args: &ReadyArgs) -> Result<Answer, Answer> {
    let json = args.model.json;
    let layout = args.layout.policy("ready", json)?;
    let session = Session::open(&args.model)?;
    if let Some(results) = session.no_sizes() {
        return Ok(session.answer(results, Command::Ready, json, End::Refused));
    }
    let runs: Vec<(&Run, Build)> = session
        .runs()
        .iter()
        .map(|run| (run, session.main_build(run)))
        .collect();
    let wanted = Wanted {
        scope: Scope::Export(layout),
        step: None,
    };
    let made = make_all(&runs, &wanted);
    let mut checked: Vec<Option<Checked>> = runs.iter().map(|_| None).collect();
    let mut ends: Vec<EndsTried> = runs.iter().map(|_| EndsTried::NotAsked).collect();
    let mut written: Vec<Option<Written>> = runs.iter().map(|_| None).collect();
    match made {
        // a folder that does not take the files needs no slicer to be told
        Err(own) => {
            let (at, refusal) = *own;
            written[at] = Some(refusal);
        }
        Ok(all) => {
            // the first time it builds an image, so one that nobody needs is not looked for
            let orca = match args.no_slicer {
                _ if all.is_empty() => None,
                true => None,
                false => Some(Orca::open()),
            };
            for (at, own) in all.iter().enumerate() {
                let Judged::Verified(verified) = &runs[at].1.judged else {
                    continue;
                };
                let checks = Checked::of(own, verified, orca.as_ref(), args.walls);
                checked[at] = Some(Checked {
                    is_starter: session.text() == STARTER,
                    ..checks
                });
            }
            for ((run, build), ends) in runs.iter().zip(&mut ends) {
                if !build.is_good() {
                    continue;
                }
                *ends = if args.no_ends {
                    EndsTried::LeftOut
                } else {
                    session.ends(run, build, args.builds.unwrap_or(MOST_BUILDS))
                };
            }
            // last, as the ends take the most time
            let changed = session.changed(&args.model);
            for own in checked.iter_mut().flatten() {
                own.changed.clone_from(&changed);
            }
            let is_good = !all.is_empty()
                && ends.iter().all(EndsTried::is_good)
                && checked
                    .iter()
                    .all(|own| own.as_ref().is_some_and(|own| own.pass().is_some()));
            if is_good {
                written = write_all(&runs, all, &wanted);
            }
        }
    }
    let all = runs.into_iter().zip(checked).zip(ends).zip(written);
    let all: Vec<Done<'_>> = all
        .map(|((((run, build), ready), ends), written)| {
            let is_good = written.as_ref().is_some_and(|own| own.result.is_ok());
            Done {
                run,
                there: (!is_good).then(|| build.files_in(&run.out)),
                build,
                ends,
                written,
                certificate: Certified::NotAsked,
                ready,
                is_good,
            }
        })
        .collect();
    let end = if all.iter().all(|own| own.is_good) {
        End::Done
    } else if all.iter().any(|own| {
        let is_refused = own.ready.as_ref().is_some_and(Checked::is_refused);
        is_refused || !own.build.is_good() || !own.ends.is_good()
    }) {
        End::Refused
    } else {
        // the designs are right as far as anybody knows, and the machine is not
        End::Failed
    };
    Ok(session.answer(session.results(all), Command::Ready, json, end))
}

impl Checked {
    fn of(
        files: &ReadyFiles,
        verified: &Verified,
        orca: Option<&Result<Orca, Trouble>>,
        walls: u8,
    ) -> Self {
        let design = verified.design();
        let project = format!("{}.3mf", design.name());
        let mut own = Self {
            project,
            files: Looked::Done(FilesTold::default()),
            slicing: Slicing::LeftOut,
            changed: Vec::new(),
            is_starter: false,
        };
        let folder = tempfile::Builder::new().prefix("feruscad-ready-").tempdir();
        let folder = folder.and_then(|folder| {
            for file in files.export.files() {
                put(folder.path(), file)?;
            }
            Ok(folder)
        });
        let folder = match folder {
            Ok(own) => own,
            Err(error) => {
                let why = format!("no copy of them could be written: {error}");
                own.files = Looked::NotDone(why.clone());
                if orca.is_some() {
                    own.slicing = Slicing::NotDone(why);
                }
                return own;
            }
        };
        own.files = Looked::Done(FilesTold::of(folder.path()));
        own.slicing = match orca {
            None => Slicing::LeftOut,
            Some(Err(Trouble::NotDone(why) | Trouble::Refused(why))) => {
                Slicing::NotDone(why.clone())
            }
            Some(Ok(orca)) => {
                let bed = design.printer().bed();
                let project = folder.path().join(&own.project);
                match look(orca, &project, bed, walls, verified.pieces()) {
                    Ok(look) => Slicing::Done(look),
                    Err(Trouble::NotDone(why)) => Slicing::NotDone(why),
                    Err(Trouble::Refused(why)) => Slicing::Refused(why),
                }
            }
        };
        own
    }
}

/// Writes a file of an export into a folder that is only there to look at it
fn put(folder: &Path, file: &File) -> io::Result<()> {
    let path = folder.join(file.path());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, file.bytes())
}

impl FilesTold {
    /// Reads the files of the parts without any code of the engine
    fn of(folder: &Path) -> Self {
        match check_parts(folder, &Limits::USUAL) {
            Ok(report) => Self {
                notes: report.notes,
                faults: report.faults,
            },
            Err(error) => Self {
                notes: Vec::new(),
                faults: vec![error.to_string()],
            },
        }
    }
}

/// Slices the file as most people print, and once with every place filled
fn look(
    orca: &Orca,
    file: &Path,
    bed: Bed,
    walls: u8,
    pieces: &[PrintedPiece],
) -> Result<Look, Trouble> {
    let refused = |error: String| Trouble::Refused(format!("the file for OrcaSlicer: {error}"));
    let given = read_project(file, &Limits::USUAL).map_err(|own| refused(own.to_string()))?;
    let size = [bed.width, bed.depth].map(|own| own.in_mm());
    let plates: Vec<Vec<same::Part>> = (0..given.plates.len())
        .map(|plate| same::placed(&given, plate, size))
        .collect::<Result<_, _>>()
        .map_err(refused)?;
    let bodies = plates.iter().flatten().flat_map(|own| &own.bodies);
    let slots = bodies.flat_map(|own| own.paint.iter().chain([&own.slot]));
    let filaments = slots.copied().max().unwrap_or(1);
    let folder = file.parent().unwrap_or(Path::new(""));
    let slice = |fill: Fill, name: &str| orca.slice(file, bed, fill, &folder.join(name));
    let (usual, solid) = thread::scope(|scope| {
        let solid = scope.spawn(|| slice(Fill::Solid { filaments }, "solid"));
        let usual = slice(Fill::Usual { walls }, "usual");
        // a fault of this program stays one, and is not told as one of the slicer
        (usual, solid.join().unwrap_or_else(|own| resume_unwind(own)))
    });
    let (usual, solid) = (usual?, solid?);
    let opened = read_project(&usual.project(), &Limits::USUAL)
        .map_err(|own| Trouble::Refused(format!("the project that OrcaSlicer saved: {own}")))?;
    let mut out = Look {
        walls,
        problems: same::differences(&given, &opened),
        hanging: Vec::new(),
        notes: Vec::new(),
        plates: usual.plates.clone(),
    };
    for (name, own) in [("usual", &usual), ("filled", &solid)] {
        if own.plates.len() != given.plates.len() {
            out.problems.push(format!(
                "{} of {} plates came out of the {name} slicing",
                own.plates.len(),
                given.plates.len()
            ));
        }
    }
    for (at, parts) in plates.iter().enumerate() {
        out.cover(&solid, at, parts);
    }
    out.warn(&usual.warnings, pieces);
    Ok(out)
}

impl Look {
    /// Looks for places of the parts of a plate that no plastic covers
    fn cover(&mut self, solid: &Sliced, plate: usize, parts: &[same::Part]) {
        let read = solid.gcode(plate).and_then(|own| gcode::read_objects(&own));
        let printed = match read {
            Ok(own) => own,
            Err(why) => {
                self.problems.push(format!("plate {}: {why}", plate + 1));
                return;
            }
        };
        if let Some((number, own)) = printed.iter().find(|(number, _)| **number >= parts.len()) {
            self.problems.push(format!(
                "plate {} prints {} as part {number}, which the file does not have",
                plate + 1,
                own.name
            ));
        }
        for (number, part) in parts.iter().enumerate() {
            let own = printed.get(&number);
            if let Some(own) = own.filter(|own| own.name != part.name) {
                self.problems.push(format!(
                    "plate {} prints {} in the place of {}",
                    plate + 1,
                    own.name,
                    part.name
                ));
                continue;
            }
            // a part without a line is left out everywhere
            let layers = own.map_or(&[][..], |own| &own.layers);
            let found = cover::left_out(&part.bodies, layers, part.has_raft);
            self.problems.extend(found.problems);
            self.notes.extend(found.notes);
        }
    }

    /// Takes the warnings of the slicer apart
    fn warn(&mut self, warnings: &[String], pieces: &[PrintedPiece]) {
        for text in warnings {
            let Some((name, what)) = in_the_air(text) else {
                self.notes.push(format!("OrcaSlicer says: {text}"));
                continue;
            };
            // the file cannot tell it, as `.Off` without a limit is in there too. A name that no piece has settles nothing
            let mut own = pieces.iter().filter(|own| own.name.as_str() == name);
            let is_settled = own.next().is_some_and(|own| own.settles_supports)
                && own.all(|own| own.settles_supports);
            if is_settled {
                self.notes.push(format!(
                    "{name}: OrcaSlicer finds {what}, and the model says itself how it prints"
                ));
            }
            self.hanging.push(Hanging {
                part: name.into(),
                what: what.into(),
                is_settled,
            });
        }
        let support: f64 = self.plates.iter().map(|own| own.support).sum();
        if support > 0.0 {
            self.notes
                .push(format!("OrcaSlicer adds {support:.0} mm³ of supports"));
        }
    }
}

/// The part that a warning of OrcaSlicer is about, and what hangs in the air
fn in_the_air(text: &str) -> Option<(&str, &str)> {
    let own = text
        .strip_suffix(". Please re-orient the object or enable support generation.")?
        .strip_prefix("It seems object ")?;
    own.rsplit_once(" has ")
}

#[cfg(test)]
mod tests;
