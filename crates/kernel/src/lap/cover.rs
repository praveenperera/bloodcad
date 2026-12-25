//! Whether enough of a wall is left over its tongue

use super::layer::{layer_below, middle};
use super::{Lap, LapError, between};
use crate::gap::{point_segment_gap2, point_triangle_gap2};
use crate::ids::{Side, Table};
use crate::joint::{JOINT_GAP, JOINT_WALL};
use crate::section::unless_empty;
use crate::solid::Solid;
use crate::tolerance::REACH;
use crate::vector::V3;

/// A place where the wall over a tongue misses material
#[derive(Clone, Copy)]
struct Miss {
    at: V3,
    /// How far it is below the faces of the tongue, and 0 outside of them
    deep: f64,
    /// How far it is from the rims of the faces
    inward: f64,
}

impl Lap<'_> {
    /// Refuses a wall that is too thin over the room of a tongue, or not there
    ///
    /// A layer as deep as both need has to lie in the wall. Beside its rims and holes the wall may
    /// be round, beveled or lean
    pub(super) fn check_cover(&self) -> Result<(), LapError> {
        let (wall, room) = (self.wall, self.spec.room());
        let depth = room + JOINT_WALL - self.spec.slack();
        let whole = layer_below(wall, &self.faces, depth, self.spec.tolerance)?;
        let Some(need) = between(&whole, self.start, self.stop)? else {
            return Ok(());
        };
        let Some(missing) = unless_empty(need.cut(wall))? else {
            return Ok(());
        };
        let rims = self.rims()?;
        let mut worst: Option<(f64, V3)> = None;
        for body in missing.bodies()? {
            let misses: Vec<Miss> = places_of(&body)
                .into_iter()
                .map(|p| self.miss_at(p, &rims))
                .collect();
            let nearest = misses.iter().map(|m| m.inward).fold(REACH, f64::min);
            for m in misses {
                // a pocket this deep shows in the tongue
                let is_in_tongue = m.deep < JOINT_WALL / 2.0;
                // a rim may lean by 45 degrees, and a pocket behind it is none
                let is_at_rim = nearest < JOINT_GAP && m.inward <= m.deep + 2.0 * JOINT_GAP;
                if is_in_tongue || is_at_rim {
                    continue;
                }
                let left = (m.deep - room).max(0.0);
                if worst.is_none_or(|(least, _)| left < least) {
                    worst = Some((left, m.at));
                }
            }
        }
        worst.map_or(Ok(()), |(size, at)| {
            Err(LapError::Thin {
                at,
                size,
                least: JOINT_WALL,
            })
        })
    }

    /// The sides where the chosen faces end
    fn rims(&self) -> Result<Vec<[V3; 2]>, LapError> {
        let wall = self.wall;
        let mut chosen = Table::filled(wall.triangle_count(), false);
        for &t in self.spec.faces.triangles_on(wall)? {
            chosen[t] = true;
        }
        let ends = |h: &Side| chosen[h.triangle()] && !chosen[wall.pair()[*h].triangle()];
        let sides = wall.corners().ids().filter(ends);
        Ok(sides
            .map(|h| [wall.corner(h), wall.corner(h.after())])
            .collect())
    }

    fn miss_at(&self, p: V3, rims: &[[V3; 2]]) -> Miss {
        let wall = self.wall;
        let mut deep2 = f64::INFINITY;
        let mut under = self.faces[0];
        for &t in &self.faces {
            let gap2 = point_triangle_gap2(p, wall.triangle(t));
            if gap2 < deep2 {
                deep2 = gap2;
                under = t;
            }
        }
        let rim2 = rims
            .iter()
            .map(|&rim| point_segment_gap2(p, rim))
            .fold(f64::INFINITY, f64::min);
        // the layer goes out a little at a rim that bends, and nothing of the wall can be missing
        // there
        let is_outside = (p - wall.triangle(under)[0]).dot(wall.normal(under)) > 0.0;
        Miss {
            at: p,
            deep: if is_outside { 0.0 } else { deep2.sqrt() },
            inward: (rim2 - deep2).max(0.0).sqrt(),
        }
    }
}

/// The corners of a body, and places on its triangles, as a long one can have all its corners at
/// the rims
fn places_of(body: &Solid) -> Vec<V3> {
    let mut places: Vec<V3> = body.points().iter().copied().collect();
    for t in body.triangles() {
        let c = body.triangle(t);
        places.push(middle(body, t));
        places.extend((0..3).map(|i| (c[i] + c[(i + 1) % 3]) * 0.5));
    }
    places
}
