//! Faces that move, while those beside them grow or shrink to meet them again

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use crate::affine::Affine;
use crate::error::ShapeErrorKind::OutOfReach;
use crate::faces::{FaceGeometry, FaceNumber};
use crate::ids::{PointId, Table, Triangle};
use crate::level::Level;
use crate::plane::{Axis, Direction};
use crate::plane_fit::PlaneFit;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::tolerance::Tolerance;
use crate::topology::FaceId;
use crate::trig::sin_cos_degrees;
use crate::trimmed::SurfaceSpline;
use crate::vector::{ORIGIN, V3};

use super::super::rims::Rims;
use super::super::unround::{StripSides, Strips};
use super::error::EditError;

/// A cone has no straight line through a place this close to its tip, in mm
const TIP: f64 = 1e-3;

/// How a face goes: as a whole by `shift`, and a cylinder or a ball also by `wider` in its radius
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FaceMove {
    pub(super) shift: V3,
    pub(super) wider: f64,
}

impl FaceMove {
    pub(super) const NONE: Self = Self {
        shift: ORIGIN,
        wider: 0.0,
    };

    pub(super) fn by(shift: V3) -> Self {
        Self { shift, wider: 0.0 }
    }

    pub(super) fn wider(wider: f64) -> Self {
        Self {
            shift: ORIGIN,
            wider,
        }
    }
}

/// What one face of a part does in an edit
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Motion {
    /// It goes this way, or stays where it is
    Goes(FaceMove),
    /// A round or a chamfer, which keeps its size and follows the two faces that it runs between
    Follows,
}

impl Motion {
    pub(super) const STAYS: Self = Self::Goes(FaceMove::NONE);

    /// The way of a face that others follow. None of them follows others itself
    fn lead(self) -> FaceMove {
        match self {
            Self::Goes(way) => way,
            Self::Follows => FaceMove::NONE,
        }
    }
}

/// How far a point has to get along one direction
#[derive(Clone, Copy)]
struct Ask {
    way: V3,
    by: f64,
}

/// The faces that tell where a point goes
#[derive(Clone, Default)]
struct Leads {
    /// Those that it lies on, or that a strip there runs between
    all: Vec<FaceId>,
    /// The ones that it lies on
    own: Vec<FaceId>,
}

/// Triangles with one face number that are on one geometry after their points moved
struct OneWay {
    geometry: FaceGeometry,
    triangles: Vec<Triangle>,
}

/// A solid before its points move, and the geometry behind each of its face numbers after that
struct Numbered<'s> {
    solid: Cow<'s, Solid>,
    geometries: Table<FaceNumber, FaceGeometry>,
}

/// What each face of a part does, with the sides of the strips
struct Drag<'r, 't, 's> {
    rims: &'r Rims<'t, 's>,
    motions: &'r Table<FaceId, Motion>,
    sides: Table<FaceId, StripSides>,
}

impl Rims<'_, '_> {
    /// Moves faces, and lets those beside them grow or shrink to meet them again
    ///
    /// No face comes or goes. Fails with `Parted` where the faces around a corner go different ways,
    /// as on the edge between two round walls, with `TooLarge` where a face would vanish, and with
    /// `Unchanged` when nothing moves
    pub(super) fn dragged(&self, motions: &Table<FaceId, Motion>) -> Result<Solid, EditError> {
        let marked: Table<Triangle, bool> =
            self.t.face_of().map(|&f| motions[f] == Motion::Follows);
        let drag = Drag {
            rims: self,
            motions,
            sides: Strips::new(self, &marked)
                .map_err(EditError::of_strips)?
                .sides,
        };
        let leads = drag.leads()?;
        let points = drag.points(&leads)?;
        let levels = drag.levels(&points)?;
        drag.check_widths(&points)?;
        let Numbered { solid, geometries } = drag.numbered(&points, &leads);
        solid
            .refaced(points, &levels, geometries)
            .map_err(|e| EditError::of_planes(e, drag.first_to_go()))
    }
}

