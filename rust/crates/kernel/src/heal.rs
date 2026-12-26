//! Closing the openings that faces leave behind which go away

mod edge;
mod error;
mod wall;

use crate::error::{ShapeError, ShapeErrorKind::Nothing};
use crate::faces::FaceNumber;
use crate::faces::chords::Chords;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::level::Level;
use crate::plane::Axis;
use crate::region::{Region, encloses, polygon_area};
use crate::solid::{Draft, Solid};
use crate::surface::Surface;
use crate::tolerance::SPECK;
use crate::topology::{FaceId, Topology};
use crate::vector::{ORIGIN, V2, V3};

pub use error::RemoveError;

/// One rim around triangles that go away, with the material that stays on its right
struct Opening {
    row: Vec<PointId>,
    /// Sides of triangles that go away. An edge that comes back has none
    sides: Vec<Side>,
}

/// The places of a row of points, seen against a normal
pub(crate) fn flat_loop(points: &Table<PointId, V3>, row: &[PointId], normal: V3) -> Vec<V2> {
    row.iter()
        .map(|&v| points[v].without_axis_of(normal))
        .collect()
}

/// A solid from which triangles went away, with those that come instead
pub(crate) struct Patchwork<'s> {
    solid: &'s Solid,
    pub(crate) points: Table<PointId, V3>,
    triangles: Vec<[PointId; 3]>,
    of: Table<Triangle, FaceNumber>,
}

impl<'s> Patchwork<'s> {
    pub(crate) fn new(solid: &'s Solid, points: Table<PointId, V3>) -> Self {
        Self {
            solid,
            points,
            triangles: Vec::new(),
            of: Table::new(),
        }
    }

    pub(crate) fn push(&mut self, triangle: [PointId; 3], face: FaceNumber) {
        self.triangles.push(triangle);
        self.of.push(face);
    }

    fn cover(&mut self, triangles: impl IntoIterator<Item = [PointId; 3]>, face: FaceNumber) {
        for t in triangles {
            self.push(t, face);
        }
    }

    /// The solid of these triangles. `gone` marks what went, so names on it are unsure
    pub(crate) fn finished(self, gone: &Table<Triangle, bool>) -> Result<Solid, RemoveError> {
        let s = self.solid;
        let mut tidy = Table::new();
        let mut number: Table<PointId, Option<PointId>> = Table::filled(self.points.len(), None);
        let mut triangles = self.triangles;
        for v in triangles.iter_mut().flatten() {
            *v = *number[*v].get_or_insert_with(|| tidy.push(self.points[*v]));
        }
        // what covers the openings can be larger than the part of a face that went
        let mut lost = Table::filled(s.face_count(), false);
        for (t, _) in gone.numbered().filter(|(_, is_gone)| **is_gone) {
            lost[s.face_numbers()[t]] = true;
        }
        let named = s.faces().clone().with_names(s.rows_without(&lost));
        // points may have moved, and what covers an opening goes on from a face beside it, so what a
        // sweep promised about the facets is over
        let faces = named.with_chords(Chords::default()).with_triangles(self.of);
        // what does not close had other neighbors than it seemed
        let closed = Solid::from_triangles(tidy, triangles, Some(faces))
            .map_err(|_| RemoveError::NoEdge(s.place_of_gone(gone)))?
            .with_names_measured();
        let all = Table::filled(closed.triangle_count(), true);
        // the old rims leave points inside the flat faces
        let clean = Draft::from(closed).cleaned(&all, SPECK)?;
        let clean = clean.ok_or(ShapeError::from(Nothing))?;
        Ok(clean.solid.proven()?)
    }
}

/// The rims that lie in one flat face each, with the planes of these
#[derive(Default)]
struct FlatRims(Vec<(Opening, Level)>);

impl FlatRims {
    /// Covers each rim, around the ones that lie inside of it
    fn cover(self, all: &mut Patchwork<'_>, slack: f64) -> Result<(), RemoveError> {
        let s = all.solid;
        let outlines: Vec<Vec<V2>> = self
            .0
            .iter()
            .map(|(o, level)| flat_loop(&all.points, &o.row, level.normal))
            .collect();
        let areas: Vec<f64> = outlines.iter().map(|o| polygon_area(o)).collect();
        let mut uses = vec![0; self.0.len()];
        for (i, (rim, level)) in self.0.iter().enumerate() {
            if areas[i] <= 0.0 {
                continue;
            }
            uses[i] += 1;
            let mut order = rim.row.clone();
            let mut loops = vec![outlines[i].clone()];
            for (j, (hole, beside)) in self.0.iter().enumerate() {
                // a ring around something that stays, such as a groove
                if areas[j] > 0.0 || !beside.is_same(*level, slack) {
                    continue;
                }
                let inner = flat_loop(&all.points, &hole.row, level.normal);
                if !encloses(&outlines[i], inner[0]) {
                    continue;
                }
                uses[j] += 1;
                loops.push(inner);
                order.extend(&hole.row);
            }
            let face = s.face_numbers()[s.behind(rim.sides[0])];
            let filled = Region::new(loops)?.triangles()?;
            all.cover(filled.into_iter().map(|t| t.map(|c| order[c.row()])), face);
        }
        match uses.iter().position(|&n| n != 1) {
            None => Ok(()),
            Some(i) => Err(RemoveError::NoEdge(all.points[self.0[i].0.row[0]])),
        }
    }
}

