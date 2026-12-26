//! One face: triangles that belong to one flat or smooth surface

use std::fmt;

use super::short::{Short, ShortPlace};
use super::{FaceId, Grouping};
use crate::bounds::Bounds;
use crate::budget::Limit;
use crate::chosen::{ChosenFaces, FacesFrom};
use crate::faces::{FaceNumber, SmoothPatch};
use crate::ids::{Id, Side, Table, Triangle};
use crate::plane::Direction;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::trimmed::SurfaceSpline;
use crate::vector::{ORIGIN, V3};

/// How far a triangle corner may lie off the plane of its flat face, in mm
///
/// This covers the rounding of an STL file, and is far below what a printer can show
pub(crate) const FACE_FLAT: f64 = 1e-4;

/// One face of a solid: triangles that belong to one flat or smooth surface
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    of: Grouping,
    id: FaceId,
    triangles: Vec<Triangle>,
    number: FaceNumber,
    surface: Surface,
    smooth: Option<SmoothPatch>,
    is_exact: bool,
    area: f64,
    center: V3,
    /// The sum of the normals, each as long as the area of its triangle
    mean: V3,
    /// Whether it goes all the way around a line and leaves it free
    is_ring: bool,
    bounds: Bounds,
}

/// Triangles that make up a face, before anything about it is measured
pub(super) struct FaceGroup {
    /// In rising order, at least one
    pub(super) triangles: Vec<Triangle>,
    pub(super) surface: Surface,
    pub(super) is_exact: bool,
}

/// The groups of all triangles, and the one that each triangle went to
pub(super) struct FaceGroups {
    /// In the order of their first triangle
    pub(super) all: Table<FaceId, FaceGroup>,
    pub(super) face_of: Table<Triangle, FaceId>,
}

impl FaceGroup {
    /// The direction out of the material at a point, when the surface was recorded
    pub(super) fn known_outward(&self, at: V3) -> Option<V3> {
        let surface = self.surface;
        self.is_exact
            .then(|| surface.outward_beside(at))
            .flatten()
            .map(Direction::vector)
    }
}

impl Face {
    pub(super) fn grouping(&self) -> Grouping {
        self.of
    }

    /// Its number in the topology it came from
    pub fn id(&self) -> FaceId {
        self.id
    }

    /// Whether two values are the same face of equal solids that fall into the same faces
    pub fn is_same(&self, other: &Self) -> bool {
        self.of == other.of && self.id == other.id
    }

    /// The surface that the triangles follow
    ///
    /// A face that was built knows it exactly. For triangles from a file it is fitted, as far as
    /// the facets prove it, and `Free` when they fit nothing simple
    pub fn surface(&self) -> Surface {
        self.surface
    }

    /// Whether the solid has the surface on record. When not, it was fitted to the triangles
    pub fn is_exact(&self) -> bool {
        self.is_exact
    }

    /// The smooth B-spline patch of the face, if recorded
    pub fn smooth_patch(&self) -> Option<&SmoothPatch> {
        self.smooth.as_ref()
    }

    /// The smooth B-spline surface and outward orientation of the face, if recorded
    pub fn spline(&self) -> Option<(&SurfaceSpline, bool)> {
        self.smooth
            .as_ref()
            .map(|patch| (&*patch.spline, patch.outward))
    }

    /// The number of the face for [`Solid::surface`]
    ///
    /// It is the lowest one when flush faces with several numbers count as one, and other pieces of
    /// the solid can have it too
    pub fn number(&self) -> FaceNumber {
        self.number
    }

    /// Area in mm2
    pub fn area(&self) -> f64 {
        self.area
    }

    /// The balance point of the face as a thin sheet. On a round face it lies off the surface
    pub fn center(&self) -> V3 {
        self.center
    }

    /// The sum of the normals, each as long as the area of its triangle
    pub(crate) fn mean(&self) -> V3 {
        self.mean
    }

    /// The box around the face
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// Triangle numbers in rising order, at least one
    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }

    /// The face as a selection for operations such as shelling
    pub fn chosen(&self) -> ChosenFaces {
        ChosenFaces::new(self.of.solid, self.triangles.clone(), FacesFrom::Faces)
            .expect("a face has a triangle")
    }

    /// The mean direction away from the material
    ///
    /// A face that goes all the way around a line and leaves it free has none, such as the side of a
    /// whole cylinder, the shoulder of a bottle or a rounded rim. A cap over the line has one, such
    /// as a dome
    pub fn outward(&self) -> Option<Direction> {
        if self.is_ring || self.mean.len() <= 1e-6 * self.area {
            None
        } else {
            Direction::new(self.mean).ok()
        }
    }
}

