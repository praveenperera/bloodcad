//! The triangle sides along every edge of a loose mesh

use crate::ids::{Id, PointId, Side, Table, Triangle};

/// The two points of an edge, the lower number first
pub(crate) type EdgeKey = [PointId; 2];

/// All sides that run between the same two points, whichever way
///
/// A sound surface has two at each edge. A loose one can have a single side at a border, and any
/// number where bodies touch
pub(crate) struct Edges {
    /// The edge of each side. `None` for one between a point and itself
    of: Table<Side, Option<usize>>,
    /// Where the sides of each edge begin in `sides`, and the end of the last
    first: Vec<usize>,
    /// Rising within each edge
    sides: Vec<Side>,
}

pub(crate) fn edge_key(triangles: &Table<Triangle, [PointId; 3]>, h: Side) -> EdgeKey {
    let ids = triangles[h.triangle()];
    let (a, b) = (ids[h.place()], ids[h.after().place()]);
    if a < b { [a, b] } else { [b, a] }
}

impl Edges {
    pub(crate) fn of(triangles: &Table<Triangle, [PointId; 3]>) -> Self {
        let sides = (0..3 * triangles.len()).map(Side::new);
        let mut all: Vec<(EdgeKey, Side)> = sides
            .map(|h| (edge_key(triangles, h), h))
            .filter(|([a, b], _)| a != b)
            .collect();
        all.sort_unstable();
        let mut of = Table::filled(3 * triangles.len(), None);
        let mut first = Vec::new();
        for (i, &(key, h)) in all.iter().enumerate() {
            if i == 0 || all[i - 1].0 != key {
                first.push(i);
            }
            of[h] = Some(first.len() - 1);
        }
        first.push(all.len());
        Self {
            of,
            first,
            sides: all.into_iter().map(|(_, h)| h).collect(),
        }
    }

    /// The sides along the edge of a side, itself among them
    pub(crate) fn around(&self, h: Side) -> &[Side] {
        self.of[h].map_or(&[], |e| self.sides_at(e))
    }

    /// The other side of the edge at a side, if exactly two triangles meet there
    pub(crate) fn only_other(&self, h: Side) -> Option<Side> {
        match *self.around(h) {
            [a, b] => Some(if a == h { b } else { a }),
            _ => None,
        }
    }

    /// The sides of every edge
    pub(crate) fn all(&self) -> impl Iterator<Item = &[Side]> {
        (0..self.first.len() - 1).map(|e| self.sides_at(e))
    }

    fn sides_at(&self, edge: usize) -> &[Side] {
        &self.sides[self.first[edge]..self.first[edge + 1]]
    }

    /// Whether an odd number of three or more meets somewhere
    pub(crate) fn has_odd(&self) -> bool {
        self.all()
            .any(|sides| sides.len() > 2 && sides.len() % 2 == 1)
    }

    /// How many sides are at every edge, to count down while triangles go
    pub(crate) fn counts(&self) -> SideCounts<'_> {
        SideCounts {
            edges: self,
            left: self.all().map(<[Side]>::len).collect(),
        }
    }
}

/// How many sides are left at every edge
#[derive(Clone)]
pub(crate) struct SideCounts<'e> {
    edges: &'e Edges,
    left: Vec<usize>,
}

impl SideCounts<'_> {
    pub(crate) fn at(&self, h: Side) -> usize {
        self.edges.of[h].map_or(0, |e| self.left[e])
    }

    /// Takes a side away
    pub(crate) fn take(&mut self, h: Side) {
        if let Some(e) = self.edges.of[h] {
            self.left[e] -= 1;
        }
    }

    /// Whether an odd number of three or more meets at the edge of a side
    pub(crate) fn is_crowded(&self, h: Side) -> bool {
        let n = self.at(h);
        n > 2 && n % 2 == 1
    }
}
