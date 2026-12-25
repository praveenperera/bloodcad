//! How a step drive holds its wheel, and how far that can turn while it does

use std::f64::consts::{FRAC_PI_2, PI};

use super::GenevaSpec;
use crate::trig::{acos, atan2, cos, sin, sin_cos};
use crate::vector::v2;

/// Turns of the crank on each side of the middle that are looked at for the corners of the wheel
const SWINGS: i32 = 200;

/// Turns of the wheel up to half a step that are looked at for its play
const TURNS: i32 = 600;

impl GenevaSpec {
    /// How far the pin is from the axis of the crank, so that it enters its slot along the slot,
    /// without a knock
    pub(super) fn reach(&self) -> f64 {
        self.distance * sin(PI / self.steps as f64)
    }

    /// How far the corners between the rim and the hollows get from where the axis of the wheel is
    /// when the pin points at it, seen from the crank. They swing out farther than the rim while
    /// they pass the disk
    pub(super) fn relief(&self, disk: f64) -> f64 {
        let half = PI / self.steps as f64;
        let (d, share) = (self.distance, sin(half));
        let (rim, hollow) = (d * cos(half), disk + self.gap);
        let corner = half - acos((rim * rim + d * d - hollow * hollow) / (2.0 * rim * d));
        (-SWINGS..=SWINGS).fold(rim, |most, i| {
            let angle = (FRAC_PI_2 - half) * f64::from(i) / f64::from(SWINGS);
            let (sine, cosine) = sin_cos(angle);
            let along = PI - atan2(share * sine, 1.0 - share * cosine) + corner;
            let at = v2(d + rim * cos(along), rim * sin(along));
            if at.len() > hollow {
                return most;
            }
            let seen = v2(at.x * cosine + at.y * sine - d, at.y * cosine - at.x * sine);
            most.max(seen.len())
        })
    }

    /// How far the pin can be from the middle of its slot when it comes to the rim, since the wheel
    /// has some play by then
    ///
    /// The disk lets go on the side where the pin comes in, so the wheel turns until a corner of its
    /// hollow meets the disk, or an end of the disk meets the wheel. All is seen with the crank at
    /// the origin and the wheel at x = distance
    pub(super) fn stray(&self, disk: f64, relief: f64) -> f64 {
        let half = PI / self.steps as f64;
        let (d, reach) = (self.distance, self.reach());
        let (rim, hollow) = (d * cos(half), disk + self.gap);
        let away = rim + self.pin / 2.0;
        // how far the crank is before the line between both axes then, and where the pin is seen from
        // the wheel
        let before = acos((reach * reach + d * d - away * away) / (2.0 * reach * d));
        let pin = atan2(reach * sin(before), d - reach * cos(before));
        let cleared = v2(d * cos(before), -d * sin(before));
        let tip = acos((disk * disk + d * d - relief * relief) / (2.0 * disk * d));
        let corner = acos((rim * rim + d * d - hollow * hollow) / (2.0 * rim * d));
        let axis = v2(d, 0.0);
        let is_stopped = |turn: f64| {
            let (sine, cosine) = sin_cos(turn);
            let middle = v2(d - d * cosine, -d * sine);
            let corner_meets = [corner, -corner].iter().any(|side| {
                let (sine, cosine) = sin_cos(turn + side);
                let p = v2(d - rim * cosine, -rim * sine);
                p.len() < disk && (p - cleared).len() > relief
            });
            corner_meets
                || [tip, -tip].iter().any(|side| {
                    let (sine, cosine) = sin_cos(side - before);
                    let p = v2(disk * cosine, disk * sine);
                    (p - axis).len() < rim && (p - middle).len() > hollow
                })
        };
        [1.0, -1.0].iter().fold(0.0_f64, |most, way| {
            let play = (1..=TURNS)
                .map(|i| way * half * f64::from(i) / f64::from(TURNS))
                .find(|&turn| is_stopped(turn))
                .map_or(half, f64::abs);
            most.max(away * sin((pin - half - way * play).abs()))
        })
    }
}
