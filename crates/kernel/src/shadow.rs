//! The outline of a whole part, seen from far away

use crate::budget::step;
use crate::drawing::{Drawing, SeenLine};
use crate::error::ShapeError;
use crate::ids::{PointId, Table, Triangle};
use crate::plane::Plane;
use crate::sheet::Sheet;
use crate::solid::Solid;
use crate::vector::V2;

/// Triangles whose normal leans less than this from level stand upright, as a part of its length.
/// Rounding decides on which side they lie, and they are too thin from above to matter
const UPRIGHT: f64 = 1e-9;

impl Solid {
    /// The outline of the whole part as seen along the normal of a plane, on that plane
    ///
    /// Everything counts that lies above or below, so a part fits straight into a pocket of this
    /// shape whatever undercuts it has. Holes that can be seen through stay open.
    /// [`section`](Self::section) gives the outline at one height instead.
    ///
    /// The outline has the corners of the triangles, so a round part gives a polygon within the
    /// tolerance of its facets. No outline can come to one point twice. So where two parts of the
    /// shadow touch in a point, a spot of 0.004 mm joins them. Where edges lie almost on each other,
    /// corners may move by up to 0.0014 mm
    pub fn shadow(&self, on: Plane) -> Result<Sheet, ShapeError> {
        let up = on.normal().vector();
        let faces_up: Table<Triangle, bool> = self
            .triangles()
            .map(|t| {
                let normal = self.normal(t);
                normal.dot(up) > UPRIGHT * normal.len()
            })
            .collect();
        let flat: Table<PointId, V2> = self.points().map(|&p| on.to_local(p));
        // the triangles that face up cover each place of the shadow at least once. The edges between
        // two of them cancel out, and around the others the winding number counts how many there are
        let mut lines = Vec::new();
        for h in self.corners().ids() {
            step(1)?;
            if !faces_up[h.triangle()] || faces_up[self.pair()[h].triangle()] {
                continue;
            }
            let (from, to) = (flat[self.corners()[h]], flat[self.corners()[h.after()]]);
            if (from - to).len() > 0.0 {
                lines.push(SeenLine { from, to });
            }
        }
        Ok(Drawing::around_lines(&lines)?.on(on))
    }
}
