//! A sled on thin feet that goes over thin ribs

use bloodcad_kernel::{Affine, Direction, Motion, MotionError, PartRest, v3};

use super::{Bar, MechanismVerdict, hash_of, slide, way, whole};
use crate::dice::Dice;

/// A climb up to this is fine, in mm
const MOST: f64 = 0.05;

pub(in super::super) struct SledCase {
    sled: Vec<Bar>,
    ground: Vec<Bar>,
    place: Affine,
    long: f64,
    lift: f64,
}

impl SledCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let long = d.tiny(0.5, 2.5);
        let (w, b, h) = (
            d.between(2.0, 20.0),
            d.between(2.0, 20.0),
            d.between(1.0, 6.0),
        );
        let is_lifted = d.one_in(2);
        let lift = d.between(0.05, 1.0);
        let lift = if is_lifted { lift } else { 0.0 };
        let legs = d.between(0.5, 3.0);
        let z = lift + legs;
        let mut sled = vec![Bar::new(v3(0.0, 0.0, z), v3(w, b, z + h))];
        for _ in 0..=d.pick(3) {
            let thin = d.tiny(-1.6, 0.0);
            let x = d.between(0.0, w - thin);
            let y = d.between(0.0, b / 2.0);
            let wide = 0.1 + d.between(0.0, 1.0) * (b - y - 0.1);
            sled.push(Bar::new(v3(x, y, lift), v3(x + thin, y + wide, z + 0.5)));
        }
        let mut ground = vec![Bar::new(
            v3(-5.0, -2.0, -3.0),
            v3(long + w + 5.0, b + 2.0, 0.0),
        )];
        for _ in 0..d.pick(3) {
            let thin = d.tiny(-1.6, 0.0);
            let x = w + d.between(0.0, 1.0) * long;
            let y = d.between(-1.0, b - 0.5);
            let wide = 0.1 + d.between(0.0, 1.0) * (b + 1.0 - y);
            let high = d.between(0.02, 0.8) * legs;
            ground.push(Bar::new(v3(x, y, -1.0), v3(x + thin, y + wide, high)));
        }
        let place = d.place(50.0);
        Self {
            sled,
            ground,
            place,
            long,
            lift,
        }
    }

    fn up(&self) -> Direction {
        way(self.place, v3(0.0, 0.0, 1.0))
    }

    fn run(&self) -> Result<PartRest, MotionError> {
        let going = slide(way(self.place, v3(1.0, 0.0, 0.0)), 1.0);
        let mut m = Motion::new(0.0, self.long)?
            .with_part("sled", whole(&self.sled, self.place)?, &[going])?
            .with_part("ground", whole(&self.ground, self.place)?, &[])?;
        // parts without a gap have to be allowed to touch
        if self.lift == 0.0 {
            m = m.with_touching("sled", "ground", 0.05)?;
        }
        let mut rests = m.at_rest(&["ground"], self.up(), MOST)?;
        Ok(rests.remove(0))
    }

    /// How high the ribs lift the feet above the lowest place at the most
    fn climb(&self) -> f64 {
        let mut most = 0.0f64;
        for foot in &self.sled[1..] {
            for rib in &self.ground[1..] {
                let aside = foot.high.y.min(rib.high.y) - foot.low.y.max(rib.low.y);
                if aside > 0.0 && rib.low.x - foot.high.x < self.long {
                    most = most.max(rib.high.z);
                }
            }
        }
        most
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run() {
            Ok(r) => {
                let numbers = [r.sinks, r.climbs, r.value, r.place.x, r.place.y, r.place.z];
                format!("rests {}", hash_of(numbers))
            }
            Err(MotionError::Unproven { value, .. }) => format!("unproven {}", hash_of([value])),
            Err(e) => format!("refused {e}"),
        }
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let rest = match self.run() {
            Ok(rest) => rest,
            Err(e) => {
                v.refused = Some(e.to_string());
                return v;
            }
        };
        v.check((rest.sinks - self.lift).abs() < 1e-6, || {
            format!("it sinks by {} and not by {}", rest.sinks, self.lift)
        });
        let climb = self.climb();
        v.check(rest.climbs <= climb + 1e-6, || {
            format!("it climbs by {} and not by {climb}", rest.climbs)
        });
        // what is promised is twice the limit, and a little more for parts that touch
        v.check(climb <= 2.0 * MOST + 0.03 || rest.climbs > MOST, || {
            format!("it climbs by {climb}, and {} was said", rest.climbs)
        });
        v
    }
}
