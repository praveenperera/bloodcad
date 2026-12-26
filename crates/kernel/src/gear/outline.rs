//! The outline of a gear, and the solid that its teeth wind to

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

use super::foot::{Foot, Seen, polar};
use super::wall::with_wall;
use super::{GearGeometry, GearKind};
use crate::affine::Affine;
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::faces::{FaceNumber, SmoothPatch, SurfaceAccuracy};
use crate::ids::{Table, Triangle};
use crate::path::{Loop, Path};
use crate::plane::{Axis, Direction};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::surface::Surface;
use crate::sweep::{Lofted, Section, SectionEdges, extrude_tracked, loft_tracked};
use crate::tolerance::{MOST_POINTS, SPECK, Tolerance};
use crate::trig::{atan, atan2, cos, hypot, sin, tan};
use crate::trimmed::SurfaceSpline;
use crate::trimmed::fit::{
    extruded_spline, fit_curve, helical_error, helical_surface, spline_outward,
};
use crate::vector::{V2, V3, v3};

/// Endpoint match tolerance when validating defining mathematical curves against loop segments
const ENDPOINT_MATCH: f64 = 1e-4;

/// A smooth band around one tooth of a gear outline, carrying defining mathematical curve samples
#[derive(Clone)]
enum ToothBand {
    /// Contiguous segments forming one smooth involute flank or rack-cut root fillet
    Flank {
        start: usize,
        end: usize,
        /// Exact defining points along the curve from `curves[start].from` to `curves[end-1].to`
        exact_points: Vec<V2>,
        /// Independent exact midpoint samples used to bound spline fit accuracy
        check_points: Vec<V2>,
    },
    /// Internal ring root corner arc (exact circular arc of `radius` around `center`)
    CornerArc {
        start: usize,
        end: usize,
        center: V2,
        radius: f64,
        exact_points: Vec<V2>,
        check_points: Vec<V2>,
    },
    /// A circular tip or root arc centered at the origin with `radius`
    Arc { curve: usize, radius: f64 },
}

/// The three pieces that can make up one flank of a tooth from inner to outer radius
struct FlankPieces {
    /// Root fillet (external `Foot::Cut`) or single radial line below base (internal)
    foot: Vec<Seen>,
    /// Involute curve facets
    involute: Vec<Seen>,
    /// Ring root corner rounding facets (internal `Foot::Rounded`)
    corner: Vec<Seen>,
}

impl FlankPieces {
    fn all(&self) -> impl Iterator<Item = &Seen> {
        self.foot.iter().chain(&self.involute).chain(&self.corner)
    }

    fn total_len(&self) -> usize {
        self.foot.len() + self.involute.len() + self.corner.len()
    }
}

/// Exact mathematical curve samples for one tooth half (in tooth-centered polar coordinates)
struct ExactFlankCurves {
    /// Exact `Foot::Cut` trochoid points from inner root circle to involute start (empty if not cut)
    foot_exact: Vec<Seen>,
    foot_check: Vec<Seen>,
    /// Exact mathematical involute points from `flank_start` to `flank_end`
    inv_exact: Vec<Seen>,
    inv_check: Vec<Seen>,
    /// Exact internal `Foot::Rounded` circular corner arc (radius, center angle, samples)
    corner: Option<(f64, f64, Vec<Seen>, Vec<Seen>)>,
}

impl GearGeometry {
    /// The outline of an external gear, or of the hole in a ring, around the origin with a tooth on
    /// x
    ///
    /// The facets of flanks and roots stay within the tolerance, on the side that leaves more room
    /// between gears that mesh. An external gear has the root that a rack with a round tip leaves,
    /// and a ring has round corners
    pub fn outline(&self, tolerance: Tolerance) -> Result<Loop, ShapeError> {
        Ok(self.outline_bands(tolerance)?.0)
    }

    /// Exact point on the mathematical involute at roll parameter `t = tan(alpha)`
    fn exact_involute(&self, t: f64) -> Seen {
        Seen::at(self.base * hypot(1.0, t), self.half_angle(atan(t)))
    }

