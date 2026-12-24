//! A box that passes others, with about the gap that is asked for

use bloodcad_kernel::{Affine, Axis, Motion, MotionError, PartMove, v3};

use super::{Bar, MechanismVerdict, hash_of, slide, way, whole};
use crate::dice::Dice;

/// Rounding of the places and of the comparison, in mm
const ROUNDING: f64 = 3e-6;

pub(in super::super) struct GapCase {
    part: Vec<Bar>,
    others: Vec<Bar>,
    place: Affine,
    /// How far the drive goes, in mm or degrees
    long: f64,
    turns: bool,
    /// What is asked for as a share of the smallest gap
    share: f64,
    accuracy: f64,
}

impl GapCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let turns = d.one_in(3);
        let gap = d.tiny(-1.5, 1.2);
        let (part, others, long) = if turns {
            // the corner of the box comes closest to a wall beside it
            let (x, y, z) = (
                d.between(0.5, 20.0),
                d.between(0.5, 20.0),
                d.between(0.5, 9.0),
            );
            let far = (x * x + y * y).sqrt() + gap;
            let wall = Bar::new(v3(far, -40.0, -9.0), v3(far + 2.0, 40.0, 9.0));
            let part = Bar::new(v3(-x, -y, 0.0), v3(x, y, z));
            (vec![part], vec![wall], 360.0)
        } else {
            let long = d.tiny(0.5, 3.0);
            let size = v3(d.tiny(-1.5, 1.0), d.between(0.2, 9.0), d.between(0.2, 9.0));
            let part = Bar::new(v3(0.0, 0.0, 0.0), size);
            let others = (0..=d.pick(3)).map(|_| {
                let low = v3(
                    d.between(-2.0, long + 2.0),
                    size.y + gap * d.between(0.0, 1.5),
                    size.z + gap * d.between(0.0, 1.5),
                );
                // over the part, beside it, or off to a corner of it
                let low = match d.row(3) {
                    0 => v3(low.x, 0.0, low.z + 0.01),
                    1 => v3(low.x, low.y + 0.01, 0.0),
                    _ => low + v3(0.0, 0.01, 0.01),
                };
                let size = v3(d.tiny(-1.7, 1.0), d.between(0.1, 5.0), d.between(0.1, 5.0));
                Bar::new(low, low + size)
            });
            (vec![part], others.collect(), long)
        };
        Self {
            part,
            others,
            place: d.place(50.0),
            long,
            turns,
            share: d.between(0.9, 1.1),
            accuracy: d.tiny(-3.0, 0.0),
        }
    }

    fn truth(&self) -> f64 {
        if self.turns {
            let corner = self.part[0].high;
            return self.others[0].low.x - (corner.x * corner.x + corner.y * corner.y).sqrt();
        }
        let apart = |low: f64, high: f64, from: f64, to: f64| (from - high).max(low - to).max(0.0);
        let pairs = self
            .part
            .iter()
            .flat_map(|p| self.others.iter().map(move |o| (p, o)));
        pairs.fold(f64::INFINITY, |least, (p, o)| {
            // all places that the part sweeps along the way count
            let x = apart(p.low.x, p.high.x + self.long, o.low.x, o.high.x);
            let y = apart(p.low.y, p.high.y, o.low.y, o.high.y);
            let z = apart(p.low.z, p.high.z, o.low.z, o.high.z);
            least.min((x * x + y * y + z * z).sqrt())
        })
    }

    fn run(&self, asked: f64) -> Result<(), MotionError> {
        let going = if self.turns {
            PartMove::Turn {
                around: Axis {
                    through: self.place.point(v3(0.0, 0.0, 0.0)),
                    direction: way(self.place, v3(0.0, 0.0, 1.0)),
                },
                ratio: 1.0,
            }
        } else {
            slide(way(self.place, v3(1.0, 0.0, 0.0)), 1.0)
        };
        let mut m = Motion::new(0.0, self.long)?.with_part(
            "part",
            whole(&self.part, self.place)?,
            &[going],
        )?;
        for (i, other) in self.others.iter().enumerate() {
            m = m.with_part(&format!("{i}"), whole(&[*other], self.place)?, &[])?;
        }
        // the others do not move, so they may be in each other
        for i in 0..self.others.len() {
            for j in 0..i {
                m = m.with_joined(&format!("{i}"), &format!("{j}"))?;
            }
        }
        m.check_clearance(asked, self.accuracy)
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let truth = self.truth();
        let asked = truth * self.share;
        let is_enough = asked <= truth;
        let is_close = (asked - truth).abs() < ROUNDING;
        match self.run(asked) {
            Ok(()) => v.check(is_enough || is_close, || {
                format!("{asked} was proven, and the gap is {truth}")
            }),
            Err(MotionError::TooClose(a)) => {
                v.check(!is_enough || is_close, || {
                    format!("{asked} was refused, and the gap is {truth}")
                });
                v.check(
                    a.gap >= truth - ROUNDING && a.gap <= truth + self.accuracy + ROUNDING,
                    || format!("{} was said, and the gap is {truth}", a.gap),
                );
            }
            Err(e @ MotionError::Unproven { .. }) => v.refused = Some(e.to_string()),
            Err(e) => v.faults.push(e.to_string()),
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run(self.truth() * self.share) {
            Ok(()) => "clear".into(),
            Err(MotionError::TooClose(a)) => format!("close {}", hash_of([a.gap, a.value])),
            Err(e) => format!("refused {e}"),
        }
    }
}
