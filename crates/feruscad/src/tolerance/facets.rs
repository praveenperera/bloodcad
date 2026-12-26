//! How far the facets of a solid lie from the shape that they stand for

use std::collections::HashMap;

use feruscad_kernel::trig::{cos, tan};
use feruscad_kernel::{
    self as kernel, FaceNumber, Id, SPECK, Side, Solid, Surface, V3, closest_on_triangle, v3,
};

use super::solids::beside;

/// Below this sine the band intersection is too close to parallel to resolve
const LEAST_SINE: f64 = 1e-6;

/// A triangle that is lower than this, in mm, has no direction that rounding leaves alone
const SLIVER: f64 = 100.0 * SPECK;

/// How far a face may lie from the shape that it stands for
#[derive(Clone, Copy, Debug)]
struct FaceError {
    /// How far the shape may lie from its facets, which is infinite where nobody knows
    chord: f64,
    /// The same at right angles to the facets. Only the chord of a cone is longer, which runs straight
    /// out from its axis
    across: f64,
    /// How far its points are off, from a grid or the digits of a file
    points: f64,
    /// The way in which its facets are exact, which a cylinder and a cone have along their axis
    exact_along: Option<V3>,
}

impl FaceError {
    fn all(self) -> f64 {
        self.chord + self.points
    }
}

/// An edge between two faces that cross, of which at least one is off
///
/// The bands must enclose the surfaces throughout the intersection, with a resolved crossing
/// angle. A post-cut chord error on its own does not establish either condition.
#[derive(Clone, Copy, Debug)]
struct Crossing {
    ends: [V3; 2],
    /// The normals of the two bands
    normals: [V3; 2],
    errors: [f64; 2],
}

impl Crossing {
    /// How far the edge can move along a direction
    fn off_along(&self, way: V3) -> f64 {
        let [a, b] = self.normals;
        let cosine = a.dot(b);
        let (along_a, along_b) = (way.dot(a), way.dot(b));
        let cross = a.cross(b);
        let square = cross.dot(cross);
        let part = |own: f64, other: f64, error: f64| {
            if error == 0.0 {
                0.0
            } else {
                (own - cosine * other).abs() / square * error
            }
        };
        part(along_a, along_b, self.errors[0]) + part(along_b, along_a, self.errors[1])
    }

    /// How far it can move in any direction
    fn off(normals: [V3; 2], [a, b]: [f64; 2]) -> f64 {
        let cosine = normals[0].dot(normals[1]).abs().min(1.0);
        let cross = normals[0].cross(normals[1]);
        let square = cross.dot(cross);
        ((a * a + b * b + 2.0 * a * b * cosine) / square).sqrt()
    }
}

/// The faces of a solid with their errors
#[derive(Debug)]
pub(super) struct Facets {
    faces: HashMap<usize, FaceError>,
    crossings: Vec<Crossing>,
    /// How far each corner of the solid may lie from where the shape has it
    off: Vec<f64>,
    /// Whether some triangles count as the shape itself, because nobody recorded what they follow
    is_mesh: bool,
    /// Whether an edge lacks a finite crossing bound
    has_unknown_edge: bool,
}

