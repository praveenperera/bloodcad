//! Which surfaces of a solid belong together, and solids made of some of them

use std::collections::HashMap;

use super::shells::{Shell, Shells};
use super::{Rest, Solid, Weaving};
use crate::bounds::Bounds;
use crate::budget::{Limit, step};
use crate::error::{
    Excess, ShapeError,
    ShapeErrorKind::{InsideOut, Tangled, TooManySurfaces},
};
use crate::faces::Faces;
use crate::ids::{Id, PointId, Table, Triangle};
use crate::mesh::Mesh;
use crate::tolerance::MOST_SURFACES;
use crate::tree::BoxTree;
use crate::vector::V3;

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
    pub(crate) fn new(all: &Solid, shells: &Shells) -> Result<Self, Limit> {
        let of = all.split_shells(shells)?;
        let volumes = of.map(Solid::volume);
        let mut by_size: Vec<Shell> = volumes.ids().filter(|&i| volumes[i] > 0.0).collect();
        by_size.sort_by(|&a, &b| volumes[a].total_cmp(&volumes[b]).then(a.cmp(&b)));
        Ok(Self {
            boxes: of.map(Solid::bounds),
            of,
            volumes,
            by_size,
            trees: HashMap::new(),
            homes: HashMap::new(),
        })
    }

    /// The body that a surface belongs to, by the number of its outside. `None` for one that faces
    /// inward with no body around it
    ///
    /// A cavity belongs to the innermost body around it, which is the smallest one
    pub(crate) fn home(&mut self, i: Shell) -> Result<Option<Shell>, Limit> {
        if self.volumes[i] > 0.0 {
            return Ok(Some(i));
        }
        if let Some(&known) = self.homes.get(&i) {
            return Ok(known);
        }
        let home = self.innermost(i)?;
        self.homes.insert(i, home);
        Ok(home)
    }

    /// The smallest body around a surface that faces inward
    fn innermost(&mut self, i: Shell) -> Result<Option<Shell>, Limit> {
        let Self {
            of,
            boxes,
            by_size,
            trees,
            ..
        } = self;
        for &o in by_size.iter() {
            step(1)?;
            if !boxes[o].holds(boxes[i]) {
                continue;
            }
            step(of[o].triangle_count())?;
            let tree = trees.entry(o).or_insert_with(|| of[o].tree(0.0));
            if of[o].turns_around(tree, &of[i]) > 0 {
                return Ok(Some(o));
            }
        }
        Ok(None)
    }
}

impl Solid {
    /// The separate bodies of a solid, each with the cavities inside it. At least one
    ///
    /// brepjs calls this `getSolids`. Fails only when the budget is used up
    pub fn bodies(&self) -> Result<Vec<Self>, Limit> {
        let shells = self.shells();
        if shells.count == 1 {
            return Ok(vec![self.clone()]);
        }
        let mut bodies = Bodies::new(self, &shells)?;
        let numbers = (0..shells.count).map(Shell::new);
        let owner = numbers
            .map(|i| Ok(bodies.home(i)?.unwrap_or(i)))
            .collect::<Result<Table<Shell, Shell>, Limit>>()?;
        let members = shells.members(|shell| owner[shell]);
        let own = members.iter().filter(|own| !own.is_empty());
        let faces = |own: &[Triangle]| {
            self.faces
                .with_triangles(own.iter().map(|&t| self.faces.of[t]).collect())
        };
        self.taken_apart(own, faces)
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
        let mut bodies = Bodies::new(&all, &shells)?;
        let numbers = (0..shells.count).map(Shell::new);
        let homes: Table<Shell, Shell> = numbers
            .map(|i| match bodies.home(i)? {
                Some(home) if bodies.volumes[i] != 0.0 => Ok(home),
                _ => Err(InsideOut.into()),
            })
            .collect::<Result<_, ShapeError>>()?;
        let members = shells.members(|shell| homes[shell]);
        let whole: Vec<_> = members
            .into_vec()
            .into_iter()
            .filter(|own| !own.is_empty())
            .collect();
        let bodies = all.taken_apart(whole.iter(), |own| all.faces.taken_from(own))?;
        for s in &bodies {
            if let Some(place) = s.crossing_in_file()? {
                return Err(Tangled.at(place));
            }
        }
        Ok(bodies.into_iter().zip(whole).collect())
    }

    /// Every closed surface as a mesh, at least one
    ///
    /// Those around cavities come too. They face inward, so their volume is below zero.
    /// [`Solid::bodies`] keeps cavities with their body. Fails only when the budget is used up
    pub fn surfaces(&self) -> Result<Vec<Mesh>, Limit> {
        let surfaces = self.split_shells(&self.shells())?;
        Ok(surfaces.iter().map(Self::to_mesh).collect())
    }

    pub(crate) fn split_shells(&self, shells: &Shells) -> Result<Table<Shell, Self>, Limit> {
        let members = shells.members(|shell| shell);
        let parts = self.taken_apart(members.iter(), |own| self.faces.taken_from(own))?;
        Ok(parts.into())
    }

    /// The solid of some triangles. They must be whole surfaces
    pub(crate) fn part_of(&self, triangles: &Vec<Triangle>) -> Result<Self, Limit> {
        let one = std::iter::once(triangles);
        let mut made = self.taken_apart(one, |own| self.faces.taken_from(own))?;
        Ok(made.swap_remove(0))
    }

    /// A solid for each list of triangles. They must be whole surfaces, and none may be in two
    /// lists. `faces` gives the faces of a list
    fn taken_apart<'a>(
        &self,
        lists: impl Iterator<Item = &'a Vec<Triangle>> + Clone,
        faces: impl Fn(&[Triangle]) -> Faces,
    ) -> Result<Vec<Self>, Limit> {
        // no triangle and no point belongs to two of the solids, so one list of the new numbers
        // serves them all
        let mut places = Table::filled(self.triangle_count(), Triangle::new(0));
        for own in lists.clone() {
            for (i, &t) in own.iter().enumerate() {
                places[t] = Triangle::new(i);
            }
        }
        let mut fresh: Table<PointId, Option<PointId>> = Table::filled(self.points.len(), None);
        lists
            .map(|own| {
                // each solid may carry the names and surfaces of all faces
                step(own.len() + self.faces.surfaces.len())?;
                let mut points = Table::new();
                let sides = || own.iter().flat_map(|t| t.sides());
                let corners = sides()
                    .map(|h| {
                        let old = self.corners[h];
                        *fresh[old].get_or_insert_with(|| points.push(self.points[old]))
                    })
                    .collect();
                let pair = sides()
                    .map(|h| self.pair[h])
                    .map(|h| places[h.triangle()].side(h.place()))
                    .collect();
                Ok(Self {
                    points,
                    corners,
                    pair,
                    faces: faces(own),
                    rest: Rest::Unknown,
                })
            })
            .collect()
    }
}

impl Shells {
    /// The triangles of each owner in order, where `owner` tells to which surface another one
    /// belongs
    fn members(&self, owner: impl Fn(Shell) -> Shell) -> Table<Shell, Vec<Triangle>> {
        let mut members: Table<Shell, Vec<Triangle>> = Table::filled(self.count, Vec::new());
        for (t, &shell) in self.of.numbered() {
            members[owner(shell)].push(t);
        }
        members
    }
}
