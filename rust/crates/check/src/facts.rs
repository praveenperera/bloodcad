//! Measures parts against a list of facts, as docs/facts.md describes them

mod asked;
mod bore;
mod clauses;
mod cut;
mod edges;
mod found;
mod kinds;
mod measure;
mod meet;
mod model;
mod reader;
mod ride;
mod shape;
mod skins;
mod steps;
mod thin;
mod words;

use std::fmt::Write as _;

use rayon::prelude::*;
use rustc_hash::FxHashSet;

use self::asked::{Asked, Measure, Move, Movement, Pair, PartFact, Question, Subject};
use self::found::{Finding, Found, Verdict};
use self::shape::{SPECK, Shape};
use self::skins::Skins;
use self::steps::Pace;
use self::thin::{Searched, Thin, thinnest};
use crate::point::{Bounds, Point};
use crate::text::{brief, spot};
pub use kinds::kinds;
pub use model::Model;
pub use reader::BadFacts;
pub use words::BadFact;

/// How a bed is measured, where no line gives the angle that hangs
const USUAL_ANGLE: f64 = 50.0;

/// What was found out about all facts of a list
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Judged {
    /// One line for each fact and one with what was found, and at last how many hold
    pub told: String,
    /// How many facts there are, with one for each part that it is closed and clean. At least one
    pub count: usize,
    /// Those that do not hold, each with its line in the list, its part and its words
    pub missed: Vec<String>,
    /// Those that nobody knows, in the same words. Nothing says that they are wrong, and they are not proven either
    pub untold: Vec<String>,
}

impl Judged {
    /// Whether every fact holds and is proven
    pub fn holds(&self) -> bool {
        self.missed.is_empty() && self.untold.is_empty()
    }

    fn add(&mut self, verdict: Verdict, about: &str, told: &str, notes: &[String]) {
        self.count += 1;
        let about_it = || about.trim_start().to_owned();
        let ok = match verdict {
            Verdict::Holds => "ok  ",
            Verdict::Fails => {
                self.missed.push(about_it());
                "FAIL"
            }
            Verdict::Untold => {
                self.untold.push(about_it());
                "????"
            }
        };
        let _ = write!(self.told, "{ok} {about}\n          {told}\n");
        for n in notes {
            let _ = writeln!(self.told, "          {n}");
        }
    }
}

/// A line while names are given
enum Answer<'a> {
    Found(Found),
    /// To be measured once every body has its name
    Open(&'a Measure),
}

impl Model {
    /// Measures all facts of a list, and says for each what was found
    pub fn measure(mut self, text: &str) -> Result<Judged, BadFacts> {
        // with only one part every line is about it, also when its bodies have names
        let asked = reader::read_facts(text, &self.parts, &self.bodies)?;
        // names come first, since any line may use them
        let first: Vec<Answer> = asked
            .iter()
            .map(|a| match &a.question {
                Question::Body { part, name, at } => Answer::Found(self.name_body(part, name, *at)),
                Question::Measure(m) => Answer::Open(m),
            })
            .collect();
        self.take_bodies_apart();
        let found: Vec<Found> = first
            .into_par_iter()
            .map(|a| match a {
                Answer::Found(f) => f,
                Answer::Open(m) => self.answer(m),
            })
            .collect();
        let mut out = Judged {
            told: String::new(),
            count: 0,
            missed: Vec::new(),
            untold: Vec::new(),
        };
        // a surface that is not whole makes all else doubtful, so it comes first
        for p in &self.parts {
            self.judge_surface(p, &mut out);
        }
        let is_alone = self.parts.len() == 1 && self.names.len() == 1;
        for (a, f) in asked.iter().zip(&found) {
            let about = a
                .about()
                .filter(|_| !is_alone)
                .map_or_else(String::new, |s| format!("{}: ", s.name()));
            let notes = if f.verdict == Verdict::Holds {
                &[][..]
            } else {
                &f.notes
            };
            out.add(
                f.verdict,
                &format!("{:>4} {about}{}", a.line, a.text),
                &f.said,
                notes,
            );
        }
        let used: FxHashSet<&str> = asked.iter().flat_map(Asked::names).collect();
        let quiet: Vec<&str> = self
            .parts
            .iter()
            .map(String::as_str)
            .filter(|p| !used.contains(p))
            .collect();
        if !quiet.is_empty() && self.parts.len() > 1 {
            let _ = writeln!(out.told, "note: no fact is about {}", quiet.join(", "));
        }
        let _ = if out.holds() {
            writeln!(out.told, "all {} facts hold", out.count)
        } else {
            let (wrong, unknown) = (out.missed.len(), out.untold.len());
            let more = if unknown > 0 {
                format!(", and {unknown} could not be told")
            } else {
                String::new()
            };
            writeln!(out.told, "{wrong} of {} facts do not hold{more}", out.count)
        };
        Ok(out)
    }

