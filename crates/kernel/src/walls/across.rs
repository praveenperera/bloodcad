//! The faces across from others, found through trees over the triangles

use crate::bounds::Bounds;
use crate::ids::{Table, Triangle};
use crate::solid::Solid;
use crate::tolerance::LEVEL;
use crate::tree::{BoxTree, STEPS_PER_BOX, TreeKind};
use crate::vector::V3;

use super::floor::Floor;
use super::{Looks, Through};

/// A row with more triangles across from it than this is too long or too bent to look together
const MOST_ACROSS: usize = 64;

/// Memory that every step of a search uses again
#[derive(Default)]
pub(super) struct Lists {
    pub(super) stack: Vec<u32>,
    pub(super) between: Vec<Triangle>,
}

/// The triangles that face mostly along one axis, with a box around their unit normals
///
/// Around a triangle of a flat face lie many of the same plane, and none of them can be on the other
/// side of a wall. A search that leaves out their whole side does not meet them
struct Half {
    tree: BoxTree,
    triangles: Vec<Triangle>,
    normals: Bounds,
    /// The boxes around the normals below each node of the tree
    turns: Vec<Bounds>,
}

/// All triangles by the way that they face, and the unit normal of every one of them
pub(super) struct Sides {
    all: Vec<Half>,
    pub(super) units: Table<Triangle, V3>,
}

impl Half {
    /// Some triangles of a solid. `None` without any
    fn new(solid: &Solid, units: &Table<Triangle, V3>, triangles: Vec<Triangle>) -> Option<Self> {
        if triangles.is_empty() {
            return None;
        }
        let boxes = triangles.iter().map(|&t| Bounds::of(&solid.triangle(t)));
        let tree = BoxTree::new(boxes.collect());
        let mut turns = vec![Bounds::NONE; tree.nodes.len()];
        // what is below a node comes after it
        for (i, node) in tree.nodes.iter().enumerate().rev() {
            turns[i] = match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = &tree.order[TreeKind::leaf(first, count)];
                    Bounds::of(row.iter().map(|&k| &units[triangles[k as usize]]))
                }
                TreeKind::Branch { right } => turns[i + 1].join(turns[right as usize]),
            };
        }
        Some(Self {
            tree,
            normals: Bounds::of(triangles.iter().map(|&t| &units[t])),
            triangles,
            turns,
        })
    }

    /// Whether one of the normals can turn against `normal` by at least `least`, the cosine of the
    /// angle between them
    fn faces(&self, normal: V3, least: f64) -> bool {
        least_dot(self.normals, normal) <= -least + 1e-9
    }

    /// Adds the triangles that the floor may have a way to that is shorter than `most`
    ///
    /// It compares along the sides of the floor. A box around a long and slanted triangle, or around
    /// the way from it, would hold far more
    fn collect_over(
        &self,
        floor: &Floor,
        most: f64,
        stack: &mut Vec<u32>,
        found: &mut Vec<Triangle>,
    ) {
        let tree = &self.tree;
        stack.clear();
        stack.push(0);
        while let Some(i) = stack.pop() {
            let node = tree.nodes[i as usize];
            if !floor.is_under(node.bounds, most) {
                continue;
            }
            match node.kind {
                TreeKind::Leaf { first, count } => {
                    let row = tree.order[TreeKind::leaf(first, count)].iter();
                    let under = row.filter(|&&k| floor.is_under(tree.boxes[k as usize], most));
                    found.extend(under.map(|&k| self.triangles[k as usize]));
                }
                TreeKind::Branch { right } => stack.extend([right, i + 1]),
            }
        }
    }
}

