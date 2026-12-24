//! What a round line of plastic leaves of a texture

use std::collections::VecDeque;
use std::f64::consts::TAU;

use super::net::{Cells, Net};
use crate::tolerance::{JOIN, SPECK};
use crate::trig::sin_cos;
use crate::vector::{V2, v2};

/// Places on the rim of the line that are looked at when it lies within a cell
const RIM: u32 = 8;

/// What is left of a texture
#[derive(Clone, Copy, Debug)]
pub(in super::super) struct Drawn {
    /// How much of the ups and downs the line can follow, from 0 to 1
    pub(in super::super) share_left: f64,
    /// From the lowest to the highest point of the map, in mm
    pub(in super::super) depth: f64,
}

/// Which heights around a place count
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Highest,
    Lowest,
}

/// The ups and downs of a texture on its surface, for [`Nozzle::texture`](crate::Nozzle::texture)
#[derive(Clone, Debug)]
pub struct TextureShape {
    pub(super) net: Net,
    /// Width and height of the cells at the place, in mm
    pub(super) cell: V2,
    /// How far the steepest cell leans out, in degrees
    pub(in super::super) overhang: f64,
}

impl TextureShape {
    /// What a round line of a width leaves of the texture. It leaves out ridges that are narrower,
    /// and fills valleys that are narrower
    pub(in super::super) fn drawn(&self, line: f64) -> Drawn {
        let r = v2(0.5 * line / self.cell.x, 0.5 * line / self.cell.y);
        let drawn = self
            .net
            .outermost(r, Reach::Lowest)
            .outermost(r, Reach::Highest)
            .outermost(r, Reach::Highest)
            .outermost(r, Reach::Lowest);
        let heights = &self.net.heights;
        let low = heights.iter().fold(f64::INFINITY, |low, &h| low.min(h));
        let high = heights
            .iter()
            .fold(f64::NEG_INFINITY, |high, &h| high.max(h));
        let before = self.net.spread();
        Drawn {
            share_left: if before > SPECK {
                (drawn.spread() / before).min(1.0)
            } else {
                1.0
            },
            depth: high - low,
        }
    }
}

/// Half the length of the chords of an ellipse at each whole step from its middle, for `most` steps
/// or less
fn chords(reach: f64, half: f64, most: usize) -> Vec<f64> {
    (0..=most)
        .map(|j| j as f64 / reach)
        .take_while(|&share| share <= 1.0)
        .map(|share| half * (1.0 - share * share).sqrt())
        .collect()
}

/// The highest number up to `reach` places away from each one, where a row that `closes` starts anew
/// at its end
fn highest_near(row: &[f64], reach: usize, closes: bool) -> Vec<f64> {
    let n = row.len();
    if 2 * reach + 1 >= n && closes {
        let most = row.iter().fold(f64::NEG_INFINITY, |most, &h| most.max(h));
        return vec![most; n];
    }
    // the places of a closed row are counted from `reach` before its first one
    let before = if closes { reach } else { 0 };
    let last = if closes { n + 2 * reach } else { n };
    let mut out = Vec::with_capacity(n);
    // places that may still be the highest, each lower than the one before
    let mut open: VecDeque<(usize, f64)> = VecDeque::new();
    let mut next = 0;
    for i in 0..n {
        let window = (before + i).saturating_sub(reach)..(before + i + reach + 1).min(last);
        for k in next..window.end {
            let h = row[(k + n - before) % n];
            while open.back().is_some_and(|&(_, last)| last <= h) {
                open.pop_back();
            }
            open.push_back((k, h));
        }
        next = window.end;
        while open.front().is_some_and(|&(k, _)| k < window.start) {
            open.pop_front();
        }
        out.push(open.front().map_or(f64::NEG_INFINITY, |&(_, h)| h));
    }
    out
}

impl Cells {
    /// The rows that lie `d` above and below one
    fn rows_beside(&self, j: usize, d: usize) -> impl Iterator<Item = usize> + use<> {
        let (above, below) = if self.rise.closes() {
            (
                Some((j + d) % self.up),
                Some((j + self.up - d % self.up) % self.up),
            )
        } else {
            (
                Some(j + d).filter(|&k| k <= self.up),
                (d > 0).then(|| j.checked_sub(d)).flatten(),
            )
        };
        above.into_iter().chain(below)
    }
}