impl Facets {
    pub(super) fn of(solid: &Solid) -> Self {
        let mut faces: HashMap<usize, FaceError> = HashMap::new();
        let mut is_mesh = false;
        for (corners, &face) in solid.places().zip(solid.face_numbers()) {
            let surface = solid.surface(face);
            let promised = solid.chord_bound(face);
            let chord = match surface {
                None | Some(kernel::Surface::Unknown { .. }) => {
                    is_mesh |= promised.is_none();
                    promised.unwrap_or(0.0)
                }
                Some(known) => chord_error(known, corners)
                    .or(promised)
                    .unwrap_or(f64::INFINITY),
            };
            let across = match surface {
                Some(kernel::Surface::Cone { degrees, .. }) => chord * cos(degrees.to_radians()),
                _ => chord,
            };
            let digits = match surface {
                Some(kernel::Surface::Unknown { within, .. }) => within,
                _ => 0.0,
            };
            let exact_along = match surface {
                Some(
                    kernel::Surface::Cylinder { axis, .. } | kernel::Surface::Cone { axis, .. },
                ) => Some(axis.direction.vector()),
                _ => None,
            };
            faces
                .entry(face.index())
                .and_modify(|own| {
                    own.chord = own.chord.max(chord);
                    own.across = own.across.max(across);
                })
                .or_insert_with(|| FaceError {
                    chord,
                    across,
                    points: solid.grid_error(face) + digits,
                    exact_along,
                });
        }
        let mut found = Self {
            faces,
            crossings: Vec::new(),
            off: vec![0.0; solid.points().len()],
            is_mesh,
            has_unknown_edge: false,
        };
        found.find_edges(solid);
        found
    }

    /// Looks at the edges between two faces, and at how far their ends are off
    fn find_edges(&mut self, solid: &Solid) {
        let numbers = solid.face_numbers();
        let sides = solid.triangles().flat_map(|t| t.sides());
        for side in sides {
            let other = solid.pair()[side];
            let faces = [side, other].map(|h| numbers[h.triangle()]);
            let ids = [side, side.after()].map(|h| solid.corners()[h]);
            let ends = ids.map(|v| solid.points()[v]);
            let own = self.at(faces[0]);
            for (id, p) in ids.into_iter().zip(ends) {
                let off = corner_error(solid.surface(faces[0]), own, p) + own.points;
                let row = &mut self.off[id.row()];
                *row = row.max(off);
            }
            // each edge comes up from both sides
            if faces[0] == faces[1] || other < side {
                continue;
            }
            let surfaces = faces.map(|f| solid.surface(f));
            let curved = surfaces.map(|surface| {
                !matches!(
                    surface,
                    None | Some(Surface::Flat { .. } | Surface::Unknown { .. })
                )
            });
            // A seam on one exact surface adds no intersection to bound.
            if curved == [true, true]
                && surfaces[0] == surfaces[1]
                && !matches!(surfaces[0], Some(Surface::Free))
            {
                continue;
            }
            let errors = faces.map(|f| self.at(f)).map(|own| own.across + own.points);
            if curved == [false, false] && errors == [0.0, 0.0] {
                continue;
            }

            let sides = [side, other];
            let crossing = match (surfaces, curved) {
                (
                    [
                        Some(Surface::Cylinder { axis, radius, .. }),
                        Some(Surface::Flat { through, outward }),
                    ],
                    _,
                )
                | (
                    [
                        Some(Surface::Flat { through, outward }),
                        Some(Surface::Cylinder { axis, radius, .. }),
                    ],
                    _,
                ) => {
                    let row = usize::from(curved[1]);
                    cylinder_crossing(
                        ends,
                        solid.triangle(sides[row].triangle()),
                        axis,
                        radius,
                        (through, outward.vector()),
                        faces.map(|f| self.at(f).points)[row],
                        errors[1 - row],
                    )
                }
                (_, [false, false]) => {
                    let middle = (ends[0] + ends[1]) * 0.5;
                    match sides.map(|h| outward(solid, h, middle)) {
                        [Some(a), Some(b)] if a.cross(b).len() > LEAST_SINE => Some(Crossing {
                            ends,
                            normals: [a, b],
                            errors,
                        }),
                        _ => None,
                    }
                }
                _ => None,
            };
            let Some(crossing) = crossing else {
                self.has_unknown_edge = true;
                for id in ids {
                    self.off[id.row()] = f64::INFINITY;
                }
                continue;
            };
            let off = Crossing::off(crossing.normals, crossing.errors);
            for id in ids {
                let row = &mut self.off[id.row()];
                *row = row.max(off);
            }
            self.crossings.push(crossing);
        }
    }

    fn at(&self, face: FaceNumber) -> FaceError {
        self.faces[&face.index()]
    }

