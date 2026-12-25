//! A drawing as cells of ink and paper, and what a round line leaves of them

use super::super::error::{DetailError, DetailErrorKind};
use crate::budget::{Limit, step};
use crate::curve::by_place;
use crate::region::{Region, encloses, polygon_area};
use crate::vector::{V2, v2};

/// Cells of the picture along one line of the nozzle
const LINE_CELLS: usize = 8;

/// The longest tip of a stroke in cells that may get lost, which is two lines and leaves corners from
/// 25 degrees on
const TIP: f64 = 2.0 * LINE_CELLS as f64;

/// The deepest notch that may fill up, five lines. In a bold M it takes about four
const NOTCH: f64 = 5.0 * LINE_CELLS as f64;

/// The free border around the drawing, two lines wide
const BORDER: usize = 2 * LINE_CELLS;

/// The most cells of a picture, for a sign of about 300 x 200 mm
const MOST_CELLS: f64 = 3e7;

/// The share of an area that corners may lose
const MOST_LOST: f64 = 0.1;

/// How far the edge of an area can be from what is left of it, in cells, where the line follows the
/// edge
const BESIDE: usize = 3;

/// What an area of the picture is made of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Color {
    /// A stroke
    Ink,
    /// A gap, a hole, or all around the drawing
    Paper,
}

impl Color {
    /// How long a lost piece of it may be, in cells
    fn longest_loss(self) -> f64 {
        match self {
            Self::Ink => TIP,
            Self::Paper => NOTCH,
        }
    }
}

/// The number of an area. Those outside of all loops have 0, and the others the place of their loop
/// among `edges`, counted from 1
type Area = u32;

/// The area outside of all loops
const OUTSIDE: Area = 0;

/// A closed line in cells, and the areas right inside and outside of it
struct Edge {
    points: Vec<V2>,
    inner: Area,
    outer: Area,
}

/// A picture of a drawing with a free border
///
/// Each cell has the number of the innermost loop around it. So each number stands for one stroke or
/// one gap
pub(super) struct Picture {
    areas: Vec<Area>,
    colors: Vec<Color>,
    width: usize,
    height: usize,
    edges: Vec<Edge>,
}

/// A piece of an edge of at most one cell
#[derive(Clone, Copy)]
struct Step {
    length: f64,
    /// Whether something of the area is left next to it
    is_near: bool,
}

/// Fills all cells of the same kind that hang together with the first one, over their four sides
///
/// `take` tells whether a cell belongs to them, and is asked only until it says yes. Fails when the
/// budget is used up
fn flood(
    first: usize,
    open: &mut Vec<usize>,
    picture: &Picture,
    mut take: impl FnMut(usize) -> bool,
) -> Result<(), Limit> {
    open.push(first);
    while let Some(i) = open.pop() {
        step(1)?;
        open.extend(picture.beside(i).filter(|&k| take(k)));
    }
    Ok(())
}

