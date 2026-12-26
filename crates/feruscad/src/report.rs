//! What the checks found

use std::fmt;

use feruscad_units::Quantity;

use crate::answers::Answers;
use crate::digest::Digest;
use crate::displacement::PlayEvidence;
use crate::name::Name;
use crate::place::{Axis, Direction};
use crate::point::Point3;
use crate::text::{plain, way_id};
use crate::tolerance::StackReport;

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
    /// What a part holds
    Strength,
    /// The gap that parts keep while they move
    Motion,
    /// How far loose parts climb while they move
    Rest,
    /// How far a part goes before another one stops it
    Play,
    /// Whether parts go together one after the other, with nothing in the way of any
    AssemblyOrder,
    /// What it takes to open a latch
    Latch,
    /// The gap that parts keep wherever their play lets them go
    PlayClearance,
    /// A screw with its head, its thread and the material around it
    Fastener,
    /// The way of a tool to the head of a screw
    ToolAccess,
    /// A compression spring, which may not buckle
    Spring,
    /// What a length comes to over all tolerances
    ToleranceStack,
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
            Self::Strength => "strength",
            Self::Motion => "motion",
            Self::Rest => "rest",
            Self::Play => "play",
            Self::AssemblyOrder => "assembly-order",
            Self::Latch => "latch",
            Self::PlayClearance => "play-clearance",
            Self::Fastener => "fastener",
            Self::ToolAccess => "tool-access",
            Self::Spring => "spring",
            Self::ToleranceStack => "tolerance-stack",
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
            | Subject::Size
            | Subject::Strength
            | Subject::Motion
            | Subject::Rest
            | Subject::Play
            | Subject::AssemblyOrder
            | Subject::Latch
            | Subject::PlayClearance
            | Subject::Fastener
            | Subject::ToolAccess
            | Subject::ToleranceStack
            | Subject::Spring => Self::Requirements,
        }
    }
}

/// What supports a decided answer, ordered from samples to proof.
///
/// The ordering is for minimum-evidence gates and for combining answers. The kind
/// describes the check within its stated assumptions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Basis {
    /// Finite probes of a larger domain.
    Sampled,
    /// A conservative numerical or geometric bound.
    Bounded,
    /// Every discrete case of the stated check was covered.
    Exhaustive,
    /// An analytic or certified result within the stated model.
    Proof,
}

impl Basis {
    /// The report evidence for this basis.
    pub const fn evidence(self) -> Evidence {
        match self {
            Self::Sampled => Evidence::Sampled,
            Self::Bounded => Evidence::Bounded,
            Self::Exhaustive => Evidence::Exhaustive,
            Self::Proof => Evidence::Proof,
        }
    }
}

/// What supports a report answer, including the absence of evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Evidence {
    /// An analytic or certified result within the stated model.
    Proof,
    /// Every discrete case of the stated check was covered.
    Exhaustive,
    /// A conservative numerical or geometric bound.
    Bounded,
    /// Finite probes of a larger domain.
    Sampled,
    /// The check was inconclusive, unsupported, skipped, or unmeasured.
    None,
}

impl Evidence {
    /// The stable name in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proof => "proof",
            Self::Exhaustive => "exhaustive",
            Self::Bounded => "bounded",
            Self::Sampled => "sampled",
            Self::None => "none",
        }
    }

    /// Whether this evidence meets the requested minimum. Absence of evidence
    /// never meets a requirement, even when supplied as the minimum.
    pub const fn is_at_least(self, minimum: Self) -> bool {
        match minimum {
            Self::Proof => matches!(self, Self::Proof),
            Self::Exhaustive => matches!(self, Self::Exhaustive | Self::Proof),
            Self::Bounded => matches!(self, Self::Bounded | Self::Exhaustive | Self::Proof),
            Self::Sampled => !matches!(self, Self::None),
            Self::None => false,
        }
    }
}

/// The answer to a requirement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// It holds on this basis.
    Holds(Basis),
    /// It fails on this basis.
    Fails(Basis),
    /// The check could not decide.
    NotClear,
    /// The checks do not cover it.
    NotSupported,
    /// The design explicitly waived this check.
    Skipped,
}

