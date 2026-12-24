//! What is in a STEP file, in a short text

mod bodies;
mod ends;
mod faces;
mod rounds;
mod sight;
mod words;

use bloodcad_kernel::{Bounds, V3};
use thiserror::Error;

use super::{StepFault, StepModel};
use bodies::{Lost, Named, Shown, Sorted, Unlisted, sorted};
use words::{About, SAME, Sizes, Way, Whole, counted, cut, pattern, some_of, tidy, why};

/// The longest answer in bytes, so that it does not fill the memory of the agent that reads it
const MOST_LETTERS: usize = 3900;

/// The longest line, so that no single body or hole takes the room of the others
const MOST_IN_LINE: usize = 900;

/// The last line has room of its own
const ROOM_FOR_LAST: usize = 160;

/// Bodies that an error names
const MOST_NAMED: usize = 20;

/// Something worth a line. Those that matter more have a larger `worth`
struct Fact {
    text: String,
    worth: f64,
}

/// One line of the answer
///
/// The lines with the smallest `rank` come in while there is room, in the order that they have here
struct Line {
    rank: f64,
    text: String,
    /// The line that it belongs to, without which it would tell about another body
    under: Option<usize>,
}

/// The number of a body in a listing, from 1
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyNumber(usize);

impl BodyNumber {
    /// Its place in [`StepModel::bodies`]
    pub fn row(self) -> usize {
        self.0
    }
}

/// Why a word names no body, or more than one
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum NoSuchBody {
    /// Nothing has the word in its name
    #[error("no body has \"{asked}\" in its name. There are {}", some_of(.bodies, MOST_NAMED))]
    Unknown {
        /// What was asked for
        asked: String,
        /// All bodies with their numbers, such as `2 "plate"`
        bodies: Vec<String>,
    },
    /// Several have it
    #[error(
        "{} bodies have \"{asked}\" in its name. There are {}", .bodies.len(), some_of(.bodies, MOST_NAMED)
    )]
    Several {
        /// What was asked for
        asked: String,
        /// Those that have it, with their numbers
        bodies: Vec<String>,
    },
}

impl StepModel {
    /// The body that somebody means: by its whole name, by its number in the listing, or by a part of
    /// its name that no other body has, in small or large letters
    pub fn find_body(&self, asked: &str) -> Result<BodyNumber, NoSuchBody> {
        let is_whole = |name: &str| name == asked || tidy(name) == asked;
        if let Some(i) = self.bodies.iter().position(|b| is_whole(&b.name)) {
            return Ok(BodyNumber(i));
        }
        if let Ok(n) = asked.parse::<usize>()
            && (1..=self.bodies.len()).contains(&n)
        {
            return Ok(BodyNumber(n - 1));
        }
        let small = asked.to_ascii_lowercase();
        let has_it = |&i: &usize| self.bodies[i].name.to_ascii_lowercase().contains(&small);
        let near: Vec<usize> = (0..self.bodies.len()).filter(has_it).collect();
        let named = |i: usize| {
            let name = tidy(&self.bodies[i].name);
            Named {
                number: i + 1,
                name,
            }
            .to_string()
        };
        let asked = asked.to_owned();
        match near[..] {
            [i] => Ok(BodyNumber(i)),
            [] => Err(NoSuchBody::Unknown {
                asked,
                bodies: (0..self.bodies.len()).map(named).collect(),
            }),
            _ => Err(NoSuchBody::Several {
                asked,
                bodies: near.into_iter().map(named).collect(),
            }),
        }
    }

    /// What is in the file, in under 4,000 letters: the bodies with their sizes, holes, shafts and
    /// flat faces, the largest first
    ///
    /// What could not be read comes at the top, and what did not fit is counted in the last line.
    /// `file` is the name of the file in the first line. Lengths are in mm at the places of the
    /// assembly, and volumes and areas have three digits, since the round faces were measured by
    /// their facets
    pub fn listing(&self, file: &str) -> String {
        let sorted = sorted(self, None);
        let mut lines = sorted.head(self.bodies.len(), &tidy(file));
        self.fill(&sorted, None, &mut lines)
    }

    /// The same about one body, with all that it has while there is room
    pub fn listing_of(&self, file: &str, body: BodyNumber) -> String {
        let sorted = sorted(self, Some(body));
        let (file, n) = (tidy(file), self.bodies.len());
        let text = format!("{file}, one of {n} bodies. {UNITS}");
        self.fill(&sorted, Some(body), &mut vec![Line::first(text)])
    }

