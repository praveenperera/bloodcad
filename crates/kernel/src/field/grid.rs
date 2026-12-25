//! The places at which a shape is sampled

use super::error::{
    CellLimit, FieldError,
    FieldErrorKind::{BadSampling, BadSize, Nothing, TooManySamples},
};
use crate::bounds::Bounds;
use crate::solid::parts;
use crate::tolerance::REACH;
use crate::vector::{V3, v3};

/// Most places at which a field is sampled, which takes 512 MB. About 100 mm in each direction at
/// 0.2 mm
pub const MOST_SAMPLES: usize = 134_217_728;

/// The smallest cell in mm. Crossings stay a hundredth of a cell apart, well above `SPECK`
pub(crate) const LEAST_CELL: f64 = 0.01;

/// How many cells the longest side gets unless someone asks for another number
const STANDARD_ACROSS: usize = 48;

/// Empty cells around a shape unless someone asks for more
const STANDARD_PADDING: usize = 2;

/// How finely a shape is sampled, and how much empty space goes around it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampling {
    detail: Detail,
    padding: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Detail {
    Cell(f64),
    Across(usize),
}

/// The same as [`Sampling::STANDARD`]
impl Default for Sampling {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Sampling {
    /// 48 cells along the longest side, with 2 empty cells around, like brepjs
    pub const STANDARD: Self = Self {
        detail: Detail::Across(STANDARD_ACROSS),
        padding: STANDARD_PADDING,
    };

    /// Cells of one size in mm. Edges are rounded by up to 0.9 of a cell, and walls need two cells
    ///
    /// Whatever sticks out or cuts in by less than a cell can vanish without an error. A tip that
    /// gets thinner all the way loses the end below about a cell of thickness, up to 3 cells long
    /// at 30 degrees and 8 at 10
    pub fn cell(size: f64) -> Result<Self, FieldError> {
        if !(LEAST_CELL..=REACH).contains(&size) {
            return Err(BadSampling.into());
        }
        Ok(Self {
            detail: Detail::Cell(size),
            padding: STANDARD_PADDING,
        })
    }

    /// This many cells along the longest side of the shape. brepjs calls this `resolution`
    pub fn across(cells: usize) -> Result<Self, FieldError> {
        if !(1..=MOST_SAMPLES).contains(&cells) {
            return Err(BadSampling.into());
        }
        Ok(Self {
            detail: Detail::Across(cells),
            padding: STANDARD_PADDING,
        })
    }

    /// Changes the number of empty cells around the shape. A later outward offset needs room for
    /// its distance
    pub fn padded(self, cells: usize) -> Result<Self, FieldError> {
        if !(1..=MOST_SAMPLES).contains(&cells) {
            return Err(BadSampling.into());
        }
        Ok(Self {
            padding: cells,
            ..self
        })
    }

    /// The size of the cells for a shape whose longest side has this length
    pub(crate) fn cell_for(self, longest: f64) -> f64 {
        match self.detail {
            Detail::Cell(size) => size,
            Detail::Across(cells) => longest / cells as f64,
        }
    }
}

/// The places at which shapes are sampled. Fields on the same grid can be combined
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub(crate) first: V3,
    pub(crate) cell: f64,
    /// How many places there are along x, y and z
    pub(crate) count: [usize; 3],
}

/// How many samples lie along a side of this length
fn samples_along(length: f64, cell: f64, padding: usize) -> f64 {
    // the small allowance keeps a whole number of cells from gaining one
    (length / cell - 1e-9).ceil().max(1.0) + 2.0 * padding as f64
}

