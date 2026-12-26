//! What the 3D viewer can play: parts that follow a drive, and parts that go together
//!
//! A track is data and no program. The page knows how to turn and to slide, and a track says which parts do so, around what and
//! how far

use feruscad_kernel::{Affine, Direction, PartMove, PartTrack, REACH, V3};
use serde::Serialize;

use super::{affine_to_gl_mat4, round4, round6};
use crate::error::TrackError;

/// The most places of one path that a page holds. It goes evenly from each to the next
pub(super) const MOST_PLACES: usize = 720;

/// What the drive of a motion counts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveUnit {
    /// The angle of something that turns
    Degrees,
    /// The way of something that slides
    Millimeters,
}

/// Parts of a viewer that make the same way
#[derive(Clone, Debug)]
pub struct Mover {
    /// Their numbers in the parts of the [`Viewer`](super::Viewer), from 0
    pub parts: Vec<usize>,
    /// How they follow the drive, from where the assembled view has them
    pub track: PartTrack,
}

/// One part that goes into its place
#[derive(Clone, Debug)]
pub struct Insertion {
    /// What the page calls it
    pub name: String,
    /// The numbers of what belongs to it in the parts of the [`Viewer`](super::Viewer), from 0
    pub parts: Vec<usize>,
    /// The way that it goes until it is in its place
    pub toward: Direction,
    /// How far before its place it starts, in mm. More than 0 and at most 1 km
    pub distance: f64,
}

