//! Which samples a triangle covers, and how high it is there

use feruscad_kernel::V3;

/// Steps of the grid that corners are rounded to, per sample
const STEPS: i64 = 256;

/// One side of a flat triangle, from the corner at `x`, `y`
#[derive(Clone, Copy)]
struct Border {
    run: i64,
    x: i64,
    y: i64,
    across: i64,
    own: i64,
}

impl Border {
    fn new([ax, ay]: [i64; 2], [bx, by]: [i64; 2]) -> Self {
        let (dx, dy) = (bx - ax, by - ay);
        // of two triangles at one edge, which run along it in opposite directions, exactly one owns it
        let own = if dy < 0 || (dy == 0 && dx > 0) { 0 } else { -1 };
        Self {
            run: dy,
            x: ax,
            y: ay,
            across: dx,
            own,
        }
    }
}

/// A triangle on the sample grid. Corners are x to the right, y down, and z toward the viewer in mm
///
/// Corners are rounded to a fine grid first, and then every test is exact. Triangles that share an
/// edge therefore cover each sample along it exactly once
pub(crate) struct Patch {
    borders: [Border; 3],
    /// Whether the outside faces the viewer
    pub front: bool,
    left: i64,
    right: i64,
    top: i64,
    bottom: i64,
    corner: V3,
    slope_x: f64,
    slope_y: f64,
    low: f64,
    high: f64,
}

/// The samples of one row that a triangle covers
pub(crate) struct Row {
    pub y: usize,
    pub from: usize,
    pub to: usize,
    base: f64,
}

/// First sample whose center is at or after a grid place
fn first_center(x: i64) -> i64 {
    -(STEPS / 2 - x).div_euclid(STEPS)
}

impl Patch {
    /// Lays out a triangle for a grid of the given size, or nothing if it covers no sample
    pub fn of(corners: [V3; 3], width: usize, height: usize) -> Option<Self> {
        let grid = |x: f64| (x * STEPS as f64).round() as i64;
        let places = corners.map(|p| [grid(p.x), grid(p.y)]);
        let span = |k: usize, size: usize| {
            let along = places.map(|p| p[k]);
            let [low, high] = [
                along.into_iter().min().unwrap_or(0),
                along.into_iter().max().unwrap_or(0),
            ];
            let from = first_center(low).max(0);
            let to = first_center(high + 1).min(size as i64);
            (from < to).then_some((from, to))
        };
        let (left, right) = span(0, width)?;
        let (top, bottom) = span(1, height)?;
        let [a, b, c] = places;
        let twice = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if twice == 0 {
            return None;
        }
        // y runs down, so a triangle that is counterclockwise for the viewer has a negative area here
        let front = twice < 0;
        let around = if front { [a, c, b] } else { [a, b, c] };
        let borders = [0, 1, 2].map(|k| Border::new(around[k], around[(k + 1) % 3]));
        let [a, b, c] = corners;
        let (u, v) = (b - a, c - a);
        let flat = u.x * v.y - u.y * v.x;
        let (low, high) = (a.z.min(b.z).min(c.z), a.z.max(b.z).max(c.z));
        // a triangle seen almost edge-on has no useful slope. Its nearest corner stands for it
        let (z, slope_x, slope_y) = if flat.abs() < 1e-7 {
            (high, 0.0, 0.0)
        } else {
            (
                a.z,
                (u.z * v.y - u.y * v.z) / flat,
                (u.x * v.z - u.z * v.x) / flat,
            )
        };
        Some(Self {
            borders,
            front,
            left,
            right,
            top,
            bottom,
            corner: V3 { z, ..a },
            slope_x,
            slope_y,
            low,
            high,
        })
    }

    /// The rows with samples inside the triangle
    pub fn rows(&self) -> impl Iterator<Item = Row> + '_ {
        (self.top..self.bottom).filter_map(|y| {
            let (from, to) = self.row(y)?;
            // the height at the start of the row, before it is kept between `low` and `high`
            let base = self.corner.z
                + self.slope_y * (y as f64 + 0.5 - self.corner.y)
                + self.slope_x * (0.5 - self.corner.x);
            Some(Row {
                y: y as usize,
                from: from as usize,
                to: to as usize,
                base,
            })
        })
    }

    /// The height at a sample of a row
    #[inline]
    pub fn height(&self, row: &Row, x: usize) -> f64 {
        (row.base + self.slope_x * x as f64)
            .max(self.low)
            .min(self.high)
    }

    /// The samples of row `y` inside the triangle, as the first one and the one after the last
    fn row(&self, y: i64) -> Option<(i64, i64)> {
        let (mut from, mut to) = (self.left, self.right);
        let middle = y * STEPS + STEPS / 2;
        for b in &self.borders {
            let reach = b.across * (middle - b.y) + b.run * (b.x - STEPS / 2) + b.own;
            if b.run > 0 {
                to = to.min(reach.div_euclid(b.run * STEPS) + 1);
            } else if b.run < 0 {
                from = from.max(-reach.div_euclid(-b.run * STEPS));
            } else if reach < 0 {
                return None;
            }
        }
        (from < to).then_some((from, to))
    }
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::v3;

    use super::*;

    #[test]
    fn triangles_that_share_edges_cover_each_sample_exactly_once() {
        // a fan around a point that lies on sample centers, on corners and between them
        for center in [[20.5, 20.5], [20.0, 20.0], [20.3, 19.9]] {
            let rim = [
                [2.5, 2.5],
                [38.5, 2.5],
                [38.5, 20.5],
                [38.5, 38.5],
                [11.5, 38.5],
                [2.5, 38.5],
            ];
            let flat = |[x, y]: [f64; 2]| v3(x, y, 0.0);
            let mut count = [0; 1600];
            for k in 0..6 {
                let corners = [flat(center), flat(rim[k]), flat(rim[(k + 1) % 6])];
                let patch = Patch::of(corners, 40, 40).unwrap();
                for row in patch.rows() {
                    count[row.y * 40 + row.from..row.y * 40 + row.to]
                        .iter_mut()
                        .for_each(|n| *n += 1);
                }
            }
            assert!(count.iter().all(|&n| n <= 1));
            assert_eq!(count.iter().sum::<usize>(), 36 * 36);
        }
    }
}
