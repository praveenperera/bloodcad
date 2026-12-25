//! Whether a body from a file passes through itself

use super::{least_depth, steps_at};
use crate::bounds::Bounds;
use crate::budget::Limit;
use crate::fold::lost_wall;
use crate::ids::{Id, Side, Triangle};
use crate::solid::Solid;
use crate::tolerance::SPECK;
use crate::tree::BoxTree;
use crate::vector::V3;

impl Solid {
    /// A place where a body passes through itself, folds onto itself or has a wall without
    /// thickness, as far as a file can tell
    ///
    /// One surface may lie on itself, as the gap there may be what has no thickness. Crossings less
    /// deep than a speck do not count. Far out along an axis the steps of 32-bit coordinates are
    /// coarser that way and do not count either. [`self_crossing`](Self::self_crossing) has one
    /// limit for all directions, so it cannot tell. Each triangle has the steps of its own corners,
    /// so a far end does not hide a fault near the origin
    pub(crate) fn crossing_in_file(&self) -> Result<Option<V3>, Limit> {
        let places: Vec<[V3; 3]> = self.places().collect();
        if let Some(place) = lost_wall(&places, self.pair())? {
            return Ok(Some(place));
        }
        let steps: Vec<V3> = places.iter().map(|&t| steps_at(t)).collect();
        if let Some(h) = self.fold_in_steps(&steps) {
            return Ok(Some((self.corner(h) + self.corner(h.after())) * 0.5));
        }
        // two boxes that grow by their own steps meet wherever the coarser one counts
        let boxes = places.iter().zip(&steps).map(|(t, by)| {
            let by = SPECK.max(by.x).max(by.y).max(by.z);
            Bounds::of(t).grown(by)
        });
        let mut found = None;
        BoxTree::new(boxes.collect()).any_meeting(|t, u| {
            let blur = steps[t].high(steps[u]);
            found = runs_through(places[t], places[u], blur)
                .or_else(|| runs_through(places[u], places[t], blur));
            Ok(found.is_some())
        })?;
        Ok(found)
    }

    /// The side of a triangle that its neighbor there lies folded onto
    fn fold_in_steps(&self, steps: &[V3]) -> Option<Side> {
        let is_folded = |(h, &g): (Side, &Side)| {
            let (t, u) = (h.triangle(), g.triangle());
            let (n, blur) = (self.normal(t), steps[t.row()].high(steps[u.row()]));
            // the far corner of the neighbor lies on this triangle, facing the other way
            let over = (self.corner(g.before()) - self.corner(h)).dot(n).abs();
            n.dot(self.normal(u)) < 0.0
                && over <= least_depth(blur, n)
                // what lies on each other is no wider than either of them. Cuts leave flat needles,
                // and rounding folds those over
                && self.is_wide(t, blur)
                && self.is_wide(u, blur)
        };
        self.pair().numbered().find(|&x| is_folded(x)).map(|x| x.0)
    }

    /// Whether a triangle reaches farther from each of its sides than rounding can move a corner
    /// that way
    ///
    /// A needle reaches far from its short sides, so all three count
    fn is_wide(&self, t: Triangle, blur: V3) -> bool {
        let n = self.normal(t);
        // the way across a side has the length of the normal times that of the side, which turns
        // the height into this
        t.sides().iter().all(|&h| {
            let side = self.corner(h.after()) - self.corner(h);
            n.dot(n) > least_depth(blur, n.cross(side))
        })
    }
}

/// Where an edge of `p` goes through the inside of `q`
fn runs_through(p: [V3; 3], q: [V3; 3], blur: V3) -> Option<V3> {
    let n = (q[1] - q[0]).cross(q[2] - q[0]);
    if n.dot(n) == 0.0 {
        return None;
    }
    let deep = least_depth(blur, n);
    (0..3).find_map(|k| {
        let (a, b) = (p[k], p[(k + 1) % 3]);
        let (over_a, over_b) = ((a - q[0]).dot(n), (b - q[0]).dot(n));
        if !(over_a > deep && over_b < -deep || over_a < -deep && over_b > deep) {
            return None;
        }
        let x = a + (b - a) * (over_a / (over_a - over_b));
        let is_inside = (0..3).all(|e| {
            let inward = n.cross(q[(e + 1) % 3] - q[e]);
            (x - q[e]).dot(inward) > least_depth(blur, inward)
        });
        is_inside.then_some(x)
    })
}
