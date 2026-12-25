//! What the checks found

use std::fmt;

use bloodcad_units::Quantity;

use crate::answers::Answers;
use crate::digest::Digest;
use crate::name::Name;
use crate::place::Direction;
use crate::point::Point3;
use crate::text::{plain, way_id};

/// What a check looks at
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Subject {
    /// Every edge of the triangles in a file joins two of them
    Closed,
    /// Triangles in a file pass through each other or lie folded onto each other
    Crossing,
    /// The part can be turned to the bed, and cut into its pieces where it has seams
    Pieces,
    /// The part has room on the bed
    Bed,
    /// All parts have a place on a plate, with room between them
    Plates,
    /// The gap between parts on one plate
    PlateGap,
    /// Separate bodies in one part
    Bodies,
    /// How close the bodies of one part come to each other
    BodyGap,
    /// What the spread of the first layer leaves of the gap between bodies of one part
    FirstLayer,
    /// Sealed hollows inside of a part
    Hollows,
    /// Area that rests on the bed
    Contact,
    /// Area that faces down and may need supports
    Overhang,
    /// How far an overhang reaches out from the walls that carry it
    Reach,
    /// Points and edges that start in the air between steep sides, which no slicer marks as an
    /// overhang
    MidAir,
    /// How a part stands on the bed: firmly enough for its height, and with its weight over what
    /// lies there
    Foot,
    /// Walls and strokes that are too narrow for the line of a printer, seen from above
    BodyWidth,
    /// Material that parts share in the finished object, or that bodies of one part share
    Overlap,
    /// A gap that the design asked for
    Clearance,
    /// The way that a part slides to one side until it meets the other one, where the design asks
    /// for the gap on it
    SideGap,
    /// Whether a part lies on another one
    RestsOn,
    /// The way that a tail slides into its slot
    Slide,
    /// The pieces of a split part have all of its material, but for the gaps in the joints
    Fill,
    /// No more material in a part than this
    VolumeAtMost,
    /// No less material in a part than this
    VolumeAtLeast,
    /// The weight of a part, which is no more than this
    MassAtMost,
    /// The size of a part
    Size,
}

impl Subject {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Crossing => "crossing",
            Self::Pieces => "pieces",
            Self::Bed => "bed",
            Self::Plates => "plates",
            Self::PlateGap => "plate-gap",
            Self::Bodies => "bodies",
            Self::BodyGap => "body-gap",
            Self::FirstLayer => "first-layer",
            Self::Hollows => "hollows",
            Self::Contact => "contact",
            Self::Overhang => "overhang",
            Self::Reach => "overhang-reach",
            Self::MidAir => "mid-air",
            Self::Foot => "foot",
            Self::BodyWidth => "body-width",
            Self::Overlap => "overlap",
            Self::Clearance => "clearance",
            Self::SideGap => "side-gap",
            Self::RestsOn => "rests-on",
            Self::Slide => "slide",
            Self::Fill => "fill",
            Self::VolumeAtMost => "volume-at-most",
            Self::VolumeAtLeast => "volume-at-least",
            Self::MassAtMost => "mass-at-most",
            Self::Size => "size",
        }
    }
}

/// The groups of answers in a report, in their order
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    /// Each part and what lies between parts, wherever they print
    Parts,
    /// How the parts lie on the plates
    Layout,
    /// What the design asks for
    Requirements,
}

impl Group {
    pub(crate) fn of(subject: Subject) -> Self {
        match subject {
            Subject::Closed
            | Subject::Crossing
            | Subject::Pieces
            | Subject::Bodies
            | Subject::BodyGap
            | Subject::FirstLayer
            | Subject::Hollows
            | Subject::Contact
            | Subject::Overhang
            | Subject::Reach
            | Subject::MidAir
            | Subject::Foot
            | Subject::BodyWidth
            | Subject::Overlap
            | Subject::Clearance
            | Subject::SideGap
            | Subject::RestsOn
            | Subject::Slide
            | Subject::Fill => Self::Parts,
            Subject::Bed | Subject::Plates | Subject::PlateGap => Self::Layout,
            Subject::VolumeAtMost
            | Subject::VolumeAtLeast
            | Subject::MassAtMost
            | Subject::Size => Self::Requirements,
        }
    }
}

