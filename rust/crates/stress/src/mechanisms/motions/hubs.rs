//! A loose wheel that hangs on a turning pin with a flat, with the axis lying down

use bloodcad_kernel::trig::{acos, cos, sin};
use bloodcad_kernel::{
    Affine, Axis, Motion, MotionError, PartMove, PartRest, RoundOptions, Solid, cylinder, v3,
};

use super::{Bar, MechanismVerdict, hash_of, way};
use crate::dice::Dice;
use std::f64::consts::{PI, TAU};

/// The facets of the pin and of the hole are off by so much together, in mm
const FACETS: f64 = 0.025;

/// So many places on the way tell how far the flat turns up
const PLACES: u32 = 20_000;

pub(in super::super) struct HubCase {
    pin: f64,
    hole: f64,
    /// Half of the angle that the flat takes of the pin
    flat: f64,
    /// The angle of the flat from the way up at the start
    start: f64,
    /// How far the pin turns, in degrees
    long: f64,
    /// How fast the wheel turns against the pin
    ratio: f64,
    most: f64,
    place: Affine,
}

impl HubCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let pin = d.between(1.0, 8.0);
        Self {
            pin,
            hole: pin * d.between(1.02, 2.0),
            flat: d.between(0.05, 1.3),
            start: d.between(0.0, TAU),
            long: d.tiny(1.0, 3.0),
            ratio: d.between(-3.0, 3.0),
            most: d.tiny(-1.2, 0.0),
            place: d.place(50.0),
        }
    }

    fn round(&self, radius: f64, height: f64, z: f64) -> Result<Solid, MotionError> {
        let options = RoundOptions {
            at: v3(0.0, 0.0, z),
            ..RoundOptions::default()
        };
        Ok(cylinder(radius, height, options)?)
    }

    fn run(&self) -> Result<PartRest, MotionError> {
        // the flat looks along x, which is up, before it turns to where it starts
        let cut = Bar::new(
            v3(self.pin * cos(self.flat), -20.0, -9.0),
            v3(20.0, 20.0, 9.0),
        );
        let pin = self
            .round(self.pin, 6.0, -3.0)?
            .cut(&cut.solid()?)?
            .moved(Affine::turn_z(self.start * 180.0 / PI))?
            .moved(self.place)?;
        let wheel = self
            .round(self.hole + 2.0, 2.0, -1.0)?
            .cut(&self.round(self.hole, 8.0, -4.0)?)?
            .moved(self.place)?;
        let turn = |ratio| PartMove::Turn {
            around: Axis {
                through: self.place.point(v3(0.0, 0.0, 0.0)),
                direction: way(self.place, v3(0.0, 0.0, 1.0)),
            },
            ratio,
        };
        let m = Motion::new(0.0, self.long)?
            .with_part("wheel", wheel, &[turn(self.ratio)])?
            .with_part("pin", pin, &[turn(1.0)])?;
        let mut rests = m.at_rest(&["pin"], way(self.place, v3(1.0, 0.0, 0.0)), self.most)?;
        Ok(rests.remove(0))
    }

    /// How deep the wheel is when the flat has turned by an angle
    fn sinks(&self, turned: f64) -> f64 {
        let off = (self.start + turned).rem_euclid(TAU);
        let off = off.min(TAU - off);
        // the highest place of the pin that is still round holds the wheel
        let from_top = (self.flat - off).max(0.0);
        let aside = self.pin * sin(from_top);
        (self.hole * self.hole - aside * aside).sqrt() - self.pin * cos(from_top)
    }

    fn range(&self) -> [f64; 2] {
        let depth = |k: u32| self.sinks(self.long * f64::from(k) / f64::from(PLACES) * PI / 180.0);
        (0..=PLACES)
            .map(depth)
            .fold([f64::INFINITY, 0.0], |[low, high], x| {
                [f64::min(low, x), f64::max(high, x)]
            })
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        // half of the flat never takes more than a quarter turn
        debug_assert!(self.flat < acos(0.0));
        let [low, high] = self.range();
        match self.run() {
            Ok(r) => {
                let climbs = high - low;
                v.check(r.climbs > self.most || climbs <= self.most + FACETS, || {
                    format!(
                        "it climbs by {climbs}, {} may be, and {r:?} was said",
                        self.most
                    )
                });
                v.check(r.climbs <= climbs + FACETS, || {
                    format!("it climbs by {} and not by {climbs}", r.climbs)
                });
                v.check(r.sinks <= high + FACETS && r.sinks >= low - FACETS, || {
                    format!("it sinks by {} and not by {low} to {high}", r.sinks)
                });
            }
            Err(e @ (MotionError::Unproven { .. } | MotionError::CloseClimb { .. })) => {
                v.refused = Some(e.to_string())
            }
            Err(e) => v.faults.push(e.to_string()),
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run() {
            Ok(r) => format!("rests {}", hash_of([r.sinks, r.climbs, r.value])),
            Err(MotionError::Unproven { value, .. } | MotionError::CloseClimb { value, .. }) => {
                format!("unproven {}", hash_of([value]))
            }
            Err(e) => format!("refused {e}"),
        }
    }
}
