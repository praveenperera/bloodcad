//! What is asked about a part
//!
//! Nothing here has a default, except for the safety, which every answer shows. Whoever asks says
//! how long the load stays, how warm the part gets and how it prints

use std::fmt;
use std::sync::Arc;

use feruscad_kernel::{Direction, Solid, V3};
use feruscad_units::{Force, Length, Positive, Time};

use crate::decide::Safety;
use crate::evidence::{Known, PrintSettings, Temperature, Treated, Water};
use crate::profile::Profile;

/// A place on the surface of a part, in the coordinates of its solid, in mm
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// The surface up to half of `wide` around a point, as far as it hangs together there. A wall
    /// behind a slot is not part of it
    Around {
        /// The middle
        at: V3,
        /// How wide it is
        wide: Positive<Length>,
    },
    /// The whole flat or round face at a point
    Face {
        /// Any point on it
        at: V3,
    },
}

impl Place {
    /// The point that names it
    pub fn at(self) -> V3 {
        match self {
            Self::Around { at, .. } | Self::Face { at } => at,
        }
    }
}

/// A force, spread evenly over the area of its places together
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    /// How much. 1 kg pulls with 9.81 N
    pub force: Positive<Force>,
    /// Which way it pushes or pulls
    pub toward: Direction,
    /// Where it touches the part. Never empty in a [`Question`]
    pub on: Vec<Place>,
}

/// What keeps a part from moving away
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Supports {
    /// Places that do not move at all, in any direction, at any spot: what is screwed, glued or
    /// clamped
    pub held: Vec<Place>,
    /// Places that lie on something stiff, which stops them and never pulls them back, and on which
    /// they slide
    pub against: Vec<Place>,
}

/// What happens to the part
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// It carries loads
    Carries(Vec<Load>),
    /// It is bent this far, as a clip that snaps in or a clamp that opens
    Opens {
        /// How far
        by: Positive<Length>,
        /// Which way the first place moves
        toward: Direction,
        /// What is moved
        at: Place,
        /// What moves the other way, in place of a support. The distance is that between the two
        against: Option<Place>,
    },
}

/// How long a load stays
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lasts {
    /// It comes and goes at once, as when somebody pulls on a hook
    Moment,
    /// It stays for so long. Plastic then goes on bending, and breaks at much less
    For(Positive<Time>),
}

impl fmt::Display for Lasts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Moment => f.write_str("a moment"),
            Self::For(time) => write!(f, "{:.4} hours", time.get().in_minutes() / 60.0),
        }
    }
}

/// How a part is used, and with that what bars must have been like to tell something about it
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    /// How long the load stays
    pub lasts: Lasts,
    /// The warmest that the part gets while it is loaded
    pub warmest: Temperature,
    /// Whether it takes water. Where nobody says it, a part counts as damp if its plastic is known to
    /// get weaker by that
    pub water: Known<Water>,
    /// What is done to it after the print
    pub treated: Treated,
    /// The way in which it prints, as far as somebody named it. A load that stays is judged by bars that
    /// were printed in this way, and in every way that anybody tested if none is named
    pub way: PrintSettings,
}

impl Service {
    /// A part that is not treated after the print, and nothing else is said about it
    pub const fn new(lasts: Lasts, warmest: Temperature) -> Self {
        Self {
            lasts,
            warmest,
            water: Known::NotSaid,
            treated: Treated::No,
            way: PrintSettings::NOT_SAID,
        }
    }
}

/// The way in which the layers of a part are stacked
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stacked {
    /// Up from the bed, in the coordinates of the solid
    Along(Direction),
    /// Nobody said it, so the worst of all directions counts
    Unknown,
}

/// How the lines of full layers run
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lines {
    /// Each layer across the one below, as slicers do unless told otherwise. An answer names this
    /// as an assumption
    Crossed,
    /// All of them the same way, so the limit of layers counts in every direction
    OneWay,
}

/// How a part prints, as far as that changes what it carries
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Print {
    /// Which way is up
    pub stacked: Stacked,
    /// How the lines run
    pub lines: Lines,
    /// Lines around the outline of each layer
    pub walls: u32,
    /// How wide a line is
    pub line_width: Positive<Length>,
    /// How thick the full layers at the top and at the bottom are, each
    pub lids: Positive<Length>,
    /// The share of the inside that is plastic, above 0 and up to 1
    pub filled: f64,
}

/// Loads, supports and print settings that can be applied to a solid
#[derive(Clone, Debug, PartialEq)]
pub struct LoadCase {
    ask: Ask,
    supports: Supports,
    print: Print,
}

/// A question about one part, which has everything that an answer needs
#[derive(Clone, Debug)]
pub struct Question {
    part: Arc<Solid>,
    ask: Ask,
    supports: Supports,
    service: Service,
    print: Print,
    profile: Arc<Profile>,
    safety: Safety,
    most_move: Option<Positive<Length>>,
}

