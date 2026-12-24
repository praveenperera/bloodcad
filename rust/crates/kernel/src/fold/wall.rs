//! A search for walls without thickness between two surfaces of one body

use super::OPPOSITE;
use super::place::{PLACE, Places};
use super::sides::Sides;
use super::spot::{FoldSpot, Spotted};
use crate::budget::{Limit, step};
use crate::facet::Facet;
use crate::ids::{Table, Triangle};
use crate::in_file::depth_across;
use crate::solid::{Bodies, Shell, Shells, Solid};
use crate::vector::V3;

/// A search for a place where the wall between two surfaces of one body has no thickness, such as
/// between a cavity and the outside
///
/// Two faces of it lie back to back there, closer than a file can tell, over more than `PLACE`.
/// Faces of two bodies that touch look the same and are fine, so this asks which body each surface
/// belongs to
pub(crate) struct WallSearch<'a, W> {
    shells: &'a Shells,
    /// Six times the volume in each surface, below zero for a cavity
    volumes: Table<Shell, f64>,
    /// How many times farther apart than a file asks for two faces have to be
    room: f64,
    whole: W,
}

impl<'a, W: FnOnce() -> Solid> WallSearch<'a, W> {
    /// `at` gives the corners of a triangle, and `whole` the solid, when some place asks for it
    pub(crate) fn new(
        shells: &'a Shells,
        at: impl Fn(Triangle) -> [V3; 3],
        room: f64,
        whole: W,
    ) -> Self {
        let mut volumes = Table::filled(shells.count, 0.0);
        let mut from: Table<Shell, Option<V3>> = Table::filled(shells.count, None);
        for (t, &shell) in shells.of.numbered() {
            let [a, b, c] = at(t);
            let o = *from[shell].get_or_insert(a);
            volumes[shell] += (a - o).dot((b - o).cross(c - o));
        }
        Self {
            shells,
            volumes,
            room,
            whole,
        }
    }

    pub(crate) fn lost_wall(
        self,
        spot: &FoldSpot<'_>,
        facets: &Table<Spotted, Facet>,
        sides: &mut Sides,
    ) -> Result<Option<V3>, Limit> {
        // one side of such a wall is always a cavity
        if self.volumes.iter().all(|&v| v >= 0.0) {
            return Ok(None);
        }
        let mut thin: Table<Shell, Places> = Table::filled(self.shells.count, Places::default());
        let mut found = Vec::new();
        // hardly any part has such a place, so finding out what belongs together waits for the
        // first one
        let mut whole = Some(self.whole);
        let mut bodies: Option<Bodies> = None;
        for (t, a) in facets.numbered() {
            let own = self.shells.of[spot.own[t]];
            if self.volumes[own] >= 0.0 {
                continue;
            }
            sides.collect_opposite(a, &mut found);
            step(1 + found.len())?;
            for &u in &found {
                let b = &facets[u];
                let other = self.shells.of[spot.own[u]];
                if other == own
                    || !spot.is_fresh(t, u)
                    || u < t && self.volumes[other] < 0.0
                    || a.normal.dot(b.normal) > OPPOSITE
                {
                    continue;
                }
                // coarse steps along the wall say nothing about how thick it is
                let across = |f: &Facet| depth_across(f.at, f.normal);
                let limit = self.room * across(a).max(across(b));
                let Some(piece) = a.piece_on(b, limit) else {
                    continue;
                };
                if !spot.is_news(t, u) {
                    continue;
                }
                if let Some(whole) = whole.take() {
                    bodies = Some(Bodies::new(&whole(), self.shells)?);
                }
                let bodies = bodies.as_mut().expect("just made");
                let (Some(body), beside) = (bodies.home(own)?, bodies.home(other)?) else {
                    continue;
                };
                if beside != Some(body) {
                    continue;
                }
                let middle = piece.room.center();
                if thin[body].add(piece, limit) > PLACE {
                    return Ok(Some(middle));
                }
            }
        }
        Ok(None)
    }
}
