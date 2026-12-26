//! What a line of facts asks, once it is understood

use crate::point::{Bounds, Point, axis};

/// Tolerances without a `within`, in mm, as a share and in degrees
pub(super) const LENGTH_WITHIN: f64 = 0.1;
pub(super) const GAP_WITHIN: f64 = 0.05;
pub(super) const SHARE_WITHIN: f64 = 0.01;
pub(super) const TURN_WITHIN: f64 = 1.0;

/// How much a number may miss its limit, which comes from rounding
const HAIR: f64 = 1e-6;

/// One of the three axes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub(super) fn named(word: &str) -> Option<Self> {
        match word {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        ["x", "y", "z"][self.number()]
    }

    pub(super) fn number(self) -> usize {
        self as usize
    }

    /// The numbers of the two other axes, in the order in which a place has them
    pub(super) fn others(self) -> (usize, usize) {
        match self {
            Self::X => (1, 2),
            Self::Y => (0, 2),
            Self::Z => (0, 1),
        }
    }

    pub(super) fn way(self) -> Point {
        axis(self.number())
    }

    /// The place with these two numbers beside the axis
    pub(super) fn beside(self, u: f64, v: f64) -> Point {
        let (i, j) = self.others();
        axis(i) * u + axis(j) * v
    }

    /// The axis itself, with the two others as its sides
    pub(super) fn frame(self) -> Frame {
        let (i, j) = self.others();
        Frame {
            at: Point::ORIGIN,
            way: self.way(),
            u: axis(i),
            v: axis(j),
        }
    }
}

/// A line that is measured along, with two directions square to it. Places on it count in mm from `at` along `way`
#[derive(Clone, Copy, Debug)]
pub(super) struct Frame {
    pub at: Point,
    pub way: Point,
    pub u: Point,
    pub v: Point,
}

/// From one place on a line to another, in the order in which they were written. An end outside of the part is infinite
#[derive(Clone, Copy, Debug)]
pub(super) struct Range {
    pub from: f64,
    pub to: f64,
}

impl Range {
    pub(super) fn low(self) -> f64 {
        self.from.min(self.to)
    }

    pub(super) fn high(self) -> f64 {
        self.from.max(self.to)
    }
}

/// Where along a line something is asked
#[derive(Clone, Debug)]
pub(super) enum Heights {
    /// Between these ends, at least one pair
    Ranges(Vec<Range>),
    /// The place of the line itself counts
    Here,
    /// Wherever it is
    Anywhere,
}

/// A line with at least one range that counts
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub frame: Frame,
    pub ranges: Vec<Range>,
}

/// What a number may be
#[derive(Clone, Copy, Debug)]
pub(super) enum Limit {
    Near { value: f64, within: f64 },
    Between { low: f64, high: f64 },
    Least(f64),
    Most(f64),
}

impl Limit {
    pub(super) fn holds(self, x: f64) -> bool {
        match self {
            Self::Near { value, within } => (x - value).abs() <= within + HAIR,
            Self::Between { low, high } => x >= low - HAIR && x <= high + HAIR,
            Self::Least(low) => x >= low - HAIR,
            Self::Most(high) => x <= high + HAIR,
        }
    }

    /// Whether it is too small, so that no smaller number would do either
    pub(super) fn is_above(self, x: f64) -> bool {
        match self {
            Self::Near { value, within } => x < value - within - HAIR,
            Self::Between { low, .. } | Self::Least(low) => x < low - HAIR,
            Self::Most(_) => false,
        }
    }

    /// The largest number that can still decide something
    pub(super) fn top(self) -> f64 {
        match self {
            Self::Near { value, within } => value + within,
            Self::Between { high, .. } => high,
            Self::Least(x) | Self::Most(x) => x,
        }
    }
}

/// An outline around the middle of a hole or a post. All sizes are whole widths
#[derive(Clone, Copy, Debug)]
pub(super) enum Outline {
    Circle {
        across: f64,
    },
    Rectangle {
        wide: f64,
        high: f64,
        corner: f64,
    },
    Hexagon {
        across: f64,
    },
    /// An ellipse whose whole edge was then moved outward by `grown`
    Ellipse {
        wide: f64,
        high: f64,
        grown: f64,
    },
}