/// The answer to a requirement
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// It holds
    Holds,
    /// It does not
    Fails,
    /// The range of the measurement crosses the limit
    NotClear,
    /// The checks do not cover it
    NotSupported,
}

impl Verdict {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Holds => "holds",
            Self::Fails => "fails",
            Self::NotClear => "not_clear",
            Self::NotSupported => "not_supported",
        }
    }
}

/// What a measured value should lie between. The value of a warning lies outside
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limits {
    /// No less than this
    AtLeast(Quantity),
    /// No more than this
    AtMost(Quantity),
    /// Between two values
    Between(Quantity, Quantity),
}

impl fmt::Display for Limits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AtLeast(least) => write!(f, "should be at least {least}"),
            Self::AtMost(most) => write!(f, "should be at most {most}"),
            Self::Between(least, most) => write!(f, "should be from {least} to {most}"),
        }
    }
}

/// Which of several questions of one subject about the same parts an answer is to
///
/// It is the end of [`Answer::id`]
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Detail {
    /// It is about one of several bodies, as in `closed:sign/letters`
    Body(Name),
    /// It is about two of the bodies, as in `overlap:sign/plate+letters`
    Bodies([Name; 2]),
    /// Which bodies, move or direction a fit asks about, as in `clearance:base+lid/0,0,2`,
    /// `clearance:hinge+hinge/-5,0,2+5,0,2`, `rests-on:lid+box/+x` or
    /// `side-gap:box+lid/0,0,2/+x`
    Fit {
        /// The point inside each body that the fit names, or none for a whole part
        sides: [Option<Point3>; 2],
        /// The move of the second part before the gap is measured, in mm
        pull: Option<Point3>,
        /// The direction in which a part rests or slides
        way: Option<Direction>,
    },
}

impl Detail {
    /// None when a fit has whole parts, no move and the usual direction
    pub(crate) fn fit(
        sides: [Option<Point3>; 2],
        pull: Option<Point3>,
        way: Option<Direction>,
    ) -> Option<Self> {
        let has_any = sides.iter().any(Option::is_some) || pull.is_some() || way.is_some();
        has_any.then_some(Self::Fit { sides, pull, way })
    }
}

impl fmt::Display for Detail {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Body(name) => write!(f, "{name}"),
            Self::Bodies([one, other]) => write!(f, "{one}+{other}"),
            Self::Fit { sides, pull, way } => {
                let spot = |by: Point3| {
                    let [x, y, z] = [by.x, by.y, by.z].map(|x| plain(x.in_mm()));
                    format!("{x},{y},{z}")
                };
                let mut parts = Vec::new();
                if sides[0].is_some() || sides[1].is_some() {
                    let [one, other] = sides.map(|side| side.map(spot).unwrap_or_default());
                    parts.push(format!("{one}+{other}"));
                }
                if let Some(by) = pull {
                    parts.push(spot(*by));
                }
                if let Some(way) = way {
                    parts.push(way_id(way.0));
                }
                write!(f, "{}", parts.join("/"))
            }
        }
    }
}

/// What came of one requirement
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Answer {
    /// What it looks at
    pub subject: Subject,
    /// The parts that it is about
    pub parts: Vec<Name>,
    /// Which question about them it is to, where one subject has several
    pub detail: Option<Detail>,
    /// Whether it holds
    pub verdict: Verdict,
    /// Whether somebody should look at something that holds, before the part prints. An answer that
    /// does not hold has it too when it is about several bodies or places and one of the others is a
    /// warning, which its text tells
    pub is_warning: bool,
    /// What was found, if it is a number
    pub measured: Option<Quantity>,
    /// What it has to be
    pub limits: Option<Limits>,
    /// A place that shows it
    pub place: Option<Point3>,
    /// What it means and what may help, for a person to read
    pub text: String,
    /// What it takes for granted
    pub assumptions: Vec<String>,
}