    /// Exact mathematical curve samples for the curved pieces of one tooth flank
    fn exact_flank_curves(&self, pieces: &FlankPieces) -> ExactFlankCurves {
        // external rack-cut root trochoid from `cutter.mark(around)`
        let (foot_exact, foot_check) = match self.foot {
            Foot::Cut(cutter) if !pieces.foot.is_empty() => {
                let n = (pieces.foot.len() * 2).max(16);
                let mut exact = Vec::with_capacity(n + 1);
                let mut check = Vec::with_capacity(n);
                for k in 0..=n {
                    let a = cutter.first + (cutter.last - cutter.first) * k as f64 / n as f64;
                    exact.push(cutter.seen(cutter.mark(a).at));
                    if k < n {
                        let am = cutter.first
                            + (cutter.last - cutter.first) * (k as f64 + 0.5) / n as f64;
                        check.push(cutter.seen(cutter.mark(am).at));
                    }
                }
                (exact, check)
            }
            _ => (Vec::new(), Vec::new()),
        };

        // mathematical involute for both external and internal gears
        let (inv_exact, inv_check) = if !pieces.involute.is_empty() {
            let (from, to) = (tan(self.flank_start), tan(self.flank_end));
            let n = (pieces.involute.len() * 2).max(16);
            let mut exact = Vec::with_capacity(n + 1);
            let mut check = Vec::with_capacity(n);
            for k in 0..=n {
                let t = from + (to - from) * k as f64 / n as f64;
                exact.push(self.exact_involute(t));
                if k < n {
                    let tm = from + (to - from) * (k as f64 + 0.5) / n as f64;
                    check.push(self.exact_involute(tm));
                }
            }
            (exact, check)
        } else {
            (Vec::new(), Vec::new())
        };

        // exact circular arc for internal ring root corners
        let corner = match self.foot {
            Foot::Rounded { radius, angle } if radius > SPECK && !pieces.corner.is_empty() => {
                let center = polar(self.root - radius, angle);
                let end = polar(
                    self.base / cos(self.flank_end),
                    self.half_angle(self.flank_end),
                ) - center;
                let from = atan2(end.y, end.x);
                let n = (pieces.corner.len() * 2).max(12);
                let mut exact = Vec::with_capacity(n + 1);
                let mut check = Vec::with_capacity(n);
                for k in 0..=n {
                    let a = from + (angle - from) * k as f64 / n as f64;
                    let p = center + polar(radius, a);
                    exact.push(Seen::at(p.len(), atan2(p.y, p.x)));
                    if k < n {
                        let am = from + (angle - from) * (k as f64 + 0.5) / n as f64;
                        let pm = center + polar(radius, am);
                        check.push(Seen::at(pm.len(), atan2(pm.y, pm.x)));
                    }
                }
                Some((radius, angle, exact, check))
            }
            _ => None,
        };

        ExactFlankCurves {
            foot_exact,
            foot_check,
            inv_exact,
            inv_check,
            corner,
        }
    }

