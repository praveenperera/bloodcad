//! Random edits of finished parts, judged by points and by the part that has the new sizes from the
//! start

mod dials;
mod roofs;
mod tools;
mod workshop;

use bloodcad_kernel::{ShapeError, Solid, V3, closest_on_triangle};

use crate::dice::Dice;
use crate::judge::{Filed, in_file, surrounds};
use crate::stored::Digits;

/// A family of edits
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    /// One size of a plate with holes, a pocket and a boss
    Dials,
    /// The same after a binary file has held the plate
    DialsFromFile,
    /// One size of a plate whose edges are rounded
    Soft,
    /// The same after a binary file has held the plate
    SoftFromFile,
    /// Any feature or flat face of a part from a workshop
    Workshop,
    /// The same after a binary file has held the part
    WorkshopFromFile,
    /// Holes, pockets and bosses in a part from a workshop
    Tools,
    /// Roofs over random outlines, half of them with a hole
    Roofs,
}

/// What is wrong with one edit, or why there was none
#[derive(Clone, Debug, Default)]
pub struct EditedVerdict {
    /// Why the engine refused it
    pub refused: Option<String>,
    /// Whether the part to edit could not be made, or has nothing to edit
    pub is_unbuilt: bool,
    /// What is wrong with the result
    pub faults: Vec<String>,
    /// Points where the result was held against what it should be
    pub samples: usize,
    /// Whether the edit back was refused. That is no fault, as it is another edit
    pub is_one_way: bool,
}

/// An edit that was tried
#[derive(Clone, Debug)]
pub struct Tried {
    /// What was done, in words
    pub what: String,
    /// The part before
    pub before: Solid,
    /// The part after, or why not
    pub after: Result<Solid, String>,
}

impl Edited {
    /// Every family
    pub const ALL: [Self; 8] = [
        Self::Dials,
        Self::DialsFromFile,
        Self::Soft,
        Self::SoftFromFile,
        Self::Workshop,
        Self::WorkshopFromFile,
        Self::Tools,
        Self::Roofs,
    ];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Dials => "dials",
            Self::DialsFromFile => "dials-from-file",
            Self::Soft => "soft",
            Self::SoftFromFile => "soft-from-file",
            Self::Workshop => "workshop",
            Self::WorkshopFromFile => "workshop-from-file",
            Self::Tools => "tools",
            Self::Roofs => "roofs",
        }
    }
}

/// Where the part to edit comes from
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Built,
    File,
}

impl Source {
    fn hold(self, s: Solid) -> Result<Solid, ShapeError> {
        match self {
            Self::Built => Ok(s),
            Self::File => Digits::Binary.of(&s),
        }
    }
}

/// Does the edit of a seed. None when there is no part or nothing to edit in it
pub fn edit(family: Edited, seed: u64) -> Option<Tried> {
    match family {
        Edited::Dials => dials::Turned::plain(seed, Source::Built).map(|t| t.tried),
        Edited::DialsFromFile => dials::Turned::plain(seed, Source::File).map(|t| t.tried),
        Edited::Soft => dials::Turned::soft(seed, Source::Built).map(|t| t.tried),
        Edited::SoftFromFile => dials::Turned::soft(seed, Source::File).map(|t| t.tried),
        Edited::Workshop => workshop::Work::of(seed, Source::Built).map(|w| w.tried),
        Edited::WorkshopFromFile => workshop::Work::of(seed, Source::File).map(|w| w.tried),
        Edited::Tools => tools::Tooled::of(seed).map(|t| t.tried),
        Edited::Roofs => roofs::Roofed::of(seed).map(|r| Tried {
            what: "roof".into(),
            before: r.floor,
            after: r.made,
        }),
    }
}

/// Does the edit of a seed and judges it
pub fn edited_judge(family: Edited, seed: u64) -> EditedVerdict {
    let done = match family {
        Edited::Dials => dials::Turned::plain(seed, Source::Built).map(|t| t.judged()),
        Edited::DialsFromFile => dials::Turned::plain(seed, Source::File).map(|t| t.judged()),
        Edited::Soft => dials::Turned::soft(seed, Source::Built).map(|t| t.judged()),
        Edited::SoftFromFile => dials::Turned::soft(seed, Source::File).map(|t| t.judged()),
        Edited::Workshop => workshop::Work::of(seed, Source::Built).map(|w| w.judged(seed)),
        Edited::WorkshopFromFile => workshop::Work::of(seed, Source::File).map(|w| w.judged(seed)),
        Edited::Tools => tools::Tooled::of(seed).map(|t| t.judged(seed)),
        Edited::Roofs => roofs::Roofed::of(seed).map(|r| r.judged()),
    };
    done.unwrap_or(EditedVerdict {
        is_unbuilt: true,
        ..EditedVerdict::default()
    })
}

