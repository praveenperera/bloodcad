//! Lines so close that they would turn a surface black

use std::ops::Range;

use crate::ink::{FINE, Ink, Line};
use crate::layer::{Layer, Owner};

/// How far a crowd of lines reaches from its middle, in pixels. A crowd is a square of that size, so
/// that small letters, whose lines also touch each other, are none
const REACH: usize = 8;

/// Width of the tiles that remember where lines are, in pixels
pub(crate) const TILE: usize = 16;

/// Sums over blocks of pixels. Entry (x, y) holds the sum of everything above and to the left of it
struct Blocks {
    width: usize,
    height: usize,
    sums: Vec<u32>,
}

impl Blocks {
    /// The sum over the pixels at most [`REACH`] away
    fn near(&self, x: usize, y: usize) -> u32 {
        let (left, top) = (x.saturating_sub(REACH), y.saturating_sub(REACH));
        let right = (x + REACH + 1).min(self.width);
        let bottom = (y + REACH + 1).min(self.height);
        let sum = |x: usize, y: usize| self.sums[y * (self.width + 1) + x];
        sum(right, bottom) + sum(left, top) - sum(left, bottom) - sum(right, top)
    }
}

/// How many samples of a square are lines. A crowd starts where they fill two thirds, which looks
/// black, and spreads from there as long as they fill half. With one limit, a pattern right at it
/// would go in patches
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum Density {
    Sparse,
    Dense,
    Black,
}

impl Density {
    fn of(lines: u32) -> Self {
        const SQUARE: u32 = ((2 * REACH + 1) * (2 * REACH + 1) * FINE * FINE) as u32;
        if 3 * lines > 2 * SQUARE {
            Self::Black
        } else if 2 * lines > SQUARE {
            Self::Dense
        } else {
            Self::Sparse
        }
    }
}

/// Marks the dense places that join a black one with 1, and everything else with 0
fn spread(density: &[Density], width: usize) -> Vec<u8> {
    let mut reached = vec![0; density.len()];
    let mut open = Vec::new();
    for start in 0..density.len() {
        if density[start] != Density::Black || reached[start] == 1 {
            continue;
        }
        reached[start] = 1;
        open.push(start);
        while let Some(i) = open.pop() {
            let x = i % width;
            let beside = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then_some(i + 1),
                i.checked_sub(width),
                (i + width < density.len()).then_some(i + width),
            ];
            for next in beside.into_iter().flatten() {
                if density[next] != Density::Sparse && reached[next] == 0 {
                    reached[next] = 1;
                    open.push(next);
                }
            }
        }
    }
    reached
}

/// How many samples of every pixel are lines
struct LineCounts {
    width: usize,
    height: usize,
    creases: Vec<u8>,
    outlines: Vec<u8>,
}

/// The pixels in the middle of crowds, as 1 in `all` for lines of any kind and in `outlines` for
/// outlines alone
struct Crowds {
    tiles: Vec<bool>,
    all: Vec<u8>,
    outlines: Vec<u8>,
}

impl Crowds {
    /// Whether a tile or one that touches it has the middle of a crowd
    fn touch(&self, column: usize, row: usize, across: usize) -> bool {
        let rows = row.saturating_sub(1)..(row + 2).min(self.tiles.len() / across);
        let columns = column.saturating_sub(1)..(column + 2).min(across);
        rows.into_iter()
            .any(|y| self.tiles[y * across..][columns.clone()].contains(&true))
    }
}

/// A square of [`TILE`] pixels, and what lies around it as far as its pixels look
struct Tile {
    columns: Range<usize>,
    rows: Range<usize>,
    /// The left, right, top and bottom of what lies around
    around: [usize; 4],
}

impl Tile {
    fn new(i: usize, across: usize, width: usize, height: usize) -> Self {
        let span = |k: usize, size: usize| {
            let start = k * TILE;
            let end = (start + TILE).min(size);
            let around = [
                start.saturating_sub(REACH),
                (start + TILE + REACH).min(size),
            ];
            (start..end, around)
        };
        let (columns, [left, right]) = span(i % across, width);
        let (rows, [top, bottom]) = span(i / across, height);
        Self {
            columns,
            rows,
            around: [left, right, top, bottom],
        }
    }

    /// The rows of a picture of numbers that is `across` pixels wide, as far as this tile looks
    fn rows_around<'a>(&self, counts: &'a [u8], across: usize) -> impl Iterator<Item = &'a [u8]> {
        let [left, right, top, bottom] = self.around;
        (top..bottom).map(move |y| &counts[y * across + left..y * across + right])
    }

    fn blocks(&self, counts: &[u8], across: usize) -> Blocks {
        let [left, right, top, bottom] = self.around;
        let (width, height) = (right - left, bottom - top);
        let mut sums = vec![0; (width + 1) * (height + 1)];
        for (y, row) in self.rows_around(counts, across).enumerate() {
            let mut sum = 0;
            for (x, &n) in row.iter().enumerate() {
                sum += u32::from(n);
                sums[(y + 1) * (width + 1) + x + 1] = sums[y * (width + 1) + x + 1] + sum;
            }
        }
        Blocks {
            width,
            height,
            sums,
        }
    }

    /// Its pixels, each with its place in what lies around
    fn pixels(&self) -> impl Iterator<Item = ([usize; 2], [usize; 2])> + '_ {
        let [left, _, top, _] = self.around;
        self.rows.clone().flat_map(move |y| {
            let columns = self.columns.clone();
            columns.map(move |x| ([x, y], [x - left, y - top]))
        })
    }
}

