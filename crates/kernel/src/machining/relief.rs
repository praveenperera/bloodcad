//! Heights on a grid as a solid

use super::error::{
    FeatureError,
    FeatureErrorKind::{self, BadSize, Mismatch},
};
use crate::error::ShapeErrorKind::{OutOfReach, TooFine};
use crate::ids::{Id, PointId};
use crate::solid::Solid;
use crate::sweep::Soup;
use crate::tolerance::{MOST_TRIANGLES, REACH, SPECK};
use crate::vector::v3;

/// How large a relief is
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefOptions {
    /// Size along x. One mm from column to column if `None`
    pub width: Option<f64>,
    /// Size along y. One mm from row to row if `None`
    pub depth: Option<f64>,
    /// A factor for all heights
    pub scale_z: f64,
    /// Material below the lowest point
    pub base: f64,
}

impl Default for ReliefOptions {
    fn default() -> Self {
        Self {
            width: None,
            depth: None,
            scale_z: 1.0,
            base: 1.0,
        }
    }
}

/// A block whose top runs through `heights[row][column]`, with rows along y and columns along x,
/// such as a landscape or a picture
///
/// The squares between the points are two flat triangles each, and the bottom lies `base` below the
/// lowest point
pub fn relief(heights: &[Vec<f64>], options: ReliefOptions) -> Result<Solid, FeatureError> {
    let rows = heights.len();
    let columns = heights.first().map_or(0, Vec::len);
    if rows < 2 || columns < 2 || heights.iter().any(|r| r.len() != columns) {
        return Err(Mismatch.into());
    }
    if rows.saturating_mul(columns).saturating_mul(4) > MOST_TRIANGLES {
        return Err(FeatureErrorKind::Shape(TooFine).into());
    }
    let count = |n: usize| f64::from(u32::try_from(n).expect("fewer than the triangles"));
    let width = options.width.unwrap_or_else(|| count(columns - 1));
    let depth = options.depth.unwrap_or_else(|| count(rows - 1));
    let is_size = |x: f64| x > SPECK && x <= REACH;
    let has_size = [width, depth, options.base].into_iter().all(is_size);
    if !has_size || options.scale_z == 0.0 || !options.scale_z.is_finite() {
        return Err(BadSize.into());
    }
    let high = |z: f64| z * options.scale_z;
    let all = || heights.iter().flatten().map(|&z| high(z));
    if !all().all(|z| z.abs() <= REACH) {
        return Err(FeatureErrorKind::Shape(OutOfReach).into());
    }
    let floor = all().fold(f64::INFINITY, f64::min) - options.base;
    let mut soup = Soup::default();
    for (r, row) in heights.iter().enumerate() {
        for (c, &z) in row.iter().enumerate() {
            let x = width * count(c) / count(columns - 1);
            let y = depth * count(r) / count(rows - 1);
            soup.points.push(v3(x, y, high(z)));
        }
    }
    let at = |r: usize, c: usize| PointId::new(r * columns + c);
    let (last_row, last) = (rows - 1, columns - 1);
    // counterclockwise, seen from above
    let rim: Vec<PointId> = (0..last)
        .map(|c| at(0, c))
        .chain((0..last_row).map(|r| at(r, last)))
        .chain((0..last).map(|c| at(last_row, last - c)))
        .chain((0..last_row).map(|r| at(last_row - r, 0)))
        .collect();
    let below: Vec<PointId> = rim
        .iter()
        .map(|&i| {
            let p = soup.points[i];
            soup.points.push(v3(p.x, p.y, floor))
        })
        .collect();
    let hub = soup.points.push(v3(width / 2.0, depth / 2.0, floor));
    for r in 0..last_row {
        for c in 0..last {
            soup.quad([at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c)]);
        }
    }
    for i in 0..rim.len() {
        let j = (i + 1) % rim.len();
        soup.quad([below[i], below[j], rim[j], rim[i]]);
        soup.triangle([hub, below[j], below[i]]);
    }
    Ok(Solid::from_triangles(soup.points, soup.triangles, None)?.proven()?)
}
