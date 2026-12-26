//! The outline of a gear, and the solid that its teeth wind to

use super::foot::{Foot, Seen, polar};
use super::wall::with_wall;
use super::{GearGeometry, GearKind};
use crate::affine::Affine;
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::path::{Loop, Path};
use crate::profile::Profile;
use crate::solid::Solid;
use crate::sweep::{Section, extrude, loft};
use crate::tolerance::{MOST_POINTS, SPECK, Tolerance};
use crate::trig::{atan, atan2, cos, hypot, sin, tan};
use crate::vector::v3;

impl GearGeometry {
    /// The outline of an external gear, or of the hole in a ring, around the origin with a tooth on
    /// x
    ///
    /// The facets of flanks and roots stay within the tolerance, on the side that leaves more room
    /// between gears that mesh. An external gear has the root that a rack with a round tip leaves,
    /// and a ring has round corners
    pub fn outline(&self, tolerance: Tolerance) -> Result<Loop, ShapeError> {
        let (inner, outer) = (self.tip.min(self.root), self.tip.max(self.root));
        let (foot, head) = match self.foot {
            Foot::Cut(cutter) => (cutter.foot(), self.half_angle(self.flank_end)),
            Foot::Rounded { angle, .. } => (self.half_angle(self.flank_start), angle),
            Foot::Bare => (
                self.half_angle(self.flank_start),
                self.half_angle(self.flank_end),
            ),
        };
        let flank = self.flank(tolerance)?;
        if flank.len().saturating_mul(self.spec.teeth) > MOST_POINTS {
            return Err(TooFine.into());
        }
        let mut path = Path::start(polar(inner, -foot))?;
        for tooth in 0..self.spec.teeth {
            let middle = tooth as f64 * self.tooth_pitch();
            for p in &flank {
                path.line_to(polar(p.radius, middle - p.angle))?;
            }
            // round corners may leave nothing of the circle between them
            if head > 0.0 {
                path.arc_through(polar(outer, middle), polar(outer, middle + head))?;
            }
            for p in flank.iter().rev().skip(1) {
                path.line_to(polar(p.radius, middle + p.angle))?;
            }
            path.line_to(polar(inner, middle + foot))?;
            let next = middle + self.tooth_pitch();
            // a fully round cutter leaves nothing of the root circle
            if (self.tooth_pitch() - 2.0 * foot) * inner > SPECK {
                path.arc_through(
                    polar(inner, f64::midpoint(middle, next)),
                    polar(inner, next - foot),
                )?;
            }
        }
        path.close()
    }

    /// The corners of a flank from the inside out, without the first
    pub(super) fn flank(&self, tolerance: Tolerance) -> Result<Vec<Seen>, ShapeError> {
        let mut out = match self.foot {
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
        let mut last = from;
        for k in 1..=steps {
            let t = from + (to - from) * k as f64 / steps as f64;
            // corners on the involute make a tooth thinner. The space of a ring must not get
            // narrower, so its corners are where the tangents at two points of the involute meet
            if self.kind == GearKind::Internal {
                let (middle, half) = (f64::midpoint(last, t), (t - last) / 2.0);
                let along = half / sin(half);
                let across = middle / cos(half);
                out.push(Seen::at(
                    self.base * hypot(along, across),
                    self.half_angle(0.0) - middle + atan2(across, along),
                ));
            }
            if k == steps {
                out.push(Seen::at(
                    self.base / cos(self.flank_end),
                    self.half_angle(self.flank_end),
                ));
            } else if self.kind == GearKind::External {
                out.push(Seen::at(
                    self.base * hypot(1.0, t),
                    self.half_angle(atan(t)),
                ));
            }
            last = t;
        }
        if let Foot::Rounded { radius, angle } = self.foot {
            out.extend(self.ring_corners(radius, angle, tolerance)?);
        }
        Ok(out)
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
        let teeth = self.outline(tolerance)?;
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
            return extrude(&profile, thickness, tolerance);
        }
        let turning = self.wound_teeth(&Profile::new(teeth)?, thickness, tolerance)?;
        match wall {
            Some(radius) => with_wall(&turning, radius, thickness, self.kind, tolerance),
            None => Ok(turning),
        }
    }

    /// The solid inside the outline of the teeth, twisted along them
    fn wound_teeth(
        &self,
        profile: &Profile,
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
        loft(&sections, tolerance)
    }
}