    /// The gear outline together with its defining smooth flank and circular-arc bands in curve
    /// order
    fn outline_bands(&self, tolerance: Tolerance) -> Result<(Loop, Vec<ToothBand>), ShapeError> {
        let (inner, outer) = (self.tip.min(self.root), self.tip.max(self.root));
        let (foot, head) = match self.foot {
            Foot::Cut(cutter) => (cutter.foot(), self.half_angle(self.flank_end)),
            Foot::Rounded { angle, .. } => (self.half_angle(self.flank_start), angle),
            Foot::Bare => (
                self.half_angle(self.flank_start),
                self.half_angle(self.flank_end),
            ),
        };
        let pieces = self.flank_pieces(tolerance)?;
        let flank: Vec<Seen> = pieces.all().copied().collect();
        if flank.len().saturating_mul(self.spec.teeth) > MOST_POINTS {
            return Err(TooFine.into());
        }
        let exact = self.exact_flank_curves(&pieces);
        let n_foot = pieces.foot.len();
        let n_inv = pieces.involute.len();
        let n_corner = pieces.corner.len();
        let mut bands = Vec::new();
        let mut idx = 0usize;

        let map_seen = |pts: &[Seen], middle: f64, sign: f64, rev: bool| -> Vec<V2> {
            let iter = pts.iter().map(|p| polar(p.radius, middle + sign * p.angle));
            if rev {
                iter.rev().collect()
            } else {
                iter.collect()
            }
        };

        let mut path = Path::start(polar(inner, -foot))?;
        for tooth in 0..self.spec.teeth {
            let middle = tooth as f64 * self.tooth_pitch();
            for p in &flank {
                path.line_to(polar(p.radius, middle - p.angle))?;
            }
            if n_foot > 0 {
                if !exact.foot_exact.is_empty() {
                    bands.push(ToothBand::Flank {
                        start: idx,
                        end: idx + n_foot,
                        exact_points: map_seen(&exact.foot_exact, middle, -1.0, false),
                        check_points: map_seen(&exact.foot_check, middle, -1.0, false),
                    });
                }
                idx += n_foot;
            }
            if n_inv > 0 {
                bands.push(ToothBand::Flank {
                    start: idx,
                    end: idx + n_inv,
                    exact_points: map_seen(&exact.inv_exact, middle, -1.0, false),
                    check_points: map_seen(&exact.inv_check, middle, -1.0, false),
                });
                idx += n_inv;
            }
            if n_corner > 0 {
                if let Some((radius, angle, ref c_exact, ref c_check)) = exact.corner {
                    bands.push(ToothBand::CornerArc {
                        start: idx,
                        end: idx + n_corner,
                        center: polar(self.root - radius, middle - angle),
                        radius,
                        exact_points: map_seen(c_exact, middle, -1.0, false),
                        check_points: map_seen(c_check, middle, -1.0, false),
                    });
                }
                idx += n_corner;
            }

            // round corners may leave nothing of the circle between them
            if head > 0.0 {
                path.arc_through(polar(outer, middle), polar(outer, middle + head))?;
                bands.push(ToothBand::Arc {
                    curve: idx,
                    radius: outer,
                });
                idx += 1;
            }
            for p in flank.iter().rev().skip(1) {
                path.line_to(polar(p.radius, middle + p.angle))?;
            }
            path.line_to(polar(inner, middle + foot))?;
            if n_corner > 0 {
                if let Some((radius, angle, ref c_exact, ref c_check)) = exact.corner {
                    bands.push(ToothBand::CornerArc {
                        start: idx,
                        end: idx + n_corner,
                        center: polar(self.root - radius, middle + angle),
                        radius,
                        exact_points: map_seen(c_exact, middle, 1.0, true),
                        check_points: map_seen(c_check, middle, 1.0, true),
                    });
                }
                idx += n_corner;
            }
            if n_inv > 0 {
                bands.push(ToothBand::Flank {
                    start: idx,
                    end: idx + n_inv,
                    exact_points: map_seen(&exact.inv_exact, middle, 1.0, true),
                    check_points: map_seen(&exact.inv_check, middle, 1.0, true),
                });
                idx += n_inv;
            }
            if n_foot > 0 {
                if !exact.foot_exact.is_empty() {
                    bands.push(ToothBand::Flank {
                        start: idx,
                        end: idx + n_foot,
                        exact_points: map_seen(&exact.foot_exact, middle, 1.0, true),
                        check_points: map_seen(&exact.foot_check, middle, 1.0, true),
                    });
                }
                idx += n_foot;
            }

            let next = middle + self.tooth_pitch();
            // a fully round cutter leaves nothing of the root circle
            if (self.tooth_pitch() - 2.0 * foot) * inner > SPECK {
                path.arc_through(
                    polar(inner, f64::midpoint(middle, next)),
                    polar(inner, next - foot),
                )?;
                bands.push(ToothBand::Arc {
                    curve: idx,
                    radius: inner,
                });
                idx += 1;
            }
        }
        let outline = path.close()?;
        if outline.curves().len() != idx {
            bands.clear();
        }
        Ok((outline, bands))
    }

