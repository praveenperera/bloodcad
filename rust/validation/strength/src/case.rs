//! A part with its holds and loads, as a file of `cases/` says it

use crate::Trouble;
use crate::patch::Patch;
use crate::point::{Point, Turn, point};
use crate::tensor::Stuff;
use crate::words::{Words, digits, of_point, rows, short};

/// How a part of the surface is held
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// It does not move at all
    Fixed,
    /// It stays in its plane and slides there, as on a mirror. Only for a face square to x, y or z
    Slides,
    /// A round hole around a bolt: it can turn there and slide along the bolt, but not go sideways. Only for an axis
    /// along x, y or z
    Pinned,
    /// It lies on something hard that pushes back and never pulls, such as a wall. It may slide and lift off
    Leans,
    /// It stands still only as a mean over the face, which may shrink and sag. No real hold does that: it is a mistake
    /// that is planted, to see whether anybody notices
    Average,
}

/// What pulls or pushes a part of the surface
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Push {
    /// A force in N, the same on each mm2
    Force(Point),
    /// MPa toward the surface
    Pressure(f64),
    /// A moment in N mm around an axis, as slides that grow with the distance from it
    Twist {
        /// A place on the axis
        at: Point,
        /// The way of the axis
        axis: Point,
        /// In N mm
        moment: f64,
    },
}

/// What is asked about a part
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Question {
    /// Does it hold these loads?
    Carries,
    /// Does it hold when the first load moves its place so many mm along the load? The size of the load does not
    /// matter then
    Opens(f64),
}

/// How much strain a plastic takes, along and across its layers
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Along the layers
    pub along: f64,
    /// Across them
    pub across: f64,
}

/// What is between the walls of a part
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Inside {
    /// The same plastic all the way through
    Solid,
    /// A weaker stuff from some way below the surface on, which stands for a sparse infill
    Core {
        /// How far below the surface it begins, in mm
        skin: f64,
        /// How stiff it is
        stuff: Stuff,
        /// What it takes
        limits: Limits,
    },
}

/// A part with its holds and loads
#[derive(Clone, Debug, PartialEq)]
pub struct Case {
    /// The STL file beside the text
    pub part: String,
    /// How stiff the plastic is
    pub stuff: Stuff,
    /// What it takes
    pub limits: Limits,
    /// What is between the walls
    pub inside: Inside,
    /// The direction in which the printer adds layers
    pub up: Point,
    /// What does not move, and how
    pub holds: Vec<(Patch, Grip)>,
    /// What pulls and pushes
    pub loads: Vec<(Patch, Push)>,
    /// What is asked
    pub question: Question,
    /// The case of the same part with a sharp edge in place of a rounding, in the same folder
    pub sharp: Option<String>,
}

const HOLDS: [(&str, Grip); 5] = [
    ("hold", Grip::Fixed),
    ("slide", Grip::Slides),
    ("pin", Grip::Pinned),
    ("lean", Grip::Leans),
    ("average", Grip::Average),
];

impl Case {
    /// Reads the text of a case. Each line begins with a word that says what it is
    pub fn parse(text: &str) -> Result<Self, Trouble> {
        let (mut part, mut stuff, mut limits, mut up, mut inside) = (None, None, None, None, None);
        let (mut holds, mut loads, mut question) = (vec![], vec![], Question::Carries);
        let mut sharp = None;
        for mut row in rows(text) {
            let kind = row.word()?;
            match kind {
                "part" => part = Some(row.word()?.to_owned()),
                "sharp" => sharp = Some(row.word()?.to_owned()),
                "stiffness" => stuff = Some(stuff_of(&mut row)?),
                "allowed" => limits = Some(limits_of(&mut row)?),
                "solid" => inside = Some(Inside::Solid),
                "inside" => {
                    row.want("from")?;
                    let skin = row.above("a thickness in mm")?;
                    row.want("stiffness")?;
                    let stuff = stuff_of(&mut row)?;
                    row.want("allowed")?;
                    inside = Some(Inside::Core {
                        skin,
                        stuff,
                        limits: limits_of(&mut row)?,
                    });
                }
                "up" => up = Some(row.way()?),
                "load" => loads.push((patch_of(&mut row)?, push_of(&mut row)?)),
                "opens" => question = Question::Opens(row.above("a way in mm")?),
                _ => {
                    let Some((_, grip)) = HOLDS.iter().find(|(word, _)| *word == kind) else {
                        return Err(row.wrong("a line of a case"));
                    };
                    holds.push((patch_of(&mut row)?, *grip));
                }
            }
            row.end()?;
        }
        let (Some(part), Some(stuff), Some(limits), Some(up), Some(inside)) =
            (part, stuff, limits, up, inside)
        else {
            let why = "a case needs the lines part, stiffness, allowed and up, and solid or inside";
            return Err(Trouble::Unreadable(why.into()));
        };
        if holds.is_empty() || loads.is_empty() {
            return Err(Trouble::Unreadable("a case needs a hold and a load".into()));
        }
        if matches!(question, Question::Opens(_)) && !matches!(loads[0].1, Push::Force(_)) {
            return Err(Trouble::Unreadable(
                "opens needs a force as its first load".into(),
            ));
        }
        if part.contains('/') || sharp.as_ref().is_some_and(|own| own.contains('/')) {
            return Err(Trouble::Unreadable(
                "the part and its twin are files in the same folder".into(),
            ));
        }
        Ok(Self {
            part,
            stuff,
            limits,
            inside,
            up,
            holds,
            loads,
            question,
            sharp,
        })
    }