impl Drag<'_, '_, '_> {
    fn solid(&self) -> &Solid {
        self.rims.t.solid()
    }

    /// A place on a face that moves, for an error that has no better one
    fn first_to_go(&self) -> V3 {
        let goes = |m: &Motion| m.lead() != FaceMove::NONE;
        let first = self.motions.numbered().find(|(_, m)| goes(m));
        first.map_or(ORIGIN, |(f, _)| {
            let t = self.rims.face(f).triangles()[0];
            self.solid().corner(t.side(0))
        })
    }

    /// The faces that lead each point
    fn leads(&self) -> Result<Table<PointId, Leads>, EditError> {
        let s = self.solid();
        let mut out = Table::filled(s.points().len(), Leads::default());
        for (h, &v) in s.corners().numbered() {
            let f = self.rims.t.face_of()[h.triangle()];
            let at: &mut Leads = &mut out[v];
            let leads: &[FaceId] = match self.motions[f] {
                Motion::Follows => self.sides[f].faces(),
                Motion::Goes(_) => {
                    at.own.push(f);
                    &[f]
                }
            };
            if leads.is_empty() {
                return Err(EditError::Parted(s.points()[v]));
            }
            for &a in leads {
                if !at.all.contains(&a) {
                    at.all.push(a);
                }
            }
        }
        Ok(out)
    }

    /// Where each point goes
    fn points(&self, leads: &Table<PointId, Leads>) -> Result<Table<PointId, V3>, EditError> {
        let s = self.solid();
        let slack = 1e-6 * (1.0 + s.bounds().size().len());
        let mut out = s.points().clone();
        let mut went = false;
        for (v, leads) in leads.numbered() {
            let from = s.points()[v];
            let way = |f: FaceId| self.motions[f].lead();
            if leads.all.iter().all(|&f| way(f) == FaceMove::NONE) {
                continue;
            }
            let mut fit = PlaneFit::default();
            let mut asked: Vec<Ask> = Vec::new();
            for &f in &leads.all {
                let asks = way(f).asks(self.rims.surface(f), from, leads.own.contains(&f));
                asks.iter().for_each(|a| fit.add(a.way, a.by));
                asked.extend(asks);
            }
            let by = fit.solve();
            if asked.iter().any(|a| (a.way.dot(by) - a.by).abs() > slack) {
                return Err(EditError::Parted(from));
            }
            out[v] = from + by;
            went |= by.len() > slack;
            if !out[v].is_in_reach() {
                return Err(EditError::Shape(OutOfReach.into()));
            }
        }
        if went {
            Ok(out)
        } else {
            Err(EditError::Unchanged)
        }
    }

    /// The new plane of each triangle. A flat face keeps its plane exactly, and each facet of a
    /// round one gets that of its corners
    fn levels(&self, points: &Table<PointId, V3>) -> Result<Table<Triangle, Level>, EditError> {
        let s = self.solid();
        let level = |t: Triangle| {
            let f = self.rims.t.face_of()[t];
            if let (Surface::Flat { through, outward }, Motion::Goes(way)) =
                (self.rims.surface(f), self.motions[f])
            {
                return Ok(Level::through(through + way.shift, outward));
            }
            let [a, b, c] = t.sides().map(|h| points[s.corners()[h]]);
            let n = (b - a).cross(c - a);
            let before = s.normal(t);
            // the way of a facet turns only when it was pushed through its neighbors
            if n.len() > 1e-9 * before.len() && n.dot(before) > 0.0 {
                let normal = n.unit();
                Ok(Level {
                    normal,
                    height: normal.dot(a),
                })
            } else {
                Err(EditError::TooLarge(self.farthest(t, points)))
            }
        };
        s.triangles().map(level).collect()
    }

    /// Refuses a face that gets narrower than the facets of a round one are exact
    ///
    /// Nothing would find it anymore, so a hole that is as wide as its counterbore but for that
    /// would silently have none
    fn check_widths(&self, points: &Table<PointId, V3>) -> Result<(), EditError> {
        let s = self.solid();
        let old = s.points();
        for (f, face) in self.rims.t.faces().numbered() {
            let went = |&&t: &&Triangle| {
                let mut corners = t.sides().into_iter().map(|h| s.corners()[h]);
                corners.any(|v| points[v] != old[v])
            };
            let Some(&first) = face.triangles().iter().find(went) else {
                continue;
            };
            let least = Tolerance::STANDARD.chord;
            if self.width(f, points) <= least && self.width(f, old) > least {
                return Err(EditError::TooLarge(self.farthest(first, points)));
            }
        }
        Ok(())
    }

    /// Mean width (`2 * area / border`) of a face with its points at these places
    ///
    /// Exact for a strip or an even ring, and half the side for a square
    fn width(&self, f: FaceId, points: &Table<PointId, V3>) -> f64 {
        let s = self.solid();
        let face_of = self.rims.t.face_of();
        // a flat face gets new triangles afterwards, and until then its old ones can fold over each
        // other; their signed areas still add up to its true area
        let flat = match self.rims.surface(f) {
            Surface::Flat { outward, .. } => Some(outward.vector()),
            Surface::Unknown { flat: true, .. } => {
                self.rims.face(f).outward().map(Direction::vector)
            }
            _ => None,
        };
        let (mut area, mut around) = (0.0, 0.0);
        for t in self.rims.face(f).triangles() {
            let [a, b, c] = t.sides().map(|h| points[s.corners()[h]]);
            let cross = (b - a).cross(c - a);
            area += match flat {
                Some(outward) => cross.dot(outward) / 2.0,
                None => cross.len() / 2.0,
            };
            for h in t.sides() {
                if face_of[s.pair()[h].triangle()] != f {
                    let [p, q] = [h, h.after()].map(|h| points[s.corners()[h]]);
                    around += (q - p).len();
                }
            }
        }
        // a whole ball has no border
        if around > 0.0 {
            2.0 * area / around
        } else {
            f64::INFINITY
        }
    }

    /// The corner of a triangle that moves the most
    fn farthest(&self, t: Triangle, points: &Table<PointId, V3>) -> V3 {
        let s = self.solid();
        let way = |v: PointId| (points[v] - s.points()[v]).len();
        let farther = |a: PointId, b: PointId| if way(b) > way(a) { b } else { a };
        let [a, b, c] = t.sides().map(|h| s.corners()[h]);
        s.points()[farther(farther(a, b), c)]
    }

    /// The surface behind each face number after its points moved
    ///
    /// Faces with one number can go different ways, as where one drill went through two walls and
    /// one of the holes gets wider. The first way keeps the number, and each other one gets a number
    /// of its own with the same names. Without that nobody would know the shape of any of them
    fn numbered(&self, points: &Table<PointId, V3>, leads: &Table<PointId, Leads>) -> Numbered<'_> {
        let s = self.solid();
        let old = &s.faces().geometries;
        let mut ways: Table<FaceNumber, Vec<OneWay>> = old.map(|_| Vec::new());
        let mut spline_cache: HashMap<*const SurfaceSpline, Arc<SurfaceSpline>> = HashMap::new();
        for (f, face) in self.rims.t.faces().numbered() {
            // a face of a part that was joined from two halves has two numbers and two surfaces
            let mut pieces: BTreeMap<FaceNumber, Vec<Triangle>> = BTreeMap::new();
            for &t in face.triangles() {
                pieces.entry(s.faces().of[t]).or_default().push(t);
            }
            for (i, triangles) in pieces {
                let new = match &old[i] {
                    FaceGeometry::Plain(surface) => {
                        let surface = *surface;
                        if surface.is_free() {
                            continue;
                        }
                        let next = match self.motions[f] {
                            Motion::Goes(way) => surface.dragged(way),
                            Motion::Follows => self.strip(f, &triangles, surface, points, leads),
                        };
                        FaceGeometry::Plain(next)
                    }
                    FaceGeometry::Spline(_) => match self.motions[f] {
                        Motion::Goes(way) if way.wider == 0.0 => {
                            if way.shift == ORIGIN {
                                old[i].clone()
                            } else {
                                old[i]
                                    .moved(Affine::shift(way.shift), &mut spline_cache)
                                    .unwrap_or(FaceGeometry::Plain(Surface::Free))
                            }
                        }
                        // widening or following deforms a spline face, so clear it explicitly
                        Motion::Goes(_) | Motion::Follows => FaceGeometry::Plain(Surface::Free),
                    },
                };
                let is_same = |w: &&mut OneWay| match (&w.geometry, &new) {
                    (FaceGeometry::Plain(a), FaceGeometry::Plain(b)) => {
                        a.is_flush_with(*b) || a.is_free() && b.is_free()
                    }
                    (FaceGeometry::Spline(a), FaceGeometry::Spline(b)) => {
                        Arc::ptr_eq(&a.spline, &b.spline) && a.outward == b.outward
                    }
                    _ => false,
                };
                match ways[i].iter_mut().find(is_same) {
                    Some(way) => {
                        way.geometry = new;
                        way.triangles.extend(triangles);
                    }
                    None => ways[i].push(OneWay {
                        geometry: new,
                        triangles,
                    }),
                }
            }
        }
        let mut solid = Cow::Borrowed(s);
        let mut changed: Vec<(FaceNumber, FaceGeometry)> = Vec::new();
        for (i, ways) in ways.numbered() {
            let Some((first, others)) = ways.split_first() else {
                continue;
            };
            changed.push((i, first.geometry.clone()));
            for way in others {
                let mut faces = solid.faces().clone();
                let split = faces.split(&way.triangles);
                changed.extend(split.iter().map(|f| (f.now, way.geometry.clone())));
                solid = Cow::Owned(solid.into_owned().with_faces(faces));
            }
        }
        let mut geometries = solid.faces().geometries.clone();
        for (f, geometry) in changed {
            geometries[f] = geometry;
        }
        Numbered { solid, geometries }
    }

    /// The surface behind some triangles of a round or a chamfer after its points moved
    fn strip(
        &self,
        f: FaceId,
        triangles: &[Triangle],
        surface: Surface,
        points: &Table<PointId, V3>,
        leads: &Table<PointId, Leads>,
    ) -> Surface {
        let s = self.solid();
        // prefer a corner that lies on the true surface over a split point in the middle of a chord
        let v = triangles
            .iter()
            .flat_map(|t| t.sides())
            .map(|h| s.corners()[h])
            .min_by(|&a, &b| {
                let off = |v| {
                    surface
                        .round_gap(s.points()[v])
                        .map_or(f64::INFINITY, |g| g.off.abs())
                };
                off(a).total_cmp(&off(b))
            })
            .expect("a strip has a triangle");
        let (from, to) = (s.points()[v], points[v]);
        let base = |v: PointId| 1e-9 * (1.0 + points[v].len());
        // one that only went along keeps its shape
        let same = surface.dragged(FaceMove::by(to - from));
        if self.still_fits(triangles, points, surface, same, base) {
            return same;
        }
        let sides = self.sides[f].faces();
        let wider = sides
            .iter()
            .fold(0.0, |sum, &a| sum + self.motions[a].lead().wider);
        // a split corner on a cylinder chord moves by `wider * (out / radius)` instead of `wider`,
        // so its own sag changes by `|wider * (1 - out / radius)|`; unsplit corners stay tight
        let slack = |v: PointId| {
            let p = s.points()[v];
            let lag = sides.iter().fold(0.0, |sum, &a| {
                let Surface::Cylinder { axis, radius, .. } = self.rims.surface(a) else {
                    return sum;
                };
                if !leads[v].own.contains(&a) {
                    return sum;
                }
                let dw = self.motions[a].lead().wider;
                sum + (dw * (1.0 - axis.view(p).out / radius)).abs()
            });
            base(v) + lag
        };
        match surface.ringed(to, from, wider) {
            Some(ring) if self.still_fits(triangles, points, surface, ring, slack) => ring,
            _ => Surface::Free,
        }
    }

    /// Whether the corners of some triangles are as far from a surface at their new places as they
    /// were from the old one, within each corner's allowed slack
    fn still_fits(
        &self,
        triangles: &[Triangle],
        points: &Table<PointId, V3>,
        old: Surface,
        new: Surface,
        slack: impl Fn(PointId) -> f64,
    ) -> bool {
        let s = self.solid();
        let fits = |v: PointId| match (new.round_gap(points[v]), old.round_gap(s.points()[v])) {
            (Some(now), Some(before)) => (now.off - before.off).abs() <= slack(v),
            _ => false,
        };
        let mut sides = triangles.iter().flat_map(|t| t.sides());
        sides.all(|h| fits(s.corners()[h]))
    }
}