/// Why something is no question
#[derive(Clone, Debug, PartialEq)]
pub enum QuestionError {
    /// There is no load, or one that touches the part nowhere
    NoLoad,
    /// Nothing holds the part, and the load would push it away
    NothingHolds,
    /// A place is not a point within reach
    BadPlace(V3),
    /// The filling is not a share above 0 and up to 1
    BadFilling(f64),
    /// Without walls there is nothing solid to count on
    NoWalls,
}

impl fmt::Display for QuestionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLoad => f.write_str("there is no load, or one that touches nothing"),
            Self::NothingHolds => {
                f.write_str("nothing holds the part, so the load would push it away")
            }
            Self::BadPlace(at) => {
                write!(f, "{}, {}, {} is no place within reach", at.x, at.y, at.z)
            }
            Self::BadFilling(share) => {
                write!(
                    f,
                    "a filling is a share above 0 and up to 1, and not {share}"
                )
            }
            Self::NoWalls => f.write_str("a part with hollows has at least one wall"),
        }
    }
}

impl std::error::Error for QuestionError {}

impl Question {
    /// A question with a safety of [`Safety::USUAL`]
    pub fn new(
        part: &Arc<Solid>,
        ask: Ask,
        supports: Supports,
        service: Service,
        print: Print,
        profile: &Arc<Profile>,
    ) -> Result<Self, QuestionError> {
        Ok(LoadCase::new(ask, supports, print)?.on(part, service, profile))
    }
}

impl LoadCase {
    /// Checks the load and its supports before a material or geometry is chosen
    pub fn new(ask: Ask, supports: Supports, print: Print) -> Result<Self, QuestionError> {
        let mut places: Vec<Place> = supports.held.clone();
        places.extend(&supports.against);
        let holds_itself = match &ask {
            Ask::Carries(loads) => {
                if loads.is_empty() || loads.iter().any(|l| l.on.is_empty()) {
                    return Err(QuestionError::NoLoad);
                }
                places.extend(loads.iter().flat_map(|l| &l.on));
                false
            }
            Ask::Opens { at, against, .. } => {
                places.push(*at);
                places.extend(against);
                against.is_some()
            }
        };
        if supports.held.is_empty() && !holds_itself {
            return Err(QuestionError::NothingHolds);
        }
        if let Some(bad) = places.iter().find(|p| !p.at().is_in_reach()) {
            return Err(QuestionError::BadPlace(bad.at()));
        }
        // written so that a value that is no number is refused too
        let is_share = print.filled > 0.0 && print.filled <= 1.0;
        if !is_share {
            return Err(QuestionError::BadFilling(print.filled));
        }
        if print.walls == 0 && print.filled < 1.0 {
            return Err(QuestionError::NoWalls);
        }
        Ok(Self {
            ask,
            supports,
            print,
        })
    }

    /// Applies the layer direction of the selected print orientation
    #[must_use]
    pub fn with_stacking(mut self, stacked: Stacked) -> Self {
        self.print.stacked = stacked;
        self
    }

    /// Applies this load case to a part in service
    pub fn on(self, part: &Arc<Solid>, service: Service, profile: &Arc<Profile>) -> Question {
        Question {
            part: part.clone(),
            ask: self.ask,
            supports: self.supports,
            service,
            print: self.print,
            profile: profile.clone(),
            safety: Safety::USUAL,
            most_move: None,
        }
    }
}

impl crate::InPieces for LoadCase {
    fn in_pieces(&self, to: &mut dyn crate::Pieces) {
        let Self {
            ask,
            supports,
            print,
        } = self;
        let Print {
            stacked,
            walls,
            line_width,
            lids,
            filled,
            lines,
        } = print;
        ask.in_pieces(to);
        supports.in_pieces(to);
        match stacked {
            Stacked::Along(way) => {
                to.text("along");
                way.in_pieces(to);
            }
            Stacked::Unknown => to.text("unknown"),
        }
        to.count(*walls as usize);
        line_width.in_pieces(to);
        lids.in_pieces(to);
        filled.in_pieces(to);
        lines.in_pieces(to);
    }
}

impl Question {
    /// The same with another safety
    #[must_use]
    pub fn with_safety(self, safety: Safety) -> Self {
        Self { safety, ..self }
    }

    /// The same with a limit for how far the load may move the part, up to the end of its time
    #[must_use]
    pub fn moving_at_most(self, far: Positive<Length>) -> Self {
        Self {
            most_move: Some(far),
            ..self
        }
    }

    /// The part
    pub fn part(&self) -> &Arc<Solid> {
        &self.part
    }

    /// What happens to it
    pub fn ask(&self) -> &Ask {
        &self.ask
    }

    /// What keeps it in place
    pub fn supports(&self) -> &Supports {
        &self.supports
    }

    /// How it is used
    pub fn service(&self) -> &Service {
        &self.service
    }

    /// How it prints
    pub fn print(&self) -> &Print {
        &self.print
    }

    /// Its filament
    pub fn profile(&self) -> &Arc<Profile> {
        &self.profile
    }

    /// How many times the load it has to take
    pub fn safety(&self) -> Safety {
        self.safety
    }

    /// How far it may move, if somebody asked
    pub fn most_move(&self) -> Option<Positive<Length>> {
        self.most_move
    }
}
