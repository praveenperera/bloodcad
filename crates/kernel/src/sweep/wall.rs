//! The wall that a sweep leaves of its inside, as thick everywhere as it was asked for

mod caps;
mod corner;
mod cuts;
mod moved;
mod progress;
mod ring;
mod skin;

use super::along::slide;
use super::error::{SweepError, in_hundredths};
use super::rings::{Rings, check_walls, ring_cut, shift_of_cut};
use super::stations::{Station, check_bends};
use crate::budget::{CURVES, Limit, step};
use crate::error::ShapeErrorKind::TooFine;
use crate::tolerance::{MOST_TRIANGLES, REACH, SPECK, Tolerance};
use crate::vector::V3;
use cuts::wall_cuts;
use moved::{Move, moved_ring};
use progress::Progress;

pub(super) use caps::{capped_ends, closing_ring};

/// The most that a wall may miss its thickness, in mm, on top of the chord of its facets
///
/// It may be thicker by `WALL_SPARE`, and by more beside a corner that it goes around
pub(super) const WALL_SLACK: f64 = 0.01;

/// Two sides that turn by less than this stand for one curve, as a cosine
const WALL_SMOOTH: f64 = 0.966;

/// How often a gap between two rings is halved for an even wall, and how many times as many rings
/// there may be then
const WALL_HALVES: usize = 8;
const WALL_RINGS: usize = 4;

/// What `sweep` leaves of the inside
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SweepWall {
    /// All of it
    #[default]
    Solid,
    /// A tube with this wall inside the outline, open at both ends
    ///
    /// The thickness is measured square to the surface, also where the outline grows, twists or
    /// bends. Corners stay sharp
    Inside(f64),
    /// A tube with this wall around the outline, which gives the size of the passage
    Outside(f64),
}

impl SweepWall {
    /// How far a wall around the outline reaches beyond it. None for a size that is refused later
    pub(super) fn outside(self) -> Option<f64> {
        match self {
            Self::Outside(w) if w > 0.0 && w <= REACH => Some(w),
            Self::Solid | Self::Inside(_) | Self::Outside(_) => None,
        }
    }

    /// The wall to build, if there is to be one
    pub(super) fn side(self) -> Result<Option<WallSide>, SweepError> {
        let checked = |w: f64, side: fn(f64) -> WallSide| {
            if w > SPECK && w <= REACH {
                Ok(Some(side(w)))
            } else {
                Err(SweepError::BadSize)
            }
        };
        match self {
            Self::Solid => Ok(None),
            Self::Inside(w) => checked(w, WallSide::Inside),
            Self::Outside(w) => checked(w, WallSide::Outside),
        }
    }
}

/// On which side of the outline a wall lies, and how thick it is
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WallSide {
    Inside(f64),
    Outside(f64),
}

impl WallSide {
    /// The thickness
    pub(super) fn wall(self) -> f64 {
        match self {
            Self::Inside(w) | Self::Outside(w) => w,
        }
    }

    /// Above zero toward the inside, which is on the left of every side of an outline
    fn sign(self) -> f64 {
        match self {
            Self::Inside(_) => 1.0,
            Self::Outside(_) => -1.0,
        }
    }

    /// The thickness with its sign
    fn signed(self) -> f64 {
        self.sign() * self.wall()
    }
}

/// The rings of a tube, which hold the outer loop and then the inner one that runs the other way
/// around
pub(super) struct Tube {
    pub(super) rings: Rings,
    /// More than before where the wall needed them
    pub(super) stops: Vec<Station>,
    /// How many points further each loop lies at the end of a closed path
    pub(super) shift: Option<Vec<usize>>,
}

/// Puts a second ring beside every ring, as far away as the wall is thick
///
/// `seam` says how many points further the last ring of a closed path lies on the first one, and
/// `rows_at` gives the outline at other stops
pub(super) fn walled(
    mut rows: Vec<Vec<V3>>,
    mut stops: Vec<Station>,
    seam: Option<usize>,
    side: WallSide,
    length: f64,
    tolerance: Tolerance,
    rows_at: impl Fn(&[Station]) -> Result<Vec<Vec<V3>>, SweepError>,
) -> Result<Tube, SweepError> {
    let cuts = wall_cuts(&rows, &stops, seam, side.wall())?;
    let seam = seam.map(|by| shift_of_cut(&cuts, by));
    let n: usize = cuts.iter().sum();
    let mut known = Progress::start(rows.len());
    // more rings go where the wall between two of them is not even yet
    let most = WALL_RINGS * rows.len();
    let mut halved = 0;
    let made = loop {
        check_walls(2 * n, rows.len() - 1)?;
        if 4 * n * rows.len() > MOST_TRIANGLES {
            return Err(TooFine.into());
        }
        for row in &mut rows {
            *row = ring_cut(row, &cuts);
        }
        let old = progress::OldRings {
            rows: &rows,
            stops: &stops,
            seam,
            length,
        };
        let made = old.walled(known, side, tolerance)?;
        if halved == WALL_HALVES {
            break made;
        }
        match made.finer(&stops, most) {
            Err(made) => break made,
            Ok((more, kept)) => {
                halved += 1;
                rows = rows_at(&more)?;
                stops = more;
                known = kept;
            }
        }
    };
    if let Some(k) = made.gaps.iter().position(|g| g.uneven) {
        return Err(SweepError::UnevenWall {
            along: in_hundredths(stops[k].share * length),
            wall: side.wall(),
        });
    }
    let moved: Vec<Vec<V3>> = made.rings.into_iter().map(|r| r.points).collect();
    check_bends(&moved, &stops, length, 0.0)?;
    let places = rows
        .into_iter()
        .zip(moved)
        .map(|(own, moved)| {
            let (mut outer, inner) = match side {
                WallSide::Inside(_) => (own, moved),
                WallSide::Outside(_) => (moved, own),
            };
            // a hole runs the other way around
            outer.extend((0..n).map(|i| inner[(n - i) % n]));
            outer
        })
        .collect();
    Ok(Tube {
        rings: Rings {
            outline: vec![n, n],
            places,
        },
        stops,
        shift: seam.map(|by| vec![by, (n - by) % n]),
    })
}

/// The rings of a wall around the outline, moved out flat, to see early where a bend is too tight
/// for them
pub(super) fn rough_wall(
    rows: &[Vec<V3>],
    stops: &[Station],
    wall: f64,
) -> Result<Vec<Vec<V3>>, Limit> {
    let moved = |(row, stop): (&Vec<V3>, &Station)| {
        step(CURVES * row.len())?;
        // a ring that leans moves square to the path, and then slides back into its plane
        let is_slanted = stop.is_corner() || stop.leans();
        let mut level = row.clone();
        let normal = if is_slanted {
            slide(&mut level, stop.at, stop.before, stop.before);
            stop.before
        } else {
            stop.normal()
        };
        // the true wall can miss by the slack
        let far = -(wall + WALL_SLACK);
        let moves = vec![
            Move {
                start: far,
                end: far
            };
            row.len()
        ];
        Ok(match moved_ring(&level, normal, &moves) {
            Some(mut ring) => {
                if is_slanted {
                    slide(&mut ring.points, stop.at, normal, stop.normal());
                }
                ring.points
            }
            None => row.clone(),
        })
    };
    rows.iter().zip(stops).map(moved).collect()
}
