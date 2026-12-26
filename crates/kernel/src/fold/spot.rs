//! A search for places where one connected surface lies on itself

use std::cell::LazyCell;

use super::OPPOSITE;
use super::place::{PLACE, Places};
use super::sides::Sides;
use crate::budget::{Limit, step};
use crate::facet::{Facet, are_folded};
use crate::ids::{Id, Side, Table, Triangle, id};
use crate::in_file::depth_across;
use crate::solid::{Shell, Shells, shells_of};
use crate::vector::V3;

id! {
    /// The place of a triangle among those that a search looks at
    Spotted
}

/// Where a triangle comes from. A flaw between two old ones of the same solid was there before
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    New,
    First,
    Second,
}

type Origins<'a> =
    LazyCell<Table<Spotted, Origin>, Box<dyn FnOnce() -> Table<Spotted, Origin> + 'a>>;

/// The triangles of a solid that a search looks at
///
/// Of two triangles that are compared at least one has a mark in `fresh`
pub(crate) struct FoldSpot<'a> {
    /// Their numbers in the solid, in order
    pub(super) own: &'a Table<Spotted, Triangle>,
    fresh: Table<Spotted, bool>,
    /// Waits until something is close enough to ask
    origins: Origins<'a>,
}

/// Which surface each triangle of a solid belongs to, found out when first asked
pub(crate) struct Surfaces {
    shells: Option<Shells>,
    /// Whether a search saw triangles of two surfaces that may lie on each other
    has_met: bool,
}

impl Surfaces {
    pub(crate) fn unknown() -> Self {
        Self {
            shells: None,
            has_met: false,
        }
    }

    pub(super) fn known(shells: Shells) -> Self {
        Self {
            shells: Some(shells),
            has_met: false,
        }
    }

    /// The surfaces, if two of them may lie on each other
    pub(crate) fn met(&self) -> Option<&Shells> {
        self.shells.as_ref().filter(|_| self.has_met)
    }
}

/// So many triangles in a row look for the ones that face them together. They mostly lie next to
/// each other
const OPPOSITE_RUN: usize = 16;

impl<'a> FoldSpot<'a> {
    /// `learn` tells the origins
    pub(crate) fn new(
        own: &'a Table<Spotted, Triangle>,
        fresh: Table<Spotted, bool>,
        learn: impl FnOnce() -> Table<Spotted, Origin> + 'a,
    ) -> Self {
        Self {
            own,
            fresh,
            origins: LazyCell::new(Box::new(learn)),
        }
    }

    /// All triangles of a solid, as if each was new
    pub(super) fn whole(own: &'a Table<Spotted, Triangle>) -> Self {
        let count = own.len();
        Self::new(own, Table::filled(count, true), move || {
            Table::filled(count, Origin::New)
        })
    }

    /// Whether one of two triangles is marked as new
    pub(super) fn is_fresh(&self, t: Spotted, u: Spotted) -> bool {
        self.fresh[t] || self.fresh[u]
    }

    /// Whether two triangles are not both old ones of the same solid
    pub(crate) fn is_news(&self, t: Spotted, u: Spotted) -> bool {
        self.is_fresh(t, u)
            && (self.origins[t] == Origin::New || self.origins[t] != self.origins[u])
    }

    /// The place of a triangle of the solid in this search
    fn place_of(&self, t: Triangle) -> Option<Spotted> {
        // a search through the whole solid keeps all numbers
        let same = Spotted::new(t.row());
        if self.own.get(same) == Some(&t) {
            return Some(same);
        }
        let place = self.own.as_slice().binary_search(&t);
        place.ok().map(Spotted::new)
    }

