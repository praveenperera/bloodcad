//! Which parts of a sweep follow no simple surface, so that nobody has to look for one in them

use super::{RingEnds, Rings, loops_of, sides_of};
use crate::faces::{FaceNumber, Faces};
use crate::ids::{Id, Table, Triangle};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::LEVEL;
use crate::vector::V3;

/// What the rings follow from one to the next
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::sweep) enum Way {
    /// A line or a circle. The walls can be flat, or parts of cylinders and rings
    Simple,
    /// A helix or a free curve. The walls are free surfaces, unless they are flat
    Free,
}

/// The free sides between the rings, and the triangles that fill them
pub(super) struct FreeSides {
    /// For the gap after each ring whether each side is free there. Empty where none is
    gaps: Vec<Vec<bool>>,
    /// The same for each triangle so far
    triangles: Table<Triangle, bool>,
}

impl Rings {
    /// Finds the sides that are free from each ring to the next
    pub(super) fn free_sides(&self, ends: &RingEnds, way: impl Fn(usize) -> Way) -> FreeSides {
        let closing = self.closing_ring(ends);
        let mut rows: Vec<&[V3]> = self.places.iter().map(Vec::as_slice).collect();
        rows.extend(closing.as_deref());
        let ways: Vec<Way> = (1..rows.len()).map(|k| way(k - 1)).collect();
        let mut gaps = Vec::with_capacity(ways.len());
        for run in ways.chunk_by(|a, b| a == b) {
            let first = gaps.len();
            let sides = match run[0] {
                Way::Simple => Vec::new(),
                Way::Free => {
                    let rows = &rows[first..=first + run.len()];
                    let ends = sides_of(&self.outline);
                    ends.map(|(a, b)| !is_flat(rows, a, b)).collect()
                }
            };
            gaps.extend(run.iter().map(|_| sides.clone()));
        }
        FreeSides {
            gaps,
            triangles: Table::new(),
        }
    }

    /// The first ring as the last one goes on to it, if it does
    fn closing_ring(&self, ends: &RingEnds) -> Option<Vec<V3>> {
        let RingEnds::Joined { shift } = ends else {
            return None;
        };
        let loops = loops_of(&self.outline).zip(shift);
        let first = &self.places[0];
        let points = loops.flat_map(|((start, n), by)| (0..n).map(move |i| start + (i + by) % n));
        Some(points.map(|i| first[i]).collect())
    }
}

/// Whether the side from `a` to `b` stays in one plane, as the side of a bar does that bends flat on
/// a table
fn is_flat(rows: &[&[V3]], a: usize, b: usize) -> bool {
    let quads = rows.windows(2);
    let normals = quads.map(|w| (w[1][b] - w[0][a]).cross(w[1][a] - w[0][b]));
    let Some(largest) = normals.max_by(|m, n| m.len().total_cmp(&n.len())) else {
        return true;
    };
    let through = rows[0][a];
    let normal = largest.unit();
    let mut points = rows.iter().flat_map(|row| [row[a], row[b]]);
    points.all(|p| (p - through).dot(normal).abs() <= LEVEL)
}

impl FreeSides {
    /// Says that the triangles up to `count` fill a side from a ring to the next
    pub(super) fn mark(&mut self, gap: usize, side: usize, count: usize) {
        let is_free = self.gaps[gap].get(side).copied().unwrap_or(false);
        while self.triangles.len() < count {
            self.triangles.push(is_free);
        }
    }

    /// The solid whose faces are free where its sides are
    ///
    /// `made` has the triangles that were marked, in the same order, and its ends after them
    pub(super) fn told(self, made: Solid) -> Solid {
        let free = |t: Triangle| t.row() < self.triangles.len() && self.triangles[t];
        if !made.triangles().any(free) {
            return made;
        }
        let old = made.faces();
        let mut faces: Faces = old.clone();
        let mut fresh: Table<FaceNumber, Option<FaceNumber>> =
            Table::filled(old.surfaces.len(), None);
        for t in made.triangles().filter(|&t| free(t)) {
            let number = old.of[t];
            let is_flat = matches!(old.surfaces[number], Surface::Unknown { flat: true, .. });
            if !is_flat {
                let to = *fresh[number].get_or_insert_with(|| faces.surfaces.push(Surface::Free));
                faces.of[t] = to;
            }
        }
        made.with_faces(faces)
    }
}
