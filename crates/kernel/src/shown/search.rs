//! The search for surfaces over all patches of a net, from the starts that promise most

use super::grow::{Growth, TIRED};
use super::net::{BendId, Net, PatchId};
use super::proof::Claim;
use super::round::Round;
use crate::budget::{CURVES, Limit, step};
use crate::ids::{Side, Table, Triangle};

/// A patch is no longer a start when one surface over it proved nothing so many times in a row
const FAILED: usize = 12;

/// What a search over the patches of a net has come to so far
struct Search<'n, 's> {
    net: &'n Net<'s>,
    /// The patches that no surface has yet
    free: Table<PatchId, bool>,
    /// How many tries came to nothing around each patch
    tired: Table<PatchId, u8>,
    /// The last surface over each patch that proved nothing, and how many times in a row
    failed: Table<PatchId, Option<(Round, usize)>>,
    claims: Vec<Claim>,
}

impl Net<'_> {
    /// The surfaces that the `open` triangles follow
    pub(super) fn claims(&self, open: &Table<Triangle, bool>) -> Result<Vec<Claim>, Limit> {
        // a sliver at the rim of a facet can belong to the flat wall beside it, and the facet is still free
        let free = self.patches.map(|p| {
            let own = p.triangles.iter().filter(|&&t| open[t]);
            let left = own.fold(0.0, |sum, &t| sum + self.solid.normal(t).len() / 2.0);
            left > 0.99 * p.area
        });
        let mut search = Search {
            net: self,
            tired: Table::filled(free.len(), 0),
            failed: Table::filled(free.len(), None),
            free,
            claims: Vec::new(),
        };
        // a band around a ball fits a cone too, so what curves both ways goes first
        search.follow_corners()?;
        search.follow_strips()?;
        search.follow_scattered()?;
        let Search {
            mut free,
            mut claims,
            ..
        } = search;
        self.join_pieces(&mut free, &mut claims)?;
        self.joined_claims(claims)
    }
}

impl Search<'_, '_> {
    /// Looks for balls and rings around each corner of the net
    fn follow_corners(&mut self) -> Result<(), Limit> {
        let solid = self.net.solid;
        let mut seen = Table::filled(solid.points().len(), false);
        for (h, &v) in solid.corners().numbered() {
            step(1)?;
            if std::mem::replace(&mut seen[v], true) {
                continue;
            }
            let Some(fan) = self.fan_to_try(h) else {
                continue;
            };
            let ideas = self.net.curved_both_ways(v, &fan);
            self.claim(ideas, self.net.bends[fan[0]].a)?;
        }
        Ok(())
    }

    /// The bends around a corner, if a search from there has not come to nothing yet
    fn fan_to_try(&self, h: Side) -> Option<Vec<BendId>> {
        let fan = self.net.fan(h)?;
        let bends = || fan.iter().map(|&k| self.net.bends[k]);
        let is_free = bends().all(|b| self.free[b.a] && self.free[b.b]);
        (is_free && bends().any(|b| self.tired[b.a] < TIRED)).then_some(fan)
    }

    /// Looks for cylinders and cones whose facets run along their axis
    fn follow_strips(&mut self) -> Result<(), Limit> {
        self.rest();
        for i in self.net.patches.ids() {
            if self.free[i] && self.tired[i] < TIRED {
                step(CURVES)?;
                self.claim(self.net.curved_one_way(i), i)?;
            }
        }
        Ok(())
    }

    /// Looks for cylinders and cones with triangles in any order
    fn follow_scattered(&mut self) -> Result<(), Limit> {
        self.rest();
        for i in self.net.patches.ids() {
            if !self.free[i] || self.tired[i] > 0 {
                continue;
            }
            step(CURVES)?;
            let was = self.claims.len();
            self.claim(self.net.scattered(i, &self.free), i)?;
            // a failed start tells about its neighbors too
            if self.claims.len() == was {
                for (_, _, other) in self.net.beyond(i) {
                    self.tired[other] = 1;
                }
            }
        }
        Ok(())
    }

    /// Lets every patch be a start again
    fn rest(&mut self) {
        self.tired = Table::filled(self.free.len(), 0);
    }

    /// Follows some surfaces from a patch, and keeps the one with the most facets if they prove it
    fn claim(
        &mut self,
        ideas: impl IntoIterator<Item = Round>,
        seed: PatchId,
    ) -> Result<(), Limit> {
        let mut best: Option<Claim> = None;
        for idea in ideas {
            let Some(growth) = self.net.grow(idea, seed, &self.free, &mut self.tired)? else {
                continue;
            };
            let count = growth.members.len();
            if best
                .as_ref()
                .is_some_and(|b| b.growth.members.len() >= count)
            {
                continue;
            }
            match self.net.proof(&growth) {
                Some(proof) => best = Some(Claim { growth, proof }),
                None => self.count_failure(&growth),
            }
        }
        if let Some(found) = best {
            for &i in &found.growth.members {
                self.free[i] = false;
            }
            self.claims.push(found);
        }
        Ok(())
    }

    /// Where the same surface fails again and again, the other starts mostly come to it too
    fn count_failure(&mut self, growth: &Growth) {
        for &i in &growth.members {
            let times = match self.failed[i] {
                Some((s, n)) if s.is_like(growth.surface, 1e-9) => n + 1,
                _ => 1,
            };
            self.failed[i] = Some((growth.surface, times));
            if times == FAILED {
                self.tired[i] = TIRED;
            }
        }
    }
}
