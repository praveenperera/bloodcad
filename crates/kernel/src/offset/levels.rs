//! Moves the planes of faces and keeps how they are connected

use std::collections::HashSet;

use crate::error::ShapeErrorKind::InsideOut;
use crate::faces::names::{FaceLink, face_areas, rows_joined};
use crate::faces::{FaceGeometry, FaceNumber};
use crate::heal::flat_loop;
use crate::ids::{Id, PointId, Side, Table, Triangle};
use crate::level::Level;
use crate::offset::error::OffsetError;
use crate::offset::fit::PlaneFit;
use crate::plane::Direction;
use crate::region::{Region, polygon_area};
use crate::solid::Solid;
use crate::surface::Surface;
use crate::vector::V3;

/// New triangles, with the face number of each
struct Refilled {
    triangles: Vec<[PointId; 3]>,
    of: Table<Triangle, FaceNumber>,
    /// Which faces went into which
    links: Vec<FaceLink>,
}

/// What happened to a face whose triangles moved
#[derive(Clone, Copy)]
struct Moved {
    /// The first triangle of the face
    lead: Triangle,
    /// Whether the face stays in one plane
    is_flat: bool,
    /// Whether it moves outward evenly
    is_even: bool,
}

impl Solid {
    /// Moves every triangle onto its own new plane, and keeps how they are connected
    ///
    /// Fails where the planes around a corner do not meet in a point, and where a face would vanish
    /// or turn over. Every face keeps its face number, but flush faces become one under the lowest
    /// of theirs
    pub(super) fn on_levels(&self, levels: &Table<Triangle, Level>) -> Result<Self, OffsetError> {
        let mut points: Table<PointId, Option<V3>> = Table::filled(self.points().len(), None);
        let size = self.bounds().size().len();
        for (h, &v) in self.corners().numbered() {
            if points[v].is_some() {
                continue;
            }
            let from = self.points()[v];
            let mut fit = PlaneFit::default();
            for k in self.fan(h) {
                let l = levels[k.triangle()];
                fit.add(l.normal, l.height - l.normal.dot(from));
            }
            let to = from + fit.solve();
            // facets of a curved face share small errors, but flat faces have to meet
            let parts = |k: Side| levels[k.triangle()].over(to).abs() > 1e-6 * (1.0 + size);
            if self.fan(h).any(parts) {
                return Err(OffsetError::PartedCorner(from));
            }
            points[v] = Some(to);
        }
        let points = points
            .numbered()
            .map(|(v, to)| to.unwrap_or(self.points()[v]))
            .collect();
        let geometries = self.geometries_on(&points, levels);
        self.refaced(points, levels, geometries)
    }

    /// The solid whose points and triangles have moved to `points` and `levels`, where flat faces
    /// get new triangles
    pub(crate) fn refaced(
        &self,
        points: Table<PointId, V3>,
        levels: &Table<Triangle, Level>,
        geometries: Table<FaceNumber, FaceGeometry>,
    ) -> Result<Self, OffsetError> {
        let Refilled {
            mut triangles,
            of,
            links,
        } = self.filled_again(&points, levels)?;
        let count = self.face_count();
        let names = if self.faces().names.is_empty() {
            Vec::new()
        } else {
            let places = triangles.iter().map(|t| t.map(|v| points[v]));
            let areas = face_areas(places, &of, count);
            let rows = self.rows_without(&self.faces_cut_back(&points));
            rows_joined(&rows, &links, &areas, count)
        };
        let mut number: Table<PointId, Option<PointId>> = Table::filled(points.len(), None);
        let mut tidy = Table::new();
        for v in triangles.iter_mut().flatten() {
            *v = *number[*v].get_or_insert_with(|| tidy.push(points[*v]));
        }
        let faces = self
            .faces()
            .clone()
            .with_geometries_table(geometries)
            .with_numbers(of)
            .with_names(names)
            .with_sides(None);
        let made =
            Self::from_triangles(tidy, triangles, Some(faces)).map_err(|e| match e.kind {
                InsideOut => OffsetError::TooLarge,
                _ => e.into(),
            })?;
        Ok(made.proven()?)
    }