    fn fill(&self, sorted: &Sorted, only: Option<BodyNumber>, lines: &mut Vec<Line>) -> String {
        lost_lines(&sorted.missing, lines);
        for (i, shown) in sorted.shown.iter().enumerate() {
            shown.lines(i, only.is_some(), lines);
        }
        fitted(lines, only.is_some())
    }
}

/// What the numbers of a listing mean
const UNITS: &str = "Lengths in mm, places as (x, y, z)";

impl Line {
    /// A line at the top, which always has room
    fn first(text: String) -> Self {
        Self {
            rank: 0.0,
            text,
            under: None,
        }
    }
}

/// The number, and the name if there is one
impl std::fmt::Display for Named {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { number, name } = self;
        if name.is_empty() {
            write!(f, "{number}")
        } else {
            write!(f, "{number} \"{name}\"")
        }
    }
}

impl Sorted {
    /// The first lines about a whole file
    fn head(&self, bodies: usize, file: &str) -> Vec<Line> {
        let count = counted(bodies, "body", "bodies");
        let lost = match self.missing.len() {
            0 => String::new(),
            n => format!(", of which {n} COULD NOT BE READ"),
        };
        let mut out = vec![Line::first(format!("{file}: {count}{lost}. {UNITS}"))];
        let turned = |s: &Shown| {
            s.turned
                .iter()
                .flat_map(|t| t.boxes.clone())
                .collect::<Vec<_>>()
        };
        let shown = self.shown.iter().flat_map(|s| [s.boxes.clone(), turned(s)]);
        let missing = self.missing.iter().map(|l| l.boxes.clone());
        let boxes: Vec<Bounds> = shown.chain(missing).flatten().collect();
        let unknown = self.missing.iter().filter(|l| l.boxes.is_empty()).count();
        let rest = match (self.missing.len(), unknown) {
            (0, _) => String::new(),
            (_, 0) => ", with the edges of what could not be read".into(),
            (_, n) => format!(
                ", WITHOUT {} whose edges could not be read either",
                counted(n, "body", "bodies")
            ),
        };
        if boxes.len() + unknown > 1
            && let Some(all) = boxes.into_iter().reduce(Bounds::join)
        {
            out.push(Line::first(format!("whole: {}{rest}", Whole(all))));
        }
        out
    }
}

/// How often something is there and where
fn copies(boxes: &[Bounds]) -> String {
    let middles: Vec<V3> = boxes.iter().map(|b| b.center()).collect();
    format!("with its middle {}", pattern(&middles, V3::default()))
}

impl Shown {
    fn lines(&self, i: usize, is_alone: bool, lines: &mut Vec<Line>) {
        let base = 10.0 * i as f64 + 1.0;
        let who = match &self.named[..] {
            [one] => format!("body {one}"),
            all => format!("{} bodies alike, {}", all.len(), some_of(all, 3)),
        };
        let here = self.boxes.len();
        let total = here + self.turned.iter().map(|t| t.boxes.len()).sum::<usize>();
        let places = copies(&self.boxes);
        let there = match (total, self.turned.is_empty()) {
            (1, _) => String::new(),
            (_, true) => format!(". It is there {total} times, {places}"),
            (_, false) if here == 1 => {
                format!(". It is there {total} times, 1 of them this way round")
            }
            (_, false) => {
                format!(". It is there {total} times, {here} of them this way round, {places}")
            }
        };
        let head = lines.len();
        let (size, volume) = (Whole(self.boxes[0]), About(self.volume));
        lines.push(Line {
            rank: base,
            text: format!("{who}: {size}, about {volume} mm3{there}"),
            under: None,
        });
        let mut add = |rank: f64, text: &str| {
            lines.push(Line {
                rank: base + rank,
                text: format!("  {text}"),
                under: Some(head),
            });
        };
        let most_turned = self.turned.len().min(4);
        for t in &self.turned[..most_turned] {
            let [x, _, z, _] = t.by.columns();
            let place = match &t.boxes[..] {
                [one] => Whole(*one).to_string(),
                all => format!("{} times {}, {}", all.len(), Sizes(all[0]), copies(all)),
            };
            let (x, z) = (Way(x), Way(z));
            add(
                0.5,
                &format!("turned, with its +x toward {x} and its +z toward {z}: {place}"),
            );
        }
        let rest = &self.turned[most_turned..];
        let boxes: Vec<Bounds> = rest.iter().flat_map(|t| t.boxes.iter().copied()).collect();
        let times = boxes.len();
        if let Some(all) = boxes.into_iter().reduce(Bounds::join) {
            let (n, all) = (rest.len(), Whole(all));
            add(
                0.6,
                &format!("turned {n} other ways: {times} times, all of them within {all}"),
            );
        }
        for (k, fact) in self.rounds.iter().enumerate() {
            add(2.0 + 3.0 * k as f64, &fact.text);
        }
        if let Some(text) = &self.free {
            add(39.0, text);
        }
        let most = match i {
            _ if is_alone => 40,
            0 => 4,
            1 | 2 => 2,
            _ => 0,
        };
        for (k, fact) in self.flats.iter().take(most).enumerate() {
            add(40.0 + 8.0 * k as f64, &fact.text);
        }
    }
}