    fn judge_surface(&self, part: &str, out: &mut Judged) {
        let about = Subject {
            names: vec![part.to_owned()],
        };
        let mut troubles = Vec::new();
        let mut flat = 0;
        for m in self.members_of(&about) {
            troubles.extend(m.health.troubles.iter().map(ToString::to_string));
            flat += m.health.flat;
        }
        if troubles.is_empty() {
            let more = if flat > 0 {
                format!(". Triangles without area, which do no harm: {flat}")
            } else {
                String::new()
            };
            out.count += 1;
            let _ = writeln!(out.told, "ok        {part}: closed and clean{more}");
        } else {
            out.add(
                Verdict::Fails,
                &format!("     {part}: closed and clean"),
                &troubles.join(", "),
                &[],
            );
        }
    }

    /// Why nothing can be measured, if that is so
    fn hindered(&self, m: &Measure) -> Option<String> {
        let (movement, when): (Option<&Movement>, &[Move]) = match m {
            Measure::Part { .. } => (None, &[]),
            Measure::Gap { when, .. } => (None, when),
            Measure::Free { movement, .. } | Measure::Stopped { movement, .. } => {
                (Some(movement), &movement.when)
            }
        };
        let mut names = m.names();
        names.extend(movement.iter().flat_map(|m| &m.against).map(String::as_str));
        names.extend(when.iter().flat_map(|v| &v.part.names).map(String::as_str));
        // without names, all other parts are in the way
        if matches!(
            m,
            Measure::Gap {
                pair: Pair::All,
                ..
            }
        ) || movement.is_some_and(|m| m.against.is_empty())
        {
            names.extend(self.parts.iter().map(String::as_str));
        }
        for n in names {
            let Some(own) = self.names.get(n) else {
                return Some(format!(
                    "the body `{n}` was not found, so nothing can be said about it"
                ));
            };
            if own.iter().any(|&i| self.solids[i].health.skins.is_none()) {
                return Some(format!(
                    "{n} has open edges, so nothing can be measured on it"
                ));
            }
        }
        let ways = movement.iter().flat_map(|m| &m.ways).map(Vec::as_slice);
        ways.chain([when]).find_map(|w| self.moved_twice(w))
    }

    fn answer(&self, m: &Measure) -> Found {
        if let Some(why) = self.hindered(m) {
            return Found::wrong(why);
        }
        match m {
            Measure::Part { about, fact } => self.answer_part(about, fact),
            Measure::Gap { pair, room, when } => self.gap(pair, *room, when),
            Measure::Free { movement, least } => at_each(&movement.ways, |w| {
                self.free(w, *least, movement, Pace::START)
            }),
            Measure::Stopped { movement, after } => at_each(&movement.ways, |w| {
                self.stopped(w, *after, movement, Pace::START)
            }),
        }
    }

