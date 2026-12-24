//! Triangles over a patch that keep to the tolerance

use super::judge::{Corner, Judge};
use super::{FreePatch, region};
use crate::budget::step;
use crate::freeform::MOST_SPOTS;
use crate::freeform::error::{
    FreeformError,
    FreeformErrorKind::{Outside, TooFine},
};
use crate::freeform::sheet::{Border, FreeSheet};
use crate::freeform::web::{Home, Web};
use crate::ids::{Id, PointId, Table};
use crate::tolerance::{MOST_POINTS, Tolerance};
use crate::vector::{V2, V3};
use crate::wire::SpaceCurve;

impl FreePatch {
    pub(super) fn sheet(
        &self,
        layers: &[f64],
        tolerance: Tolerance,
    ) -> Result<FreeSheet, FreeformError> {
        let mut judge = Judge::new(layers, tolerance);
        let curves = self.wire.curves();
        let mut corners: Table<PointId, Corner> = Table::default();
        let mut flat: Vec<V2> = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
        for c in curves {
            starts.push(flat.len());
            for t in self.rim(*c, &mut judge)? {
                // the corner lies on the curve itself, and takes its direction from the patch
                let at = c.at(t);
                let mut l = self.look(self.plane.to_local(at));
                l.at = at;
                corners.push(judge.corner(&l));
                flat.push(self.plane.to_local(at));
            }
        }
        let count = flat.len();
        let mut w = Web::new(&region(self.plane, flat)?)?;
        for &q in &self.through {
            step(self.plate.steps() + w.triangle_count())?;
            let l = self.look(q);
            let home = w.find(q).ok_or_else(|| Outside.at(l.at))?;
            corners.push(judge.corner(&l));
            w.add(home, q);
        }
        self.refine(&mut w, &mut corners, &mut judge)?;
        judge.check()?;
        starts.push(count);
        let sides = curves.len();
        let borders = starts
            .windows(2)
            .enumerate()
            .map(|(i, s)| Border {
                side: if self.is_turned { sides - 1 - i } else { i },
                path: (s[0]..=s[1]).map(|p| PointId::new(p % count)).collect(),
            })
            .collect();
        Ok(FreeSheet {
            at: corners.map(|c| c.at),
            front: corners.map(|c| c.front),
            triangles: w.triangles().map(|t| w.ids(t)).collect(),
            borders,
            sides,
        })
    }

    /// Splits triangles until all of them lie close enough to the patch
    fn refine(
        &self,
        w: &mut Web,
        corners: &mut Table<PointId, Corner>,
        judge: &mut Judge,
    ) -> Result<(), FreeformError> {
        w.touched = w.triangles().collect();
        while let Some(t) = w.touched.pop() {
            step(self.plate.steps())?;
            if w.at.len() > MOST_SPOTS / 4 {
                judge.check()?;
                return Err(TooFine.into());
            }
            let own = w.ids(t).map(|p| corners[p]);
            let mut worst = None;
            let mut most = 1.0;
            // the rim has been divided already
            for h in t.sides().into_iter().filter(|&h| w.pair[h].is_some()) {
                let [from, to, _] = w.places(h);
                let used = judge.use_of(&own, to - from);
                if used > most {
                    most = used;
                    worst = Some((h, (from + to) * 0.5));
                }
            }
            if let Some((h, place)) = worst {
                corners.push(judge.corner(&self.look(place)));
                w.add(Home::On(h), place);
                continue;
            }
            // the ends of a long side may miss a bend between them, so look at the middle as well
            let [a, b, c] = w.places(t.side(0));
            let place = (a + b + c) * (1.0 / 3.0);
            let middle = judge.corner(&self.look(place));
            if !judge.keeps(&own, &middle) {
                corners.push(middle);
                w.add(Home::Inside(t), place);
            }
        }
        Ok(())
    }

    /// Places on one curve of the loop, without its end, close enough for the curve and for the
    /// patch beside it
    fn rim(&self, c: SpaceCurve, judge: &mut Judge) -> Result<Vec<f64>, FreeformError> {
        let mut out: Vec<f64> = Vec::new();
        // from the start on, with the part that still waits last
        let mut waiting = if c.is_line() {
            vec![(0.0, 1.0)]
        } else {
            vec![(0.5, 1.0), (0.0, 0.5)]
        };
        while let Some((from, to)) = waiting.pop() {
            if out.len() > MOST_POINTS {
                return Err(TooFine.into());
            }
            step(3 * self.plate.steps())?;
            let places = [from, (from + to) / 2.0, to].map(|t| self.plane.to_local(c.at(t)));
            let ends = places.map(|p| judge.corner(&self.look(p)));
            let bow = |[a, m, b]: [V3; 3]| (m - (a + b) * 0.5).len();
            let mut most: f64 = bow([from, (from + to) / 2.0, to].map(|t| c.at(t)));
            // each layer has a bow of its own, where the front turns along the curve
            for &layer in judge.layers {
                most = most.max(bow(ends.map(|c| c.at_layer(layer))));
            }
            let turn = c.tangent(from).vector().dot(c.tangent(to).vector());
            let is_long = most > judge.chord
                || turn < judge.least_cosine()
                || judge.use_of(&ends, places[2] - places[0]) > 1.0;
            if is_long {
                let middle = (from + to) / 2.0;
                waiting.push((middle, to));
                waiting.push((from, middle));
            } else {
                out.push(from);
            }
        }
        Ok(out)
    }
}
