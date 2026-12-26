//! A picture of a surface as a grid of heights

use std::fmt;

/// A picture of a surface: a grid of heights from 0, the lowest, to 1, the highest
///
/// Each number stands for a small square, like a pixel, and they blend into each other
#[derive(Clone, Debug, PartialEq)]
pub struct HeightMap {
    columns: usize,
    rows: usize,
    heights: Vec<f64>,
}

/// Why some numbers are no height map
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeightMapError {
    /// Fewer than 2 rows, or fewer than 2 numbers in a row
    TooSmall,
    /// A row that is not as long as the first one
    Uneven {
        /// Its number, counted from 0
        row: usize,
    },
    /// A height below 0 or above 1, or one that is not a number
    OutOfRange {
        /// The number of its row, counted from 0
        row: usize,
        /// Its place in the row, counted from 0
        column: usize,
    },
    /// All heights are the same, so nothing can stretch them
    Even,
}

impl fmt::Display for HeightMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooSmall => f.write_str("a height map has at least 2 rows of 2 numbers"),
            Self::Uneven { row } => write!(f, "row {row} is not as long as the first one"),
            Self::OutOfRange { row, column } => {
                write!(f, "number {column} of row {row} is no height from 0 to 1")
            }
            Self::Even => f.write_str("all heights are the same"),
        }
    }
}

impl std::error::Error for HeightMapError {}

impl HeightMap {
    /// The heights row by row from the top, each row from left to right. At least 2 x 2 numbers
    /// from 0 to 1
    pub fn new(rows: &[impl AsRef<[f64]>]) -> Result<Self, HeightMapError> {
        let columns = rows.first().map_or(0, |r| r.as_ref().len());
        if rows.len() < 2 || columns < 2 {
            return Err(HeightMapError::TooSmall);
        }
        let mut heights = Vec::with_capacity(rows.len() * columns);
        for (r, row) in rows.iter().enumerate() {
            let row = row.as_ref();
            if row.len() != columns {
                return Err(HeightMapError::Uneven { row: r });
            }
            if let Some(column) = row.iter().position(|h| !(0.0..=1.0).contains(h)) {
                return Err(HeightMapError::OutOfRange { row: r, column });
            }
            heights.extend(row);
        }
        Ok(Self {
            columns,
            rows: rows.len(),
            heights,
        })
    }

    /// Takes heights in any unit, and stretches them so that the lowest becomes 0 and the highest 1
    pub fn stretched(rows: &[impl AsRef<[f64]>]) -> Result<Self, HeightMapError> {
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for (r, row) in rows.iter().enumerate() {
            for (column, &h) in row.as_ref().iter().enumerate() {
                if !h.is_finite() {
                    return Err(HeightMapError::OutOfRange { row: r, column });
                }
                low = low.min(h);
                high = high.max(h);
            }
        }
        // the range of huge numbers can be endless, and all of them would become the same
        let has_range = high > low && (high - low).is_finite();
        if !has_range {
            return Err(if low > high {
                HeightMapError::TooSmall
            } else {
                HeightMapError::Even
            });
        }
        let share = |h: &f64| ((h - low) / (high - low)).clamp(0.0, 1.0);
        let shares: Vec<Vec<f64>> = rows
            .iter()
            .map(|row| row.as_ref().iter().map(share).collect())
            .collect();
        Self::new(&shares)
    }

    /// How many numbers each row of the map has
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// How many rows of numbers the map has
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The heights of a row, counted from 0 at the top, from left to right
    pub fn row(&self, row: usize) -> &[f64] {
        &self.heights[row * self.columns..(row + 1) * self.columns]
    }
}