impl FaceMove {
    /// Asks for the move of a point `p` of a surface, such that it stays on the surface when that
    /// moves
    ///
    /// On a flat face a point can slide any way, and on a cylinder or a cone along the straight line
    /// through it. So the facets of a round wall stay flat, and only get longer. All other shapes
    /// move as they are. A point on the strip beside the surface, which is not its `own`, goes the
    /// same way
    fn asks(self, s: Surface, p: V3, own: bool) -> Vec<Ask> {
        let Self { shift, wider } = self;
        let along = |way: V3| Ask {
            way,
            by: shift.dot(way),
        };
        let whole = |by: V3| {
            [Direction::X, Direction::Y, Direction::Z]
                .map(Direction::vector)
                .into_iter()
                .zip([by.x, by.y, by.z])
                .map(|(way, by)| Ask { way, by })
                .collect()
        };
        match s {
            Surface::Flat { outward, .. } => vec![along(outward.vector())],
            Surface::Cylinder { axis, radius, .. } => {
                let at = axis.view(p);
                // a corner in the middle of a facet lies a little under the surface, and stays in
                // that facet
                let share = if own { at.out / radius } else { 1.0 };
                let out = Ask {
                    way: at.way,
                    by: shift.dot(at.way) + wider * share,
                };
                vec![out, along(axis.direction.vector().cross(at.way))]
            }
            // the tip has no line of its own
            Surface::Cone { axis, .. } if axis.view(p).out <= TIP => whole(shift),
            Surface::Cone { axis, degrees, .. } => {
                let at = axis.view(p);
                let (sin, cos) = sin_cos_degrees(degrees);
                let slope = at.way * cos - axis.direction.vector() * sin;
                vec![along(slope), along(axis.direction.vector().cross(at.way))]
            }
            // a ball that gets wider is scaled from its center, so its facets keep their directions
            Surface::Sphere { center, radius, .. } => {
                whole(shift + (p - center) * (wider / radius))
            }
            Surface::Torus { .. }
            | Surface::Turned { .. }
            | Surface::Free
            | Surface::Unknown { .. } => whole(shift),
        }
    }
}