    /// The corners of a flank from the inside out, without the first
    #[cfg(test)]
    pub(super) fn flank(&self, tolerance: Tolerance) -> Result<Vec<Seen>, ShapeError> {
        Ok(self.flank_pieces(tolerance)?.all().copied().collect())
    }

    /// The corners of a flank split into its smooth root, involute and ring-corner pieces
    fn flank_pieces(&self, tolerance: Tolerance) -> Result<FlankPieces, ShapeError> {
        let foot = match self.foot {
            Foot::Cut(cutter) => cutter.corners(tolerance)?,
            // below its base circle, a ring tooth goes straight to the center
            Foot::Rounded { .. } if self.base > self.tip => {
                vec![Seen::at(self.base, self.half_angle(0.0))]
            }
            Foot::Rounded { .. } | Foot::Bare => Vec::new(),
        };
        // after unwinding by the angle t, an involute heads in the direction t and bends with the
        // radius base t
        let (from, to) = (tan(self.flank_start), tan(self.flank_end));
        let steps = tolerance.facets(self.base * to, to - from);
        if steps > MOST_POINTS {
            return Err(TooFine.into());
        }
        let mut involute = Vec::with_capacity(steps + 1);
        let mut last = from;
        for k in 1..=steps {
            let t = from + (to - from) * k as f64 / steps as f64;
            // corners on the involute make a tooth thinner. The space of a ring must not get
            // narrower, so its corners are where the tangents at two points of the involute meet
            if self.kind == GearKind::Internal {
                let (middle, half) = (f64::midpoint(last, t), (t - last) / 2.0);
                let along = half / sin(half);
                let across = middle / cos(half);
                involute.push(Seen::at(
                    self.base * hypot(along, across),
                    self.half_angle(0.0) - middle + atan2(across, along),
                ));
            }
            if k == steps {
                involute.push(Seen::at(
                    self.base / cos(self.flank_end),
                    self.half_angle(self.flank_end),
                ));
            } else if self.kind == GearKind::External {
                involute.push(Seen::at(
                    self.base * hypot(1.0, t),
                    self.half_angle(atan(t)),
                ));
            }
            last = t;
        }
        let corner = if let Foot::Rounded { radius, angle } = self.foot {
            self.ring_corners(radius, angle, tolerance)?
        } else {
            Vec::new()
        };
        let pieces = FlankPieces {
            foot,
            involute,
            corner,
        };
        if pieces.total_len() > MOST_POINTS {
            return Err(TooFine.into());
        }
        Ok(pieces)
    }

    /// The solid between z = 0 and `thickness` with teeth that wind, and a round wall that does not
    ///
    /// `wall` is the radius of the bore, or of the outside of a ring
    pub(super) fn wound(
        &self,
        thickness: f64,
        wall: Option<f64>,
        tolerance: Tolerance,
    ) -> Result<Solid, ShapeError> {
        let (teeth, bands) = self.outline_bands(tolerance)?;
        // this also finds a wall that touches the teeth
        let profile = match (wall, self.kind) {
            (None, _) => Profile::new(teeth.clone())?,
            (Some(radius), GearKind::Internal) => {
                Profile::with_holes(Loop::circle(radius)?, vec![teeth.clone()])?
            }
            (Some(radius), GearKind::External) => {
                Profile::with_holes(teeth.clone(), vec![Loop::circle(radius)?])?
            }
        };
        if self.helix == 0.0 {
            let lofted = extrude_tracked(&profile, thickness, tolerance)?;
            let teeth_loop = usize::from(wall.is_some() && self.kind == GearKind::Internal);
            let reversed = (profile.loops()[teeth_loop].area() < 0.0) != (teeth.area() < 0.0);
            let mapped = remap_bands(&bands, teeth.curves().len(), reversed);
            return Ok(tag_spur_flanks(
                lofted, &profile, teeth_loop, &mapped, thickness,
            ));
        }
        let turning =
            self.wound_teeth(&Profile::new(teeth.clone())?, &bands, thickness, tolerance)?;
        match wall {
            Some(radius) => with_wall(&turning, radius, thickness, self.kind, tolerance),
            None => Ok(turning),
        }
    }