impl Answer {
    /// An answer about the whole design, without numbers
    pub(crate) fn new(subject: Subject, verdict: Verdict, text: String) -> Self {
        Self {
            subject,
            parts: Vec::new(),
            detail: None,
            verdict,
            is_warning: false,
            measured: None,
            limits: None,
            place: None,
            text,
            assumptions: Vec::new(),
        }
    }

    /// An answer that holds, with something that a person should look at
    ///
    /// It keeps its number and its place, which a [`Note`] has no room for
    pub(crate) fn warning(subject: Subject, text: String) -> Self {
        Self {
            is_warning: true,
            ..Self::new(subject, Verdict::Holds, format!("warning: {text}"))
        }
    }

    /// The name to except it by, such as `bed:lid`, `clearance:base+lid` or `plates`
    ///
    /// It tells the whole question, so it stays the same whatever else a design asks for. No two
    /// answers of a report share one, see [`Answers`]
    pub fn id(&self) -> String {
        let mut id = String::from(self.subject.as_str());
        if !self.parts.is_empty() {
            let parts: Vec<&str> = self.parts.iter().map(Name::as_str).collect();
            id += &format!(":{}", parts.join("+"));
        }
        if let Some(detail) = &self.detail {
            id += &format!("/{detail}");
        }
        id
    }
}

/// The name, the number with its limits, and the text
impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.id())?;
        if let Some(found) = self.measured {
            write!(f, " {found}")?;
        }
        if let Some(limits) = self.limits {
            write!(f, " ({limits})")?;
        }
        write!(f, " {}", self.text)
    }
}

/// Something to know that keeps nothing from being printed
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The part that it is about, or none for the whole design
    pub part: Option<Name>,
    /// For a person to read
    pub text: String,
}

/// Every answer about a design, with the digest of what they are about
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Report {
    /// One for each requirement
    pub answers: Answers,
    /// The names of answers that the caller goes on without
    pub exceptions: Vec<String>,
    /// What else is worth to know
    pub notes: Vec<Note>,
    /// Of the name, the inputs, the printer, the geometry and the requirements
    pub digest: Digest,
}

impl Report {
    /// The same with the answers about another layout of the same parts, in the place of the old
    /// ones
    pub(crate) fn with_layout(&self, found: Vec<Answer>) -> Self {
        let is_other = |a: &&Answer| Group::of(a.subject) != Group::Layout;
        let others = self.answers.iter().filter(is_other).cloned();
        Self {
            answers: Answers::gather(others.chain(found)),
            ..self.clone()
        }
    }

    /// Whether the caller goes on without this answer
    ///
    /// An exception is for one answer. Should two ever share a name, it is for neither of them, as
    /// one that nobody has seen could hide behind the other
    pub fn is_excepted(&self, answer: &Answer) -> bool {
        let id = answer.id();
        self.exceptions.contains(&id) && self.answers.iter().filter(|a| a.id() == id).count() == 1
    }

    /// The answers that keep the design from being printed
    pub fn open(&self) -> impl Iterator<Item = &Answer> {
        self.answers
            .iter()
            .filter(|a| a.verdict != Verdict::Holds && !self.is_excepted(a))
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for a in &self.answers {
            let excepted = if self.is_excepted(a) {
                " (excepted)"
            } else {
                ""
            };
            writeln!(f, "{}{excepted} {a}", a.verdict.as_str())?;
        }
        for note in &self.notes {
            let part = note
                .part
                .as_ref()
                .map(|p| format!("{p}: "))
                .unwrap_or_default();
            writeln!(f, "note {part}{}", note.text)?;
        }
        write!(f, "digest {}", self.digest)
    }
}
