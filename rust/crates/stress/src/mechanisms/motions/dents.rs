//! A pin that goes straight down into the tip of a dent, or into the round bottom of a groove, whose
//! facets turn as little as you like

use bloodcad_kernel::trig::{atan, cos, sin};
use bloodcad_kernel::{
    Affine, BoxPosition, Loop, Motion, MotionError, MotionReport, Profile, RoundOptions, Solid,
    Tolerance, V2, block, cone, extrude, v2, v3,
};
use std::f64::consts::PI;

use super::{Bar, MechanismVerdict, hash_of, slide, way};
use crate::dice::Dice;

/// A ball that is up to this much smaller than what is allowed may count too
const NEAR: f64 = 0.89;

/// The least depth that tells parts in each other from parts that touch, in mm
const LEAST: f64 = 0.02;

enum Dent {
    /// So many mm wider to each side for each mm that it goes up
    Cone(f64),
    /// The radius of a round bottom, and the number of its facets, which is even
    Groove(f64, usize),
}

/// How far a cone is open at a height, which stays inside of the block
fn wide_at(slope: f64, high: f64) -> f64 {
    (high * slope).min(25.0)
}

pub(in super::super) struct DentCase {
    dent: Dent,
    /// How deep the dent is
    low: f64,
    pin: f64,
    deep: f64,
    /// How far above its tip the pin starts
    start: f64,
    place: Affine,
}

impl DentCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let deep = d.tiny(-1.8, 0.3);
        let dent = if d.one_in(3) {
            Dent::Groove(d.tiny(-0.7, 1.0), 2 * (2 + d.row(100)))
        } else {
            Dent::Cone(d.tiny(-0.4, 1.0))
        };
        Self {
            dent,
            low: d.between(1.0, 8.0),
            pin: deep.max(LEAST) * d.between(1.02, 1.5),
            deep,
            start: d.between(0.2, 3.0),
            place: d.place(50.0),
        }
    }

    /// The block with its top at 0 and the lowest place of the dent at z = -low under it
    fn ground(&self) -> Result<Solid, MotionError> {
        let size = v3(60.0, 60.0, self.low + 12.0);
        let whole = block(size, BoxPosition::Corner(v3(-30.0, -30.0, -size.z)))?;
        let hole = match self.dent {
            Dent::Cone(slope) => {
                let high = self.low + 1.0;
                let options = RoundOptions {
                    at: v3(0.0, 0.0, -self.low),
                    ..RoundOptions::default()
                };
                cone(0.0, wide_at(slope, high), high, options)?
            }
            Dent::Groove(radius, facets) => {
                // a half circle with one of its corners at the bottom, and straight walls above it
                let on = |k: usize| {
                    let turn = PI * (k as f64 / facets as f64 - 1.0);
                    v2(radius * cos(turn), radius * sin(turn) + radius - self.low)
                };
                let mut outline: Vec<V2> = (0..=facets).map(on).collect();
                outline.extend([v2(radius, 12.0), v2(-radius, 12.0)]);
                let flat = Profile::new(Loop::polygon(&outline)?)?;
                let long = extrude(&flat, 80.0, Tolerance::STANDARD)?;
                // it is drawn from the front, and goes along y
                let up = Affine {
                    x: v3(1.0, 0.0, 0.0),
                    y: v3(0.0, 0.0, 1.0),
                    z: v3(0.0, -1.0, 0.0),
                    origin: v3(0.0, 40.0, 0.0),
                };
                long.moved(up)?
            }
        };
        Ok(whole.cut(&hole)?.moved(self.place)?)
    }

    fn run(&self) -> Result<MotionReport, MotionError> {
        let half = self.pin / 2.0;
        let from = self.start - self.low;
        let pin = Bar::new(v3(-half, -half, from), v3(half, half, from + 40.0));
        let down = slide(way(self.place, v3(0.0, 0.0, -1.0)), 1.0);
        Motion::new(0.0, self.start + 2.0 * self.pin + 3.0)?
            .with_part("pin", pin.solid()?.moved(self.place)?, &[down])?
            .with_part("ground", self.ground()?, &[])?
            .with_touching("pin", "ground", self.deep)?
            .check(0.01)
    }

    /// Between which places of the pin a ball as wide as what is allowed first fits into both
    ///
    /// At the latest it fits right below the lowest place of the dent. At the earliest it leans on
    /// the side of the pin, and touches a dent that is a little smaller than the real one with its
    /// facets
    fn window(&self) -> [f64; 2] {
        let wide = self.deep.max(LEAST);
        let small = NEAR * wide / 2.0;
        let room = self.pin / 2.0 - small;
        // how far its middle is above the lowest place
        let above = match self.dent {
            Dent::Cone(slope) => {
                let aside = room * std::f64::consts::SQRT_2;
                let high = self.low + 1.0;
                let half = atan(0.98 * wide_at(slope, high) / high);
                if aside <= small * cos(half) {
                    -(small * small - aside * aside).sqrt()
                } else {
                    (aside * cos(half) - small) / sin(half)
                }
            }
            Dent::Groove(radius, facets) => {
                let far = radius * cos(PI / (2.0 * facets as f64)) + small;
                if room >= far {
                    f64::INFINITY
                } else {
                    radius - (far * far - room * room).sqrt()
                }
            }
        };
        [self.start + small - above, self.start + wide]
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let [from, to] = self.window();
        match self.run() {
            Ok(MotionReport::Collides(a)) => {
                v.check(a.value >= from - 0.02, || {
                    format!("they meet at {}, and not from {from} on", a.value)
                });
                v.check(a.value <= to + 0.02, || {
                    format!("they meet at {}, and not up to {to}", a.value)
                });
            }
            Ok(clear) => v.faults.push(format!(
                "the pin goes through the ground from {to} on, and {clear:?} was said"
            )),
            Err(e @ MotionError::Unproven { .. }) => v.refused = Some(e.to_string()),
            Err(e) => v.faults.push(e.to_string()),
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run() {
            Ok(MotionReport::Collides(a)) => format!("meets {}", hash_of([a.value])),
            Ok(MotionReport::Clear { .. }) => "clear".into(),
            Err(MotionError::Unproven { value, .. }) => format!("unproven {}", hash_of([value])),
            Err(e) => format!("refused {e}"),
        }
    }
}
