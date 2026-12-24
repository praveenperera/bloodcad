//! The size and the scale of each view

use bloodcad_kernel::{V3, v3};

use crate::camera::View;
use crate::mesh::bounds_of;
use crate::pane::Frame;
use crate::scene::Scene;
use crate::words::{decimals_of, fixed, round_length, short};

/// The views of a sheet as a table
#[derive(Clone, Copy)]
pub(crate) struct Table {
    pub columns: usize,
    /// Pixels between two views and around all of them
    pub gap: usize,
    /// Width of a view in pixels
    pub wide: usize,
    /// Most pixels that a view is high
    pub high: usize,
    /// Width of one dot of the letters in pixels
    pub size: usize,
}

impl Table {
    pub fn new(width: usize, views: usize) -> Self {
        let size = (width / 750).max(2);
        let gap = 5 * size;
        let columns = if views == 4 { 2 } else { views.min(3) };
        let wide = (width - gap * (columns + 1)) / columns;
        let high = if columns == 1 {
            wide * 7 / 10
        } else {
            wide * 22 / 25
        };
        Self {
            columns,
            gap,
            wide,
            high,
            size,
        }
    }

    /// The views with the largest scale that fits
    ///
    /// Those straight from a side share one scale, so that a length looks the same in all of them.
    /// A view that would come out very small gets a scale of its own
    pub fn lay_out(&self, views: &[View], s: &Scene) -> Vec<Frame> {
        let (width, highest) = (self.wide as f64, self.high as f64);
        let k = self.size as f64;
        // room for the title above, and for the ruler and the scale bar below
        let (top, bottom) = (22.0 * k, 33.0 * k);
        let least = 1e-6 * s.bounds.size().len();
        let ruler = ruler_room(s, width / k) * k;
        let mut common = f64::INFINITY;
        let mut frames = Vec::with_capacity(views.len());
        let mut tall = Vec::with_capacity(views.len());
        for &view in views {
            let camera = view.camera();
            let b = if let Some(z) = s.zoom {
                let half = v3(z.size / 2.0, z.size / 2.0, z.size / 2.0);
                let middle = camera.see(z.place);
                bounds_of([middle - half, middle + half])
            } else {
                let points = s.parts.iter().flat_map(|p| p.mesh.points.iter().copied());
                let bed = s.bed.iter().flat_map(|b| b.corners());
                let spots = s.spots.iter().map(|q| q.at);
                let all = points.chain(bed).chain(spots);
                bounds_of(all.map(|p| camera.see(p)))
            };
            let (left, right) = if camera.is_square() {
                (ruler + 4.0 * k, 12.0 * k)
            } else {
                (8.0 * k, 8.0 * k)
            };
            let across = (width - left - right) / b.size().x.max(least);
            let scale = across.min((highest - top - bottom) / b.size().y.max(least));
            if camera.is_square() {
                common = common.min(scale);
            }
            tall.push(b.size().y);
            frames.push(Frame {
                view,
                camera,
                width: self.wide,
                height: 0,
                scale,
                enlarged: false,
                center: [(left + width - right) / 2.0, 0.0],
                middle: b.center(),
                size: self.size,
                ruler,
            });
        }
        for f in frames.iter_mut().filter(|f| f.camera.is_square()) {
            f.enlarged = f.scale > 3.0 * common;
            if !f.enlarged {
                f.scale = common;
            }
        }
        // a row is as high as its highest view needs
        for (row, tall) in frames
            .chunks_mut(self.columns)
            .zip(tall.chunks(self.columns))
        {
            let needs = row.iter().zip(tall).map(|(f, tall)| tall * f.scale);
            let need = needs.fold(60.0 * k, f64::max);
            let height = ((need + top + bottom).ceil() as usize).min(self.high);
            for f in row {
                f.height = height;
                f.center[1] = (top + height as f64 - bottom) / 2.0;
            }
        }
        frames
    }
}

/// Dots to the left of an upright ruler, so that its longest number fits, and the first number of
/// the level ruler stays clear of the axes. `wide` is the width of a view in dots
fn ruler_room(s: &Scene, wide: f64) -> f64 {
    let V3 { x, y, z } = s.part_bounds.low;
    let high = s.part_bounds.high;
    let longest = |numbers: &[String]| numbers.iter().map(String::len).max().unwrap_or(0);
    let mut upright = longest(&[y, high.y, z, high.z].map(short));
    // from the back and from the left the high end stands beside the axes
    let mut level = longest(&[x, high.x, y, high.y].map(short));
    if let Some(zoom) = s.zoom {
        // round numbers in a small place have more digits than the ends of the parts
        let decimals = decimals_of(round_length(15.0 * zoom.size / wide));
        let around =
            |at: f64| longest(&[at - zoom.size, at + zoom.size].map(|x| fixed(x, decimals)));
        let [x, y, z] = [zoom.place.x, zoom.place.y, zoom.place.z].map(around);
        upright = upright.max(y).max(z);
        level = level.max(x).max(y);
    }
    (6.0 * upright as f64 + 5.0)
        .max(3.0 * level as f64 + 17.0)
        .max(30.0)
}