    /// The most that any place of the shape is off, in any direction. It is infinite where the curve
    /// behind some facets is not known
    pub(super) fn most(&self) -> f64 {
        if self.has_unknown_edge {
            return f64::INFINITY;
        }
        let faces = self.faces.values().map(|own| own.all());
        let edges = self.crossings.iter();
        let edges = edges.map(|own| Crossing::off(own.normals, own.errors));
        faces.chain(edges).fold(0.0, f64::max)
    }

    /// The farthest that the shape can reach along a direction
    pub(super) fn most_along(&self, solid: &Solid, way: V3) -> f64 {
        if self.has_unknown_edge {
            return f64::INFINITY;
        }
        let faces = solid
            .places()
            .zip(solid.face_numbers())
            .map(|(corners, &face)| {
                let error = self.at(face);
                let chord = match error.exact_along {
                    Some(along) => error.chord * beside(way, along).len(),
                    None => error.chord,
                };
                let reach = corners.map(|p| p.dot(way)).into_iter();
                reach.fold(f64::NEG_INFINITY, f64::max) + error.points + chord
            });
        let edges = self.crossings.iter().map(|own| {
            let [a, b] = own.ends.map(|p| p.dot(way));
            a.max(b) + own.off_along(way)
        });
        faces.chain(edges).fold(f64::NEG_INFINITY, f64::max)
    }

    /// How far each corner of the solid may lie from where the shape has it
    pub(super) fn off(&self) -> &[f64] {
        &self.off
    }

    /// Whether some triangles count as the shape itself, because nobody recorded what they follow
    pub(super) fn is_mesh(&self) -> bool {
        self.is_mesh
    }
}

/// A cylinder facet lies in an axial plane at radial depth h. Its full uncut chord has
/// sagitta R - h, even when only a tiny part of the triangle survives a Boolean.
///
/// On the full uncut arc above that chord, h <= n·r <= R. Its end normals differ
/// from n by at most sqrt(2(R - h)/R). Also include the entire possible
/// displacement when testing for tangency, since the edge can move outside the clipped facet.
/// Lifting from the inscribed chord until n·r reaches R must encounter the cylinder by then.
/// A strictly positive derivative certifies the branch over the full chord and lift neighborhood.
fn cylinder_crossing(
    ends: [V3; 2],
    [a, b, c]: [V3; 3],
    axis: kernel::Axis,
    radius: f64,
    (through, plane): (V3, V3),
    curved_points: f64,
    flat_points: f64,
) -> Option<Crossing> {
    let along = axis.direction.vector();
    let radial = |p: V3| beside(p - axis.through, along);
    let [a, b, c] = [a, b, c].map(radial);
    let edge = [b - a, c - b, a - c]
        .into_iter()
        .max_by(|a, b| a.dot(*a).total_cmp(&b.dot(*b)))?;
    if edge.len() <= radius * 1e-12 {
        return None;
    }
    let normal = along.cross(edge).unit();
    let normal = if normal.dot(a) < 0.0 { -normal } else { normal };
    let pad = radius * 1e-12;
    let chord = [a, b, c].map(|p| (radius - p.dot(normal)).abs());
    let chord = chord.into_iter().fold(0.0, f64::max) + pad;
    let plane_error = ends.map(|p| (p - through).dot(plane).abs());
    let flat = flat_points + plane_error[0].max(plane_error[1]);
    let normals = [normal, plane];
    let errors = [chord + curved_points, flat];
    let tangent = beside(normal, plane);
    let sine = tangent.len();
    if sine <= LEAST_SINE || errors.iter().any(|e| !e.is_finite()) {
        return None;
    }

    let reach = Crossing::off(normals, errors);
    let full_chord = (2.0 * radius * chord).sqrt();
    let ends_from_normal = ends.map(|p| (radial(p) - normal * radius).len());
    let zone = full_chord.max(ends_from_normal[0].max(ends_from_normal[1])) + reach;
    // In the flat plane, the derivative of |r|²/2 along the unit lift direction u is
    // r·u. At R*n it equals R*sin(theta); within the zone it can drop by at most
    // zone*|u_radial|. If that includes zero, the near branch is no longer certified.
    let radial_share = beside(tangent * (1.0 / sine), along).len();
    if radius * sine <= zone * radial_share + pad {
        return None;
    }
    Some(Crossing {
        ends,
        normals,
        errors,
    })
}