    fn answer_part(&self, about: &Subject, fact: &PartFact) -> Found {
        let healths = || self.members_of(about).map(|m| &m.health);
        let skins = || healths().filter_map(|h| h.skins.as_ref());
        let ups = |up: Option<Point>| -> Vec<Point> {
            self.members_of(about).map(|m| up.unwrap_or(m.up)).collect()
        };
        let shape = self.shape(about);
        match fact {
            PartFact::Volume(limit) => {
                let sum: f64 = healths().fold(0.0, |sum, h| sum + h.volume);
                Found::verdict(limit.holds(sum), format!("{} mm3", brief(sum)))
            }
            PartFact::Bodies(n) => {
                let sum: usize = skins().map(Skins::bodies).sum();
                Found::verdict(sum == *n as usize, sum.to_string())
            }
            PartFact::Tunnels(n) => {
                let sum: i64 = skins().map(Skins::tunnels).sum();
                Found::verdict(sum == i64::from(*n), sum.to_string())
            }
            PartFact::Overhang { most, degrees, up } => {
                let h = shape.hanging(&ups(*up), *degrees);
                let at = h.largest.map_or_else(String::new, |p| {
                    format!(", the largest piece at {}", spot(p))
                });
                Found::verdict(h.hangs <= *most, format!("{} mm2{at}", brief(h.hangs)))
            }
            PartFact::Bed { least, up } => {
                let h = shape.hanging(&ups(*up), USUAL_ANGLE);
                Found::verdict(h.lies >= *least, format!("{} mm2", brief(h.lies)))
            }
            PartFact::Bounds { low, high, within } => shape.corners(*low, *high, *within),
            PartFact::Size { size, within } => shape.size(*size, *within),
            PartFact::Places { is_solid, at } => at_each(at, |p| shape.place(*is_solid, *p)),
            PartFact::Stretch {
                is_solid,
                lines,
                within,
            } => at_each(lines, |l| shape.stretch(*is_solid, l, *within)),
            PartFact::Bore { bore, lines } => Found::together(bore::bores(&shape, bore, lines)),
            PartFact::Wall { thick, at } => at_each(at, |p| shape.wall(*thick, *p)),
            PartFact::Walls { least, within } => walls(&shape, *least, *within),
            PartFact::Face { at, within } => at_each(at, |t| shape.face(t, *within)),
            PartFact::Edge {
                shape: edge,
                angle,
                at,
                within,
            } => at_each(at, |p| shape.edge(*edge, *angle, *p, *within)),
            PartFact::Cut(cut) => shape.cut(cut),
            PartFact::Reach {
                is_far,
                radius,
                lines,
                within,
            } => at_each(lines, |l| shape.reach(*is_far, *radius, l, *within)),
            PartFact::Thread { screw, lines } => at_each(lines, |l| shape.thread(screw, l)),
            PartFact::Teeth { teeth, lines } => at_each(lines, |l| shape.teeth(teeth, l)),
        }
    }
}

/// Whether every wall of a shape is so thick, all over or in a box
fn walls(shape: &Shape, least: f64, within: Option<Bounds>) -> Found {
    let too_thin = |t: Thin| {
        format!(
            "a wall is only {} mm thick at {}",
            brief(t.thick),
            spot(t.at)
        )
    };
    match thinnest(shape, least - SPECK, within, thin::WORK) {
        Searched::AllThick => Found::right(format!("no wall is thinner than {} mm", brief(least))),
        Searched::Thinnest(t) => Found::wrong(too_thin(t)),
        Searched::Unfinished(Some(t)) => Found::wrong(format!(
            "{}. To look at all of it takes too long, so there may be thinner ones",
            too_thin(t)
        )),
        Searched::Unfinished(None) => Found::untold(
            "to look at all walls takes too long, and none that is too thin was found until then",
        ),
        Searched::Unclear(Some(t)) => Found::wrong(too_thin(t)),
        Searched::Unclear(None) => Found::untold(
            "the sides of some faces do not come in clear pairs, so the walls cannot be measured",
        ),
        Searched::Joined => Found::untold(
            "each solid is thick enough by itself, but some of them touch, and walls that go through a joint are not measured. Ask about each part alone",
        ),
        Searched::NoSurface => {
            let there = within.map_or_else(String::new, |b| {
                format!(" from {} to {}", spot(b.low), spot(b.high))
            });
            Found::wrong(format!(
                "no surface lies{there}, so there is no wall to measure"
            ))
        }
    }
}

/// Looks at every place that a line asks about
fn at_each<T>(all: &[T], look: impl Fn(&T) -> Finding) -> Found {
    Found::together(all.iter().map(look).collect())
}