    /// All patches, first those of the holds and then those of the loads. Their places in this list are the labels of
    /// a mesh
    pub fn patches(&self) -> Vec<Patch> {
        self.holds
            .iter()
            .map(|one| one.0)
            .chain(self.loads.iter().map(|one| one.0))
            .collect()
    }

    /// The lines of the case, as `Case::parse` reads them, without that of its twin, which changes nothing in the part
    pub fn words(&self) -> String {
        let inside = match self.inside {
            Inside::Solid => "solid".into(),
            Inside::Core {
                skin,
                stuff,
                limits,
            } => {
                format!(
                    "inside from {} {} {}",
                    short(skin),
                    stuff_words(stuff),
                    limits_words(limits)
                )
            }
        };
        let mut out = format!(
            "part {}\n{}\n{}\n{inside}\nup {}\n",
            self.part,
            stuff_words(self.stuff),
            limits_words(self.limits),
            of_point(self.up)
        );
        for (patch, grip) in &self.holds {
            let (word, _) = HOLDS
                .iter()
                .find(|one| one.1 == *grip)
                .expect("every grip has a word");
            out += &format!("{word} {}\n", patch_words(*patch));
        }
        for (patch, push) in &self.loads {
            let push = match *push {
                Push::Force(way) => format!("force {}", of_point(way)),
                Push::Pressure(size) => format!("pressure {}", short(size)),
                Push::Twist { at, axis, moment } => {
                    format!(
                        "twist {} around {} along {}",
                        short(moment),
                        of_point(at),
                        of_point(axis)
                    )
                }
            };
            out += &format!("load {} {push}\n", patch_words(*patch));
        }
        if let Question::Opens(by) = self.question {
            out += &format!("opens {}\n", short(by));
        }
        out
    }

    /// The same case for a part that lies another way in its file. Nothing about the answer changes
    pub fn turned(&self, turn: Turn) -> Self {
        let push_of = |push: Push| match push {
            Push::Force(way) => Push::Force(turn.of(way)),
            Push::Pressure(size) => Push::Pressure(size),
            Push::Twist { at, axis, moment } => Push::Twist {
                at: turn.of(at),
                axis: turn.of(axis),
                moment,
            },
        };
        Self {
            up: turn.of(self.up),
            holds: self
                .holds
                .iter()
                .map(|(patch, grip)| (patch.turned(turn), *grip))
                .collect(),
            loads: self
                .loads
                .iter()
                .map(|(p, push)| (p.turned(turn), push_of(*push)))
                .collect(),
            ..self.clone()
        }
    }

    /// The sum of all forces, in N
    pub fn force(&self) -> Point {
        let each = self.loads.iter().map(|(_, push)| match push {
            Push::Force(way) => *way,
            Push::Pressure(_) | Push::Twist { .. } => point(0.0, 0.0, 0.0),
        });
        each.fold(point(0.0, 0.0, 0.0), |sum, way| sum + way)
    }
}

