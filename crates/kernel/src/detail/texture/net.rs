//! The heights of a map at the corners of the cells that lie on a surface

use super::super::heights::HeightMap;
use super::super::stretch::Tips;
use crate::tolerance::JOIN;

/// What becomes of the lowest and of the highest row of a net
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rise {
    /// The last row is the first one again, as around the tube of a ring
    Closes,
    /// Each of them ends in an edge or at the tip of a dome, where the whole row is one point
    Ends(Tips),
}

impl Rise {
    pub(super) fn closes(self) -> bool {
        self == Self::Closes
    }

    pub(super) fn has_low_edge(self) -> bool {
        matches!(self, Self::Ends(tips) if !tips.low)
    }

    pub(super) fn has_high_edge(self) -> bool {
        matches!(self, Self::Ends(tips) if !tips.high)
    }
}

/// How the cells of a net lie on their surface
#[derive(Clone, Debug)]
pub(super) struct Cells {
    pub(super) across: usize,
    pub(super) up: usize,
    /// How many copies of the map lie side by side
    pub(super) copies: usize,
    /// Whether the net goes all the way around the part, so that its last column is the first one
    /// again
    pub(super) closes: bool,
    pub(super) rise: Rise,
    /// How much wider the cells of each row are than those at the place
    pub(super) wide: Vec<f64>,
}

impl Cells {
    /// The columns of points that differ from each other
    pub(super) fn columns(&self) -> usize {
        if self.closes {
            self.across
        } else {
            self.across + 1
        }
    }

    /// The place of a corner in a list of all heights
    pub(super) fn point(&self, i: usize, j: usize) -> usize {
        j * self.columns() + i % self.columns()
    }
}

/// A share of a row of pixels
#[derive(Clone, Copy, Debug, PartialEq)]
struct PixelShare {
    pixel: usize,
    share: f64,
}

/// The shares of the pixels that lie within one cell around each of `count + 1` points, or within
/// one pixel when that is wider. That blends neighbors, and keeps all of a fine map
fn pixel_shares(pixels: usize, count: usize, closes: bool) -> Vec<Vec<PixelShare>> {
    let all = pixels as f64;
    let wide = (all / count as f64).max(1.0);
    let n = pixels as i64;
    let around = |i: usize| {
        let from = all * i as f64 / count as f64 - 0.5 * wide;
        let to = from + wide;
        let part = |p: i64| to.min(p as f64 + 1.0) - from.max(p as f64);
        (from.floor() as i64..to.ceil() as i64)
            .filter(|&p| part(p) > 0.0)
            .map(|p| {
                // beyond the edge, the last pixel goes on
                let pixel = if closes {
                    p.rem_euclid(n)
                } else {
                    p.clamp(0, n - 1)
                };
                PixelShare {
                    pixel: pixel as usize,
                    share: part(p) / wide,
                }
            })
            .collect()
    };
    (0..=count).map(around).collect()
}

/// The sum of a row of pixels up to a place in it. `sums` has those at the edges of all pixels
fn pixels_up_to(sums: &[f64], x: f64, closes: bool) -> f64 {
    let n = sums.len() - 1;
    let all = n as f64;
    if closes {
        let laps = (x / all).floor();
        let rest = (x - laps * all).clamp(0.0, all);
        let i = (rest.floor() as usize).min(n - 1);
        return laps * sums[n] + sums[i] + (rest - i as f64) * (sums[i + 1] - sums[i]);
    }
    // beyond the edge, the last pixel goes on
    let i = (x.max(0.0).floor() as usize).min(n - 1);
    sums[i] + (x - i as f64) * (sums[i + 1] - sums[i])
}

/// Heights over the surface at the corners of the cells, row by row from below
///
/// A net that closes around the part leaves out the last column, which is the first one again. One
/// that closes from its top to its bottom still has its last row, which is the same as the first
/// one
#[derive(Clone, Debug)]
pub(super) struct Net {
    pub(super) cells: Cells,
    pub(super) heights: Vec<f64>,
}

impl Net {
    /// The map at the corners of the cells, still from 0 to 1
    pub(super) fn new(map: &HeightMap, cells: Cells) -> Self {
        let closes = cells.closes;
        let widest = cells.wide.iter().fold(0.0_f64, |most, &w| most.max(w));
        let rows = pixel_shares(map.rows(), cells.up, cells.rise.closes());
        let sums: Vec<Vec<f64>> = (0..map.rows())
            .map(|r| {
                let mut sum = 0.0;
                let edges = map.row(r).iter().map(|h| {
                    sum += h;
                    sum
                });
                [0.0].into_iter().chain(edges).collect()
            })
            .collect();
        let all = (map.columns() * cells.copies) as f64;
        let across = cells.across as f64;
        let mut heights = Vec::with_capacity((cells.up + 1) * cells.columns());
        for j in 0..=cells.up {
            // where cells get narrower, each covers more of the map, so nothing gets finer than the
            // widest cells. At a tip each covers a whole row
            let wide = (all / across * (widest / cells.wide[j].max(JOIN)))
                .max(1.0)
                .min(all);
            for i in 0..cells.columns() {
                let middle = all * i as f64 / across;
                let sum = rows[cells.up - j].iter().fold(0.0, |sum, s| {
                    let sums = &sums[s.pixel];
                    sum + s.share
                        * (pixels_up_to(sums, middle + 0.5 * wide, closes)
                            - pixels_up_to(sums, middle - 0.5 * wide, closes))
                });
                heights.push((sum / wide).clamp(0.0, 1.0));
            }
        }
        Self { cells, heights }
    }

    pub(super) fn at(&self, i: usize, j: usize) -> f64 {
        self.heights[self.cells.point(i, j)]
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::trig::cos;

    fn assert_near(a: f64, b: f64, slack: f64) {
        assert!((a - b).abs() <= slack, "{a} and not {b}");
    }

    #[test]
    fn narrow_rows_take_the_mean_of_all_of_the_map_that_they_cover() {
        // waves of four pixels, and cells of one pixel. In the middle row each is a quarter as wide
        let wave = |c: usize| 0.5 + 0.5 * cos(16.0 * TAU * (c as f64 + 0.5) / 64.0);
        let row: Vec<f64> = (0..64).map(wave).collect();
        let map = HeightMap::new(&[row.clone(), row.clone(), row]).unwrap();
        let net = Net::new(
            &map,
            Cells {
                across: 64,
                up: 2,
                copies: 1,
                closes: true,
                rise: Rise::Ends(Tips::default()),
                wide: vec![1.0, 0.25, 1.0],
            },
        );
        for i in 0..64 {
            assert_near(net.at(i, 1), 0.5, 1e-9);
        }
        for j in [0, 2] {
            assert!((net.at(0, j) - net.at(2, j)).abs() > 0.4);
        }
    }

    #[test]
    fn the_shares_of_the_pixels_around_each_point_make_up_one() {
        for (pixels, count, closes) in [(5, 3, false), (3, 7, false), (6, 4, true), (2, 2, true)] {
            let all = pixel_shares(pixels, count, closes);
            assert_eq!(all.len(), count + 1);
            for shares in &all {
                assert_near(shares.iter().map(|s| s.share).sum(), 1.0, 1e-12);
                assert!(shares.iter().all(|s| s.pixel < pixels));
            }
            // the last point of a ring is the first one again
            let pixels_of = |i: usize| all[i].iter().map(|s| s.pixel).collect::<Vec<_>>();
            assert_eq!(pixels_of(0) == pixels_of(count), closes);
        }
    }
}
