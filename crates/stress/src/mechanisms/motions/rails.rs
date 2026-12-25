//! A block with fins that slides over a long floor with walls and posts

use feruscad_kernel::{Affine, MotionError, Play, play_of, v3};

use super::{Bar, Holds, Stop, judge_play, play_text, slide, way, whole};
use crate::dice::Dice;
use crate::mechanisms::MechanismVerdict;

/// How much later than the first touch a part may stop, in mm of the way
const LATE: f64 = 0.03;

pub(in super::super) struct RailCase {
    part: Vec<Bar>,
    rail: Vec<Bar>,
    place: Affine,
    ratio: f64,
}

impl RailCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let long = d.tiny(0.0, 3.0);
        let (w, b, h) = (
            d.between(1.0, 20.0),
            d.between(2.0, 30.0),
            d.between(1.0, 10.0),
        );
        let is_lifted = d.one_in(4);
        let lift = d.between(0.05, 2.0);
        let z = if is_lifted { lift } else { 0.0 };
        let mut part = vec![Bar::new(v3(0.0, 0.0, z), v3(w, b, z + h))];
        for _ in 0..d.pick(3) {
            let thin = d.tiny(-1.6, 0.0);
            let x = d.between(0.0, w - thin);
            let y = d.between(0.0, b / 2.0);
            let wide = 0.1 + d.between(0.0, 1.0) * (b - y - 0.1);
            let top = z + h + d.between(0.5, 5.0);
            part.push(Bar::new(v3(x, y, z), v3(x + thin, y + wide, top)));
        }
        let mut rail = vec![Bar::new(
            v3(-5.0, -2.0, -3.0),
            v3(long + w + 5.0, b + 2.0, 0.0),
        )];
        for _ in 0..=d.pick(4) {
            let thin = d.tiny(-1.6, 0.0);
            let x = w + d.between(0.0, 1.0) * long;
            let is_beside = d.one_in(4);
            let graze = [0.0, 0.3, -0.008, -0.05][d.row(4)];
            let y = d.between(-1.0, b - 0.5);
            let wide = 0.1 + d.between(0.0, 1.0) * (b + 1.0 - y);
            let (low, high) = d.upright(h);
            let (y, wide) = if is_beside {
                (b + graze, 1.5)
            } else {
                (y, wide)
            };
            rail.push(Bar::new(v3(x, y, low), v3(x + thin, y + wide, high)));
        }
        let place = d.place(50.0);
        let ratio = d.tiny(-2.0, 2.0);
        Self {
            part,
            rail,
            place,
            ratio,
        }
    }

    fn run(&self) -> Result<Play, MotionError> {
        let part = whole(&self.part, self.place)?;
        let rail = whole(&self.rail, self.place)?;
        let going = slide(way(self.place, v3(1.0, 0.0, 0.0)), self.ratio);
        play_of(&part, &[("rail", &rail)], going)
    }

    fn stops(&self) -> Vec<Stop> {
        let pairs = self
            .part
            .iter()
            .flat_map(|p| self.rail.iter().map(move |r| (p, r)));
        pairs
            .filter(|(p, r)| r.low.x >= p.high.x)
            .map(|(p, r)| {
                let aside = p.high.y.min(r.high.y) - p.low.y.max(r.low.y);
                let far = r.low.x - p.high.x;
                Stop {
                    // a part that already rubs along something tells the begin of a stop from a
                    // ball that does not grow evenly there
                    from: far - 1.5e-3,
                    to: far + LATE,
                    holds: Holds::by(aside.min(p.shared_height(*r))),
                }
            })
            .collect()
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let end = self.rail.iter().fold(0.0, |far, r| f64::max(far, r.high.x));
        judge_play(self.run(), &self.stops(), end)
    }

    pub(in super::super) fn digest(&self) -> String {
        play_text(&self.run())
    }
}
