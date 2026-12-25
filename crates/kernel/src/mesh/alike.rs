//! Turns the triangles of a mesh so that neighbors face alike

use super::Mesh;
use super::edges::Edges;
use crate::ids::{Id, PointId, Side, Table, Triangle, id};
use crate::vector::V3;

id! {
    /// Triangles that hang together over edges with exactly two of them
    Patch
}

/// A surface with only one side, such as a Möbius strip
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OneSided {
    /// A side where the triangles cannot face alike
    pub(crate) at: Side,
}

/// Which triangles to turn over so that neighbors run in opposite directions along their common edge
///
/// Each connected surface keeps the direction that the larger part of its area has
pub(crate) fn turns_to_alike(
    points: &Table<PointId, V3>,
    triangles: &Table<Triangle, [PointId; 3]>,
) -> Result<Table<Triangle, bool>, OneSided> {
    let edges = Edges::of(triangles);
    let start = |h: Side| triangles[h.triangle()][h.place()];
    let mut turned: Table<Triangle, Option<bool>> = Table::filled(triangles.len(), None);
    for seed in triangles.ids() {
        if turned[seed].is_some() {
            continue;
        }
        turned[seed] = Some(false);
        let mut surface = vec![(seed, false)];
        let (mut next, mut kept, mut changed) = (0, 0.0, 0.0);
        while let Some(&(t, mine)) = surface.get(next) {
            next += 1;
            let [a, b, c] = triangles[t].map(|p| points[p]);
            let area = (b - a).cross(c - a).len();
            *(if mine { &mut changed } else { &mut kept }) += area;
            for h in t.sides() {
                let Some(g) = edges.only_other(h) else {
                    continue;
                };
                let wanted = mine != (start(g) == start(h));
                match turned[g.triangle()] {
                    Some(is) if is != wanted => return Err(OneSided { at: h }),
                    Some(_) => {}
                    None => {
                        turned[g.triangle()] = Some(wanted);
                        surface.push((g.triangle(), wanted));
                    }
                }
            }
        }
        for (t, mine) in surface {
            turned[t] = Some(mine == (changed <= kept));
        }
    }
    Ok(turned.map(|t| *t == Some(true)))
}

/// The surfaces that triangles make between the edges where more than two meet, and rims
pub(crate) struct Patches {
    pub(crate) of: Table<Triangle, Patch>,
    /// Rising within each patch
    pub(crate) triangles: Table<Patch, Vec<Triangle>>,
}

impl Patches {
    pub(crate) fn of(triangles: &Table<Triangle, [PointId; 3]>, edges: &Edges) -> Self {
        let mut of: Table<Triangle, Option<Patch>> = Table::filled(triangles.len(), None);
        let mut patches: Table<Patch, Vec<Triangle>> = Table::new();
        for seed in triangles.ids() {
            if of[seed].is_some() {
                continue;
            }
            let mine = Patch::new(patches.len());
            of[seed] = Some(mine);
            let mut all = vec![seed];
            let mut next = 0;
            while let Some(&t) = all.get(next) {
                next += 1;
                for g in t.sides().into_iter().filter_map(|h| edges.only_other(h)) {
                    let beyond = g.triangle();
                    if of[beyond].is_none() {
                        of[beyond] = Some(mine);
                        all.push(beyond);
                    }
                }
            }
            all.sort_unstable();
            patches.push(all);
        }
        Self {
            of: of.map(|p| p.expect("every triangle was a seed or is joined to one")),
            triangles: patches,
        }
    }
}

impl Mesh {
    /// Turns triangles so that neighbors run in opposite directions along their common edge
    pub(crate) fn facing_alike(&self) -> Result<Self, OneSided> {
        let turned = turns_to_alike(&self.points, &self.rows())?;
        let mut out = self.clone();
        out.turn_over(|t| turned[t]);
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

    /// The triangles of each patch
    pub(crate) fn patches(&self) -> Table<Patch, Vec<Triangle>> {
        let rows = self.rows();
        Patches::of(&rows, &Edges::of(&rows)).triangles
    }

    /// The point at the start of each side
    pub(crate) fn corners(&self) -> Table<Side, PointId> {
        self.triangles.iter().flatten().copied().collect()
    }

    /// The points of each triangle, by its number
    pub(crate) fn rows(&self) -> Table<Triangle, [PointId; 3]> {
        self.triangles.iter().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::{Id, Triangle};
    use crate::mesh::Mesh;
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
        let e = strip.facing_alike().unwrap_err();
        assert!(e.at.triangle() < Triangle::new(6));
    }
}
