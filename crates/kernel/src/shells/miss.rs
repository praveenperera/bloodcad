//! How far the new faces of a layer from a grid are off

use crate::bounds::Bounds;
use crate::error::ShapeError;
use crate::field::facets::facet_gap2;
use crate::gap::triangle_gap2;
use crate::ids::{Id, Triangle};
use crate::shells::level::{Look, Search};
use crate::shells::reach::{WallPart, WallReach};
use crate::solid::Solid;
use crate::threads::fill_rows;
use crate::tolerance::SPECK;
use crate::tree::TreeKind;
use crate::vector::{V3, v3};
use crate::winding::Surrounding;

/// How far off a new face may be to get measured, in cells
const PAST_ERROR: f64 = 8.0;
/// Places closer to the old surface than this are on it, in cells
const ON_OLD: f64 = 0.01;
/// How far from a new face to look for the place where the layer ends at first, in cells
const LEAST_STEP: f64 = 0.2;
/// How much the error may be overstated, as a part of it and in cells
const OVERSTATED: f64 = 1.1;
const OVERSTATED_CELLS: f64 = 0.02;
/// Pieces of a new triangle with a smaller radius than this are not split again, in cells
const LEAST_PIECE: f64 = 0.1;
/// So many triangles are measured at a time
const GROUP: usize = 256;

fn middle([a, b, c]: [V3; 3]) -> V3 {
    (a + b + c) * (1.0 / 3.0)
}

/// Its corners and its middle
fn spots(t: [V3; 3]) -> [V3; 4] {
    [t[0], t[1], t[2], middle(t)]
}

/// Measures new faces against the layer that they should end
pub(super) struct Measured<'a> {
    pub(super) reach: &'a WallReach,
    /// The surface from before
    pub(super) old: &'a Surrounding,
    pub(super) cell: f64,
}

/// Whether a place is on a surface, for cells of this size
pub(super) fn is_on(old: &Surrounding, p: V3, cell: f64, search: &mut Search) -> bool {
    let near = ON_OLD * cell;
    old.nearest2(p, near * near, &mut search.nodes) < near * near
}

impl WallReach {
    /// No new face is farther than this from where the layer ends. `old` is the surface from before
    pub(super) fn error_of(
        &self,
        made: &Solid,
        old: &Surrounding,
        cell: f64,
    ) -> Result<f64, ShapeError> {
        let m = Measured {
            reach: self,
            old,
            cell,
        };
        let each = |of: &(dyn Fn([V3; 3], V3, &mut Search) -> f64 + Sync)| {
            let mut off = vec![0.0; made.triangle_count()];
            fill_rows(&mut off, GROUP, |r, out| {
                let mut search = Search::default();
                for (i, off) in out.iter_mut().enumerate() {
                    let t = Triangle::new(GROUP * r + i);
                    *off = of(made.triangle(t), made.normal(t).unit(), &mut search);
                }
            })?;
            Ok::<f64, ShapeError>(off.into_iter().fold(0.0, f64::max))
        };
        let most = each(&|t, way, search| {
            spots(t)
                .into_iter()
                .map(|p| m.miss(p, way, search))
                .fold(0.0, f64::max)
        })?;
        // what lies between those places can be farther off
        let enough = OVERSTATED * most + OVERSTATED_CELLS * cell;
        Ok(most.max(each(&|t, way, search| {
            m.miss_within(t, way, enough, search)
        })?))
    }

    /// The squared distance between a triangle and the nearest one of the walls, or `limit` if none
    /// is nearer
    fn nearest_to(&self, c: [V3; 3], limit: f64, search: &mut Search) -> f64 {
        let around = Bounds::of(&c);
        let gap = |k: u32| (around.gap2(self.walls.nodes[k as usize].bounds), k);
        let nodes = &mut search.nodes;
        let mut best = limit;
        nodes.clear();
        nodes.push(gap(0));
        while let Some((far, i)) = nodes.pop() {
            if far >= best {
                continue;
            }
            match self.walls.nodes[i as usize].kind {
                TreeKind::Leaf { first, count } => {
                    best = self.walls.triangles[TreeKind::leaf(first, count)]
                        .iter()
                        .map(|&t| triangle_gap2(c, t))
                        .fold(best, f64::min);
                }
                TreeKind::Branch { right } => nodes.extend([gap(i + 1), gap(right)]),
            }
        }
        best
    }
}