    /// The solid inside the outline of the teeth, twisted along them
    fn wound_teeth(
        &self,
        profile: &Profile,
        bands: &[ToothBand],
        thickness: f64,
        tolerance: Tolerance,
    ) -> Result<Solid, ShapeError> {
        let turns_back = self.spec.lean.turns_back();
        let length = if turns_back {
            thickness / 2.0
        } else {
            thickness
        };
        let twist = self.twist(length);
        // a facet between two sections is off the winding surface by a quarter of how far its edge
        // turns
        let (mut longest, mut widest) = (0.0_f64, 0.0_f64);
        for l in profile.region(tolerance)?.loops() {
            for (i, &p) in l.iter().enumerate() {
                let last = l[(i + l.len() - 1) % l.len()];
                longest = longest.max((p - last).len());
                widest = widest.max(p.len());
            }
        }
        let by_edge = (longest * twist.abs() / (4.0 * tolerance.chord)).ceil();
        // narrow teeth stay clear of themselves when a step is much smaller than a tooth
        let by_tooth = (8.0 * twist.abs() / self.tooth_pitch()).ceil();
        let wanted = by_edge.max(by_tooth);
        // a number that is none is no number of sections either
        let is_small = wanted <= MOST_POINTS as f64;
        if !is_small {
            return Err(TooFine.into());
        }
        let steps = (wanted as usize).max(tolerance.facets(widest, twist.abs()));
        let layers = if turns_back { 2 * steps } else { steps };
        let sections: Vec<Section> = (0..=layers)
            .map(|k| {
                let share = k as f64 / steps as f64;
                let turn = twist * if share > 1.0 { 2.0 - share } else { share };
                Section {
                    profile: profile.clone(),
                    place: Affine::turn_z(turn * 180.0 / std::f64::consts::PI)
                        .then(Affine::shift(v3(0.0, 0.0, length * share))),
                }
            })
            .collect();
        let lofted = loft_tracked(&sections, SectionEdges::Sampled, tolerance)?;
        let reversed = profile.loops()[0].area() < 0.0;
        let mapped = remap_bands(bands, profile.loops()[0].curves().len(), reversed);
        Ok(tag_helical_teeth(
            lofted,
            &profile.loops()[0],
            &mapped,
            steps,
            turns_back,
            length,
            twist,
            tolerance,
        ))
    }
}

/// Remaps tooth band curve indices and curve directions when `Profile::with_holes` reverses a loop
fn remap_bands(bands: &[ToothBand], curve_count: usize, reversed: bool) -> Vec<ToothBand> {
    if !reversed {
        return bands.to_vec();
    }
    bands
        .iter()
        .map(|band| match band {
            ToothBand::Flank {
                start,
                end,
                exact_points,
                check_points,
            } => {
                let mut exact = exact_points.clone();
                let mut check = check_points.clone();
                exact.reverse();
                check.reverse();
                ToothBand::Flank {
                    start: curve_count - *end,
                    end: curve_count - *start,
                    exact_points: exact,
                    check_points: check,
                }
            }
            ToothBand::CornerArc {
                start,
                end,
                center,
                radius,
                exact_points,
                check_points,
            } => {
                let mut exact = exact_points.clone();
                let mut check = check_points.clone();
                exact.reverse();
                check.reverse();
                ToothBand::CornerArc {
                    start: curve_count - *end,
                    end: curve_count - *start,
                    center: *center,
                    radius: *radius,
                    exact_points: exact,
                    check_points: check,
                }
            }
            ToothBand::Arc { curve, radius } => ToothBand::Arc {
                curve: curve_count - 1 - *curve,
                radius: *radius,
            },
        })
        .collect()
}

