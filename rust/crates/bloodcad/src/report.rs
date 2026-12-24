//! What the checks found

use std::fmt;

use bloodcad_units::Quantity;

use crate::digest::Digest;
use crate::name::Name;
use crate::point::Point3;

/// What a check looks at
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Subject {
    /// The surface of every part is closed and sound
    Sound,
    /// The part can be turned to the bed, and cut into its pieces where it has seams
    Pieces,
    /// The part has room on the bed
    Bed,
    /// All parts have a place on a plate, with room between them
    Plates,
    /// What a file, a slicer and a printer make of the part: walls, bodies, contact, overhangs and
    /// gaps
    Printing,
    /// A fit between two parts
    Fit,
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
}

impl Subject {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sound => "sound",
            Self::Pieces => "pieces",
            Self::Bed => "bed",
            Self::Plates => "plates",
            Self::Printing => "printing",
            Self::Fit => "fit",
            Self::Slide => "slide",
            Self::Fill => "fill",
            Self::Volume => "volume",
            Self::Mass => "mass",
            Self::Size => "size",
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

/// What a measured value has to lie between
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
            measured: None,
            limits: None,
            place: None,
            text,
            assumptions: Vec::new(),
        }
    }

    /// The name to except it by, such as `bed:lid`, `fit:base+lid` or `plates`. Answers with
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
    /// The answers that keep the design from being printed
    pub fn open(&self) -> impl Iterator<Item = &Answer> {
        self.answers
            .iter()
            .filter(|a| a.verdict != Verdict::Holds && !self.exceptions.contains(&a.id()))
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for a in &self.answers {
            let excepted = if self.exceptions.contains(&a.id()) {
                ", excepted"
            } else {
                ""
            };
            writeln!(f, "{} {}{excepted}: {}", a.verdict.as_str(), a.id(), a.text)?;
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
