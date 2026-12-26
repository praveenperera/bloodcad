//! Whether a file can hold what a Boolean has just changed. The rule is the one of `fold_in_file`

use std::collections::HashMap;

use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::facet::{DEEP, Facet};
use crate::fold::{FoldSpot, NEEDLE_IN_FILE, Origin, Sides, Spotted, Surfaces, WallSearch};
use crate::ids::{Id, Table, Triangle};
use crate::in_file::{grain, point_in_file};
use crate::solid::Solid;
use crate::tangle::{CrossingSearch, tree_over};
use crate::tolerance::SPECK;
use crate::vector::{ORIGIN, V3};

/// How much farther apart than a file asks for two faces should be after a Boolean, so that they
/// still are after a move
pub(super) const ROOM_TO_MOVE: f64 = 1.25;

impl Solid {
    /// Whether a Boolean of `p` and `q` made something in this solid that a file cannot hold
    ///
    /// Only triangles marked in `changed` can be new. A flaw that came with one of the two solids
    /// does not count, because no way to join them takes it away. With `room` above 1, faces have
    /// to be that many times farther apart than a file asks for
    pub(super) fn is_thin_near(
        &self,
        changed: &Table<Triangle, bool>,
        room: f64,
        p: &Self,
        q: &Self,
    ) -> Result<bool, Limit> {
        let place = changed
            .marked()
            .fold(Bounds::NONE, |b, t| b.join(Bounds::of(&self.triangle(t))));
        if place == Bounds::NONE {
            return Ok(false);
        }
        // a file holds steps of up to `grain` at the farthest corner
        let deep = room * SPECK.max(grain(&[place.low, place.high, ORIGIN]));
        let around = place.grown(2.0 * deep);
        let own: Table<Spotted, Triangle> = self.triangles_in(around).collect();
        // rounding alone can fold a sliver that stands up in the solid, or leave no area of it
        let facets: Table<Spotted, Facet> = own.map(|&t| {
            let at = self.triangle(t).map(point_in_file);
            Facet::new(at, room * SPECK.max(grain(&at)))
        });
        let fresh = own.map(|&t| changed[t]);
        let spot = FoldSpot::new(&own, fresh, || self.origins_of(&own, p, q, around));
        // a triangle lower than the step of the file's numbers has an area or not by where it
        // stands
        let has_low = facets.numbered().any(|(t, f)| {
            let is_low = f.normal.len() == 0.0 || room > 1.0 && f.height < grain(&f.at);
            is_low && spot.is_news(t, t)
        });
        if has_low {
            return Ok(true);
        }
        let mut surfaces = Surfaces::unknown();
        let mut sides = Sides::of(&facets);
        let needle = NEEDLE_IN_FILE / room;
        if spot
            .fold(&facets, self.pair(), needle, &mut surfaces, &mut sides)?
            .is_some()
        {
            return Ok(true);
        }
        let Some(shells) = surfaces.met() else {
            return Ok(false);
        };
        let search = WallSearch::new(shells, |t| self.triangle(t), room, || self.clone());
        Ok(search.lost_wall(&spot, &facets, &mut sides)?.is_some())
    }

    /// Whether a Boolean of `p` and `q` made surfaces that cross, also where they do so along
    /// nothing but edges
    ///
    /// This is `self_crossing` around the triangles marked in `changed`. The search that every
    /// result goes through misses such places. They come from wide hairs, or stand beside another flaw,
    /// so a clean result of a fine hair does not pay for this
    pub(super) fn crosses_near(
        &self,
        changed: &Table<Triangle, bool>,
        p: &Self,
        q: &Self,
    ) -> Result<bool, Limit> {
        let facets: Table<Triangle, Facet> = self.places().map(|t| Facet::new(t, DEEP)).collect();
        let tree = tree_over(&facets, 0.0);
        let own: Table<Spotted, Triangle> = self.triangles().collect();
        let fresh = own.map(|&t| changed[t]);
        let spot = FoldSpot::new(&own, fresh, || self.origins_of(&own, p, q, self.bounds()));
        let mut search = CrossingSearch::new(self, &facets, &tree);
        let (mut stack, mut near) = (Vec::new(), Vec::new());
        for t in self.triangles().filter(|&t| changed[t]) {
            near.clear();
            tree.collect(Bounds::of(&facets[t].at), &mut stack, &mut near);
            step(1 + near.len())?;
            for u in near.iter().map(|&u| Triangle::new(u as usize)) {
                // the tree gives them in an order of its own, and two marked ones meet once
                if u == t || changed[u] && u < t {
                    continue;
                }
                if !search.meets(t.min(u), t.max(u)) {
                    continue;
                }
                if spot.is_news(Spotted::new(t.row()), Spotted::new(u.row())) {
                    return Ok(true);
                }
                search.found = None;
            }
        }
        Ok(false)
    }

    /// Which triangles of the result are those of `p` or `q` as they were, among those of number
    /// `own` in the room `around`
    fn origins_of(
        &self,
        own: &Table<Spotted, Triangle>,
        p: &Self,
        q: &Self,
        around: Bounds,
    ) -> Table<Spotted, Origin> {
        let mut known = HashMap::new();
        for (s, origin) in [(q, Origin::Second), (p, Origin::First)] {
            known.extend(
                s.triangles_in(around)
                    .map(|t| (corners_key(s.triangle(t)), origin)),
            );
        }
        own.map(|&t| {
            let key = corners_key(self.triangle(t));
            known.get(&key).copied().unwrap_or(Origin::New)
        })
    }
}

/// The same for each order of the corners
fn corners_key(at: [V3; 3]) -> [[u64; 3]; 3] {
    let mut keys = at.map(V3::key);
    keys.sort_unstable();
    keys
}
