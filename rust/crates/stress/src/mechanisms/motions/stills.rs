//! Two boxes that stand still or move alike, in every way in which boxes can be in each other

use feruscad_kernel::{Affine, Axis, Motion, MotionError, MotionReport, PartMove, v3};

use super::{Bar, MechanismVerdict, hash_of, slide, whole};
use crate::dice::Dice;

/// So far parts are always in each other before that counts, in mm
const LEAST: f64 = 0.02;

/// A ball that is up to this much smaller may count too
const NEAR: f64 = 0.89;

pub(in super::super) struct StillCase {
    first: Bar,
    second: Bar,
    /// How far they may be in each other, if they may touch
    deep: Option<f64>,
    moves: Vec<PartMove>,
    place: Affine,
}

impl StillCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let size = v3(d.tiny(-0.5, 2.0), d.tiny(-0.5, 2.0), d.tiny(-0.5, 2.0));
        let first = Bar::new(v3(0.0, 0.0, 0.0), size);
        let deep = d.tiny(-2.5, 0.5);
        let touches = !d.one_in(4);
        // the ball that fits is mostly about as wide as what is allowed
        let wide = if touches { deep.max(LEAST) } else { LEAST } * d.between(0.5, 1.5);
        let way = d.row(5);
        let second = match way {
            // the same box
            0 => first,
            // all inside of the other one
            1 => {
                let at = v3(
                    d.between(0.0, 0.4),
                    d.between(0.0, 0.4),
                    d.between(0.0, 0.4),
                );
                let low = v3(size.x * at.x, size.y * at.y, size.z * at.z);
                Bar::new(low, low + size * d.between(0.2, 0.55))
            }
            // through it, with all corners outside
            2 => {
                let high = v3(size.x * 0.4 + wide, size.y + 9.0, size.z + 9.0);
                Bar::new(v3(size.x * 0.4, -9.0, -9.0), high)
            }
            // across it, so that each one goes through the other
            3 => Bar::new(
                v3(size.x * 0.3, -9.0, size.z - wide),
                v3(size.x * 0.6, size.y + 9.0, size.z + 9.0),
            ),
            // a little in one of its sides, or beside it
            _ => {
                let off = if d.one_in(4) { -wide } else { wide };
                let low = v3(size.x - off, size.y * 0.3, size.z * 0.3);
                Bar::new(low, low + size * d.between(0.3, 1.5))
            }
        };
        let place = d.place(50.0);
        let along = slide(super::way(place, v3(1.0, 0.0, 0.0)), d.between(0.1, 3.0));
        let around = PartMove::Turn {
            around: Axis {
                through: place.point(v3(d.between(-9.0, 9.0), 0.0, 0.0)),
                direction: super::way(place, v3(0.0, 0.6, 0.8)),
            },
            ratio: d.between(0.5, 9.0),
        };
        let moves = match d.row(4) {
            0 => vec![],
            1 => vec![along],
            2 => vec![around],
            _ => vec![around, along],
        };
        Self {
            first,
            second,
            deep: touches.then_some(deep),
            moves,
            place,
        }
    }

    /// The widest ball in both boxes, or less than 0 for the gap between them
    fn shared(&self) -> f64 {
        let (a, b) = (self.first, self.second);
        let along = |from: f64, to: f64, low: f64, high: f64| to.min(high) - from.max(low);
        along(a.low.x, a.high.x, b.low.x, b.high.x)
            .min(along(a.low.y, a.high.y, b.low.y, b.high.y))
            .min(along(a.low.z, a.high.z, b.low.z, b.high.z))
    }

    fn motion(&self) -> Result<Motion, MotionError> {
        let m = Motion::new(0.0, 40.0)?
            .with_part("first", whole(&[self.first], self.place)?, &self.moves)?
            .with_part("second", whole(&[self.second], self.place)?, &self.moves)?;
        match self.deep {
            Some(deep) => m.with_touching("first", "second", deep),
            None => Ok(m),
        }
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let ball = self.shared();
        let least = self.deep.unwrap_or(0.0).max(LEAST);
        // parts that may not touch may count as in each other as soon as they share anything
        let none = if self.deep.is_some() {
            NEAR * least
        } else {
            0.0
        };
        let found = self
            .motion()
            .and_then(|m| Ok((m.check(0.01)?, m.collisions()?)));
        let (report, all) = match found {
            Ok(found) => found,
            Err(e) => {
                v.refused = Some(e.to_string());
                return v;
            }
        };
        let meets = matches!(report, MotionReport::Collides(_));
        let told =
            || format!("a ball of {ball} fits into both, {least} may, and {report:?} was said");
        v.check(meets || ball <= least + 1e-6, told);
        v.check(!meets || ball >= none - 1e-6, told);
        v.check(meets != all.is_empty(), || format!("{meets} and {all:?}"));
        if let MotionReport::Collides(a) = &report {
            v.check(a.value == 0.0, || format!("they meet only at {}", a.value));
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.motion().and_then(|m| m.check(0.01)) {
            Ok(MotionReport::Collides(a)) => {
                format!(
                    "meets {}",
                    hash_of([a.value, a.place.x, a.place.y, a.place.z])
                )
            }
            Ok(MotionReport::Clear { .. }) => "clear".into(),
            Err(e) => format!("refused {e}"),
        }
    }
}