/// How far a corner lies from the surface of its face, or may lie where that has no formula
fn corner_error(surface: Option<kernel::Surface>, error: FaceError, p: V3) -> f64 {
    match surface.and_then(|own| own.round_gap(p)) {
        Some(gap) if gap.off.is_finite() => gap.off.abs(),
        _ => error.across,
    }
}

/// The direction out of the material beside a place on a side. A sliver has none of its own and takes
/// that of its surface, if there is a formula for it
fn outward(solid: &Solid, side: Side, at: V3) -> Option<V3> {
    let t = side.triangle();
    let normal = solid.normal(t);
    let [a, b, c] = solid.triangle(t);
    let long = (a - b).len().max((b - c).len()).max((c - a).len());
    outward_at(solid.surface(solid.face_numbers()[t]), normal, long, at)
}

fn outward_at(surface: Option<Surface>, normal: V3, long: f64, at: V3) -> Option<V3> {
    if normal.len() > SLIVER * long {
        return Some(normal.unit());
    }
    let surface = surface?;
    let hollow = match surface {
        Surface::Flat { outward, .. } => return Some(outward.vector()),
        Surface::Cylinder { hollow, .. }
        | Surface::Cone { hollow, .. }
        | Surface::Sphere { hollow, .. }
        | Surface::Torus { hollow, .. } => hollow,
        Surface::Free | Surface::Turned { .. } | Surface::Unknown { .. } => return None,
    };
    let way = surface.round_gap(at)?.way;
    (way.len() > 0.5).then(|| if hollow { -way.unit() } else { way.unit() })
}

/// The farthest that a facet lies from the surface that it follows, or none for a surface that only
/// the step that made it knows
///
/// Each is a bound over the whole facet that needs no other one, so it holds however little of a face
/// is left and however coarse it is
fn chord_error(surface: kernel::Surface, corners: [V3; 3]) -> Option<f64> {
    Some(match surface {
        kernel::Surface::Flat { .. } => 0.0,
        kernel::Surface::Cylinder { axis, radius, .. } => {
            let way = axis.direction.vector();
            let seen = corners.map(|p| beside(p - axis.through, way));
            off_circle(seen, radius)
        }
        kernel::Surface::Cone { axis, degrees, .. } => cone_error(axis, degrees, corners),
        kernel::Surface::Sphere { center, radius, .. } => {
            let nearest = closest_on_triangle(center, corners).distance_to(center);
            let farthest = corners.map(|p| p.distance_to(center));
            let farthest = farthest.into_iter().fold(0.0, f64::max);
            (radius - nearest).abs().max((farthest - radius).abs())
        }
        kernel::Surface::Torus {
            axis,
            ring_radius,
            tube_radius,
            ..
        } => torus_error(axis, ring_radius, tube_radius, corners),
        // the kernel tells of these, and of any kind that it gets later
        _ => return None,
    })
}

/// The farthest that a triangle lies from a circle around the origin, all in one plane
fn off_circle(corners: [V3; 3], radius: f64) -> f64 {
    let [a, b, c] = corners;
    let sides = [(a, b), (b, c), (c, a)];
    let normal = (b - a).cross(c - a);
    let nearest = if sides.iter().all(|(p, q)| p.cross(*q).dot(normal) > 0.0) {
        // the origin lies inside
        0.0
    } else {
        let each = sides.map(|(p, q)| to_segment(p, q));
        each.into_iter().fold(f64::INFINITY, f64::min)
    };
    let farthest = corners.map(V3::len).into_iter().fold(0.0, f64::max);
    (radius - nearest).abs().max((farthest - radius).abs())
}