impl Outline {
    /// The outline moved out by some mm all around, or why there is none
    pub(super) fn grown(self, by: f64) -> Result<Self, &'static str> {
        let (grown, least) = match self {
            Self::Circle { across } => (
                Self::Circle {
                    across: across + 2.0 * by,
                },
                across + 2.0 * by,
            ),
            Self::Hexagon { across } => (
                Self::Hexagon {
                    across: across + 2.0 * by,
                },
                across + 2.0 * by,
            ),
            Self::Rectangle { wide, high, corner } => {
                let (wide, high) = (wide + 2.0 * by, high + 2.0 * by);
                (
                    Self::Rectangle {
                        wide,
                        high,
                        corner: (corner + by).max(0.0),
                    },
                    wide.min(high),
                )
            }
            // the edge around an ellipse is none itself. Farther in than the smallest radius, it would cross itself
            Self::Ellipse { wide, high, grown } => {
                let grown = grown + by;
                let least = wide.min(high) * wide.min(high) / wide.max(high) / 2.0 + grown;
                (Self::Ellipse { wide, high, grown }, least)
            }
        };
        if least <= LEAST_OUTLINE {
            return Err("nothing is left of this outline");
        }
        if grown.widest() > MOST_OUTLINE {
            return Err("an outline is at most 10000 mm wide");
        }
        Ok(grown)
    }

    fn widest(&self) -> f64 {
        match *self {
            Self::Circle { across } | Self::Hexagon { across } => across,
            Self::Rectangle { wide, high, .. } => wide.max(high),
            Self::Ellipse { wide, high, grown } => wide.max(high) + 2.0 * grown,
        }
    }
}

/// An outline narrower than this has no edge to look at, in mm
const LEAST_OUTLINE: f64 = 1e-6;

/// The widest outline in mm. The places along its edge take room and time, and no part is larger
const MOST_OUTLINE: f64 = 10_000.0;

#[derive(Clone, Copy, Debug)]
pub(super) enum EdgeShape {
    Round(f64),
    Bevel(f64),
    Sharp,
}

/// Parts that are measured as one, at least one
#[derive(Clone, Debug)]
pub(super) struct Subject {
    pub names: Vec<String>,
}

impl Subject {
    pub(super) fn name(&self) -> String {
        self.names.join(" + ")
    }
}

/// A turn around a line and then a straight way, as a movement goes from nothing to all of it
#[derive(Clone, Copy, Debug)]
pub(super) struct Travel {
    pub at: Point,
    pub axis: Point,
    pub degrees: f64,
    pub slide: Point,
}

#[derive(Clone, Debug)]
pub(super) struct Move {
    pub part: Subject,
    pub travel: Travel,
}

/// A place on the surface, with the way out if the line gives one
#[derive(Clone, Copy, Debug)]
pub(super) struct Target {
    pub at: Point,
    pub facing: Option<Point>,
}

/// The wall of a hole or a post
#[derive(Clone, Debug)]
pub(super) struct Bore {
    pub is_hole: bool,
    pub outline: Outline,
    /// The width at the second end of a round one that widens
    pub end: Option<f64>,
    pub is_flat: bool,
    pub is_through: bool,
    pub is_ring: bool,
    /// How many degrees of the edge have to be there
    pub arc: f64,
    pub within: f64,
}

/// The ridge of a thread
#[derive(Clone, Copy, Debug)]
pub(super) struct Screw {
    pub radius: f64,
    pub rise: f64,
    pub wide: f64,
    pub turns: Option<f64>,
    pub is_left: bool,
    pub starts: u32,
    pub within: f64,
}

/// Teeth around an axis
#[derive(Clone, Copy, Debug)]
pub(super) struct Teeth {
    pub count: u32,
    pub radius: f64,
    pub wide: Option<f64>,
    pub lean: f64,
    pub within: f64,
}

/// What a cut has to show. At least one of the four is there
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub axis: Axis,
    pub at: f64,
    pub area: Option<Limit>,
    pub outlines: Option<u32>,
    pub holes: Option<u32>,
    pub reach: Option<(Range, Range)>,
    pub within: f64,
}

/// A fact about one part, or about several that are measured as one
#[derive(Clone, Debug)]
pub(super) enum PartFact {
    Bounds {
        low: Point,
        high: Point,
        within: f64,
    },
    Size {
        size: Point,
        within: f64,
    },
    Volume(Limit),
    Bodies(u32),
    Tunnels(u32),
    Places {
        is_solid: bool,
        at: Vec<Point>,
    },
    Stretch {
        is_solid: bool,
        lines: Vec<Line>,
        within: f64,
    },
    Bore {
        bore: Bore,
        lines: Vec<(Frame, Heights)>,
    },
    Wall {
        thick: Limit,
        at: Vec<Point>,
    },
    /// Without `within` it is all of the part
    Walls {
        least: f64,
        within: Option<Bounds>,
    },
    Face {
        at: Vec<Target>,
        within: f64,
    },
    Edge {
        shape: EdgeShape,
        angle: f64,
        at: Vec<Point>,
        within: f64,
    },
    Cut(Cut),
    Reach {
        is_far: bool,
        radius: f64,
        lines: Vec<Line>,
        within: f64,
    },
    Thread {
        screw: Screw,
        lines: Vec<Line>,
    },
    Teeth {
        teeth: Teeth,
        lines: Vec<Line>,
    },
    /// Without `up` it is the way that the part prints
    Overhang {
        most: f64,
        degrees: f64,
        up: Option<Point>,
    },
    Bed {
        least: f64,
        up: Option<Point>,
    },
}

