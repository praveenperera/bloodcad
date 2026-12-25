//! Random edits of finished parts, judged by points and by the part that has the new sizes from the
//! start

mod dials;
mod roofs;
mod tools;
mod tubes;
mod workshop;

use bloodcad_kernel::{
    Bounds, Direction, Feature, FeatureKind, Plane, Solid, V3, closest_on_triangle, v3,
};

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
    /// The same after cuts through its holes and its boss, which are closed again
    DialsFromHalves,
    /// One size of a plate whose edges are rounded
    Soft,
    /// The same after a binary file has held the plate
    SoftFromFile,
    /// The same after cuts through its holes and its boss, which are closed again
    SoftFromHalves,
    /// Any feature or flat face of a part from a workshop
    Workshop,
    /// The same after a binary file has held the part
    WorkshopFromFile,
    /// The same after cuts through its holes and bosses, which are closed again
    WorkshopFromHalves,
    /// Holes, pockets and bosses in a part from a workshop
    Tools,
    /// Roofs over random outlines, half of them with a hole
    Roofs,
}

/// What came of the edit of one seed
#[derive(Clone, Debug)]
pub enum EditedVerdict {
    /// The part to edit could not be made, or has nothing to edit
    Unbuilt,
    /// Why the engine refused the edit
    Refused(String),
    /// What the judge found in the result
    Judged(Findings),
}

/// What the judge found in the result of an edit
#[derive(Clone, Debug, Default)]
pub struct Findings {
    /// What is wrong with it
    pub faults: Vec<String>,
    /// Points where the result was held against what it should be
    pub samples: usize,
    /// Whether there is no edit back: it was refused, as it is another edit, or the feature is not told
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
    pub const ALL: [Self; 11] = [
        Self::Dials,
        Self::DialsFromFile,
        Self::DialsFromHalves,
        Self::Soft,
        Self::SoftFromFile,
        Self::SoftFromHalves,
        Self::Workshop,
        Self::WorkshopFromFile,
        Self::WorkshopFromHalves,
        Self::Tools,
        Self::Roofs,
    ];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Dials => "dials",
            Self::DialsFromFile => "dials-from-file",
            Self::DialsFromHalves => "dials-from-halves",
            Self::Soft => "soft",
            Self::SoftFromFile => "soft-from-file",
            Self::SoftFromHalves => "soft-from-halves",
            Self::Workshop => "workshop",
            Self::WorkshopFromFile => "workshop-from-file",
            Self::WorkshopFromHalves => "workshop-from-halves",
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
    /// Each round feature has the face numbers of two parts that were joined through its axis
    Halves,
}

impl Source {
    fn hold(self, s: Solid) -> Option<Solid> {
        match self {
            Self::Built => Some(s),
            Self::File => Digits::Binary.of(&s).ok(),
            Self::Halves => from_halves(s),
        }
    }
}

/// The most round features that a part is cut through
const CUTS: usize = 4;

/// A part that was cut along the axes of its first holes and bosses, and joined again each time
fn from_halves(s: Solid) -> Option<Solid> {
    let features = s
        .topology()
        .ok()?
        .features()
        .iter()
        .cloned()
        .collect::<Vec<_>>();
    let is_round = |f: &&Feature| {
        matches!(
            f.kind(),
            FeatureKind::Hole { .. } | FeatureKind::Boss { .. }
        )
    };
    let mut whole = s;
    for f in features.iter().filter(is_round).take(CUTS) {
        let Some(axis) = f.axis().map(Direction::vector) else {
            continue;
        };
        let across = if axis.x.abs() < 0.7 {
            v3(1.0, 0.0, 0.0)
        } else {
            v3(0.0, 1.0, 0.0)
        };
        let along = Plane::facing(f.at(), Direction::new(axis.cross(across)).ok()?).ok()?;
        let halves = whole.halved(along).ok()?;
        if let (Some(front), Some(back)) = (halves.front, halves.back) {
            whole = front.union(&back).ok()?;
        }
    }
    Some(whole)
}