/// Directions at right angles to an axis that a facet may look to
fn ways_out(aside: [V3; 3], corners: [V3; 3], way: V3) -> impl Iterator<Item = V3> {
    let [a, b, c] = corners;
    let normal = beside((b - a).cross(c - a), way);
    let middle = aside[0] + aside[1] + aside[2];
    let each = [normal, -normal, middle].into_iter();
    each.filter(|v| v.len() > 0.0).map(V3::unit)
}

/// The farthest that a facet lies from a cone, straight out from the axis
///
/// Where a point is `out` from the axis and `along` from the tip, the cone is off by
/// `out - along * tan`. That is convex, so no point of the facet has more of it than a corner. A step
/// in one direction is never longer than the whole way out, so with that instead of `out`, which is
/// linear, no point has less than a corner does either
fn cone_error(axis: kernel::Axis, degrees: f64, corners: [V3; 3]) -> f64 {
    let way = axis.direction.vector();
    let slope = tan(degrees.to_radians());
    let aside = corners.map(|p| beside(p - axis.through, way));
    let wanted = corners.map(|p| (p - axis.through).dot(way) * slope);
    let least = |out: [f64; 3]| {
        let each = out.into_iter().zip(wanted);
        each.map(|(out, wanted)| out - wanted)
            .fold(f64::INFINITY, f64::min)
    };
    let most = aside.into_iter().zip(wanted);
    let most = most.map(|(p, wanted)| p.len() - wanted);
    let most = most.fold(f64::NEG_INFINITY, f64::max);
    // each direction gives a bound, and the best one counts
    let low = ways_out(aside, corners, way)
        .map(|to| least(aside.map(|p| p.dot(to))))
        .fold(f64::NEG_INFINITY, f64::max);
    low.abs().max(most.abs())
}

/// The farthest that a facet lies from a ring, within the planes through the axis
///
/// The facet as seen around the axis lies no farther in than `sunk` from the flat triangle that its
/// corners make in such a plane, by the same bound as for a cone
fn torus_error(axis: kernel::Axis, ring_radius: f64, tube_radius: f64, corners: [V3; 3]) -> f64 {
    let way = axis.direction.vector();
    let aside = corners.map(|p| beside(p - axis.through, way));
    let sunk = ways_out(aside, corners, way)
        .map(|to| {
            let each = aside.into_iter().map(|p| p.len() - p.dot(to));
            each.fold(0.0, f64::max)
        })
        .fold(f64::INFINITY, f64::min);
    let seen = [0, 1, 2].map(|i| {
        let along = (corners[i] - axis.through).dot(way);
        v3(aside[i].len() - ring_radius, along, 0.0)
    });
    sunk + off_circle(seen, tube_radius)
}

