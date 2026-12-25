//! Red marks over places where two parts share material

use crate::pane::Frame;
use crate::scene::Scene;

impl Frame {
    /// Which pixels are in front of or behind an overlap of two parts. Nothing if there is none to
    /// mark
    ///
    /// A cut shows overlaps in its cut face instead
    pub(super) fn overlap_marks(&self, s: &Scene) -> Option<Vec<bool>> {
        if s.overlaps.is_empty() || self.view.cut().is_some() {
            return None;
        }
        // a close view has large squares, many on one place. So each is written as a step up and
        // down at its corners, and the sums tell how many squares cover a pixel
        let row = self.width + 1;
        let mut steps_at = vec![0_i32; row * (self.height + 1)];
        for o in &s.overlaps {
            let wide = (o.spacing * self.scale).ceil().max(1.0);
            let span = |middle: f64, size: usize| {
                let start = (middle - wide / 2.0).round() as i64;
                let end = (start + wide as i64).min(size as i64);
                let start = start.max(0);
                (start < end).then_some([start as usize, end as usize])
            };
            for stroke in &o.strokes {
                let [[x0, y0], [x1, y1]] = stroke.map(|p| self.inside(p));
                let steps = ((x1 - x0).abs().max((y1 - y0).abs()) / wide)
                    .ceil()
                    .max(1.0);
                for i in 0..=steps as usize {
                    let t = i as f64 / steps;
                    let columns = span(x0 + (x1 - x0) * t, self.width);
                    let rows = span(y0 + (y1 - y0) * t, self.height);
                    let (Some([left, right]), Some([top, bottom])) = (columns, rows) else {
                        continue;
                    };
                    steps_at[top * row + left] += 1;
                    steps_at[top * row + right] -= 1;
                    steps_at[bottom * row + left] -= 1;
                    steps_at[bottom * row + right] += 1;
                }
            }
        }
        let mut marks = Vec::with_capacity(self.width * self.height);
        let mut above = vec![0; self.width];
        for steps in steps_at.chunks_exact(row).take(self.height) {
            let mut sum = 0;
            for (above, step) in above.iter_mut().zip(steps) {
                sum += step;
                *above += sum;
                marks.push(*above > 0);
            }
        }
        Some(marks)
    }
}