/// Verifies that the defining mathematical curve endpoints match the curve range `start..end`
fn endpoints_match(outline: &Loop, start: usize, end: usize, exact_points: &[V2]) -> bool {
    let curves = outline.curves();
    if start >= end || end > curves.len() || exact_points.len() < 2 {
        return false;
    }
    let first = curves[start].from_point();
    let last = curves[end - 1].to_point();
    exact_points[0].distance_to(first) <= ENDPOINT_MATCH
        && exact_points[exact_points.len() - 1].distance_to(last) <= ENDPOINT_MATCH
}

/// Maximum deviation of `spline` from independent exact mathematical check points at height `z`
fn spline_curve_error(spline: &SurfaceSpline, check_points: &[V2], z: f64) -> f64 {
    let query = spline.query(true);
    check_points
        .iter()
        .map(|p| query.distance(p.at_height(z)))
        .fold(0.0f64, f64::max)
}

/// First non-degenerate triangle centroid and unit normal among `tris`
fn sample_face_normal(solid: &Solid, tris: &[Triangle]) -> Option<(V3, V3)> {
    for &t in tris {
        let [a, b, c] = solid.triangle(t);
        let n = (b - a).cross(c - a);
        if n.len() > 1e-12 {
            return Some(((a + b + c) * (1.0 / 3.0), n.unit()));
        }
    }
    None
}

/// Groups triangles of `solid` by their current `FaceNumber`
fn triangles_by_face(solid: &Solid) -> Table<FaceNumber, Vec<Triangle>> {
    let mut by_face: Table<FaceNumber, Vec<Triangle>> =
        Table::filled(solid.face_count(), Vec::new());
    for (t, &f) in solid.faces().of.numbered() {
        by_face[f].push(t);
    }
    by_face
}

/// Attaches defining smooth extruded `SurfaceSpline` patches (and exact cylinders on internal ring
/// corners) directly onto the existing modeling `FaceNumber`s of a spur/internal gear
///
/// Modeling face numbers and `sides` stay completely intact; STEP export merges adjacent segments
/// sharing the same `Arc<SurfaceSpline>` into one smooth face
fn tag_spur_flanks(
    lofted: Lofted,
    profile: &Profile,
    teeth_loop: usize,
    bands: &[ToothBand],
    thickness: f64,
) -> Solid {
    let Lofted { solid, wall_faces } = lofted;
    if bands.is_empty() || wall_faces.is_empty() || teeth_loop >= wall_faces[0].len() {
        return solid;
    }
    let curve_faces = &wall_faces[0][teeth_loop];
    let outline = &profile.loops()[teeth_loop];
    if curve_faces.len() != outline.curves().len() {
        return solid;
    }
    let by_face = triangles_by_face(&solid);
    let mut faces = solid.faces().clone();
    let mut changed = false;

    for band in bands {
        match band {
            ToothBand::Flank {
                start,
                end,
                exact_points,
                check_points,
            } => {
                if !endpoints_match(outline, *start, *end, exact_points) {
                    continue;
                }
                let pts: Vec<V3> = exact_points.iter().map(|p| p.at_height(0.0)).collect();
                let Some(spline) = extruded_spline(&pts, thickness) else {
                    continue;
                };
                let Some((p, n)) = sample_face_normal(&solid, &by_face[curve_faces[*start]]) else {
                    continue;
                };
                let Some(outward) = spline_outward(&spline, p, n) else {
                    continue;
                };
                let max_error = spline_curve_error(&spline, check_points, thickness * 0.5);
                let patch = SmoothPatch::from_spline(
                    Arc::new(spline),
                    outward,
                    SurfaceAccuracy::Approximate { max_error },
                );
                for &face in &curve_faces[*start..*end] {
                    faces.attach_patch(face, &patch);
                }
                changed = true;
            }
            ToothBand::CornerArc {
                start,
                end,
                center,
                radius,
                exact_points,
                ..
            } => {
                if !endpoints_match(outline, *start, *end, exact_points) {
                    continue;
                }
                let Some((p, n)) = sample_face_normal(&solid, &by_face[curve_faces[*start]]) else {
                    continue;
                };
                let radial = v3(p.x - center.x, p.y - center.y, 0.0);
                if radial.len() <= SPECK {
                    continue;
                }
                let hollow = radial.dot(n) < 0.0;
                let cylinder = Surface::Cylinder {
                    axis: Axis {
                        through: center.at_height(0.0),
                        direction: Direction::Z,
                    },
                    radius: *radius,
                    hollow,
                };
                for &face in &curve_faces[*start..*end] {
                    faces.set_surface(face, cylinder);
                }
                changed = true;
            }
            ToothBand::Arc { .. } => {}
        }
    }
    if changed {
        solid.with_faces(faces)
    } else {
        solid
    }
}