/// Something that the page can play
///
/// [`Viewer::render`](super::Viewer::render) refuses one that has nothing to play, or numbers for which no part has a place
#[derive(Clone, Debug)]
pub enum Track {
    /// Parts that move together, because one drive moves all of them
    Motion {
        /// What the page calls it
        name: String,
        /// What the drive counts
        unit: DriveUnit,
        /// Where the drive starts and where it ends, which are two different places. The parts are where the assembled view has them when it is at 0
        range: [f64; 2],
        /// The parts that move, at least one
        movers: Vec<Mover>,
    },
    /// Parts that go together one after the other
    Assembly {
        /// What the page calls it
        name: String,
        /// Those that go in, at least one, the first one first. All others are there from the start
        steps: Vec<Insertion>,
    },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum RawTrack {
    Motion {
        name: String,
        unit: &'static str,
        from: f64,
        to: f64,
        movers: Vec<RawMover>,
    },
    Assembly {
        name: String,
        steps: Vec<RawStep>,
    },
}

#[derive(Serialize)]
pub(super) struct RawMover {
    parts: Vec<usize>,
    #[serde(flatten)]
    way: RawWay,
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum RawWay {
    /// All of these, one after the other
    Moves(Vec<RawMove>),
    /// From one place to the next
    Path {
        /// The place in the assembled part that goes straight between two places
        middle: [f64; 3],
        places: Vec<RawPlace>,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
enum RawMove {
    /// By so many degrees for each unit of the drive
    Turn {
        through: [f64; 3],
        axis: [f64; 3],
        ratio: f64,
    },
    /// By so many mm for each unit of the drive
    Slide { along: [f64; 3], ratio: f64 },
}

#[derive(Serialize)]
struct RawPlace {
    at: f64,
    mat: [f64; 16],
}

#[derive(Serialize)]
pub(super) struct RawStep {
    name: String,
    parts: Vec<usize>,
    toward: [f64; 3],
    distance: f64,
}

impl Track {
    /// Refuses what would leave a part of the page without a place. `count` is how many parts the viewer has
    pub(super) fn check(&self, count: usize) -> Result<(), TrackError> {
        let parts: Vec<&[usize]> = match self {
            Self::Motion { range, movers, .. } => {
                let [from, to] = *range;
                // what is no number is never within reach
                let is_range = from.abs() <= REACH && to.abs() <= REACH && from != to;
                if !is_range {
                    return Err(TrackError::BadRange);
                }
                for mover in movers {
                    let moves = match &mover.track {
                        PartTrack::Moves(moves) => moves,
                        PartTrack::Path(path) => {
                            // The middle is the average of the two corners of the bounds.
                            if !path.middle().is_finite() {
                                return Err(TrackError::BadPath);
                            }
                            continue;
                        }
                    };
                    for m in moves {
                        if !(-REACH..=REACH).contains(&m.ratio()) {
                            return Err(TrackError::BadRatio);
                        }
                        if let PartMove::Turn { around, .. } = m
                            && (!around.through.is_in_reach()
                                || !around.direction.vector().is_finite())
                        {
                            return Err(TrackError::BadAxis);
                        }
                    }
                }
                movers.iter().map(|own| own.parts.as_slice()).collect()
            }
            Self::Assembly { steps, .. } => {
                let is_way = |own: &Insertion| own.distance > 0.0 && own.distance <= REACH;
                if !steps.iter().all(is_way) {
                    return Err(TrackError::BadDistance);
                }
                steps.iter().map(|own| own.parts.as_slice()).collect()
            }
        };
        if parts.iter().all(|group| group.is_empty()) {
            return Err(TrackError::Empty);
        }
        match parts.into_iter().flatten().find(|&&part| part >= count) {
            Some(&part) => Err(TrackError::MissingPart { part }),
            None => Ok(()),
        }
    }

    /// For the page, with the numbers of the parts that it shows. `shown` has that number for each part of the viewer
    pub(super) fn raw(&self, shown: &[usize]) -> RawTrack {
        match self {
            Self::Motion {
                name,
                unit,
                range: [from, to],
                movers,
            } => RawTrack::Motion {
                name: name.clone(),
                unit: match unit {
                    DriveUnit::Degrees => "deg",
                    DriveUnit::Millimeters => "mm",
                },
                from: *from,
                to: *to,
                movers: movers
                    .iter()
                    .map(|own| RawMover {
                        parts: numbers(&own.parts, shown),
                        way: way_of(&own.track, [*from, *to]),
                    })
                    .collect(),
            },
            Self::Assembly { name, steps } => RawTrack::Assembly {
                name: name.clone(),
                steps: steps
                    .iter()
                    .map(|own| RawStep {
                        name: own.name.clone(),
                        parts: numbers(&own.parts, shown),
                        toward: unit(own.toward),
                        distance: own.distance,
                    })
                    .collect(),
            },
        }
    }
}

/// The parts that the page shows, each of them once. Bodies of one part are one there
fn numbers(parts: &[usize], shown: &[usize]) -> Vec<usize> {
    let mut all: Vec<usize> = parts
        .iter()
        .filter_map(|&part| shown.get(part).copied())
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn way_of(track: &PartTrack, [from, to]: [f64; 2]) -> RawWay {
    match track {
        PartTrack::Moves(moves) => RawWay::Moves(moves.iter().map(move_of).collect()),
        PartTrack::Path(path) => {
            let mut places: Vec<(f64, Affine)> =
                path.places().map(|(at, p)| (at, p.map())).collect();
            if places.len() > MOST_PLACES {
                let share = |k: usize| k as f64 / (MOST_PLACES - 1) as f64;
                places = (0..MOST_PLACES)
                    .map(|k| from + (to - from) * share(k))
                    .map(|at| (at, path.placement_at(at).map()))
                    .collect();
            }
            RawWay::Path {
                middle: point(path.middle()),
                places: told_apart(places.into_iter().map(|(at, map)| RawPlace {
                    at: round6(at),
                    mat: affine_to_gl_mat4(map),
                })),
            }
        }
    }
}

/// One place for each value of the drive that the page tells apart, and always both ends of the path
fn told_apart(places: impl Iterator<Item = RawPlace>) -> Vec<RawPlace> {
    let mut out: Vec<RawPlace> = Vec::new();
    let mut last = None;
    for place in places {
        if out.last().is_none_or(|own| own.at != place.at) {
            out.push(place);
            last = None;
        } else {
            last = Some(place);
        }
    }
    if let Some(last) = last {
        // the end takes the place of what is at the same value, but not that of the start
        if out.len() > 1 {
            out.pop();
        }
        out.push(last);
    }
    out
}

fn move_of(own: &PartMove) -> RawMove {
    match own {
        PartMove::Turn { around, ratio } => RawMove::Turn {
            through: point(around.through),
            axis: unit(around.direction),
            ratio: *ratio,
        },
        PartMove::Slide { along, ratio } => RawMove::Slide {
            along: unit(*along),
            ratio: *ratio,
        },
    }
}

fn point(at: V3) -> [f64; 3] {
    [at.x, at.y, at.z].map(round4)
}

fn unit(way: Direction) -> [f64; 3] {
    let V3 { x, y, z } = way.vector();
    [x, y, z].map(round6)
}