impl PartFact {
    /// How many places and lines it asks about
    fn spots(&self) -> usize {
        match self {
            Self::Places { at, .. } | Self::Wall { at, .. } | Self::Edge { at, .. } => at.len(),
            Self::Face { at, .. } => at.len(),
            Self::Bore { lines, .. } => lines
                .iter()
                .map(|(_, h)| match h {
                    Heights::Ranges(all) => all.len(),
                    Heights::Here | Heights::Anywhere => 1,
                })
                .sum(),
            Self::Stretch { lines, .. }
            | Self::Reach { lines, .. }
            | Self::Thread { lines, .. }
            | Self::Teeth { lines, .. } => lines.iter().map(|l| l.ranges.len()).sum(),
            _ => 1,
        }
    }

    /// Whether several parts that are joined have no answer
    pub(super) fn is_of_one_part(&self) -> bool {
        matches!(
            self,
            Self::Bodies(_)
                | Self::Tunnels(_)
                | Self::Cut(_)
                | Self::Overhang { .. }
                | Self::Bed { .. }
        )
    }
}

/// Which parts a `gap` is between
#[derive(Clone, Debug)]
pub(super) enum Pair {
    All,
    Of(Subject, Subject),
}

/// Movements, each way in `ways` by itself. Without names in `against`, all other parts are in the way
#[derive(Clone, Debug)]
pub(super) struct Movement {
    pub ways: Vec<Vec<Move>>,
    pub against: Vec<String>,
    pub when: Vec<Move>,
}

/// What is measured, and of what
#[derive(Clone, Debug)]
pub(super) enum Measure {
    Part {
        about: Subject,
        fact: PartFact,
    },
    Gap {
        pair: Pair,
        room: Limit,
        when: Vec<Move>,
    },
    Free {
        movement: Movement,
        least: f64,
    },
    Stopped {
        movement: Movement,
        after: Option<Limit>,
    },
}

/// What a line asks
#[derive(Clone, Debug)]
pub(super) enum Question {
    /// Gives the body at a place a name, which all lines may use
    Body {
        part: Subject,
        name: String,
        at: Point,
    },
    Measure(Measure),
}

impl Measure {
    /// How many places, lines and movements it asks about
    fn spots(&self) -> usize {
        match self {
            Self::Part { fact, .. } => fact.spots(),
            Self::Free { movement, .. } | Self::Stopped { movement, .. } => {
                movement.ways.iter().map(Vec::len).sum()
            }
            Self::Gap { .. } => 1,
        }
    }

    /// Every part that is measured or moved, but not those that only stand in the way
    pub(super) fn names(&self) -> Vec<&str> {
        let own: Vec<&Subject> = match self {
            Self::Part { about, .. } => vec![about],
            Self::Gap {
                pair: Pair::All, ..
            } => Vec::new(),
            Self::Gap {
                pair: Pair::Of(a, b),
                ..
            } => vec![a, b],
            Self::Free { movement, .. } | Self::Stopped { movement, .. } => {
                movement.ways.iter().flatten().map(|m| &m.part).collect()
            }
        };
        own.into_iter()
            .flat_map(|s| s.names.iter().map(String::as_str))
            .collect()
    }
}

/// A question with the line that asks it
#[derive(Clone, Debug)]
pub(super) struct Asked {
    pub line: u64,
    pub text: String,
    pub question: Question,
}

impl Asked {
    /// The part that the line is about, if it stands under a heading
    pub(super) fn about(&self) -> Option<&Subject> {
        match &self.question {
            Question::Body { part, .. } => Some(part),
            Question::Measure(Measure::Part { about, .. }) => Some(about),
            Question::Measure(_) => None,
        }
    }

    /// How many places, lines and movements it asks about
    pub(super) fn spots(&self) -> usize {
        match &self.question {
            Question::Body { .. } => 1,
            Question::Measure(m) => m.spots(),
        }
    }

    /// Every part that is measured or moved, but not those that only stand in the way
    pub(super) fn names(&self) -> Vec<&str> {
        match &self.question {
            Question::Body { part, .. } => part.names.iter().map(String::as_str).collect(),
            Question::Measure(m) => m.names(),
        }
    }
}
