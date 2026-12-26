//! The sizes that everything else is measured against. They hang together, so all of them live here

use std::f64::consts::PI;

use crate::error::{ShapeError, ShapeErrorKind::BadTolerance};
use crate::trig::{acos, hypot};

/// The farthest a coordinate may be from zero, in mm. Beyond this, rounding comes too close to
/// `SPECK`
pub const REACH: f64 = 1e6;

/// Points closer than this are one point in a sketch
pub(crate) const JOIN: f64 = 1e-9;

/// Edges and triangle heights below this disappear in Booleans, in mm
///
/// 0.02 micron keeps points apart in an STL file, where a coordinate near 128 mm has steps of 0.008 micron
pub const SPECK: f64 = 2e-5;

/// A point may leave the planes around it by this much when it is merged away
pub(crate) const LEVEL: f64 = 1e-6;

/// The finest speck that a Boolean falls back to, when removing larger ones damages the result
pub(crate) const FINEST: f64 = 2e-7;

/// How far a Boolean moves one of the solids along its normals while it asks what lies where
///
/// Faces closer than this count as meeting. It is well above the rounding of any sum of
/// coordinates, so faces meant to be flush end up on one side of each other, and far below a speck
pub(crate) const HAIR: f64 = 1e-6;

/// The hair for when `HAIR` leaves a wall or gap that no file can hold. It goes away with this one,
/// and what a file can hold stays
pub(crate) const WIDE_HAIR: f64 = SPECK;

/// Most points along one curve or path
pub(crate) const MOST_POINTS: usize = 10_000;

/// Most points of all outlines and holes together, which is about 10,000 round holes. Every step up
/// to a solid uses an index, so this only keeps the time and the size of the file sensible
pub(crate) const MOST_DRAWN: usize = 500_000;

/// Most triangles of one swept shape
pub(crate) const MOST_TRIANGLES: usize = 4_000_000;

/// Most separate surfaces in one mesh. The search for the body around a cavity may look at all of
/// them
pub(crate) const MOST_SURFACES: usize = 50_000;

/// How closely flat facets follow a curve
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    pub(crate) chord: f64,
    pub(crate) step: f64,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Tolerance {
    /// A chord of 0.01 mm and turns of 8 degrees, finer than a printer can show
    ///
    /// Facets of cylinders and cones stay within 0.01 mm of the true surface. A ball or a ring curves
    /// both ways and has the chord in both, so the middle of a facet lies up to 0.02 mm deep
    pub const STANDARD: Self = Self {
        chord: 0.01,
        step: 8.0 * PI / 180.0,
    };

    /// `chord` is the largest gap between curve and facet in mm, `degrees` the largest turn per
    /// facet of a circle. A surface that curves both ways can be off by twice the chord
    ///
    /// An ellipse gets as many facets as a circle of its longer radius. It keeps the chord, and
    /// turns faster at its two tips
    pub fn new(chord: f64, degrees: f64) -> Result<Self, ShapeError> {
        let is_good = (SPECK..=10.0).contains(&chord) && (0.1..=90.0).contains(&degrees);
        if is_good {
            Ok(Self {
                chord,
                step: degrees * PI / 180.0,
            })
        } else {
            Err(BadTolerance.into())
        }
    }

    /// The farthest that a surface which curves both ways lies from its facets
    pub(crate) fn most_off(self) -> f64 {
        2.0 * self.chord
    }

    /// The tolerance to use before a stretch, so that it holds afterwards
    pub(crate) fn shrunk(self, stretch: f64) -> Self {
        Self {
            chord: self.chord / stretch,
            step: self.step,
        }
    }

    /// Facets for a circular sweep in radians
    ///
    /// Far too many come out as one more than `MOST_POINTS`, which every caller refuses
    pub(crate) fn facets(self, radius: f64, sweep: f64) -> usize {
        let by_chord = 2.0 * acos((1.0 - self.chord / radius).max(-1.0));
        // the small allowance keeps an exact quarter turn from gaining a facet
        whole_steps((sweep / by_chord.min(self.step) - 1e-9).ceil())
    }
}

/// A count of steps from a number that is already whole, at least 1 and at most one more than
/// `MOST_POINTS`
pub(crate) fn whole_steps(n: f64) -> usize {
    // a number that is none counts as too many
    if n <= MOST_POINTS as f64 {
        n.max(1.0) as usize
    } else {
        MOST_POINTS + 1
    }
}

/// Whether a size is 0, also after the rounding of a calculation
///
/// Such a size switches a feature off and leaves the shape as it is, so that one dimension of a
/// part can do so
pub(crate) fn is_off(size: f64) -> bool {
    size.abs() <= 1e-9
}

/// The longest radius of the ellipse that two vectors span, from their products with themselves and
/// with each other
pub(crate) fn longest_reach(uu: f64, vv: f64, uv: f64) -> f64 {
    ((uu + vv + hypot(uu - vv, 2.0 * uv)) / 2.0).sqrt()
}
