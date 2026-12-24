//! Sweeps, tubes and lofts of random outlines along random paths

pub mod cases;
pub mod coils;
pub mod judge;
pub mod made;
mod necks;
pub mod spread;

use bloodcad_kernel::{Profile, ShapeError, Solid, SweepError, SweepOptions, V3, Wire, sweep};

/// How closely the facets of these sweeps follow the surface, in mm
pub const CHORD: f64 = 0.02;

/// A family of random sweeps
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Swept {
    /// Bars, rings and tubes along paths of every kind
    Sweeps,
    /// Ducts from a round collar to a flat mouth around a bend
    Ducts,
    /// Straight tubes from outlines with a neck
    Necks,
    /// Bends that are mostly too tight for their outline
    TightBends,
    /// Outlines that change on the way, with every frame and kind of size
    Changing,
    /// Outlines that reach out to paths beside the way
    Guided,
    /// Lofts between random outlines, some with tips
    Lofts,
    /// Springs that are pushed, pulled or turned
    Springs,
    /// Pipes with branches
    Pipes,
    /// Pipes with branches and round crotches
    RoundedPipes,
}

impl Swept {
    /// All families
    pub const ALL: [Self; 10] = [
        Self::Sweeps,
        Self::Ducts,
        Self::Necks,
        Self::TightBends,
        Self::Changing,
        Self::Guided,
        Self::Lofts,
        Self::Springs,
        Self::Pipes,
        Self::RoundedPipes,
    ];

    /// What the command line calls it
    pub fn name(self) -> &'static str {
        match self {
            Self::Sweeps => "sweeps",
            Self::Ducts => "ducts",
            Self::Necks => "necks",
            Self::TightBends => "tight-bends",
            Self::Changing => "changing",
            Self::Guided => "guided",
            Self::Lofts => "lofts",
            Self::Springs => "springs",
            Self::Pipes => "pipes",
            Self::RoundedPipes => "rounded-pipes",
        }
    }
}

/// A plane in which an open path ends
#[derive(Clone, Copy, Debug)]
pub struct End {
    /// The end of the path
    pub at: V3,
    /// The way of the path there, of length 1
    pub way: V3,
}

/// A random sweep and what it should come out as
#[derive(Clone, Debug)]
pub struct SweepCase {
    /// The outline
    pub profile: Profile,
    /// The way that it goes
    pub path: Wire,
    /// Everything else about it
    pub options: SweepOptions,
    /// The volume without the wall. Every outline keeps its middle on the path
    pub volume: f64,
    /// Where an open path ends
    pub ends: Vec<End>,
    /// What was drawn, for a report
    pub label: String,
}

impl SweepCase {
    /// Builds it
    pub fn solid(&self) -> Result<Solid, SweepError> {
        sweep(&self.profile, &self.path, &self.options)
    }
}

/// The first shape of a seed that a family cannot draw
pub type Drawn<T> = Result<T, ShapeError>;
