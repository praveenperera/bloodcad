//! What the checks found

use std::fmt;

use feruscad_units::Quantity;

use crate::digest::Digest;
use crate::name::Name;
use crate::point::Point3;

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
    /// The volume of a part
    Volume,
    /// The weight of a part
    Mass,
    /// The size of a part
    Size,
    /// The gap that parts keep while they move
    Motion,
    /// How far loose parts climb while they move
    Rest,
    /// How far a part goes before another one stops it
    Play,
    /// What it takes to open a latch
    Latch,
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
            Self::Volume => "volume",
            Self::Mass => "mass",
            Self::Size => "size",
            Self::Motion => "motion",
            Self::Rest => "rest",
            Self::Play => "play",
            Self::Latch => "latch",
        }
    }
}

/// The groups of answers in a report, in their order
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    /// Each part and what lies between parts, wherever they print
    Parts,
    /// How the parts lie on the plates
    Layout,
    /// What the design asks for
    Requirements,
}

impl Group {
    fn of(subject: Subject) -> Self {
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
            Subject::Volume
            | Subject::Mass
            | Subject::Size
            | Subject::Motion
            | Subject::Rest
            | Subject::Play
            | Subject::Latch => Self::Requirements,
        }
    }
}

/// The answers in the order of every report, whichever check gave them first. In one group they stay
/// as they are
pub(crate) fn in_order(mut answers: Vec<Answer>) -> Vec<Answer> {
    answers.sort_by_key(|a| Group::of(a.subject));
    answers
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

/// What came of one requirement
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Answer {
    /// What it looks at
    pub subject: Subject,
    /// The parts that it is about
    pub parts: Vec<Name>,
    /// Whether it holds
    pub verdict: Verdict,
    /// Whether it holds, and somebody should look at it before the part prints. Only an answer that
    /// holds has a warning, as the others keep the design from being printed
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

    /// The name to except it by, such as `bed:lid`, `clearance:base+lid` or `plates`. Answers with
    /// the same name are excepted together
    pub fn id(&self) -> String {
        let parts: Vec<&str> = self.parts.iter().map(Name::as_str).collect();
        let subject = self.subject.as_str();
        if parts.is_empty() {
            return subject.into();
        }
        format!("{subject}:{}", parts.join("+"))
    }
}

/// The name, the number with its limits, and the text
impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:", self.id())?;
        if let Some(found) = self.measured {
            write!(f, " {found}")?;
        }
        match self.limits {
            None => {}
            Some(Limits::AtLeast(least)) => write!(f, " (should be at least {least})")?,
            Some(Limits::AtMost(most)) => write!(f, " (should be at most {most})")?,
            Some(Limits::Between(least, most)) => {
                write!(f, " (should be from {least} to {most})")?;
            }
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
    pub answers: Vec<Answer>,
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
            answers: in_order(others.chain(found).collect()),
            ..self.clone()
        }
    }

    /// How many answers there are of each kind
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for a in &self.answers {
            let count = match (a.verdict, a.is_warning) {
                (Verdict::Holds, false) => &mut tally.holds,
                (Verdict::Holds, true) => &mut tally.warnings,
                _ if self.exceptions.contains(&a.id()) => &mut tally.excepted,
                _ => &mut tally.open,
            };
            *count += 1;
        }
        tally
    }

    /// The answers that keep the design from being printed
    pub fn open(&self) -> impl Iterator<Item = &Answer> {
        self.answers
            .iter()
            .filter(|a| a.verdict != Verdict::Holds && !self.exceptions.contains(&a.id()))
    }
}

/// How many answers of a report there are of each kind. Every answer counts once
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// They hold, and there is nothing to look at
    pub holds: usize,
    /// They hold with a warning
    pub warnings: usize,
    /// They do not hold or nobody can tell, and the caller goes on without them
    pub excepted: usize,
    /// They keep the design from being printed
    pub open: usize,
}

impl fmt::Display for Tally {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            holds,
            warnings,
            excepted,
            open,
        } = self;
        write!(f, "{holds} hold")?;
        for (count, words) in [
            (warnings, "hold with a warning"),
            (excepted, "excepted"),
            (open, "open"),
        ] {
            if *count > 0 {
                write!(f, ", {count} {words}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for a in &self.answers {
            let excepted = if self.exceptions.contains(&a.id()) {
                " (excepted)"
            } else {
                ""
            };
            // its verdict is that it holds, and a reader who looks for trouble at the start of a line would go past it
            let word = if a.is_warning {
                "warns"
            } else {
                a.verdict.as_str()
            };
            writeln!(f, "{word}{excepted} {a}")?;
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
