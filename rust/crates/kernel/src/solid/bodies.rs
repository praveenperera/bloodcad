//! Which surfaces of a solid belong together, and solids made of some of them

use std::collections::HashMap;

use super::shells::{Shell, Shells};
use super::{Rest, Solid, Weaving};
use crate::bounds::Bounds;
use crate::error::{
    Excess, ShapeError,
    ShapeErrorKind::{InsideOut, Tangled, TooManySurfaces},
};
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::mesh::Mesh;
use crate::tree::BoxTree;
use crate::vector::V3;

/// Most separate surfaces in one mesh. Every cavity looks through the bodies for the one around it,
/// so the work grows with the square of this
const MOST_SURFACES: usize = 50_000;

/// The surfaces of a solid as solids of their own, to find the body that a cavity belongs to
pub(crate) struct Bodies {
    of: Table<Shell, Solid>,
    volumes: Table<Shell, f64>,
    boxes: Table<Shell, Bounds>,
    /// Those that face outward, the smallest first
    by_size: Vec<Shell>,
    trees: HashMap<Shell, BoxTree>,
    homes: HashMap<Shell, Option<Shell>>,
}

impl Bodies {
    pub(crate) fn new(all: &Solid, shells: &Shells) -> Self {
        let of = all.split_shells(shells);
        let volumes = of.map(Solid::volume);
        let mut by_size: Vec<Shell> = volumes.ids().filter(|&i| volumes[i] > 0.0).collect();
        by_size.sort_by(|&a, &b| volumes[a].total_cmp(&volumes[b]).then(a.cmp(&b)));
        Self {
            boxes: of.map(Solid::bounds),
            of,
            volumes,
            by_size,
            trees: HashMap::new(),
            homes: HashMap::new(),
        }
    }

    /// The body that a surface belongs to, by the number of its outside. `None` for one that faces
    /// inward with no body around it
    ///
    /// A cavity belongs to the innermost body around it, which is the smallest one
    pub(crate) fn home(&mut self, i: Shell) -> Option<Shell> {
        if self.volumes[i] > 0.0 {
            return Some(i);
        }
        if let Some(&known) = self.homes.get(&i) {
            return known;
        }
        let home = self.innermost(i);
        self.homes.insert(i, home);
        home
    }

    /// The smallest body around a surface that faces inward
    fn innermost(&mut self, i: Shell) -> Option<Shell> {
        let Self {
            of,
            boxes,
            by_size,
            trees,
            ..
        } = self;
        by_size.iter().copied().find(|&o| {
            boxes[o].holds(boxes[i]) && {
                let tree = trees.entry(o).or_insert_with(|| of[o].tree(0.0));
                of[o].turns_around(tree, &of[i]) > 0
            }
        })
    }
}

impl Solid {
    /// The separate bodies of a solid, each with the cavities inside it. At least one
    ///
    /// brepjs calls this `getSolids`
    pub fn bodies(&self) -> Vec<Self> {
        let shells = self.shells();
        if shells.count == 1 {
            return vec![self.clone()];
        }
        let mut bodies = Bodies::new(self, &shells);
        let numbers: Table<Shell, Shell> = (0..shells.count).map(Shell::new).collect();
        let owner = numbers.map(|&i| bodies.home(i).unwrap_or(i));
        owner
            .numbered()
            .filter(|&(i, &body)| body == i)
            .map(|(i, _)| self.without(&shells.of.map(|&t| owner[t] != i)))
            .collect()
    }

    /// Every closed surface as a mesh, at least one
    ///
    /// Those around cavities come too. They face inward, so their volume is below zero.
    /// [`Solid::bodies`] keeps cavities with their body
    pub fn surfaces(&self) -> Vec<Mesh> {
        let surfaces = self.split_shells(&self.shells());
        surfaces.iter().map(Self::to_mesh).collect()
    }

    /// The separate bodies in triangles that share point numbers. They may overlap each other, and
    /// none passes through itself, as far as a file can tell
    pub(crate) fn bodies_of(
        points: &Table<PointId, V3>,
        triangles: Vec<[PointId; 3]>,
    ) -> Result<Vec<Self>, ShapeError> {
        let traced = Self::traced_bodies_of(points, triangles)?;
        Ok(traced.into_iter().map(|(body, _)| body).collect())
    }

    /// The same, each with the triangles that it came from, in the order of its own
    pub(crate) fn traced_bodies_of(
        points: &Table<PointId, V3>,
        triangles: Vec<[PointId; 3]>,
    ) -> Result<Vec<(Self, Vec<Triangle>)>, ShapeError> {
        let all = Self::from_sides(points, Weaving::of(points, triangles)?, None);
        let shells = all.shells();
        if shells.count > MOST_SURFACES {
            return Err(TooManySurfaces(Excess {
                count: shells.count,
                most: MOST_SURFACES,
            })
            .into());
        }
        let mut bodies = Bodies::new(&all, &shells);
        let mut members: Table<Shell, Vec<Triangle>> = Table::filled(shells.count, Vec::new());
        let numbers = (0..shells.count).map(Shell::new);
        let homes: Table<Shell, Shell> = numbers
            .map(|i| match bodies.home(i) {
                Some(home) if bodies.volumes[i] != 0.0 => Ok(home),
                _ => Err(InsideOut.into()),
            })
            .collect::<Result<_, ShapeError>>()?;
        for (t, &shell) in shells.of.numbered() {
            members[homes[shell]].push(t);
        }
        let whole = members.into_vec().into_iter().filter(|own| !own.is_empty());
        whole
            .map(|own| {
                let s = all.part_of(&own);
                match s.crossing_in_file() {
                    Some(place) => Err(Tangled.at(place)),
                    None => Ok((s, own)),
                }
            })
            .collect()
    }

    pub(crate) fn split_shells(&self, shells: &Shells) -> Table<Shell, Self> {
        let mut members: Table<Shell, Vec<Triangle>> = Table::filled(shells.count, Vec::new());
        for (t, &shell) in shells.of.numbered() {
            members[shell].push(t);
        }
        members.map(|triangles| self.part_of(triangles))
    }

    /// The solid of some triangles. They must be whole surfaces
    pub(crate) fn part_of(&self, triangles: &[Triangle]) -> Self {
        let places: HashMap<Triangle, Triangle> = triangles
            .iter()
            .enumerate()
            .map(|(i, &t)| (t, Triangle::new(i)))
            .collect();
        let mut fresh: HashMap<PointId, PointId> = HashMap::new();
        let mut points = Table::new();
        let sides = || triangles.iter().flat_map(|t| t.sides());
        let corners: Table<Side, PointId> = sides()
            .map(|h| {
                let old = self.corners[h];
                *fresh
                    .entry(old)
                    .or_insert_with(|| points.push(self.points[old]))
            })
            .collect();
        let pair = sides()
            .map(|h| self.pair[h])
            .map(|h| places[&h.triangle()].side(h.place()))
            .collect();
        Self {
            points,
            corners,
            pair,
            faces: self.faces.taken_from(triangles),
            rest: Rest::Unknown,
        }
    }
}