impl Net {
    /// The highest or the lowest of the heights within a radius in cells around each corner
    ///
    /// Heights between the corners are blends, so the highest one lies on a corner or on the rim of
    /// the circle. The rim is looked at where it crosses the lines of the net, and at eight points
    /// when it lies within a cell. Where cells are narrower, the circle covers more of them
    fn outermost(&self, radius: V2, reach: Reach) -> Self {
        let sign = match reach {
            Reach::Highest => 1.0,
            Reach::Lowest => -1.0,
        };
        let cells = &self.cells;
        let columns = cells.columns();
        let lines: Vec<Vec<f64>> = (0..=cells.up)
            .map(|j| (0..columns).map(|i| sign * self.at(i, j)).collect())
            .collect();
        let mut heights = Vec::with_capacity(self.heights.len());
        for j in 0..=cells.up {
            let mut reach = v2(radius.x / cells.wide[j].max(JOIN), radius.y);
            // half of the way around reaches all of a row
            if cells.closes {
                reach.x = reach.x.min(0.5 * cells.across as f64 + 1.0);
            }
            // half the width of the circle on each line above its middle, and half its height on
            // each line beside it
            let wide = chords(reach.y, reach.x, cells.up);
            let tall = chords(reach.x, reach.y, cells.across);
            let mut rim: Vec<V2> = (0..RIM)
                .map(|turn| {
                    let (s, c) = sin_cos(TAU * f64::from(turn) / f64::from(RIM));
                    v2(c * reach.x, s * reach.y)
                })
                .collect();
            for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                let across = wide.iter().enumerate().skip(1);
                rim.extend(across.map(|(k, &w)| v2(x * w, y * k as f64)));
                let up = tall.iter().enumerate().skip(1);
                rim.extend(up.map(|(i, &t)| v2(x * i as f64, y * t)));
            }
            let mut row: Vec<f64> = (0..columns)
                .map(|i| {
                    rim.iter().fold(f64::NEG_INFINITY, |most, d| {
                        most.max(sign * self.between(i as f64 + d.x, j as f64 + d.y))
                    })
                })
                .collect();
            for (d, &half) in wide.iter().enumerate() {
                for other in cells.rows_beside(j, d) {
                    let near = highest_near(&lines[other], half.floor() as usize, cells.closes);
                    for (h, near) in row.iter_mut().zip(near) {
                        *h = h.max(near);
                    }
                }
            }
            heights.extend(row.into_iter().map(|h| sign * h));
        }
        Self {
            cells: cells.clone(),
            heights,
        }
    }

    /// The height between the corners. Beyond an edge the map goes on as it ends, or starts anew
    /// around the part
    fn between(&self, x: f64, y: f64) -> f64 {
        let within = |x: f64, count: usize, closes: bool| {
            let all = count as f64;
            let at = if closes {
                x - all * (x / all).floor()
            } else {
                x.clamp(0.0, all)
            };
            let cell = at.floor().min(all - 1.0);
            (cell as usize, at - cell)
        };
        let (a, p) = within(x, self.cells.across, self.cells.closes);
        let (b, q) = within(y, self.cells.up, self.cells.rise.closes());
        (self.at(a, b) * (1.0 - p) + self.at(a + 1, b) * p) * (1.0 - q)
            + (self.at(a, b + 1) * (1.0 - p) + self.at(a + 1, b + 1) * p) * q
    }

    /// How far the heights lie from their mean, as a standard deviation over the surface
    fn spread(&self) -> f64 {
        let columns = self.cells.columns();
        let heights = || {
            let wide = |k: usize| self.cells.wide[k / columns];
            self.heights
                .iter()
                .enumerate()
                .map(move |(k, &h)| (wide(k), h))
        };
        let (n, sum) = heights().fold((0.0, 0.0), |(n, sum), (wide, h)| (n + wide, sum + wide * h));
        let mean = sum / n;
        let squares = heights().fold(0.0, |sum, (wide, h)| sum + wide * (h - mean) * (h - mean));
        (squares / n).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::{Reach, highest_near};
    use crate::detail::stretch::Tips;
    use crate::detail::texture::net::{Cells, Net, Rise};
    use crate::vector::v2;

    #[test]
    fn highest_number_near_each_one() {
        for n in [1_usize, 2, 7, 12] {
            let row: Vec<f64> = (0..n).map(|i| ((7 * i * i + 3 * i) % 11) as f64).collect();
            for reach in [0, 1, 3, 6, 20] {
                for closes in [false, true] {
                    let is_near = |i: usize, j: usize| {
                        let away = i.abs_diff(j);
                        away <= reach || (closes && n - away <= reach)
                    };
                    let most_near = |i| {
                        let near = (0..n).filter(|&j| is_near(i, j));
                        near.map(|j| row[j]).fold(f64::NEG_INFINITY, f64::max)
                    };
                    let wanted: Vec<f64> = (0..n).map(most_near).collect();
                    assert_eq!(highest_near(&row, reach, closes), wanted, "{n} {reach}");
                }
            }
        }
    }

    fn net(across: usize, rise: Rise, wide: Vec<f64>, heights: Vec<f64>) -> Net {
        Net {
            cells: Cells {
                across,
                up: wide.len() - 1,
                copies: 1,
                closes: true,
                rise,
                wide,
            },
            heights,
        }
    }

    const OPEN: Rise = Rise::Ends(Tips {
        low: false,
        high: false,
    });

    #[test]
    fn line_covers_more_cells_of_a_narrow_row() {
        let heights = (0..3 * 32).map(|k| f64::from(k % 32 == 10));
        let row = net(32, OPEN, vec![1.0, 0.25, 1.0], heights.collect());
        let drawn = row.outermost(v2(1.0, 0.4), Reach::Highest);
        for (j, reach) in [(0, 1), (1, 4), (2, 1)] {
            assert!((drawn.at(10 + reach, j) - 1.0).abs() < 1e-9);
            assert!((drawn.at(10 - reach, j) - 1.0).abs() < 1e-9);
            assert!(drawn.at(10 + reach + 2, j) < 0.5);
        }
    }

    #[test]
    fn line_on_a_ring_goes_on_from_the_last_row_to_the_first() {
        let heights = (0..36).map(|k| f64::from(!(4..32).contains(&k)));
        let ring = net(4, Rise::Closes, vec![1.0; 9], heights.collect());
        let around = ring.outermost(v2(1.0, 1.0), Reach::Highest);
        for (j, high) in [(0, 1.0), (1, 1.0), (2, 0.0), (6, 0.0), (7, 1.0), (8, 1.0)] {
            assert!((around.at(0, j) - high).abs() < 1e-9, "row {j}");
        }
    }

    #[test]
    fn row_without_any_width_has_no_part_in_the_surface() {
        let heights = vec![0.0, 2.0, 0.0, 2.0, 50.0, -50.0, 9.0, 0.0];
        let odd = net(4, OPEN, vec![1.0, 0.0], heights);
        assert!((odd.spread() - 1.0).abs() < 1e-12);
    }
}