/// The largest bodies that cannot be read have a line each, and the others are named by their reason
fn lost_lines(missing: &[Lost], lines: &mut Vec<Line>) {
    let most = if missing.len() <= 4 { missing.len() } else { 3 };
    let (first, rest) = missing.split_at(most);
    for lost in first {
        let (named, why) = (&lost.named, why(&lost.fault));
        lines.push(Line {
            rank: 0.5,
            text: format!("NOT READ: body {named}, because {why}{}", lost.place()),
            under: None,
        });
    }
    let mut reasons: Vec<(String, Vec<&Named>)> = Vec::new();
    for lost in rest {
        let reason = match &lost.fault {
            Unlisted::Unread(StepFault::Surface { kind, .. }) => {
                format!("of faces of a kind that is not read yet ({kind})")
            }
            Unlisted::Unread(StepFault::Loose { kind }) => {
                format!("the file has only {kind} there")
            }
            fault => why(fault),
        };
        match reasons.iter_mut().find(|(r, _)| *r == reason) {
            Some((_, names)) => names.push(&lost.named),
            None => reasons.push((reason, vec![&lost.named])),
        }
    }
    for (reason, names) in reasons {
        let count = counted(names.len(), "smaller body", "smaller bodies");
        lines.push(Line {
            rank: 0.6,
            text: format!(
                "NOT READ: {count}, because {reason}: {}",
                some_of(&names, 6)
            ),
            under: None,
        });
    }
}

impl Lost {
    /// Where its edges are
    fn place(&self) -> String {
        let [first, others @ ..] = &self.boxes[..] else {
            return String::new();
        };
        let n = self.boxes.len();
        let size = first.size();
        let there = if others.is_empty() {
            String::new()
        } else if others.iter().all(|b| (b.size() - size).len() < SAME) {
            format!(". It is there {n} times, {}", copies(&self.boxes))
        } else {
            let others: Vec<Whole> = others.iter().copied().map(Whole).collect();
            format!(". It is there {n} times, also as {}", some_of(&others, 3))
        };
        format!(". Its edges span {}{there}", Whole(*first))
    }
}

/// The lines that matter most, as many as there is room for, and a word about the others
fn fitted(lines: &mut [Line], is_alone: bool) -> String {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by(|&a, &b| lines[a].rank.total_cmp(&lines[b].rank));
    let mut kept = vec![false; lines.len()];
    let (mut used, mut left) = (0, 0);
    for i in order {
        let text = cut(std::mem::take(&mut lines[i].text), MOST_IN_LINE);
        let size = text.len() + 1;
        lines[i].text = text;
        let is_orphan = lines[i].under.is_some_and(|k| !kept[k]);
        // a long line leaves the room to shorter ones
        if !is_orphan && used + size <= MOST_LETTERS - ROOM_FOR_LAST {
            kept[i] = true;
            used += size;
        } else {
            left += 1;
        }
    }
    let mut out = String::new();
    for (line, _) in lines.iter().zip(&kept).filter(|(_, kept)| **kept) {
        out.push_str(&line.text);
        out.push('\n');
    }
    if left > 0 && is_alone {
        let count = counted(left, "smaller thing", "smaller things");
        out += &format!("and {count} about this body\n");
    } else if left > 0 {
        let count = counted(left, "more line", "more lines");
        out += &format!(
            "and {count}. For one body with all it has, add its number or its name to the command\n"
        );
    }
    out
}
