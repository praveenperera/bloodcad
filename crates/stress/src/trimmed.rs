//! Families of bodies as CAD programs store them: exact surfaces that are cut out along edges

mod alone;
mod bench;
mod bumpy;
mod judge;
mod lathe;
mod prism;
mod sides;

use feruscad_kernel::{ShapeError, Solid, Tolerance, TrimmedBody, TrimmedError};

use crate::dice::Dice;
use bench::Bench;

pub use judge::{TrimmedVerdict, trimmed_judge};

/// A family of trimmed bodies
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trimmed {
    /// Walls over outlines of lines, arcs, conics and splines, with holes and slanted tops
    Prism,
    /// Curves around an axis, with tips, rims and a bore
    Lathe,
    /// A block with a spline as its top
    Bumpy,
    /// Balls, rings and eggs, whole or on one rim
    Alone,
    /// One of the first two whose faces were made apart
    Sewn,
}

impl Trimmed {
    /// All of them
    pub const ALL: [Self; 5] = [
        Self::Prism,
        Self::Lathe,
        Self::Bumpy,
        Self::Alone,
        Self::Sewn,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Prism => "prism",
            Self::Lathe => "lathe",
            Self::Bumpy => "bumpy",
            Self::Alone => "alone",
            Self::Sewn => "sewn",
        }
    }

    /// The body of a seed alone
    pub fn body(self, seed: u64) -> Result<TrimmedBody, ShapeError> {
        Ok(self.case(seed)?.body)
    }

    /// The body of a seed. Fails where the random numbers give no surface
    fn case(self, seed: u64) -> Result<TrimmedCase, ShapeError> {
        let d = &mut Dice::new(seed);
        let chord = if d.one_in(2) { 0.05 } else { 0.02 };
        let tolerance = Tolerance::new(chord, 20.0)?;
        let bench = Bench::new(d);
        let made = match self {
            Self::Prism => prism::prism(bench, d)?,
            Self::Lathe => lathe::lathe(bench, d)?,
            Self::Bumpy => bumpy::bumpy(bench, d)?,
            Self::Alone => alone::alone(bench, d)?,
            Self::Sewn => {
                let made = if d.one_in(2) {
                    prism::prism(bench, d)?
                } else {
                    lathe::lathe(bench, d)?
                };
                Made {
                    bench: made.bench.taken_apart(d),
                    ..made
                }
            }
        };
        let body = made.bench.body;
        Ok(TrimmedCase {
            body: if self == Self::Sewn {
                body.sewn(1e-5).with_outlines_agreeing()
            } else {
                body
            },
            frame: made.bench.frame,
            truth: made.truth,
            is_unclear: made.is_unclear,
            is_apart: self == Self::Sewn,
            tolerance,
            chord,
        })
    }
}

/// What a family gives
struct Made {
    bench: Bench,
    truth: judge::Truth,
    /// Whether the body closes with the material on either side of a face, so nobody can know
    is_unclear: bool,
}

/// A random trimmed body with what is known about it
struct TrimmedCase {
    body: TrimmedBody,
    frame: feruscad_kernel::Affine,
    truth: judge::Truth,
    is_unclear: bool,
    tolerance: Tolerance,
    /// Whether its faces had corners of their own
    is_apart: bool,
    /// How far a facet may leave the shape, in mm
    chord: f64,
}

/// What the kernel says about a trimmed body
pub(crate) struct TrimmedAnswers {
    /// Its solid
    pub(crate) solid: Result<Solid, TrimmedError>,
    /// How far its edges miss its faces
    pub(crate) off: Result<f64, TrimmedError>,
}

/// The answers for a seed
pub(crate) fn trimmed_answers(family: Trimmed, seed: u64) -> Result<TrimmedAnswers, ShapeError> {
    let c = family.case(seed)?;
    Ok(TrimmedAnswers {
        solid: c.body.to_solid(c.tolerance),
        off: c.body.off(c.tolerance),
    })
}