/// A size of cell just above the smallest one that needs at most `most` samples
fn smallest_cell(size: V3, padding: usize, most: f64) -> Option<f64> {
    let fits = |cell: f64| {
        let all = parts(size).map(|length| samples_along(length, cell, padding));
        all[0] * all[1] * all[2] <= most
    };
    let longest = size.x.max(size.y).max(size.z);
    let (mut low, mut high) = (0.0, longest.max(LEAST_CELL));
    if !fits(high) {
        return None;
    }
    while high - low > 1e-4 * high {
        let middle = 0.5 * (low + high);
        if fits(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    // three digits read better, and a larger cell only needs fewer samples
    let mut step = 1e-4;
    while high > 1000.0 * step {
        step *= 10.0;
    }
    let short = (high / step).ceil() * step;
    // a multiple of a decimal step has rounding of its own at the end
    let short = format!("{short:.4}").parse().unwrap_or(short);
    Some(if fits(short) { short } else { high })
}

impl Grid {
    /// Covers a box and the padding around it
    ///
    /// Fails before it takes any memory when that needs more than [`MOST_SAMPLES`], and says which
    /// size of cell fits
    pub fn over(bounds: Bounds, sampling: Sampling) -> Result<Self, FieldError> {
        Self::sized(bounds, sampling, MOST_SAMPLES)
    }

    /// [`Grid::over`] with another limit, for a grid of which only a part is sampled
    pub(crate) fn sized(
        bounds: Bounds,
        sampling: Sampling,
        most: usize,
    ) -> Result<Self, FieldError> {
        let size = bounds.size();
        if !(bounds.low.is_in_reach() && bounds.high.is_in_reach()) {
            return Err(BadSize.into());
        }
        if !(size.x > 0.0 && size.y > 0.0 && size.z > 0.0) {
            return Err(Nothing.into());
        }
        let cell = sampling.cell_for(size.x.max(size.y).max(size.z));
        // false for a cell that is not a number too
        let is_wide_enough = cell >= LEAST_CELL;
        if !is_wide_enough {
            return Err(BadSampling.into());
        }
        let counts = parts(size).map(|length| samples_along(length, cell, sampling.padding));
        if counts[0] * counts[1] * counts[2] > most as f64 {
            return Err(TooManySamples(CellLimit {
                cell,
                fits: smallest_cell(size, sampling.padding, most as f64),
            })
            .into());
        }
        // centered, so a symmetric part stays symmetric and flat sides fall between two samples
        let [x, y, z] = counts.map(|n| n - 1.0);
        let half = v3(x, y, z) * (cell / 2.0);
        let first = bounds.center() - half;
        if !(first.is_in_reach() && (bounds.center() + half).is_in_reach()) {
            return Err(BadSize.into());
        }
        Ok(Self {
            first,
            cell,
            count: counts.map(|n| n as usize),
        })
    }

    /// The size of a cell in mm
    pub fn cell(self) -> f64 {
        self.cell
    }

    /// Number of places sampled
    pub fn samples(self) -> usize {
        let [x, y, z] = self.count;
        x * y * z
    }

    /// The place of a sample by its numbers along x, y and z
    #[inline]
    pub(crate) fn place(self, [x, y, z]: [usize; 3]) -> V3 {
        v3(
            self.first.x + x as f64 * self.cell,
            self.first.y + y as f64 * self.cell,
            self.first.z + z as f64 * self.cell,
        )
    }

    /// The number of a sample in the list of all of them, where x runs fastest
    #[inline]
    pub(crate) fn index(self, [x, y, z]: [usize; 3]) -> usize {
        (z * self.count[1] + y) * self.count[0] + x
    }

    /// How far apart neighbors along x, y and z are in the list
    #[inline]
    pub(crate) fn steps(self) -> [usize; 3] {
        [1, self.count[0], self.count[0] * self.count[1]]
    }

    /// The samples of row `r` along x
    #[inline]
    pub(crate) fn row(self, r: usize) -> impl Iterator<Item = V3> {
        let [across, deep, _] = self.count;
        (0..across).map(move |x| self.place([x, r % deep, r / deep]))
    }

    /// The value at a place from the eight samples around it. Places beyond the grid count as on its
    /// rim
    pub(crate) fn between(self, values: &[f32], p: V3) -> f64 {
        let at = parts((p - self.first) * (1.0 / self.cell));
        let at = [0, 1, 2].map(|d| at[d].clamp(0.0, (self.count[d] - 1) as f64 - 1e-9));
        let low = at.map(|x| x as usize);
        let share = [0, 1, 2].map(|d| at[d] - low[d] as f64);
        let [_, back, up] = self.steps();
        let first = self.index(low);
        (0..8)
            .map(|corner| {
                let is_far = [corner & 1, corner >> 1 & 1, corner >> 2].map(|far| far == 1);
                let part = |d: usize| if is_far[d] { share[d] } else { 1.0 - share[d] };
                let [x, y, z] = is_far.map(usize::from);
                part(0) * part(1) * part(2) * f64::from(values[first + z * up + y * back + x])
            })
            .sum()
    }

    /// The box from the first to the last sample
    pub(crate) fn bounds(self) -> Bounds {
        Bounds {
            low: self.first,
            high: self.place(self.count.map(|n| n - 1)),
        }
    }

    /// Whether a sample has a neighbor on every side
    #[inline]
    pub(crate) fn is_within(self, at: [usize; 3]) -> bool {
        (0..3).all(|d| at[d] > 0 && at[d] + 1 < self.count[d])
    }
}

#[cfg(test)]
mod tests {
    use super::{Grid, MOST_SAMPLES, Sampling};
    use crate::bounds::Bounds;
    use crate::field::error::{CellLimit, FieldErrorKind};
    use crate::vector::{ORIGIN, v3};

    fn room(x: f64, y: f64, z: f64) -> Bounds {
        Bounds {
            low: ORIGIN,
            high: v3(x, y, z),
        }
    }

    #[test]
    fn a_grid_says_which_cell_fits() {
        for (size, padding) in [
            (room(300.0, 300.0, 300.0), 2),
            (room(5000.0, 3.0, 0.5), 2),
            (room(900.0, 900.0, 12.0), 40),
        ] {
            let with = |cell: f64| {
                let sampling = Sampling::cell(cell).unwrap().padded(padding).unwrap();
                Grid::over(size, sampling)
            };
            let FieldErrorKind::TooManySamples(CellLimit {
                cell,
                fits: Some(fits),
            }) = with(0.01).unwrap_err().kind
            else {
                panic!("a grid that large is refused");
            };
            assert_eq!(cell, 0.01);
            assert!(with(fits).unwrap().samples() <= MOST_SAMPLES);
            // the size works as the text writes it too
            let text = with(0.01).unwrap_err().to_string();
            let (_, told) = text.split_once("and cells of ").unwrap();
            let told = told.split_once(" mm").unwrap().0.parse().unwrap();
            assert!(with(told).is_ok(), "{text}");
            // and nothing much smaller does
            assert!(with(0.985 * fits).is_err(), "{fits}");
        }
        let much = Sampling::cell(1.0).unwrap().padded(1000).unwrap();
        assert_eq!(
            Grid::over(room(1.0, 1.0, 1.0), much).unwrap_err().kind,
            FieldErrorKind::TooManySamples(CellLimit {
                cell: 1.0,
                fits: None
            })
        );
    }
}