/// `STIFFNESS ratio R`, and `across STIFFNESS` behind it where the layers are softer on each other
fn stuff_of(row: &mut Words) -> Result<Stuff, Trouble> {
    let stiffness = row.above("a stiffness in MPa")?;
    row.want("ratio")?;
    let ratio = row.number()?;
    if !(0.0..0.49).contains(&ratio) {
        return Err(row.wrong("a ratio from 0 to 0.49"));
    }
    let across = if row.takes("across") {
        row.above("a stiffness in MPa")?
    } else {
        stiffness
    };
    Ok(Stuff {
        stiffness,
        ratio,
        across,
    })
}
fn limits_of(row: &mut Words) -> Result<Limits, Trouble> {
    row.want("along")?;
    let along = row.above("a strain")?;
    row.want("across")?;
    Ok(Limits {
        along,
        across: row.above("a strain")?,
    })
}
fn push_of(row: &mut Words) -> Result<Push, Trouble> {
    match row.word()? {
        "force" => Ok(Push::Force(row.place()?)),
        "pressure" => Ok(Push::Pressure(row.number()?)),
        "twist" => {
            let moment = row.number()?;
            row.want("around")?;
            let at = row.place()?;
            row.want("along")?;
            Ok(Push::Twist {
                at,
                axis: row.way()?,
                moment,
            })
        }
        _ => Err(row.wrong("force, pressure or twist")),
    }
}
/// `face X Y Z facing A B C size U V along D E F`, or `round d D at X Y Z along A B C long L`
fn patch_of(row: &mut Words) -> Result<Patch, Trouble> {
    match row.word()? {
        "face" => {
            let at = row.place()?;
            row.want("facing")?;
            let facing = row.way()?;
            row.want("size")?;
            let (wide, deep) = (row.above("a size")?, row.above("a size")?);
            row.want("along")?;
            let first = row.way()?;
            if first.dot(facing).abs() > 1e-6 {
                return Err(row.wrong("a direction in the face"));
            }
            Ok(Patch::Flat {
                at,
                facing,
                first,
                wide,
                deep,
            })
        }
        "round" => {
            row.want("d")?;
            let radius = row.above("a diameter")? / 2.0;
            row.want("at")?;
            let at = row.place()?;
            row.want("along")?;
            let axis = row.way()?;
            row.want("long")?;
            Ok(Patch::Round {
                at,
                axis,
                radius,
                long: row.above("a length")?,
            })
        }
        _ => Err(row.wrong("face or round")),
    }
}
fn stuff_words(m: Stuff) -> String {
    let across = if m.is_even() {
        String::new()
    } else {
        format!(" across {}", short(m.across))
    };
    format!(
        "stiffness {} ratio {}{across}",
        short(m.stiffness),
        short(m.ratio)
    )
}
fn limits_words(l: Limits) -> String {
    format!(
        "allowed along {} across {}",
        short(l.along),
        short(l.across)
    )
}
fn patch_words(patch: Patch) -> String {
    match patch {
        Patch::Flat {
            at,
            facing,
            first,
            wide,
            deep,
        } => format!(
            "face {} facing {} size {} {} along {}",
            of_point(at),
            of_point(facing),
            short(wide),
            short(deep),
            of_point(first)
        ),
        Patch::Round {
            at,
            axis,
            radius,
            long,
        } => format!(
            "round d {} at {} along {} long {}",
            digits(2.0 * radius, 6),
            of_point(at),
            of_point(axis),
            short(long)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "part a.stl\nstiffness 2800 ratio 0.35 across 2100\nallowed along 0.012 across 0.006\n\
        inside from 1.2 stiffness 200 ratio 0.3 allowed along 0.01 across 0.005\nup 0 1 0\n\
        hold round d 4.4 at 2.5 12 10 along 1 0 0 long 10\nlean face 0 0 0 facing -1 0 0 size 2 3 along 0 1 0\n\
        load face 39 12 50 facing 0 0 1 size 12 24 along 1 0 0 force 0 0 -60\nopens 4\n";

    #[test]
    fn a_case_says_the_same_after_reading() {
        let case = Case::parse(TEXT).unwrap();
        assert_eq!(case.words(), TEXT);
        assert_eq!(
            (case.holds.len(), case.loads.len(), case.patches().len()),
            (2, 1, 3)
        );
        assert_eq!(case.question, Question::Opens(4.0));
        assert_eq!(case.stuff.across, 2100.0);
    }
    #[test]
    fn nonsense_is_refused() {
        for (from, to) in [
            ("ratio 0.35", "ratio 0.5"),
            ("solid", "solid"),
            ("size 2 3", "size 2 0"),
            ("0 0 -60", "0 0 nan"),
            ("up 0 1 0", "up 0 0 0"),
            ("part a.stl", "part ../a.stl"),
            ("opens 4", "opens 4 5"),
            ("along 0 1 0\nload", "along 1 1 0\nload"),
        ] {
            let changed = TEXT.replace(from, to);
            assert_eq!(Case::parse(&changed).is_err(), from != to, "{from}");
        }
    }
}