impl Verdict {
    /// The stable name in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Holds(_) => "holds",
            Self::Fails(_) => "fails",
            Self::NotClear => "not_clear",
            Self::NotSupported => "not_supported",
            Self::Skipped => "skipped",
        }
    }

    /// The evidence that supports this verdict.
    pub const fn evidence(self) -> Evidence {
        match self {
            Self::Holds(basis) | Self::Fails(basis) => basis.evidence(),
            Self::NotClear | Self::NotSupported | Self::Skipped => Evidence::None,
        }
    }

    /// Whether the check holds, including on samples.
    pub const fn is_holds(self) -> bool {
        matches!(self, Self::Holds(_))
    }

    /// Whether the check holds with at least the requested evidence.
    pub const fn holds_with(self, minimum: Evidence) -> bool {
        self.is_holds() && self.evidence().is_at_least(minimum)
    }

    /// Whether the check holds with a proof.
    pub const fn is_proven(self) -> bool {
        self.holds_with(Evidence::Proof)
    }

    /// Whether this verdict needs an exception before the design can be exported.
    pub const fn is_open(self) -> bool {
        matches!(self, Self::Fails(_) | Self::NotClear | Self::NotSupported)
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

/// How a part moves in a play check
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum PlayWay {
    /// Slides along a direction
    Along(Direction),
    /// Turns around an axis
    Around {
        /// The axis it turns around
        axis: Axis,
        /// Whether it turns counterclockwise as seen from the tip of the axis
        is_counterclockwise: bool,
    },
}

/// What kind of limit a play check asks for
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PlayLimit {
    /// Stops before going farther than a limit
    AtMost,
    /// Goes at least this far before stopping
    AtLeast,
    /// Comes free without anything stopping it
    Free,
}

/// What an answer about a screw looks at
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum HardwareAsk {
    /// Whether the head rests on its face, has room, and lies flush in its recess
    Head,
    /// Whether the screw goes freely through the parts that it clamps
    Hole,
    /// How much of the thread holds
    Thread,
    /// The room between the tip and the end of the hole
    Tip,
    /// The material around the screw
    Wall,
    /// The material under the head and below the hole
    Floor,
}

impl HardwareAsk {
    /// The name in reports
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Hole => "hole",
            Self::Thread => "thread",
            Self::Tip => "tip",
            Self::Wall => "wall",
            Self::Floor => "floor",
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
    /// Which way up the object is used in a rest check, as in `rest:frame+slider/standing`
    Way(String),
    /// The name of a tolerance stack, as in `tolerance-stack:box+lid/lid-gap`
    Stack(Name),
    /// Which move, removed parts and limit a play check asks about, as in
    /// `play:drawer/-x/at-most`, `play:drawer/-x/without:pin/free` or
    /// `play:right/ccw/-y/0,0,0/at-least`
    Play {
        /// Direction of a slide or axis and sense of a turn
        way: PlayWay,
        /// Parts taken out before measuring
        without: Vec<Name>,
        /// Whether it asks for at most, at least or free travel
        limit: PlayLimit,
    },
    /// Which parts have play in a clearance, as in `play-clearance:frame+rotor/loose:rotor`, or
    /// `play-clearance:frame+rotor/moving/loose:rotor` where the parts follow a drive
    Loose {
        /// The parts with play, in the order in which the requirement names them
        parts: Vec<String>,
        /// Whether it is about a whole motion
        is_moving: bool,
    },
    /// Which screw or spring it is, by its place, as in `fastener:lid+box/10,10,8/-z/head` or
    /// `tool-access:lid/10,10,8/-z`
    Placed {
        /// Where the hardware is measured from
        at: Point3,
        /// The way that a screw goes in, or the way to the other end of a spring
        way: Direction,
        /// What an answer about a screw looks at
        ask: Option<HardwareAsk>,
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
        let spot = |by: Point3| {
            let [x, y, z] = [by.x, by.y, by.z].map(|x| plain(x.in_mm()));
            format!("{x},{y},{z}")
        };
        match self {
            Self::Body(name) => write!(f, "{name}"),
            Self::Bodies([one, other]) => write!(f, "{one}+{other}"),
            Self::Fit { sides, pull, way } => {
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
            Self::Way(name) => write!(f, "{name}"),
            Self::Loose { parts, is_moving } => {
                let moving = if *is_moving { "moving/" } else { "" };
                write!(f, "{moving}loose:{}", parts.join("+"))
            }
            Self::Stack(name) => write!(f, "{name}"),
            Self::Play {
                way,
                without,
                limit,
            } => {
                let mut parts = match *way {
                    PlayWay::Along(dir) => vec![way_id(dir.0)],
                    PlayWay::Around {
                        axis,
                        is_counterclockwise,
                    } => vec![
                        if is_counterclockwise { "ccw" } else { "cw" }.into(),
                        way_id(axis.direction.0),
                        spot(axis.through),
                    ],
                };
                if !without.is_empty() {
                    let names: Vec<&str> = without.iter().map(Name::as_str).collect();
                    parts.push(format!("without:{}", names.join("+")));
                }
                parts.push(
                    match limit {
                        PlayLimit::AtMost => "at-most",
                        PlayLimit::AtLeast => "at-least",
                        PlayLimit::Free => "free",
                    }
                    .into(),
                );
                write!(f, "{}", parts.join("/"))
            }
            Self::Placed { at, way, ask } => {
                write!(f, "{}/{}", spot(*at), way_id(way.0))?;
                ask.map_or(Ok(()), |ask| write!(f, "/{}", ask.as_str()))
            }
        }
    }
}

/// The identity of one answer, known before any measurements are made
pub(crate) struct AnswerKey {
    pub(crate) subject: Subject,
    pub(crate) parts: Vec<Name>,
    pub(crate) detail: Option<Detail>,
}

impl AnswerKey {
    pub(crate) fn apply(self, answer: Answer) -> Answer {
        Answer {
            subject: self.subject,
            parts: self.parts,
            detail: self.detail,
            ..answer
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
    /// Whether somebody should look at a finding or waiver before the part prints.
    /// An open answer can carry a warning from one of its other places.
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
    /// How sure a clearance with play is and what shows it. None for every other subject, and where a
    /// press fit holds parts together that the motion moves apart, as nothing is looked at then
    pub evidence: Option<PlayEvidence>,
    /// The bound, the samples and the contributors of a tolerance stack
    pub stack: Option<Box<StackReport>>,
    /// Measurements and gaps for a strength calculation with a filament profile
    pub strength: Option<Box<crate::StrengthReport>>,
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
            evidence: None,
            stack: None,
            strength: None,
        }
    }

    /// The same with everything that is known about the tolerance stack that it is about
    pub(crate) fn with_stack(self, stack: StackReport) -> Self {
        Self {
            stack: Some(Box::new(stack)),
            ..self
        }
    }

    /// An answer with something that a person should look at
    ///
    /// It keeps its number and its place, which a [`Note`] has no room for
    pub(crate) fn warning(subject: Subject, verdict: Verdict, text: String) -> Self {
        Self {
            is_warning: true,
            ..Self::new(subject, verdict, format!("warning: {text}"))
        }
    }

    /// What supports this answer.
    pub const fn evidence(&self) -> Evidence {
        self.verdict.evidence()
    }

    /// Whether this answer holds with at least the requested evidence.
    pub const fn holds_with(&self, minimum: Evidence) -> bool {
        self.verdict.holds_with(minimum)
    }

    /// Whether this answer holds with a proof.
    pub const fn is_proven(&self) -> bool {
        self.verdict.is_proven()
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
        write!(f, " {} [evidence: {}]", self.text, self.evidence().as_str())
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

impl Note {
    /// Notes are informational and carry no evidence for a verdict.
    pub const fn evidence(&self) -> Evidence {
        Evidence::None
    }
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

    /// How many answers there are of each kind
    pub fn tally(&self) -> Tally {
        let mut tally = Tally::default();
        for a in &self.answers {
            let count = match (a.verdict, a.is_warning) {
                (Verdict::Holds(_), false) => &mut tally.holds,
                (Verdict::Holds(_), true) => &mut tally.warnings,
                (Verdict::Skipped, _) => &mut tally.skipped,
                _ if self.is_excepted(a) => &mut tally.excepted,
                _ => &mut tally.open,
            };
            *count += 1;
        }
        tally
    }

    /// Whether the caller goes on without this answer
    ///
    /// An exception is for one answer. Should two ever share a name, it is for neither of them, as
    /// one that nobody has seen could hide behind the other
    pub fn is_excepted(&self, answer: &Answer) -> bool {
        let id = answer.id();
        answer.verdict.is_open()
            && self.exceptions.contains(&id)
            && self.answers.iter().filter(|a| a.id() == id).count() == 1
    }
    /// The answers that keep the design from being printed
    pub fn open(&self) -> impl Iterator<Item = &Answer> {
        self.answers
            .iter()
            .filter(|a| a.verdict.is_open() && !self.is_excepted(a))
    }
}

/// How many answers of a report there are of each kind. Every answer counts once
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// They hold, and there is nothing to look at
    pub holds: usize,
    /// They hold with a warning
    pub warnings: usize,
    /// The design waived these checks.
    pub skipped: usize,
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
            skipped,
            excepted,
            open,
        } = self;
        write!(f, "{holds} hold")?;
        for (count, words) in [
            (warnings, "hold with a warning"),
            (skipped, "skipped"),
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
            let excepted = if self.is_excepted(a) {
                " (excepted)"
            } else {
                ""
            };
            // its verdict is that it holds, and a reader who looks for trouble at the start of a line would go past it
            let word = if a.is_warning && a.verdict.is_holds() {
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
            writeln!(
                f,
                "note {part}{} [evidence: {}]",
                note.text,
                note.evidence().as_str()
            )?;
        }
        write!(f, "digest {}", self.digest)
    }
}
