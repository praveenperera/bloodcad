//! The triangles that face a triangle

use super::spot::Spotted;
use crate::bounds::Bounds;
use crate::facet::Facet;
use crate::ids::Table;
use crate::tree::BoxTree;
use crate::vector::V3;

/// A row with more triangles around it than this is too long or too bent to look together
const MOST_OPPOSITE: usize = 128;

/// The triangles that face one axis more than any other
struct Group {
    tree: BoxTree,
    /// The triangle of each box
    triangles: Vec<Spotted>,
}

/// The triangles in six groups, by the axis that they face the most
///
/// A flat face can have thousands of long triangles whose boxes all overlap. None of them faces
/// another one, so a search in the groups of the other side skips them all
pub(crate) struct Sides {
    groups: [Group; 6],
    stack: Vec<u32>,
    near: Vec<u32>,
}

/// How far a direction points along each axis, there and back
fn axis_parts(n: V3) -> [f64; 6] {
    [n.x, -n.x, n.y, -n.y, n.z, -n.z]
}

impl Facet {
    /// A box around everything that a file cannot tell from the triangle
    fn file_box(&self) -> Bounds {
        Bounds::of(&self.at).grown(self.deep)
    }

    /// The groups with triangles that can face the other way
    fn groups_across(&self) -> [bool; 6] {
        let parts = axis_parts(self.normal * -1.0);
        let most = parts.iter().fold(0f64, |most, &p| most.max(p));
        // directions within 8 degrees differ by less than 0.15 along each axis, so no group with
        // one is left out
        parts.map(|p| p >= most - 0.3)
    }
}

impl Sides {
    pub(crate) fn of(facets: &Table<Spotted, Facet>) -> Self {
        let mut members: [Vec<Spotted>; 6] = Default::default();
        for (t, f) in facets.numbered() {
            let parts = axis_parts(f.normal);
            let best = (1..6).fold(0, |best, k| if parts[k] > parts[best] { k } else { best });
            members[best].push(t);
        }
        let groups = members.map(|triangles| Group {
            tree: BoxTree::new(triangles.iter().map(|&t| facets[t].file_box()).collect()),
            triangles,
        });
        Self {
            groups,
            stack: Vec::new(),
            near: Vec::new(),
        }
    }

    /// Each of the triangles in `row` with those that `collect_opposite` finds for it, in the same
    /// order, in place of what `found` held
    pub(super) fn collect_across(
        &mut self,
        facets: &Table<Spotted, Facet>,
        row: impl Iterator<Item = Spotted> + Clone,
        found: &mut Vec<(Spotted, Spotted)>,
    ) {
        found.clear();
        let probes: Vec<(Spotted, Bounds, [bool; 6])> = row
            .clone()
            .map(|t| (t, facets[t].file_box(), facets[t].groups_across()))
            .collect();
        let Some(around) = self.around(&probes) else {
            let mut own = Vec::new();
            for t in row {
                self.collect_opposite(&facets[t], &mut own);
                found.extend(own.iter().map(|&u| (t, u)));
            }
            return;
        };
        for (t, probe, wanted) in probes {
            for &(k, i) in &around {
                let group = &self.groups[k];
                if wanted[k] && group.tree.boxes[i].touches(probe) {
                    found.push((t, group.triangles[i]));
                }
            }
        }
    }

    /// The group and the place there of everything around all probes, unless that is too much
    fn around(&mut self, probes: &[(Spotted, Bounds, [bool; 6])]) -> Option<Vec<(usize, usize)>> {
        let mut around = Vec::new();
        for (k, group) in self.groups.iter().enumerate() {
            let whole = probes
                .iter()
                .filter(|(_, _, wanted)| wanted[k])
                .fold(Bounds::NONE, |b, (_, probe, _)| b.join(*probe));
            if whole.low.x > whole.high.x {
                continue;
            }
            if !group
                .tree
                .collect_few(whole, MOST_OPPOSITE, &mut self.stack, &mut self.near)
            {
                return None;
            }
            around.extend(self.near.iter().map(|&i| (k, i as usize)));
        }
        Some(around)
    }

    /// The triangles near this one that can face the other way, in place of what `found` held
    pub(super) fn collect_opposite(&mut self, f: &Facet, found: &mut Vec<Spotted>) {
        found.clear();
        let probe = f.file_box();
        for (group, _) in self
            .groups
            .iter()
            .zip(f.groups_across())
            .filter(|&(_, is)| is)
        {
            self.near.clear();
            group.tree.collect(probe, &mut self.stack, &mut self.near);
            found.extend(self.near.iter().map(|&i| group.triangles[i as usize]));
        }
    }
}

#[cfg(test)]
mod tests;