    /// A place where a surface lies on itself. Triangles lower than `needle` times their `deep` say
    /// nothing about a fold on their own
    pub(crate) fn fold(
        &self,
        facets: &Table<Spotted, Facet>,
        pair: &Table<Side, Side>,
        needle: f64,
        surfaces: &mut Surfaces,
        sides: &mut Sides,
    ) -> Result<Option<V3>, Limit> {
        let is_needle = facets.map(|f| f.height <= needle * f.deep);
        let turned = match self.fold_at_edge(facets, pair) {
            Ok(turned) => turned,
            Err(place) => return Ok(Some(place)),
        };
        // most surfaces come close to themselves nowhere, and then nobody has to know which
        // triangles hang together
        let mut spread: Option<Spread> = None;
        let mut found = Vec::new();
        let rows = facets.ids();
        for first in (0..facets.len()).step_by(OPPOSITE_RUN) {
            let row = rows.clone().skip(first).take(OPPOSITE_RUN);
            sides.collect_across(facets, row, &mut found);
            step(OPPOSITE_RUN + found.len())?;
            for &(t, u) in &found {
                let (a, b) = (&facets[t], &facets[u]);
                if u <= t || !self.is_fresh(t, u) || a.normal.dot(b.normal) > OPPOSITE {
                    continue;
                }
                let limit = a.deep.max(b.deep);
                if surfaces.shells.is_none() {
                    let across = |f: &Facet| depth_across(f.at, f.normal);
                    if a.piece_on(b, limit.max(across(a)).max(across(b))).is_none() {
                        continue;
                    }
                }
                let shells = surfaces.shells.get_or_insert_with(|| shells_of(pair));
                let own = shells.of[self.own[t]];
                if own != shells.of[self.own[u]] {
                    surfaces.has_met = true;
                    continue;
                }
                let Some(piece) = a.piece_on(b, limit) else {
                    continue;
                };
                if !self.is_news(t, u) {
                    continue;
                }
                let spread = spread.get_or_insert_with(|| Spread::new(shells, &turned));
                let middle = piece.room.center();
                let is_flat = !is_needle[t] && !is_needle[u] && are_folded(a.at, b.at, limit);
                if is_flat && spread.flat[own].add(piece.clone(), limit) > PLACE
                    || spread.has_turned[own] && spread.close[own].add(piece, limit) > PLACE
                {
                    return Ok(Some(middle));
                }
            }
        }
        Ok(None)
    }

    /// An edge where the surface folds back onto itself as an error, or the triangles whose
    /// surfaces may do so elsewhere
    fn fold_at_edge(
        &self,
        facets: &Table<Spotted, Facet>,
        pair: &Table<Side, Side>,
    ) -> Result<Vec<Triangle>, V3> {
        let mut turned = Vec::new();
        for (t, &triangle) in self.own.numbered() {
            for h in triangle.sides() {
                let other = pair[h];
                if h > other {
                    continue;
                }
                let Some(u) = self.place_of(other.triangle()) else {
                    continue;
                };
                if !self.is_fresh(t, u) {
                    continue;
                }
                let (a, b) = (&facets[t], &facets[u]);
                if !are_folded(a.at, b.at, a.deep.max(b.deep)) || !self.is_news(t, u) {
                    continue;
                }
                let far = a.at[h.before().place()];
                // the same three corners twice cover nothing, needle or not
                let is_double = (b.at[other.before().place()] - far).len() == 0.0;
                if is_double || a.height > PLACE && b.height > PLACE {
                    return Err((a.at[h.place()] + a.at[h.after().place()]) * 0.5);
                }
                turned.push(triangle);
            }
        }
        Ok(turned)
    }
}

/// The places found so far on each surface
struct Spread {
    /// Whether the surface has a needle that lies on its neighbor
    has_turned: Table<Shell, bool>,
    /// Where triangles that are no needles lie on their neighbors
    flat: Table<Shell, Places>,
    /// Where any two triangles lie on each other
    close: Table<Shell, Places>,
}

impl Spread {
    fn new(shells: &Shells, turned: &[Triangle]) -> Self {
        let mut has_turned = Table::filled(shells.count, false);
        for &t in turned {
            has_turned[shells.of[t]] = true;
        }
        Self {
            has_turned,
            flat: Table::filled(shells.count, Places::default()),
            close: Table::filled(shells.count, Places::default()),
        }
    }
}