/// The distance from the origin to a segment, which may be a point
fn to_segment(a: V3, b: V3) -> f64 {
    let along = b - a;
    let long = along.dot(along);
    if long == 0.0 {
        return a.len();
    }
    let share = (-a.dot(along) / long).clamp(0.0, 1.0);
    (a + along * share).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use feruscad_kernel::{Axis, Direction, ORIGIN, Surface};

    #[test]
    fn spline_fits_keep_the_facet_bounds_of_gear_teeth() {
        use feruscad_kernel::{
            ExternalGearOptions, GearHand, GearSpec, InternalGearOptions, Teeth, external_gear,
            internal_gear,
        };

        let spur = GearSpec::new(12, 1.5);
        let helical = GearSpec {
            lean: Teeth::Helical {
                degrees: 20.0,
                hand: GearHand::Right,
            },
            ..spur
        };
        for gear in [
            external_gear(spur, 6.0, ExternalGearOptions::default()),
            internal_gear(GearSpec::new(24, 1.5), 6.0, InternalGearOptions::default()),
            external_gear(helical, 8.0, ExternalGearOptions::default()),
        ] {
            let solid = gear.unwrap().solid;
            let facets = Facets::of(&solid);
            let mut tagged = 0;
            for &face in solid.face_numbers() {
                if solid.smooth_patch(face).is_some() {
                    let chord = facets.faces[&face.index()].chord;
                    assert!(chord.is_finite() && chord > 0.0, "{face:?}: {chord}");
                    assert_eq!(solid.chord_bound(face), Some(chord));
                    tagged += 1;
                }
            }
            assert!(tagged > 0, "no tooth flank has a spline");
        }
    }

    #[test]
    fn a_sliver_uses_the_surface_orientation_even_if_its_normal_is_reversed() {
        let x = Direction::X.vector();
        let axis = Axis {
            direction: Direction::Z,
            through: ORIGIN,
        };
        let flat = Surface::Flat {
            through: x,
            outward: Direction::X,
        };
        let wall = |hollow| Surface::Cylinder {
            axis,
            radius: 1.0,
            hollow,
        };
        for (surface, outward) in [(flat, x), (wall(false), x), (wall(true), -x)] {
            assert_eq!(
                outward_at(Some(surface), -outward * (SLIVER / 2.0), 1.0, x),
                Some(outward)
            );
        }
        assert_eq!(outward_at(Some(Surface::Free), x * SLIVER, 1.0, x), None);
    }

    #[test]
    fn the_support_of_a_grazing_cylinder_cut_covers_the_true_edge() {
        let cylinder = kernel::cylinder(10.0, 10.0, kernel::RoundOptions::default()).unwrap();
        let cut = kernel::Plane::facing(v3(9.995, 0.0, 0.0), Direction::X).unwrap();
        let cap = cylinder.halved(cut).unwrap().front.unwrap();
        let f = Facets::of(&cap);
        let true_edge = ((10.0_f64 - 9.995) * (10.0 + 9.995)).sqrt();
        let most = f.most_along(&cap, Direction::Y.vector());
        assert!(most >= true_edge, "{most} < {true_edge}");
    }

    /// The farthest of many places on a triangle from a surface, by a distance of each
    fn farthest([a, b, c]: [V3; 3], off: impl Fn(V3) -> f64) -> f64 {
        let steps = 60;
        let mut most: f64 = 0.0;
        for i in 0..=steps {
            for j in 0..=steps - i {
                let [u, v] = [i, j].map(|x| f64::from(x) / f64::from(steps));
                most = most.max(off(a + (b - a) * u + (c - a) * v).abs());
            }
        }
        most
    }

    /// A bound that is below one of the places is no proof, and one far above all of them no help
    #[test]
    fn no_place_of_a_facet_is_farther_off_than_its_bound() {
        let axis = Axis {
            through: v3(1.0, 2.0, 3.0),
            direction: Direction::Z,
        };
        let on = |out: f64, turn: f64, along: f64| {
            let (sin, cos) = kernel::trig::sin_cos_degrees(turn);
            axis.through + v3(out * cos, out * sin, along)
        };
        let cone = |degrees: f64| Surface::Cone {
            axis,
            degrees,
            hollow: false,
        };
        let ring = Surface::Torus {
            axis,
            ring_radius: 20.0,
            tube_radius: 5.0,
            hollow: false,
        };
        let ball = Surface::Sphere {
            center: axis.through,
            radius: 10.0,
            hollow: false,
        };
        let tube = Surface::Cylinder {
            axis,
            radius: 10.0,
            hollow: true,
        };
        let slope = tan(30.0_f64.to_radians());
        for turn in [0.5, 8.0, 45.0, 80.0] {
            for shift in [0.0, 17.0, 200.0] {
                let at = |out: f64, share: f64, along: f64| on(out, shift + share * turn, along);
                // corners on the surface, and those of a facet that was cut
                let cases = [
                    (
                        cone(30.0),
                        [
                            at(10.0 * slope, 0.0, 10.0),
                            at(10.0 * slope, 1.0, 10.0),
                            at(4.0 * slope, 0.0, 4.0),
                        ],
                    ),
                    (
                        cone(30.0),
                        [
                            axis.through,
                            at(9.0 * slope, 0.0, 9.0),
                            at(9.0 * slope, 1.0, 9.0),
                        ],
                    ),
                    (
                        cone(30.0),
                        [at(5.0, 0.3, 9.0), at(5.0, 0.6, 9.0), at(5.2, 0.4, 9.5)],
                    ),
                    (
                        ring,
                        [at(25.0, 0.0, 0.0), at(25.0, 1.0, 0.0), at(20.0, 0.0, 5.0)],
                    ),
                    (
                        ring,
                        [at(15.0, 0.0, 0.0), at(15.0, 1.0, 0.0), at(20.0, 1.0, -5.0)],
                    ),
                    (
                        ring,
                        [at(24.0, 0.2, 1.0), at(24.0, 0.7, 1.0), at(23.0, 0.5, 2.0)],
                    ),
                    (
                        ball,
                        [at(10.0, 0.0, 0.0), at(10.0, 1.0, 0.0), at(8.0, 0.0, 6.0)],
                    ),
                    (
                        tube,
                        [at(10.0, 0.0, 0.0), at(10.0, 1.0, 0.0), at(10.0, 0.0, 7.0)],
                    ),
                ];
                for (surface, corners) in cases {
                    let bound = chord_error(surface, corners).expect("it has a formula");
                    let radial = |p: V3| {
                        let out = beside(p - axis.through, axis.direction.vector()).len();
                        out - (p.z - axis.through.z) * slope
                    };
                    let found = farthest(corners, |p| match surface {
                        Surface::Cone { .. } => radial(p),
                        _ => surface.round_gap(p).expect("it has a formula").off,
                    });
                    let told = format!("{surface:?} {turn} {shift}: {found} {bound}");
                    assert!(found <= bound + 1e-9, "{told}");
                    assert!(bound <= 2.5 * found + 1e-3, "{told}");
                }
            }
        }
    }

    #[test]
    fn a_shallow_bevel_within_the_tangent_cone_is_unbounded() {
        let options = kernel::RoundOptions {
            tolerance: kernel::Tolerance::new(10.0, 45.0).unwrap(),
            ..kernel::RoundOptions::default()
        };
        let axis = Axis {
            through: ORIGIN,
            direction: Direction::Z,
        };
        let round = kernel::cylinder(10.0, 10.0, options)
            .unwrap()
            .moved(kernel::Affine::turn(22.5, axis))
            .unwrap();
        let outward = Direction::new(v3(1.0, 0.0, 0.1)).unwrap();
        let cut = kernel::Plane::facing(v3(9.0, 0.0, 5.0), outward).unwrap();
        let beveled = round.halved(cut).unwrap().back.unwrap();
        let facets = Facets::of(&beveled);
        assert_eq!(facets.most(), f64::INFINITY);
    }

    /// Two walls that cross at a right angle move their edge by what each is off. A slant moves it
    /// farther
    #[test]
    fn an_edge_moves_as_far_as_the_bands_around_its_faces_have_in_common() {
        let (x, z) = (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0));
        let of = |b: V3, errors: [f64; 2]| Crossing {
            ends: [ORIGIN, ORIGIN],
            normals: [x, b],
            errors,
        };
        let square = of(z, [0.1, 0.0]);
        assert!((square.off_along(x) - 0.1).abs() < 1e-12);
        assert_eq!(square.off_along(z), 0.0);
        assert!((Crossing::off(square.normals, square.errors) - 0.1).abs() < 1e-12);
        // a cut at 45 degrees goes up by as much as it goes out
        let slanted = of((z - x).unit(), [0.1, 0.0]);
        assert!((slanted.off_along(z) - 0.1).abs() < 1e-12);
        assert!((slanted.off_along(x) - 0.1).abs() < 1e-12);
        let far = Crossing::off(slanted.normals, slanted.errors);
        assert!((far - 0.1 * 2.0_f64.sqrt()).abs() < 1e-12);
    }
}