impl Surface {
    /// The surface after it went a way
    fn dragged(self, way: FaceMove) -> Self {
        let mut moved = self.moved(Affine::shift(way.shift));
        if let Self::Cylinder { radius, .. } | Self::Sphere { radius, .. } = &mut moved {
            *radius += way.wider;
        }
        moved
    }

    /// The round or chamfer around a wall that got `wider`, where one of its points went from `old`
    /// to `new`. None for a surface that runs around no wall
    fn ringed(self, new: V3, old: V3, wider: f64) -> Option<Self> {
        match self {
            Self::Torus {
                axis,
                ring_radius,
                tube_radius,
                hollow,
            } => {
                let way = axis.direction.vector();
                Some(Self::Torus {
                    axis: Axis {
                        through: axis.through + way * (new - old).dot(way),
                        direction: axis.direction,
                    },
                    ring_radius: ring_radius + wider,
                    tube_radius,
                    hollow,
                })
            }
            Self::Cone {
                axis,
                degrees,
                hollow,
            } => {
                let (sin, _) = sin_cos_degrees(degrees);
                let back = (self.round_gap(new)?.off - self.round_gap(old)?.off) / sin;
                Some(Self::Cone {
                    axis: Axis {
                        through: axis.through - axis.direction.vector() * back,
                        direction: axis.direction,
                    },
                    degrees,
                    hollow,
                })
            }
            _ => None,
        }
    }
}
