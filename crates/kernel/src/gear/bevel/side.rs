//! One of two bevel gears, seen from the tip of its cone

use std::f64::consts::{FRAC_PI_2, PI};

use super::BevelSpec;
use crate::error::{ShapeError, ShapeErrorKind::TooFine};
use crate::gear::foot::{Seen, polar};
use crate::gear::{GearError, radians};
use crate::path::{Loop, Path};
use crate::tolerance::{MOST_POINTS, SPECK, Tolerance};
use crate::trig::{acos, asin, atan2, cos, sin, sin_cos, tan};

/// All angles are in radians from the axis
#[derive(Clone, Copy)]
pub(super) struct Side {
    /// Half the angle from tooth to tooth
    space: f64,
    /// Where it rolls on the other gear
    pub(super) pitch: f64,
    /// Where the involutes start
    pub(super) base: f64,
    pub(super) tip: f64,
    pub(super) root: f64,
    /// Half the angle of a tooth where it rolls
    half: f64,
    thinning: f64,
    /// What facets may stand out from a hollow root, as an angle
    hollow: f64,
    cutter: Cutter,
}

/// The other gear, with teeth that reach down to the root. Its corners cut the space between two
/// teeth
#[derive(Clone, Copy)]
struct Cutter {
    /// The angle between the axes
    shaft: f64,
    tip: f64,
    /// Half the angle of its teeth at that tip
    half: f64,
    /// How many degrees the gear turns for each degree of the cutter
    ratio: f64,
}

/// The turn of an involute on a sphere from the base cone to the cone with the angle `to`
fn involute(base: f64, to: f64) -> f64 {
    if to <= base {
        return 0.0;
    }
    acos((cos(to) / cos(base)).min(1.0)) / sin(base) - acos((tan(base) / tan(to)).min(1.0))
}

impl Cutter {
    /// Half the angle of the space that a corner cuts at the cone with the angle `at`, on its way
    /// in and out
    fn space(&self, at: f64) -> f64 {
        let (shaft_sin, shaft_cos) = sin_cos(self.shaft);
        let (s, k) = sin_cos(self.tip);
        let turn = acos(((cos(at) - shaft_cos * k) / (shaft_sin * s)).clamp(-1.0, 1.0));
        let around = atan2(s * sin(turn), shaft_sin * k - shaft_cos * s * cos(turn));
        // the way out comes after the way in, and the gear has turned on by then
        self.half * self.ratio + (around - turn * self.ratio).abs()
    }
}

impl Side {
    /// The angles of a gear with `z` teeth that runs with one of `other` teeth. `sign` is 1 for the
    /// one with the shift
    pub(super) fn new(
        spec: &BevelSpec,
        [z, other]: [f64; 2],
        pitch: f64,
        shaft: f64,
        reach: f64,
        sign: f64,
    ) -> Result<Self, GearError> {
        let m = spec.module;
        let (x, deep) = (sign * spec.shift, 1.0 + spec.clearance);
        let pressure = radians(spec.pressure_angle);
        let mate = shaft - pitch;
        let (tip, root) = (
            pitch + m * (1.0 + x) / reach,
            pitch - m * (deep - x) / reach,
        );
        // a wheel that is nearly flat would need teeth on its side
        let is_cone = tip < radians(85.0) && mate > 0.0;
        if !is_cone {
            return Err(GearError::BadShaftAngle);
        }
        let has_core = root > 0.0;
        if !has_core {
            return Err(GearError::ClosedRoot);
        }
        let base = asin(cos(pressure) * sin(pitch));
        let mate_base = asin(cos(pressure) * sin(mate));
        let wider = 2.0 * x * tan(pressure);
        let mate_tip = shaft - root;
        let along = (FRAC_PI_2 - wider) / other + involute(mate_base, mate);
        // a tooth that would come to a point on the way down to the root goes straight on from half
        // its width
        let corner = (along - involute(mate_base, mate_tip))
            .max((along - involute(mate_base, mate + m * (1.0 - x) / reach)) / 2.0);
        let has_corner = corner * sin(mate_tip) * reach > SPECK;
        if !has_corner {
            return Err(GearError::PointedTooth);
        }
        let thinning = spec.flank_thinning / (z * m / 2.0);
        let g = Self {
            space: PI / z,
            pitch,
            base,
            tip,
            root,
            half: (FRAC_PI_2 + wider) / z - thinning,
            thinning,
            hollow: spec.tolerance.chord / (2.0 * reach * sin(root)),
            cutter: Cutter {
                shaft,
                tip: mate_tip,
                half: corner,
                ratio: other / z,
            },
        };
        let has_flank = tip > root && tip > base;
        if !has_flank {
            return Err(GearError::NoFlank);
        }
        // teeth are half as thick at the narrow end or more
        let least = 2.0 * SPECK / reach;
        let is_wide = |half: f64, at: f64| half * sin(at) > least;
        if !is_wide(g.flank(tip), tip) {
            return Err(GearError::PointedTooth);
        }
        let is_whole = is_wide(g.tooth(tip), tip)
            && (0..64).all(|i| {
                let at = root + (tip - root) * f64::from(i) / 64.0;
                is_wide(g.tooth(at), at)
            });
        if !is_whole {
            return Err(GearError::CutOffTooth);
        }
        let has_start = g.start() < tip;
        if !has_start {
            return Err(GearError::NoFlank);
        }
        Ok(g)
    }