/// Does the edit of a seed. None when there is no part or nothing to edit in it
pub fn edit(family: Edited, seed: u64) -> Option<Tried> {
    match family {
        Edited::Dials => dials::Turned::plain(seed, Source::Built).map(|t| t.tried),
        Edited::DialsFromFile => dials::Turned::plain(seed, Source::File).map(|t| t.tried),
        Edited::DialsFromHalves => dials::Turned::plain(seed, Source::Halves).map(|t| t.tried),
        Edited::Soft => dials::Turned::soft(seed, Source::Built).map(|t| t.tried),
        Edited::SoftFromFile => dials::Turned::soft(seed, Source::File).map(|t| t.tried),
        Edited::SoftFromHalves => dials::Turned::soft(seed, Source::Halves).map(|t| t.tried),
        Edited::Workshop => workshop::Work::of(seed, Source::Built).map(|w| w.tried),
        Edited::WorkshopFromFile => workshop::Work::of(seed, Source::File).map(|w| w.tried),
        Edited::WorkshopFromHalves => workshop::Work::of(seed, Source::Halves).map(|w| w.tried),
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
        Edited::DialsFromHalves => dials::Turned::plain(seed, Source::Halves).map(|t| t.judged()),
        Edited::Soft => dials::Turned::soft(seed, Source::Built).map(|t| t.judged()),
        Edited::SoftFromFile => dials::Turned::soft(seed, Source::File).map(|t| t.judged()),
        Edited::SoftFromHalves => dials::Turned::soft(seed, Source::Halves).map(|t| t.judged()),
        Edited::Workshop => workshop::Work::of(seed, Source::Built).map(|w| w.judged(seed)),
        Edited::WorkshopFromFile => workshop::Work::of(seed, Source::File).map(|w| w.judged(seed)),
        Edited::WorkshopFromHalves => {
            workshop::Work::of(seed, Source::Halves).map(|w| w.judged(seed))
        }
        Edited::Tools => tools::Tooled::of(seed).map(|t| t.judged(seed)),
        Edited::Roofs => roofs::Roofed::of(seed).map(|r| r.judged()),
    };
    match done {
        None => EditedVerdict::Unbuilt,
        Some(Err(why)) => EditedVerdict::Refused(why),
        Some(Ok(findings)) => EditedVerdict::Judged(findings),
    }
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

impl Findings {
    /// Whether a file can hold the result. The checks have nothing in common with the engine
    fn check_soundness(&mut self, what: &str, made: &Solid) {
        if made.self_crossing() != Ok(None) {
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
                room.low + v3(x, y, z)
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

/// The exact box around a round wall, from the middles of its two ends
fn round_box(ends: [V3; 2], axis: V3, radius: f64) -> Bounds {
    let a = axis.unit();
    let [x, y, z] = [a.x, a.y, a.z].map(|along| radius * (1.0 - along * along).max(0.0).sqrt());
    let out = v3(x, y, z);
    let around = |p: V3| Bounds {
        low: p - out,
        high: p + out,
    };
    around(ends[0]).join(around(ends[1]))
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
    let told = |s: &Solid| -> Vec<Feature> {
        match s.topology() {
            Ok(t) => t.features().iter().cloned().collect(),
            Err(_) => Vec::new(),
        }
    };
    let (ours, theirs) = (told(a), told(b));
    let only = |a: &[Feature], b: &[Feature]| -> Vec<String> {
        let is_missing = |x: &&Feature| !b.iter().any(|y| is_like(x, y));
        a.iter()
            .filter(is_missing)
            .map(ToString::to_string)
            .collect()
    };
    let (more, less) = (only(&ours, &theirs), only(&theirs, &ours));
    let is_same = more.is_empty() && less.is_empty() && ours.len() == theirs.len();
    (!is_same).then(|| format!("{more:?} and not {less:?}"))
}

/// Whether two features are of one kind and size and at one place
fn is_like(a: &Feature, b: &Feature) -> bool {
    let near = |(x, y): (f64, f64)| (x - y).abs() < 3e-3 + 1e-3 * x.abs().min(y.abs());
    let (ours, theirs) = (Told::of(a.kind()), Told::of(b.kind()));
    if ours.words != theirs.words || !ours.numbers.into_iter().zip(theirs.numbers).all(near) {
        return false;
    }
    let axis = match (a.axis(), b.axis()) {
        (Some(x), Some(y)) if x.vector().dot(y.vector()) > 0.99999 => x.vector(),
        (None, None) => V3::default(),
        _ => return false,
    };
    let gap = b.at() - a.at();
    let along = gap.dot(axis);
    // the place of an edge is the middle of one of its facets, which one may be any
    let leave = match a.kind() {
        FeatureKind::Round { length, .. } | FeatureKind::Chamfer { length, .. } => length / 2.0,
        _ => PLACE,
    };
    along.abs() <= leave && (gap - axis * along).len() <= PLACE
}

/// Features this close to each other are at one place. The middle of a round goes with its facets
const PLACE: f64 = 0.02;

/// A kind of feature in words, with all digits of its numbers apart
struct Told {
    words: Vec<String>,
    numbers: Vec<f64>,
}

impl Told {
    fn of(kind: FeatureKind) -> Self {
        let mut told = Self {
            words: Vec::new(),
            numbers: Vec::new(),
        };
        for word in format!("{kind:?}").split_whitespace() {
            match word.trim_end_matches(',').parse() {
                Ok(x) => told.numbers.push(x),
                Err(_) => told.words.push(word.into()),
            }
        }
        told
    }
}

#[cfg(test)]
mod tests {
    use bloodcad_kernel::Solid;

    use super::{Findings, Source, Tried, dials, roofs, tools, workshop};

    /// How many of the first edits the judge refuses when nothing was done, out of how many
    fn noticed(judged: impl Fn(u64) -> Option<Result<Findings, String>>) -> [usize; 2] {
        let mut counts = [0; 2];
        for found in (1..=20).filter_map(judged).flatten() {
            counts[0] += usize::from(!found.faults.is_empty());
            counts[1] += 1;
        }
        counts
    }

    fn undone(tried: &mut Tried) -> Option<Solid> {
        std::mem::replace(&mut tried.after, Ok(tried.before.clone())).ok()
    }

    #[test]
    fn the_judge_notices_an_edit_that_did_nothing() {
        let [bad, all] = noticed(|seed| {
            let mut t = dials::Turned::plain(seed, Source::Built)?;
            undone(&mut t.tried)?;
            Some(t.judged())
        });
        assert_eq!((bad, all), (20, 20), "dials");
        let [bad, all] = noticed(|seed| {
            let mut t = tools::Tooled::of(seed)?;
            undone(&mut t.tried)?;
            Some(t.judged(seed))
        });
        assert!(bad * 10 >= all * 8, "{bad} of {all} tools");
        let [bad, all] = noticed(|seed| {
            let mut w = workshop::Work::of(seed, Source::Built)?;
            undone(&mut w.tried)?;
            Some(w.judged(seed))
        });
        assert!(bad * 2 >= all, "{bad} of {all} parts from a workshop");
    }

    #[test]
    fn the_judge_notices_a_roof_with_another_slope() {
        let [bad, all] = noticed(|seed| {
            let mut r = roofs::Roofed::of(seed)?;
            let raised = r.made.ok()?;
            let flatter = bloodcad_kernel::Affine::scale(1.0, 1.0, 0.99, bloodcad_kernel::ORIGIN);
            r.made = raised.moved(flatter).map_err(|e| e.to_string());
            Some(r.judged())
        });
        assert!(all >= 15 && bad == all, "{bad} of {all}");
    }
}