    /// The authoritative geometry behind each face number after its triangles moved onto new planes
    ///
    /// A face whose pieces moved in different ways has no single surface anymore and becomes
    /// `Plain(Surface::Free)`. A spline face keeps its patch only if none of its corners moved;
    /// otherwise it explicitly becomes `Plain(Surface::Free)` so no stale spline remains
    fn geometries_on(
        &self,
        points: &Table<PointId, V3>,
        levels: &Table<Triangle, Level>,
    ) -> Table<FaceNumber, FaceGeometry> {
        let mut moved: Table<FaceNumber, Option<Moved>> = Table::filled(self.face_count(), None);
        let mut corner_moved: Table<FaceNumber, bool> = Table::filled(self.face_count(), false);
        let slack = 1e-9 * (1.0 + self.bounds().size().len());
        for (t, &f) in self.face_numbers().numbered() {
            let m = moved[f].get_or_insert(Moved {
                lead: t,
                is_flat: true,
                is_even: true,
            });
            let (a, b) = (levels[m.lead], levels[t]);
            let (from, to) = (Level::of(self, m.lead), Level::of(self, t));
            if (a.normal - b.normal).len() > 1e-9 || (a.height - b.height).abs() > slack {
                m.is_flat = false;
            }
            let more = b.height - to.height - (a.height - from.height);
            if (b.normal - to.normal).len() > 1e-9 || more.abs() > slack {
                m.is_even = false;
            }
            if !corner_moved[f]
                && t.sides().into_iter().any(|h| {
                    let v = self.corners()[h];
                    points[v].distance_to(self.points()[v]) > slack
                })
            {
                corner_moved[f] = true;
            }
        }
        let now = |f: FaceNumber, old: &FaceGeometry| {
            let Some(m) = moved[f] else {
                return old.clone();
            };
            match old {
                FaceGeometry::Spline(_) => {
                    if corner_moved[f] {
                        FaceGeometry::Plain(Surface::Free)
                    } else {
                        old.clone()
                    }
                }
                FaceGeometry::Plain(old_surface) => {
                    let l = levels[m.lead];
                    let surface = match *old_surface {
                        Surface::Flat { .. } if m.is_flat => Surface::Flat {
                            through: l.normal * l.height,
                            outward: Direction::of_unit(l.normal),
                        },
                        Surface::Unknown { .. } => {
                            old_surface.grown(l.height - Level::of(self, m.lead).height)
                        }
                        _ if m.is_even => {
                            old_surface.grown(l.height - Level::of(self, m.lead).height)
                        }
                        _ => Surface::Free,
                    };
                    FaceGeometry::Plain(surface)
                }
            }
        };
        let geometries = &self.faces().geometries;
        geometries.numbered().map(|(f, old)| now(f, old)).collect()
    }

    /// Cuts every flat face into new triangles, because its corners have moved against each other
    fn filled_again(
        &self,
        points: &Table<PointId, V3>,
        levels: &Table<Triangle, Level>,
    ) -> Result<Refilled, OffsetError> {
        // the first triangle of the flat face that each one is in
        let mut home: Table<Triangle, Option<Triangle>> =
            Table::filled(self.triangle_count(), None);
        let mut out = Refilled {
            triangles: Vec::new(),
            of: Table::new(),
            links: Vec::new(),
        };
        let mut linked = HashSet::new();
        for t in self.triangles() {
            if home[t].is_some() {
                continue;
            }
            home[t] = Some(t);
            let own = levels[t];
            let is_flush = |l: Level| {
                l.normal.dot(own.normal) > 1.0 - 1e-12
                    && (l.height - own.height).abs() < 1e-9 * (1.0 + own.height.abs())
            };
            let mut work = vec![t];
            let mut face = Vec::new();
            let mut number = self.face_numbers()[t];
            while let Some(u) = work.pop() {
                for h in u.sides() {
                    let next = self.pair()[h].triangle();
                    if home[next].is_none() && is_flush(levels[next]) {
                        home[next] = Some(t);
                        work.push(next);
                    }
                }
                face.push(u);
                number = number.min(self.face_numbers()[u]);
            }
            for &u in &face {
                let link = FaceLink {
                    from: self.face_numbers()[u],
                    to: number,
                };
                if linked.insert(link) {
                    out.links.push(link);
                }
            }
            let is_inner = |h: Side| home[self.pair()[h].triangle()] == Some(t);
            // the rim of the face, loop by loop
            let mut loops = Vec::new();
            let mut seen = HashSet::new();
            for h in face.iter().flat_map(|u| u.sides()) {
                if is_inner(h) || seen.contains(&h) {
                    continue;
                }
                let mut row = Vec::new();
                let mut k = h;
                loop {
                    seen.insert(k);
                    row.push(self.corners()[k]);
                    k = k.after();
                    while is_inner(k) {
                        k = self.pair()[k].after();
                    }
                    if k == h {
                        break;
                    }
                }
                loops.push(row);
            }
            fill(points, loops, own.normal, &mut out.triangles)?;
            while out.of.len() < out.triangles.len() {
                out.of.push(number);
            }
        }
        Ok(out)
    }
}

/// Fills a flat face within its rims
fn fill(
    points: &Table<PointId, V3>,
    mut rims: Vec<Vec<PointId>>,
    normal: V3,
    out: &mut Vec<[PointId; 3]>,
) -> Result<(), OffsetError> {
    let area = |rim: &Vec<PointId>| polygon_area(&flat_loop(points, rim, normal));
    let areas: Vec<f64> = rims.iter().map(area).collect();
    // the outline is the loop with the greatest area
    let best = (1..rims.len()).fold(0, |best, i| if areas[i] > areas[best] { i } else { best });
    if (0..rims.len()).any(|i| (areas[i] > 0.0) != (i == best)) {
        return Err(OffsetError::TooLarge);
    }
    // the holes keep their order behind it
    rims[..=best].rotate_right(1);
    let flat = rims.iter().map(|r| flat_loop(points, r, normal)).collect();
    let order = rims.concat();
    if let [a, b, c] = order[..] {
        out.push([a, b, c]);
        return Ok(());
    }
    let area = Region::new(flat).map_err(|_| OffsetError::TooLarge)?;
    out.extend(area.triangles()?.iter().map(|t| t.map(|i| order[i.row()])));
    Ok(())
}