/// A rim that runs all the way around a round wall, with the triangle beside it
struct Ring {
    face: FaceId,
    row: Vec<PointId>,
}

/// The face around a rim
enum Around {
    Flat(Level),
    /// The wall of a cylinder or a cone
    Wall(Axis),
}

impl Solid {
    /// The triangle on the other side
    fn behind(&self, h: Side) -> Triangle {
        self.pair()[h].triangle()
    }

    /// A place on what goes away
    fn place_of_gone(&self, gone: &Table<Triangle, bool>) -> V3 {
        let first = gone.numbered().find(|(_, is_gone)| **is_gone);
        first.map_or(ORIGIN, |(t, _)| self.corner(t.side(0)))
    }

    fn openings(&self, gone: &Table<Triangle, bool>) -> Vec<Opening> {
        let mut out = Vec::new();
        let mut seen: Table<Side, bool> = Table::filled(self.corners().len(), false);
        for h in seen.ids() {
            if !gone[h.triangle()] || gone[self.behind(h)] || seen[h] {
                continue;
            }
            let mut rim = Opening {
                row: Vec::new(),
                sides: Vec::new(),
            };
            let mut k = h;
            loop {
                seen[k] = true;
                rim.row.push(self.corners()[k]);
                rim.sides.push(k);
                k = k.after();
                while gone[self.behind(k)] {
                    k = self.pair()[k].after();
                }
                if k == h {
                    break;
                }
            }
            out.push(rim);
        }
        out
    }
}

impl Topology<'_> {
    fn surface_of(&self, t: Triangle) -> Surface {
        self.faces()[self.face_of()[t]].surface()
    }

    /// Takes the marked triangles away and closes each rim within the one face around it
    ///
    /// A rim in a flat face gets a flat cap, and one in the wall of a cylinder or a cone gets the
    /// facets of that wall back, also where a groove ran around all of it. A rim that runs over the
    /// edge between flat faces closes in each of them. Fails with `NoEdge` where a rim leaves a
    /// round wall, or when a single rim runs around all of it
    pub(crate) fn capped(&self, gone: &Table<Triangle, bool>) -> Result<Solid, RemoveError> {
        let s = self.solid();
        let mut all = Patchwork::new(s, s.points().clone());
        for (t, _) in gone.numbered().filter(|(_, is_gone)| !**is_gone) {
            all.push(t.sides().map(|h| s.corners()[h]), s.face_numbers()[t]);
        }
        if all.triangles.is_empty() {
            return Err(RemoveError::Everything);
        }
        let slack = 1e-6 * (1.0 + s.bounds().size().len());
        let mut rims = Vec::new();
        for o in s.openings(gone) {
            rims.extend(self.rims_apart(o, slack, &mut all.points)?);
        }
        let mut flat = FlatRims::default();
        let mut rings: Vec<Ring> = Vec::new();
        for o in rims {
            let behind = s.behind(o.sides[0]);
            let axis = match self.around(&o, slack)? {
                Around::Flat(level) => {
                    flat.0.push((o, level));
                    continue;
                }
                Around::Wall(axis) => axis,
            };
            let number = s.face_numbers()[behind];
            if s.turn_of(&o.row, axis).abs() < 1.0 {
                let normal = o
                    .sides
                    .iter()
                    .fold(ORIGIN, |sum, &h| sum + s.normal(s.behind(h)));
                all.cover(s.wall_cap(&o.row, Some(normal), axis)?, number);
                continue;
            }
            // a groove all around leaves two rims on one wall
            let face = self.face_of()[behind];
            let surface = self.faces()[face].surface();
            let is_same = |r: &Ring| self.faces()[r.face].surface().is_flush_with(surface);
            if let Some(i) = rings.iter().rposition(is_same) {
                let first = rings.remove(i);
                let joined = s.ring_joined(&first.row, &o.row, axis)?;
                all.cover(s.wall_cap(&joined, None, axis)?, number);
            } else {
                rings.push(Ring { face, row: o.row });
            }
        }
        if let Some(r) = rings.first() {
            return Err(RemoveError::NoEdge(s.points()[r.row[0]]));
        }
        flat.cover(&mut all, slack)?;
        all.finished(gone)
    }

    /// The one face that a whole rim lies in
    fn around(&self, o: &Opening, slack: f64) -> Result<Around, RemoveError> {
        let s = self.solid();
        let behind = s.behind(o.sides[0]);
        let (face, surface) = (self.face_of()[behind], self.surface_of(behind));
        let level = match surface {
            Surface::Flat { through, outward } => Level::through(through, outward),
            _ => Level::of(s, behind),
        };
        let mut is_round = false;
        for &h in &o.sides {
            let other = s.behind(h);
            let is_same = self.face_of()[other] == face && !surface.is_free()
                || surface.is_flush_with(self.surface_of(other));
            if is_same {
                is_round = !matches!(surface, Surface::Flat { .. });
                continue;
            }
            let is_level = s.normal(other).unit().dot(level.normal) >= 1.0 - 1e-6;
            if level.over(s.corner(h)).abs() > slack || !is_level {
                return Err(RemoveError::NoEdge(s.corner(h)));
            }
        }
        match surface {
            _ if !is_round => Ok(Around::Flat(level)),
            Surface::Cylinder { axis, .. } | Surface::Cone { axis, .. } => Ok(Around::Wall(axis)),
            _ => Err(RemoveError::NoEdge(s.corner(o.sides[0]))),
        }
    }
}