/// What it is and where, since numbers of triangles tell nobody anything
impl fmt::Display for Face {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let round = |f: &mut fmt::Formatter<'_>, kind: &str, radius: f64, hollow: bool| {
            let side = if hollow { "hollow " } else { "" };
            write!(f, "{side}{kind} face with a radius of {} mm", Short(radius))
        };
        match self.surface {
            Surface::Flat { outward, .. } => {
                write!(
                    f,
                    "flat face looking along {}",
                    ShortPlace(outward.vector())
                )
            }
            Surface::Cylinder { radius, hollow, .. } => round(f, "cylinder", radius, hollow),
            Surface::Sphere { radius, hollow, .. } => round(f, "ball", radius, hollow),
            Surface::Torus {
                tube_radius,
                hollow,
                ..
            } => round(f, "ring", tube_radius, hollow),
            Surface::Cone {
                degrees, hollow, ..
            } => {
                let side = if hollow { "hollow " } else { "" };
                let half = Short(degrees);
                write!(f, "{side}cone face with a half angle of {half} degrees")
            }
            Surface::Turned { .. } => f.write_str("turned face"),
            Surface::Free | Surface::Unknown { .. } => f.write_str("curved face"),
        }?;
        let (area, center) = (Short(self.area), ShortPlace(self.center));
        write!(f, ", {area} mm2 around {center}")
    }
}

impl Solid {
    /// Groups the triangles into faces
    pub(super) fn group_faces(&self) -> Result<FaceGroups, Limit> {
        let mut all = self.recorded_groups();
        if all.iter().map(|g| g.triangles.len()).sum::<usize>() < self.triangle_count() {
            all.extend(self.shown_groups()?);
            all.sort_by_key(|g| g.triangles[0]);
        }
        let all: Table<FaceId, FaceGroup> = all.into();
        // no triangle keeps this number, as each is in one group
        let mut face_of = Table::filled(self.triangle_count(), FaceId::new(0));
        for (id, g) in all.numbered() {
            for &t in &g.triangles {
                face_of[t] = id;
            }
        }
        Ok(FaceGroups { all, face_of })
    }

    /// The faces whose surface is known. Pieces that touch are one face when they have one number
    /// or are flush
    fn recorded_groups(&self) -> Vec<FaceGroup> {
        let faces = self.faces();
        let mut groups = Vec::new();
        let mut seen: Table<Triangle, bool> =
            self.triangles().map(|t| self.is_unknown(t)).collect();
        for seed in self.triangles() {
            if seen[seed] {
                continue;
            }
            seen[seed] = true;
            let number = faces.of[seed];
            let surface = faces.surface(number);
            let mut triangles = vec![seed];
            let mut next = 0;
            while let Some(&t) = triangles.get(next) {
                next += 1;
                for other in t.sides().map(|h| self.pair()[h].triangle()) {
                    let theirs = faces.of[other];
                    let is_joined = !seen[other]
                        && (theirs == number || surface.is_flush_with(faces.surface(theirs)));
                    if is_joined {
                        seen[other] = true;
                        triangles.push(other);
                    }
                }
            }
            triangles.sort_unstable();
            groups.push(FaceGroup {
                triangles,
                surface,
                is_exact: true,
            });
        }
        groups
    }

    /// The faces that only their triangles describe. A cut can part a surface into several
    fn shown_groups(&self) -> Result<Vec<FaceGroup>, Limit> {
        let shown = self.surfaces_shown(self.rounding())?;
        let groups = shown.into_iter().flat_map(|f| {
            let surface = match f.surface {
                Surface::Unknown { .. } => Surface::Free,
                known => known,
            };
            let pieces = self.pieces_of(&f.triangles).into_iter();
            pieces.map(move |triangles| FaceGroup {
                triangles,
                surface,
                is_exact: false,
            })
        });
        Ok(groups.collect())
    }

    /// The face that some triangles make up
    pub(super) fn measure_face(
        &self,
        of: Grouping,
        id: FaceId,
        group: &FaceGroup,
        on: &Table<Side, bool>,
    ) -> Face {
        let triangles = group.triangles.clone();
        let first = self.triangle(triangles[0])[0];
        let mut number = self.faces().of[triangles[0]];
        let mut bounds = Bounds::NONE;
        let (mut area, mut sum, mut mean) = (0.0, ORIGIN, ORIGIN);
        for &t in &triangles {
            let [a, b, c] = self.triangle(t);
            bounds = bounds.with(a).with(b).with(c);
            let n = self.normal(t);
            let own = n.len() / 2.0;
            area += own;
            mean = mean + n * 0.5;
            let middle = (a + b + c) * (1.0 / 3.0);
            sum = sum + (middle - first) * own;
            number = number.min(self.faces().of[t]);
        }
        let center = if area > 0.0 {
            first + sum * (1.0 / area)
        } else {
            first
        };
        let smooth = group
            .is_exact
            .then(|| self.faces().smooth_patch(number).cloned())
            .flatten();
        let mut face = Face {
            of,
            id,
            triangles,
            number,
            surface: group.surface,
            smooth,
            is_exact: group.is_exact,
            area,
            center,
            mean,
            is_ring: false,
            bounds,
        };
        face.is_ring = face.goes_around(self, on);
        face
    }
}