impl Picture {
    /// Fills the cells whose middle lies inside of each loop
    pub(super) fn of(regions: &[Region], least_stroke: f64) -> Result<Self, DetailError> {
        // the round line is a cell narrower, since it can miss up to one between two edges
        let cell = least_stroke / (LINE_CELLS + 1) as f64;
        let mut low = v2(f64::INFINITY, f64::INFINITY);
        let mut high = v2(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in regions.iter().flat_map(|r| r.loops().iter().flatten()) {
            low = v2(low.x.min(p.x), low.y.min(p.y));
            high = v2(high.x.max(p.x), high.y.max(p.y));
        }
        let across = ((high.x - low.x) / cell).ceil();
        let up = ((high.y - low.y) / cell).ceil();
        let borders = 2.0 * BORDER as f64;
        let fits = (across + borders) * (up + borders) <= MOST_CELLS;
        if !fits {
            return Err(DetailErrorKind::TooFine.into());
        }
        // the outline comes first, and its holes follow
        let colors = [Color::Ink]
            .into_iter()
            .chain(std::iter::repeat(Color::Paper));
        let mut loops: Vec<(&Vec<V2>, Color)> = regions
            .iter()
            .flat_map(|r| r.loops().iter().zip(colors.clone()))
            .collect();
        // what lies within something else is smaller, and is filled after it
        loops.sort_by(|a, b| by_place(&polygon_area(b.0).abs(), &polygon_area(a.0).abs()));
        let (width, height) = (across as usize + 2 * BORDER, up as usize + 2 * BORDER);
        let mut picture = Self {
            areas: vec![OUTSIDE; width * height],
            colors: vec![Color::Paper],
            width,
            height,
            edges: Vec::with_capacity(loops.len()),
        };
        let border = v2(BORDER as f64, BORDER as f64);
        for (points, color) in loops {
            let points: Vec<V2> = points
                .iter()
                .map(|&p| (p - low) * (1.0 / cell) + border)
                .collect();
            step(picture.edges.iter().map(|e| e.points.len()).sum())?;
            // the last one that goes around it is the innermost
            let outer = picture
                .edges
                .iter()
                .rev()
                .find(|e| encloses(&e.points, points[0]))
                .map_or(OUTSIDE, |e| e.inner);
            let inner = picture.colors.len() as Area;
            picture.colors.push(color);
            picture.fill(&points, inner)?;
            picture.edges.push(Edge {
                points,
                inner,
                outer,
            });
        }
        Ok(picture)
    }

    /// Gives the cells inside a loop a number. The points are in cells
    fn fill(&mut self, points: &[V2], number: Area) -> Result<(), Limit> {
        // where each row of cells crosses the line
        let mut crossings: Vec<Vec<f64>> = vec![Vec::new(); self.height];
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            let first = (a.y.min(b.y) - 0.5).floor() as usize;
            let last = (a.y.max(b.y) - 0.5).ceil() as usize;
            step(last - first)?;
            for (row, crossings) in crossings.iter_mut().enumerate().take(last + 1).skip(first) {
                let y = row as f64 + 0.5;
                if (a.y > y) != (b.y > y) {
                    crossings.push(a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y));
                }
            }
        }
        let rows = self.areas.chunks_exact_mut(self.width);
        for (cells, mut crossings) in rows.zip(crossings) {
            step(1 + crossings.len())?;
            crossings.sort_by(by_place);
            for [from, to] in crossings.as_chunks::<2>().0 {
                let (from, to) = ((from - 0.5).ceil() as usize, (to - 0.5).ceil() as usize);
                cells[from..to.max(from)].fill(number);
            }
        }
        Ok(())
    }

    fn color_at(&self, i: usize) -> Color {
        self.colors[self.areas[i] as usize]
    }

    /// The cells at the four sides of a cell, unless the picture ends there
    fn beside(&self, i: usize) -> impl Iterator<Item = usize> + use<> {
        let (x, y) = (i % self.width, i / self.width);
        let sides = [
            (x > 0).then(|| i - 1),
            (x + 1 < self.width).then(|| i + 1),
            (y > 0).then(|| i - self.width),
            (y + 1 < self.height).then(|| i + self.width),
        ];
        sides.into_iter().flatten()
    }

    /// Whether every stroke, or every gap, stays whole when a round line fills it
    pub(super) fn survives(&self, color: Color) -> Result<bool, Limit> {
        let own: Vec<bool> = self
            .areas
            .iter()
            .map(|&a| self.colors[a as usize] == color)
            .collect();
        // where the middle of the line can go, the line fills everything around it
        let left = opposite(&self.eroded(&opposite(&self.eroded(&own)?))?);
        let lost = own.iter().zip(&left).filter(|&(&o, &l)| o && !l).count();
        let inked = (0..own.len())
            .filter(|&i| self.color_at(i) == Color::Ink)
            .count();
        Ok(lost as f64 <= MOST_LOST * inked as f64
            && self.stays_whole(&left, color)?
            && self.stays_apart(&left, color)?
            && self.loses_no_piece(&left, color)?)
    }

    /// Whether the line leaves exactly one piece of each area
    fn stays_whole(&self, left: &[bool], color: Color) -> Result<bool, Limit> {
        let mut pieces = vec![0_u32; self.colors.len()];
        let mut is_open = left.to_vec();
        let mut open = Vec::new();
        for first in 0..is_open.len() {
            if !is_open[first] {
                continue;
            }
            let area = self.areas[first];
            pieces[area as usize] += 1;
            is_open[first] = false;
            flood(first, &mut open, self, |k| {
                let takes = is_open[k] && self.areas[k] == area;
                is_open[k] &= !takes;
                takes
            })?;
        }
        let own = self.colors.iter().zip(&pieces);
        Ok(own.into_iter().all(|(&c, &n)| c != color || n == 1))
    }

    /// Whether the areas on both sides of a stroke or gap stay apart where the line leaves nothing
    fn stays_apart(&self, left: &[bool], color: Color) -> Result<bool, Limit> {
        let mut is_open = opposite(left);
        let mut open = Vec::new();
        for first in 0..is_open.len() {
            if !is_open[first] {
                continue;
            }
            is_open[first] = false;
            let mut other = None;
            let mut meets = false;
            let mut look = |i: usize| {
                if self.color_at(i) != color {
                    let area = self.areas[i];
                    meets |= *other.get_or_insert(area) != area;
                }
            };
            look(first);
            flood(first, &mut open, self, |k| {
                let takes = is_open[k];
                if takes {
                    is_open[k] = false;
                    look(k);
                }
                takes
            })?;
            if meets {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Whether no lost piece is too long
    ///
    /// It walks along the edges, because a piece can be thinner than a cell. Its two sides are twice
    /// as long as it
    fn loses_no_piece(&self, left: &[bool], color: Color) -> Result<bool, Limit> {
        let most = 2.0 * color.longest_loss();
        for e in &self.edges {
            let is_inner = self.colors[e.inner as usize] == color;
            let area = if is_inner { e.inner } else { e.outer };
            let steps = self.steps_along(e, left, area)?;
            let Some(start) = steps.iter().rposition(|s| s.is_near) else {
                return Ok(false);
            };
            let mut lost = 0.0;
            let holds = steps[start..].iter().chain(&steps[..start]).all(|s| {
                lost = if s.is_near { 0.0 } else { lost + s.length };
                lost <= most
            });
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn steps_along(&self, e: &Edge, left: &[bool], area: Area) -> Result<Vec<Step>, Limit> {
        let mut steps = Vec::new();
        for (i, &a) in e.points.iter().enumerate() {
            let way = e.points[(i + 1) % e.points.len()] - a;
            let count = way.len().ceil().max(1.0);
            // each looks at the cells around it
            step(BESIDE * BESIDE * count as usize)?;
            steps.extend((0..count as usize).map(|k| Step {
                length: way.len() / count,
                is_near: self.is_left_near(left, area, a + way * ((k as f64 + 0.5) / count)),
            }));
        }
        Ok(steps)
    }

    /// Whether a cell of an area is left next to a place on its edge
    fn is_left_near(&self, left: &[bool], area: Area, at: V2) -> bool {
        // the border keeps every edge far from the end of the picture
        let (x, y) = (at.x as usize, at.y as usize);
        (y - BESIDE..=y + BESIDE).any(|v| {
            let row = v * self.width;
            (row + x - BESIDE..=row + x + BESIDE).any(|i| left[i] && self.areas[i] == area)
        })
    }

    /// Keeps the marked cells that have a marked circle as wide as the line around them. Beyond the
    /// picture nothing changes
    fn eroded(&self, marked: &[bool]) -> Result<Vec<bool>, Limit> {
        const R: usize = LINE_CELLS / 2;
        // half the width of the circle in each row
        let half: [usize; R + 1] = std::array::from_fn(|dy| {
            (0..=R)
                .rev()
                .find(|dx| dx * dx + dy * dy <= R * R)
                .unwrap_or(0)
        });
        let mut out = marked.to_vec();
        for i in 0..marked.len() {
            step(1)?;
            // an empty cell empties the circle around it, but most lie among other empty ones
            if marked[i] || self.beside(i).all(|k| !marked[k]) {
                continue;
            }
            let (x, y) = (i % self.width, i / self.width);
            for v in y.saturating_sub(R)..=(y + R).min(self.height - 1) {
                let half = half[v.abs_diff(y)];
                let (from, to) = (x.saturating_sub(half), (x + half).min(self.width - 1));
                let row = v * self.width;
                out[row + from..=row + to].fill(false);
            }
        }
        Ok(out)
    }
}

fn opposite(marked: &[bool]) -> Vec<bool> {
    marked.iter().map(|&m| !m).collect()
}