impl Sides {
    pub(super) fn of(solid: &Solid) -> Self {
        let units: Table<Triangle, V3> =
            solid.triangles().map(|t| solid.normal(t).unit()).collect();
        let mut rows: [Vec<Triangle>; 6] = Default::default();
        for (t, n) in units.numbered() {
            let (x, y, z) = (n.x.abs(), n.y.abs(), n.z.abs());
            // x wins over y, and y over z, where two are the same
            let (axis, along) = if x >= y && x >= z {
                (0, n.x)
            } else if y >= z {
                (2, n.y)
            } else {
                (4, n.z)
            };
            // a triangle without area is on no side
            if along > 0.0 {
                rows[axis].push(t);
            } else if along < 0.0 {
                rows[axis + 1].push(t);
            }
        }
        let all = rows
            .into_iter()
            .filter_map(|row| Half::new(solid, &units, row))
            .collect();
        Self { all, units }
    }

    /// The triangles that the floor may have a way to that is shorter than `most`, in rising order,
    /// in place of what `found` held, and maybe more that do not turn against it by at least
    /// `least`, the cosine of the angle
    pub(super) fn collect_over(
        &self,
        floor: &Floor,
        most: f64,
        least: f64,
        stack: &mut Vec<u32>,
        found: &mut Vec<Triangle>,
    ) {
        found.clear();
        for side in self.all.iter().filter(|s| s.faces(floor.normal, least)) {
            side.collect_over(floor, most, stack, found);
        }
        found.sort_unstable();
    }
}

impl Looks<'_> {
    /// The triangles that some of a run can have a span to that is shorter than `most`, in rising
    /// order, in place of what `across` held, and maybe a few more. False if there are so many that
    /// each one has to look for itself
    pub(super) fn collect_across(
        &self,
        run: impl Iterator<Item = Triangle>,
        most: f64,
        stack: &mut Vec<u32>,
        across: &mut Vec<Triangle>,
    ) -> bool {
        across.clear();
        let units = &self.sides.units;
        let length = match self.search.through {
            Through::Material => -most,
            Through::Air => most,
        };
        let (mut room, mut normals) = (Bounds::NONE, Bounds::NONE);
        for t in run {
            let normal = units[t];
            if normal.len() == 0.0 {
                continue;
            }
            normals = normals.with(normal);
            let way = normal * length;
            for p in self.solid.triangle(t) {
                room = room.with(p).with(p + way);
            }
        }
        let room = room.grown(2.0 * LEVEL);
        let least = -self.search.steep + 1e-9;
        let mut steps = STEPS_PER_BOX * MOST_ACROSS;
        for side in &self.sides.all {
            let tree = &side.tree;
            stack.clear();
            stack.push(0);
            while let Some(i) = stack.pop() {
                if steps == 0 {
                    return false;
                }
                steps -= 1;
                let node = tree.nodes[i as usize];
                if !node.bounds.touches(room)
                    || least_product(side.turns[i as usize], normals) > least
                {
                    continue;
                }
                match node.kind {
                    TreeKind::Leaf { first, count } => {
                        for &k in &tree.order[TreeKind::leaf(first, count)] {
                            let t = side.triangles[k as usize];
                            if tree.boxes[k as usize].touches(room)
                                && least_dot(normals, units[t]) <= least
                            {
                                across.push(t);
                            }
                        }
                        if across.len() > MOST_ACROSS {
                            return false;
                        }
                    }
                    TreeKind::Branch { right } => stack.extend([right, i + 1]),
                }
            }
        }
        across.sort_unstable();
        true
    }
}

/// The least product of any vector in a box with `v`
fn least_dot(b: Bounds, v: V3) -> f64 {
    least_product(b, Bounds::point(v))
}

/// The least product of any vector in one box with any in another
fn least_product(a: Bounds, b: Bounds) -> f64 {
    let least = |p: f64, q: f64, x: f64, y: f64| (p * x).min(p * y).min(q * x).min(q * y);
    least(a.low.x, a.high.x, b.low.x, b.high.x)
        + least(a.low.y, a.high.y, b.low.y, b.high.y)
        + least(a.low.z, a.high.z, b.low.z, b.high.z)
}
