//! Turns the triangles of a mesh so that neighbors face alike

use std::collections::HashMap;

use super::Mesh;
use crate::ids::{Id, PointId, Side, Table, Triangle, id};

id! {
    /// Triangles that hang together over edges with exactly two of them
    Patch
}

/// The triangle sides along every edge, whichever way they run. The key of an edge has its lower
/// point first
pub(crate) type EdgeSides = HashMap<(PointId, PointId), Vec<Side>>;

/// A surface with only one side, such as a Möbius strip
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OneSided;

impl Mesh {
    /// The point at the start of each side
    pub(crate) fn corners(&self) -> Table<Side, PointId> {
        self.triangles.iter().flatten().copied().collect()
    }
}

fn edge_key(corners: &Table<Side, PointId>, h: Side) -> (PointId, PointId) {
    let (a, b) = (corners[h], corners[h.after()]);
    (a.min(b), a.max(b))
}

/// The sides along every edge that has a length
pub(crate) fn edge_sides(corners: &Table<Side, PointId>) -> EdgeSides {
    let mut around = EdgeSides::with_capacity(corners.len() / 2);
    for h in corners.ids() {
        let key = edge_key(corners, h);
        if key.0 != key.1 {
            around.entry(key).or_default().push(h);
        }
    }
    around
}

/// The other side of the edge at a side, if exactly two triangles meet there
fn only_other(corners: &Table<Side, PointId>, around: &EdgeSides, h: Side) -> Option<Side> {
    match around.get(&edge_key(corners, h))?.as_slice() {
        &[a, b] => Some(if a == h { b } else { a }),
        _ => None,
    }
}

impl Mesh {
    /// Turns triangles so that neighbors run in opposite directions along their common edge
    ///
    /// Each connected surface keeps the direction that the larger part of its area has
    pub(crate) fn facing_alike(&self) -> Result<Self, OneSided> {
        let corners = self.corners();
        let around = edge_sides(&corners);
        let count = self.triangles.len();
        let mut turned: Table<Triangle, Option<bool>> = Table::filled(count, None);
        for seed in turned.ids() {
            if turned[seed].is_some() {
                continue;
            }
            turned[seed] = Some(false);
            let mut surface = vec![(seed, false)];
            let (mut kept, mut changed) = (0.0, 0.0);
            let mut at = 0;
            while let Some(&(t, mine)) = surface.get(at) {
                at += 1;
                let [a, b, c] = self.triangles[t.row()].map(|p| self.points[p]);
                let area = (b - a).cross(c - a).len();
                if mine {
                    changed += area;
                } else {
                    kept += area;
                }
                for h in t.sides() {
                    let Some(g) = only_other(&corners, &around, h) else {
                        continue;
                    };
                    let wanted = (corners[g] == corners[h]) != mine;
                    let beyond = g.triangle();
                    match turned[beyond] {
                        Some(is) if is != wanted => return Err(OneSided),
                        Some(_) => {}
                        None => {
                            turned[beyond] = Some(wanted);
                            surface.push((beyond, wanted));
                        }
                    }
                }
            }
            for (t, mine) in surface {
                turned[t] = Some(mine == (changed <= kept));
            }
        }
        let mut out = self.clone();
        out.turn_over(|t| turned[t] == Some(true));
        Ok(out)
    }

    /// Makes some triangles face the other way
    pub(crate) fn turn_over(&mut self, turns: impl Fn(Triangle) -> bool) {
        for (i, [_, b, c]) in self.triangles.iter_mut().enumerate() {
            if turns(Triangle::new(i)) {
                std::mem::swap(b, c);
            }
        }
    }

    /// The triangles of each patch. A patch ends where more than two triangles meet, and at a rim
    pub(crate) fn patches(&self) -> Table<Patch, Vec<Triangle>> {
        let corners = self.corners();
        let around = edge_sides(&corners);
        let mut has_patch: Table<Triangle, bool> = Table::filled(self.triangles.len(), false);
        let mut patches = Table::new();
        for seed in has_patch.ids() {
            if has_patch[seed] {
                continue;
            }
            has_patch[seed] = true;
            let mut patch = vec![seed];
            let mut at = 0;
            while let Some(&t) = patch.get(at) {
                at += 1;
                for h in t.sides() {
                    let Some(g) = only_other(&corners, &around, h) else {
                        continue;
                    };
                    let beyond = g.triangle();
                    if !has_patch[beyond] {
                        has_patch[beyond] = true;
                        patch.push(beyond);
                    }
                }
            }
            patch.sort_unstable();
            patches.push(patch);
        }
        patches
    }
}

#[cfg(test)]
mod tests {
    use crate::mesh::Mesh;
    use crate::mesh::alike::OneSided;
    use crate::test_support::cube;
    use crate::vector::{V3, v3};

    #[test]
    fn triangles_that_face_the_wrong_way_are_turned_back() {
        let right = cube(10.0, 0.0, 0.0, 0.0).to_mesh();
        let mut wrong = right.clone();
        wrong.turn_over(|t| [2, 7, 8].contains(&crate::Id::row(t)));
        assert_ne!(wrong, right);
        assert_eq!(wrong.facing_alike().unwrap(), right);
        assert_eq!(right.patches().len(), 1);
    }

    #[test]
    fn a_strip_with_one_side_is_refused() {
        // three quads in a ring, with one half turn
        let turn = |k: usize| {
            let angle = [0.0, 120.0, 240.0][k];
            let (s, c) = crate::trig::sin_cos_degrees(angle);
            let (u, w) = crate::trig::sin_cos_degrees(angle / 2.0);
            let out = |r: f64| v3((10.0 + r * w) * c, (10.0 + r * w) * s, r * u);
            [out(-2.0), out(2.0)]
        };
        let points: Vec<V3> = (0..3).flat_map(turn).collect();
        let quads = [[0, 1, 3, 2], [2, 3, 5, 4], [4, 5, 0, 1]];
        let triangles = quads
            .iter()
            .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
            .collect();
        let strip = Mesh::new(points, triangles).unwrap();
        assert_eq!(strip.facing_alike().err(), Some(OneSided));
    }
}