    /// Half the angle of a tooth by its involute, which ends at the base cone
    fn flank(&self, at: f64) -> f64 {
        self.half + involute(self.base, self.pitch) - involute(self.base, at)
    }

    /// Half the angle of a tooth that the corners of the other gear leave
    fn left(&self, at: f64) -> f64 {
        self.space - self.cutter.space(at) - self.thinning - self.hollow
    }

    /// Half the angle of a tooth
    fn tooth(&self, at: f64) -> f64 {
        self.flank(at).min(self.left(at))
    }

    /// Where the involute starts, above the base cone or what the corners of the other gear leave
    fn start(&self) -> f64 {
        let (mut low, mut high) = (self.base.max(self.root), self.tip);
        if self.flank(low) <= self.left(low) {
            return low;
        }
        for _ in 0..50 {
            let middle = f64::midpoint(low, high);
            if self.flank(middle) <= self.left(middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        high
    }

    /// How far the involute has rolled on the base cone
    fn rolled(&self, at: f64) -> f64 {
        acos((cos(at) / cos(self.base)).min(1.0))
    }

    /// How long the teeth touch after they have passed the line between the axes, until this tip or
    /// the root of the other
    pub(super) fn beyond(&self, other: &Self) -> f64 {
        (self.rolled(self.tip) - self.rolled(self.pitch))
            .min(other.rolled(other.pitch) - other.rolled(other.start()))
            .max(0.0)
    }

    /// The outline of the gear in a level cut at this depth below the tip of its cone, with a tooth
    /// on x
    pub(super) fn outline(
        &self,
        teeth: usize,
        depth: f64,
        tolerance: Tolerance,
    ) -> Result<Loop, ShapeError> {
        // from the root to the tip
        let start = self.start();
        let mut stops = vec![self.root];
        if start > self.root && start < self.tip {
            stops.push(start);
        }
        stops.push(self.tip);
        let first = self.mark(self.root, depth);
        let mut flank = Vec::new();
        for w in stops.windows(2) {
            self.facets(&mut flank, [w[0], w[1]], depth, tolerance.chord / 2.0, 0);
        }
        if (flank.len() + 1).saturating_mul(teeth).saturating_mul(2) > MOST_POINTS {
            return Err(TooFine.into());
        }
        let last = flank[flank.len() - 1];
        let mut path = Path::start(polar(first.radius, -first.angle))?;
        for tooth in 0..teeth {
            let middle = 2.0 * self.space * tooth as f64;
            for p in &flank {
                path.line_to(polar(p.radius, middle - p.angle))?;
            }
            path.arc_through(
                polar(last.radius, middle),
                polar(last.radius, middle + last.angle),
            )?;
            for p in flank.iter().rev().skip(1).chain([&first]) {
                path.line_to(polar(p.radius, middle + p.angle))?;
            }
            let next = middle + 2.0 * self.space;
            if (self.space - first.angle) * first.radius > SPECK {
                path.arc_through(
                    polar(first.radius, middle + self.space),
                    polar(first.radius, next - first.angle),
                )?;
            }
        }
        path.close()
    }

    fn mark(&self, at: f64, depth: f64) -> Seen {
        Seen::at(depth * tan(at), self.tooth(at))
    }

    /// Adds the corners of a flank between two cones, without the first, so that no facet is off by
    /// more than `chord`
    fn facets(
        &self,
        out: &mut Vec<Seen>,
        [from, to]: [f64; 2],
        depth: f64,
        chord: f64,
        split: u32,
    ) {
        let end = self.mark(to, depth);
        let middle = f64::midpoint(from, to);
        let place = |p: Seen| polar(p.radius, p.angle);
        let start = place(self.mark(from, depth));
        let along = place(end) - start;
        let off = (along.cross(place(self.mark(middle, depth)) - start) / along.len()).abs();
        if split < 1 || off > chord && split < 12 {
            self.facets(out, [from, middle], depth, chord, split + 1);
            self.facets(out, [middle, to], depth, chord, split + 1);
        } else {
            out.push(end);
        }
    }
}
