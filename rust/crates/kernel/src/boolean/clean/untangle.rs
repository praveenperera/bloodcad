//! Parts sheets that hang together where they should not

use super::Workshop;
use crate::budget::{Limit, step};
use crate::ids::{PointId, Side, Table, Triangle};

impl Workshop<'_> {
    /// Whether any two points have more than one edge between them, or two triangles lie back to
    /// back
    pub(super) fn has_twins(&self) -> bool {
        let mut seen: Table<PointId, bool> = Table::filled(self.points.len(), false);
        // the last point that a side from each point led to, so that every point is looked at once
        let mut from: Table<PointId, Option<PointId>> = Table::filled(self.points.len(), None);
        for h in self.changed.marked().flat_map(Triangle::sides) {
            let start = self.corners[h];
            if self.gone[h.triangle()] || seen[start] {
                continue;
            }
            seen[start] = true;
            let mut k = h;
            let mut around = 0;
            loop {
                let to = self.corners[k.after()];
                if from[to].replace(start) == Some(start) {
                    return true;
                }
                around += 1;
                k = self.pair[k].after();
                if k == h {
                    break;
                }
            }
            // triangles that lie back to back go around their points in pairs
            if around <= 2 {
                return true;
            }
        }
        false
    }

    /// Separates sheets that share an edge up to `longest` at either end of side `h`, and removes
    /// pairs of triangles that lie back to back. Returns whether it changed anything
    ///
    /// Two edges between the same points close a loop that has no width. Joining the four sides the
    /// other way round cuts the surface along that loop without moving anything. A tube that shrank
    /// to a point comes apart at its specks. Cutting at a long edge first could undo a union,
    /// because the loop there runs through the seam and the collapsed wall behind it
    pub(super) fn untangle(&mut self, h: Side, longest: f64) -> Result<bool, Limit> {
        let mut work = vec![h, self.pair[h]];
        let mut has_changed = false;
        while let Some(start) = work.pop() {
            let t = start.triangle();
            if self.gone[t] {
                continue;
            }
            let other = self.pair[start].triangle();
            let is_back = |k: Side| self.pair[k].triangle() == other;
            if is_back(start.after()) && is_back(start.before()) {
                self.gone[t] = true;
                self.gone[other] = true;
                has_changed = true;
                continue;
            }
            let Some((a, b)) = self.twins_around(start, longest)? else {
                continue;
            };
            let (a2, b2) = (self.pair[a], self.pair[b]);
            self.link(a, b2);
            self.link(b, a2);
            self.renumber(b);
            self.renumber(b2);
            has_changed = true;
            for k in [a, a2, b, b2] {
                work.push(k);
                self.mark(k);
                for side in [k, k.after(), k.before()] {
                    self.rouse(side);
                }
            }
        }
        Ok(has_changed)
    }

    /// The last two sides from the start of `h` that lead to the same point, up to `longest` away
    fn twins_around(&self, h: Side, longest: f64) -> Result<Option<(Side, Side)>, Limit> {
        let fan = self.fan(h);
        let end = |k: Side| self.corners[k.after()];
        step(fan.len())?;
        for (i, &a) in fan.iter().enumerate().rev() {
            // merging can leave an edge that starts and ends in this point. Both its sides are in
            // the fan, so it is no pair of twins, and it goes away as a speck
            if self.edge(a).len() > longest || end(a) == self.corners[a] {
                continue;
            }
            step(fan.len() - i)?;
            if let Some(&b) = fan[i + 1..].iter().rfind(|&&b| end(b) == end(a)) {
                return Ok(Some((a, b)));
            }
        }
        Ok(None)
    }

    /// Gives the fan around the start of `h` its own copy of the point
    pub(super) fn renumber(&mut self, h: Side) {
        let id = self.add_point(self.at(h), self.strayed[self.corners[h]]);
        let fan = self.fan(h);
        for &k in &fan {
            self.set_corner(k, id);
        }
        self.rouse_around(&fan);
    }
}