/// Attaches exact `Surface::Cylinder` on tip/root arcs and open `helical_surface` `SurfaceSpline`
/// patches (from defining mathematical curves) onto the existing modeling faces of helical and
/// herringbone teeth
#[allow(clippy::too_many_arguments)]
fn tag_helical_teeth(
    lofted: Lofted,
    outline: &Loop,
    bands: &[ToothBand],
    steps: usize,
    turns_back: bool,
    length: f64,
    twist: f64,
    tolerance: Tolerance,
) -> Solid {
    let Lofted { solid, wall_faces } = lofted;
    let layers = if turns_back { 2 * steps } else { steps };
    if bands.is_empty()
        || twist.abs() <= 1e-12
        || wall_faces.len() != layers
        || wall_faces
            .iter()
            .any(|span| span.is_empty() || span[0].len() != outline.curves().len())
    {
        return solid;
    }

    let by_face = triangles_by_face(&solid);
    let mut faces = solid.faces().clone();

    // split each half into open chunks of at most 90 deg of twist
    let chunks_per_half = ((twist.abs() / FRAC_PI_2).ceil().max(1.0) as usize).min(steps);
    let mut chunks: Vec<(usize, usize, f64, f64, f64, f64)> = Vec::new();
    for c in 0..chunks_per_half {
        let l0 = c * steps / chunks_per_half;
        let l1 = (c + 1) * steps / chunks_per_half;
        if l0 < l1 {
            let s0 = l0 as f64 / steps as f64;
            let s1 = l1 as f64 / steps as f64;
            chunks.push((
                l0,
                l1,
                twist * s0,
                twist * (s1 - s0),
                length * s0,
                length / twist,
            ));
        }
    }
    if turns_back {
        for c in 0..chunks_per_half {
            let l0 = steps + c * steps / chunks_per_half;
            let l1 = steps + (c + 1) * steps / chunks_per_half;
            if l0 < l1 {
                let s0 = (l0 - steps) as f64 / steps as f64;
                let s1 = (l1 - steps) as f64 / steps as f64;
                chunks.push((
                    l0,
                    l1,
                    twist * (1.0 - s0),
                    -twist * (s1 - s0),
                    length * (1.0 + s0),
                    -length / twist,
                ));
            }
        }
    }

    // cache fitted defining 2D curves per band
    let mut band_curves: HashMap<usize, (usize, Vec<f64>, Vec<V3>, f64)> = HashMap::new();
    for (idx, band) in bands.iter().enumerate() {
        let (start, end, exact_points, check_points) = match band {
            ToothBand::Flank {
                start,
                end,
                exact_points,
                check_points,
            }
            | ToothBand::CornerArc {
                start,
                end,
                exact_points,
                check_points,
                ..
            } => (*start, *end, exact_points, check_points),
            ToothBand::Arc { .. } => continue,
        };
        if !endpoints_match(outline, start, end, exact_points) {
            continue;
        }
        let pts: Vec<V3> = exact_points.iter().map(|p| p.at_height(0.0)).collect();
        if let Some((deg, knots, controls)) = fit_curve(&pts) {
            let curve_err = extruded_spline(&pts, 1.0)
                .map_or(1e-6, |s| spline_curve_error(&s, check_points, 0.5));
            band_curves.insert(idx, (deg, knots, controls, curve_err));
        }
    }

    for (idx, band) in bands.iter().enumerate() {
        match band {
            ToothBand::Arc { curve, radius } => {
                let cylinder = Surface::Cylinder {
                    axis: Axis::default(),
                    radius: *radius,
                    hollow: false,
                };
                for span in &wall_faces {
                    faces.set_surface(span[0][*curve], cylinder);
                }
            }
            ToothBand::Flank { start, end, .. } | ToothBand::CornerArc { start, end, .. } => {
                let Some((deg, knots, controls, curve_err)) = band_curves.get(&idx) else {
                    continue;
                };
                let max_radius = controls.iter().map(|p| hypot(p.x, p.y)).fold(0.0, f64::max);
                for &(l0, l1, theta_from, sweep, z_from, z_per_rad) in &chunks {
                    let max_error = *curve_err + helical_error(max_radius, sweep, z_per_rad);
                    if max_error > tolerance.chord {
                        continue;
                    }
                    let Some(spline) = helical_surface(
                        *deg,
                        knots.clone(),
                        controls,
                        max_radius,
                        theta_from,
                        sweep,
                        z_from,
                        z_per_rad,
                    ) else {
                        continue;
                    };
                    let Some((p, n)) =
                        sample_face_normal(&solid, &by_face[wall_faces[l0][0][*start]])
                    else {
                        continue;
                    };
                    let Some(outward) = spline_outward(&spline, p, n) else {
                        continue;
                    };
                    let patch = SmoothPatch::from_spline(
                        Arc::new(spline),
                        outward,
                        SurfaceAccuracy::Approximate { max_error },
                    );
                    for span in &wall_faces[l0..l1] {
                        for &face in &span[0][*start..*end] {
                            faces.attach_patch(face, &patch);
                        }
                    }
                }
            }
        }
    }
    solid.with_faces(faces)
}