impl Measured<'_> {
    /// How far a place on a new surface is from where the layer ends, by the distance or along a few
    /// directions
    ///
    /// Beside a corner of an open face the layer can end in a step that the distances do not know of
    pub(super) fn miss(&self, p: V3, way: V3, search: &mut Search) -> f64 {
        let Self { reach, old, cell } = *self;
        if is_on(old, p, cell, search) {
            return 0.0;
        }
        let far = reach.level(p, Look::plain(PAST_ERROR * cell), search).abs();
        let mut step = LEAST_STEP * cell;
        let mut is_in = |p: V3| reach.level(p, Look::plain(cell), search) > 0.0;
        let ways = [way, v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        while step < far {
            if ways
                .iter()
                .any(|&d| is_in(p - d * step) != is_in(p + d * step))
            {
                return step;
            }
            step *= 1.25;
        }
        far
    }

    /// A limit for how far any place in a new triangle is off. It gets split until the limit is at
    /// most `enough` or the pieces are small
    fn miss_within(&self, c: [V3; 3], way: V3, enough: f64, search: &mut Search) -> f64 {
        if spots(c)
            .into_iter()
            .all(|p| is_on(self.old, p, self.cell, search))
        {
            return 0.0;
        }
        let mut most: f64 = 0.0;
        let mut pieces = vec![c];
        while let Some(t) = pieces.pop() {
            let m = middle(t);
            let radius = t.iter().map(|&p| (p - m).len()).fold(0.0, f64::max);
            let mut limit = self.even_miss(t, enough, search).unwrap_or(f64::INFINITY);
            if limit > enough && self.is_on_end(t, enough, search) {
                continue;
            }
            // a distance changes by no more than the way
            if limit > enough {
                limit = limit.min(self.miss(m, way, search) + radius);
            }
            if limit <= enough || radius <= LEAST_PIECE * self.cell {
                most = most.max(limit);
                continue;
            }
            let long = |i: usize| (t[(i + 1) % 3] - t[i]).len();
            let cut = (1..3).fold(0, |cut, i| if long(i) > long(cut) { i } else { cut });
            let (a, b, tip) = (t[cut], t[(cut + 1) % 3], t[(cut + 2) % 3]);
            let half = (a + b) * 0.5;
            pieces.extend([[a, half, tip], [half, b, tip]]);
        }
        most
    }

    /// The same limit from the distances to the kept faces, or none where the layer may end in any
    /// other way
    ///
    /// The distance to one flat triangle is largest at a corner, and the distance to all faces is no
    /// larger. How close they are is measured only if the first limit is at most `enough`, and else
    /// the limit is infinite
    fn even_miss(&self, c: [V3; 3], enough: f64, search: &mut Search) -> Option<f64> {
        let (w, cell) = (self.reach, self.cell);
        let most = w.depth + PAST_ERROR * cell;
        let mut farthest = f64::INFINITY;
        let mut least = most * most;
        for p in c {
            let (gap2, on) = w.nearest(p, most * most, search)?;
            if !w.is_whole
                && (matches!(w.facets[on].part, WallPart::Through { .. }) || !w.is_over_own(p, on))
            {
                return None;
            }
            least = least.min(gap2);
            let far = c.map(|q| facet_gap2(q, w.triangle(on)));
            farthest = farthest.min(far.into_iter().fold(0.0, f64::max));
        }
        let past = farthest.sqrt() - w.depth;
        if past > enough {
            return Some(f64::INFINITY);
        }
        if !w.is_whole {
            // no part of the triangle may be beyond an end of the layer
            let around = Bounds::of(&c).grown(farthest.sqrt() + cell + w.longest);
            if w.ends_near(around, search)
                .any(|e| c.iter().any(|&q| e.past(q) > 0.0))
            {
                return None;
            }
        }
        let close = w.nearest_to(c, least, search).sqrt();
        Some(past.max(w.depth - close).max(0.0))
    }

    /// Whether a new triangle lies in a plane that ends the layer, up to `enough`. The layer has to
    /// end no farther off than that plane at its corners and in its middle
    fn is_on_end(&self, c: [V3; 3], enough: f64, search: &mut Search) -> bool {
        let w = self.reach;
        if w.ends.is_empty() {
            return false;
        }
        let look = Look::plain(PAST_ERROR * self.cell);
        let places = spots(c).map(|p| (p, w.level(p, look, search).abs()));
        // written so that a distance that is no number counts as far
        let is_near = |off: f64| off <= enough;
        if !places.iter().all(|&(_, off)| is_near(off)) {
            return false;
        }
        let around = Bounds::point(c[0]).grown(w.depth + enough + w.longest);
        w.ends_near(around, search).any(|e| {
            places.iter().all(|&(p, off)| {
                let away = e.past(p).abs();
                is_near(away) && off <= away + SPECK
            })
        })
    }
}