impl Ink {
    /// Takes away lines that run into each other at this size, such as those between hundreds of
    /// narrow facets
    ///
    /// They would turn the surface black, and its shading tells more. All sharp edges in a crowd go,
    /// up to its border, so that a pattern looks the same everywhere. For an outline, only other
    /// outlines count, and one with bare paper beside it always stays
    pub fn clear_crowds(&mut self, layers: &[&Layer]) {
        let counts = self.count_lines();
        let Some(crowds) = counts.find_crowds(&self.tiles, self.tiles_across) else {
            return;
        };
        let (width, across) = (counts.width, self.tiles_across);
        for i in 0..self.tiles.len() {
            if !self.tiles[i] || !crowds.touch(i % across, i / across, across) {
                continue;
            }
            let tile = Tile::new(i, across, width, counts.height);
            let all = tile.blocks(&crowds.all, width);
            let outlines = tile.blocks(&crowds.outlines, width);
            for ([x, y], [u, v]) in tile.pixels() {
                let i = y * width + x;
                let no_creases = counts.creases[i] > 0 && all.near(u, v) > 0;
                let no_outlines = counts.outlines[i] > 0
                    && outlines.near(u, v) > 0
                    && !is_bare_beside(layers, x, y);
                if !no_creases && !no_outlines {
                    continue;
                }
                for v in 0..FINE {
                    let from = (y * FINE + v) * self.width + x * FINE;
                    for line in &mut self.line[from..from + FINE] {
                        let goes = match line {
                            Line::Crease => no_creases,
                            Line::Outline => no_outlines,
                            Line::None | Line::Faint | Line::Torn => false,
                        };
                        if goes {
                            *line = Line::None;
                        }
                    }
                }
            }
        }
    }

    fn count_lines(&self) -> LineCounts {
        let (width, height) = (self.width / FINE, self.height / FINE);
        let mut counts = LineCounts {
            width,
            height,
            creases: vec![0; width * height],
            outlines: vec![0; width * height],
        };
        for i in (0..self.tiles.len()).filter(|&i| self.tiles[i]) {
            let tile = Tile::new(i, self.tiles_across, width, height);
            for ([x, y], _) in tile.pixels() {
                for v in 0..FINE {
                    let from = (y * FINE + v) * self.width + x * FINE;
                    for line in &self.line[from..from + FINE] {
                        match line {
                            Line::Crease => counts.creases[y * width + x] += 1,
                            Line::Outline => counts.outlines[y * width + x] += 1,
                            Line::None | Line::Faint | Line::Torn => {}
                        }
                    }
                }
            }
        }
        counts
    }
}

impl LineCounts {
    /// Finds the middles of all crowds. There is none in most pictures
    fn find_crowds(&self, tiles: &[bool], across: usize) -> Option<Crowds> {
        let width = self.width;
        // what lies between the lines is made only for the first crowd
        let mut found: Option<(Vec<bool>, [Vec<Density>; 2])> = None;
        for i in (0..tiles.len()).filter(|&i| tiles[i]) {
            let tile = Tile::new(i, across, width, self.height);
            let sum = |counts: &[u8]| -> u32 {
                let rows = tile.rows_around(counts, width);
                rows.flatten().map(|&n| u32::from(n)).sum()
            };
            if Density::of(sum(&self.creases) + sum(&self.outlines)) == Density::Sparse {
                continue;
            }
            let creases = tile.blocks(&self.creases, width);
            let outlines = tile.blocks(&self.outlines, width);
            for ([x, y], [u, v]) in tile.pixels() {
                let borders = outlines.near(u, v);
                let dense = Density::of(borders + creases.near(u, v));
                if dense == Density::Sparse {
                    continue;
                }
                let (middles, [all, alone]) = found.get_or_insert_with(|| {
                    let nothing = vec![Density::Sparse; width * self.height];
                    (vec![false; tiles.len()], [nothing.clone(), nothing])
                });
                middles[i] = true;
                all[y * width + x] = dense;
                alone[y * width + x] = Density::of(borders);
            }
        }
        let (tiles, densities) = found?;
        let [all, outlines] = densities.map(|d| spread(&d, width));
        Some(Crowds {
            tiles,
            all,
            outlines,
        })
    }
}

/// Whether nothing is drawn at some place on a pixel or on those that touch it
fn is_bare_beside(layers: &[&Layer], x: usize, y: usize) -> bool {
    let [first, ..] = layers else { return true };
    let columns = x.saturating_sub(1) * FINE..((x + 2) * FINE).min(first.width);
    let mut rows = y.saturating_sub(1) * FINE..((y + 2) * FINE).min(first.height);
    rows.any(|v| {
        let mut columns = columns.clone();
        columns.any(|u| {
            let i = v * first.width + u;
            layers.iter().all(|l| l.owner[i] == Owner::NOTHING)
        })
    })
}