#[cfg(test)]
mod tests {
    use super::{GearGeometry, GearKind, ToothBand};
    use crate::faces::{FaceGeometry, FaceNumber, SurfaceAccuracy};
    use crate::gear::{GearHand, GearSpec, Teeth};
    use crate::ids::Id;
    use crate::profile::Profile;
    use crate::surface::Surface;
    use crate::tolerance::Tolerance;
    use crate::vector::v2;

    #[test]
    fn rejected_wound_flanks_stay_faceted() {
        let hand = GearHand::Right;
        let degrees = 20.0;
        let tolerance = Tolerance::STANDARD;
        for lean in [
            Teeth::Helical { degrees, hand },
            Teeth::Herringbone { degrees, hand },
        ] {
            let spec = GearSpec {
                lean,
                ..GearSpec::new(12, 1.5)
            };
            let gear = GearGeometry::new(spec, GearKind::External).unwrap();
            let (outline, mut bands) = gear.outline_bands(tolerance).unwrap();
            let profile = Profile::new(outline).unwrap();
            // force one band past the error limit while its neighbors still fit
            let failed = bands
                .iter_mut()
                .find_map(|band| {
                    let ToothBand::Flank {
                        start,
                        end,
                        check_points,
                        ..
                    } = band
                    else {
                        return None;
                    };
                    check_points.push(v2(0.0, 0.0));
                    Some(*end - *start)
                })
                .unwrap();
            let solid = gear.wound_teeth(&profile, &bands, 4.0, tolerance).unwrap();
            let mut free = 0;
            let mut fitted = 0;
            for i in 0..solid.face_count() {
                match solid.face_geometry(FaceNumber::new(i)).unwrap() {
                    FaceGeometry::Plain(Surface::Free) => free += 1,
                    FaceGeometry::Spline(patch) => {
                        assert!(matches!(
                            patch.accuracy,
                            SurfaceAccuracy::Approximate { .. }
                        ));
                        fitted += 1;
                    }
                    _ => {}
                }
            }
            assert!(fitted > 0);
            assert!(failed > 0 && free >= failed);
        }
    }
}