/// What a result should have at a point
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wanted {
    Material,
    Nothing,
    /// What the part had before, at this point
    AsBefore(V3),
    /// Too close to a border to say
    Unsaid,
}

/// Facets of a round wall lie this far from it at most, in mm
const FACETS: f64 = 0.03;

/// How many points of each result are held against what it should have
const SAMPLES: usize = 120;

impl EditedVerdict {
    fn refused(why: &str) -> Self {
        Self {
            refused: Some(why.to_owned()),
            ..Self::default()
        }
    }

    /// Whether a file can hold the result. The checks have nothing in common with the engine
    fn check_soundness(&mut self, what: &str, made: &Solid) {
        if made.self_crossing().is_some() {
            self.faults.push(format!("{what}: passes through itself"));
        }
        if let Filed::Wrong(faults) = in_file(made) {
            self.faults.push(format!("{what}: {faults:?}"));
        }
    }

    /// Compares a result with what it should be at random points in the box around both parts, and
    /// at the points of `close`, which know where it changes
    fn check_points(
        &mut self,
        d: &mut Dice,
        tried: &Tried,
        made: &Solid,
        mut close: impl FnMut(&mut Dice) -> V3,
        wanted: impl Fn(V3) -> Wanted,
    ) {
        let room = tried.before.bounds().join(made.bounds());
        let size = room.size();
        for i in 0..SAMPLES {
            let p = if i % 3 == 0 {
                let [x, y, z] = [size.x, size.y, size.z].map(|s| d.between(0.0, s));
                room.low + bloodcad_kernel::v3(x, y, z)
            } else {
                close(d)
            };
            let want = match wanted(p) {
                Wanted::Unsaid => continue,
                Wanted::Material => true,
                Wanted::Nothing => false,
                Wanted::AsBefore(q) => {
                    if is_near_surface(&tried.before, q) {
                        continue;
                    }
                    is_inside(&tried.before, q)
                }
            };
            self.samples += 1;
            if is_inside(made, p) != want && !is_near_surface(made, p) {
                let has = if want { "no material" } else { "material" };
                self.faults.push(format!("{}: {has} at {p:?}", tried.what));
                return;
            }
        }
    }
}

fn is_inside(s: &Solid, p: V3) -> bool {
    surrounds(s, p) > 0.5
}

fn is_near_surface(s: &Solid, p: V3) -> bool {
    s.places()
        .any(|t| (closest_on_triangle(p, t) - p).len() < FACETS)
}

/// The features that only one of two solids has. None when both have the same at the same places
fn other_features(a: &Solid, b: &Solid) -> Option<String> {
    let told = |s: &Solid| -> Vec<Line> {
        match s.topology() {
            Ok(t) => t
                .features()
                .iter()
                .map(|f| Line::of(&f.to_string()))
                .collect(),
            Err(_) => Vec::new(),
        }
    };
    let (ours, theirs) = (told(a), told(b));
    let only = |a: &[Line], b: &[Line]| -> Vec<String> {
        let is_missing = |x: &&Line| !b.iter().any(|y| y.is_like(x));
        a.iter().filter(is_missing).map(Line::text).collect()
    };
    let (more, less) = (only(&ours, &theirs), only(&theirs, &ours));
    let is_same = more.is_empty() && less.is_empty() && ours.len() == theirs.len();
    (!is_same).then(|| format!("{more:?} and not {less:?}"))
}

/// A feature in words, with its numbers apart as they are rounded
struct Line {
    words: Vec<String>,
    numbers: Vec<f64>,
}

impl Line {
    fn of(text: &str) -> Self {
        let mut line = Self {
            words: Vec::new(),
            numbers: Vec::new(),
        };
        for word in text.split_whitespace() {
            let bare = word.trim_matches(|c| matches!(c, '(' | ')' | ','));
            match bare.parse() {
                Ok(x) => {
                    line.numbers.push(x);
                    line.words.push("#".into());
                }
                Err(_) => line.words.push(word.into()),
            }
        }
        line
    }

    fn is_like(&self, other: &Self) -> bool {
        // the texts have three decimals, or four digits for a length
        let near = |(a, b): (&f64, &f64)| (a - b).abs() < 3e-3 + 1e-3 * a.abs().min(b.abs());
        self.words == other.words && self.numbers.iter().zip(&other.numbers).all(near)
    }

    fn text(&self) -> String {
        let mut numbers = self.numbers.iter();
        let words = self.words.iter().map(|w| match w.as_str() {
            "#" => numbers.next().map(ToString::to_string).unwrap_or_default(),
            word => word.to_owned(),
        });
        words.collect::<Vec<_>>().join(" ")
    }
}
