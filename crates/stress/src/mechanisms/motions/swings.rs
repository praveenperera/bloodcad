//! Two boxes that turn and slide in any way at once

use feruscad_kernel::{
    Affine, Axis, BoxPosition, Direction, Motion, MotionError, MotionReport, PartMove, PartPath,
    ShapeError, Solid, V3, block, placement_at, v3,
};

use super::{Dice, MechanismVerdict, hash_of};
use crate::mechanisms::boxes::Placed;

/// How exact the smallest gap has to be, in mm
const ACCURACY: f64 = 0.02;

/// At how many places the two are compared
const LOOKS: u32 = 400;

struct Swinging {
    size: V3,
    at: Affine,
    moves: Vec<PartMove>,
}

pub(in super::super) struct SwingCase {
    first: Swinging,
    second: Swinging,
    to: f64,
    /// Whether the first one takes the way as a path, which gets faster and faster
    is_uneven: bool,
}

impl Dice {
    fn swinging(&mut self, reach: f64) -> Swinging {
        let is_thin = self.one_in(3);
        let thin = self.tiny(-1.7, 0.0);
        let mut size = v3(
            self.between(1.0, 20.0),
            self.between(1.0, 10.0),
            self.between(1.0, 10.0),
        );
        if is_thin {
            size.y = thin;
        }
        let at = self.place(reach);
        let moves = (0..self.pick(4))
            .map(|_| {
                let is_turn = self.one_in(2);
                let through = self.shift(15.0);
                let direction = Direction::new(self.shift(1.0)).unwrap_or(Direction::X);
                let (turn, slide) = (self.between(-2.0, 2.0), self.between(-0.3, 0.3));
                if is_turn {
                    PartMove::Turn {
                        around: Axis { through, direction },
                        ratio: turn,
                    }
                } else {
                    PartMove::Slide {
                        along: direction,
                        ratio: slide,
                    }
                }
            })
            .collect();
        Swinging { size, at, moves }
    }
}

impl Swinging {
    fn solid(&self) -> Result<Solid, ShapeError> {
        block(self.size, BoxPosition::Corner(v3(0.0, 0.0, 0.0)))?.moved(self.at)
    }

    fn after(&self, value: f64) -> Placed {
        let moved = placement_at(&self.moves, value).expect("a move within reach");
        Placed {
            size: self.size,
            at: self.at.then(moved.map()),
        }
    }
}

impl SwingCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let first = d.swinging(4.0);
        let mut second = d.swinging(4.0);
        // far enough for most to start apart
        let aside = d.between(8.0, 25.0);
        second.at = second.at.then(Affine::shift(v3(aside, 0.0, 0.0)));
        let to = d.sign() * d.between(5.0, 400.0);
        let is_uneven = d.one_in(4);
        Self {
            first,
            second,
            to,
            is_uneven,
        }
    }

    /// Where the drive of an even way is when that of the uneven one is at `value`
    fn slowed(&self, value: f64) -> f64 {
        if self.is_uneven {
            value * value / self.to
        } else {
            value
        }
    }

    fn motion(&self) -> Result<Motion, MotionError> {
        let (first, second) = (self.first.solid()?, self.second.solid()?);
        let m = Motion::new(0.0, self.to)?;
        let m = if self.is_uneven {
            let place = |v: f64| {
                let there = placement_at(&self.first.moves, self.slowed(v));
                there.map_or(Affine::IDENTITY, |p| p.map())
            };
            let path = PartPath::new(0.0, self.to, first.bounds(), place)?;
            m.with_path("first", first, path)?
        } else {
            m.with_part("first", first, &self.first.moves)?
        };
        m.with_part("second", second, &self.second.moves)
    }

    pub(in super::super) fn digest(&self) -> String {
        let report = self.motion().and_then(|m| m.check(ACCURACY));
        let (name, a) = match report {
            Ok(MotionReport::Collides(a)) => ("collides", a),
            Ok(MotionReport::Clear { closest: Some(a) }) => ("clear", a),
            Ok(MotionReport::Clear { closest: None }) => return "still".into(),
            Err(e) => return format!("refused {}", name_of(&e)),
        };
        let numbers = [a.gap, a.value, a.place.x, a.place.y, a.place.z];
        format!("{name} {}", hash_of(numbers))
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let apart = |value: f64| {
            let one = self.first.after(self.slowed(value));
            one.room_to(&self.second.after(value))
        };
        // a path is right to within 0.004 mm
        let slack = if self.is_uneven { 0.005 } else { 1e-6 };
        let (last, least) = match self.motion().and_then(|m| m.check(ACCURACY)) {
            Ok(MotionReport::Collides(a)) => {
                let there = apart(a.value);
                v.check(there < 2e-4 + slack, || {
                    format!("they meet at {} and are {there} apart", a.value)
                });
                (a.value, 0.0)
            }
            Ok(MotionReport::Clear { closest: Some(a) }) => {
                let there = apart(a.value);
                v.check(there <= a.gap + slack, || format!("{a:?} and not {there}"));
                (self.to, a.gap - ACCURACY)
            }
            Ok(MotionReport::Clear { closest: None }) => (0.0, 0.0),
            Err(e) => {
                v.refused = Some(e.to_string());
                return v;
            }
        };
        let values = (0..LOOKS).map(|k| last * f64::from(k) / f64::from(LOOKS));
        // nothing is said about the moment itself when they meet, which may be the start
        for value in values.take_while(|v| v.abs() < last.abs()) {
            let there = apart(value);
            // a slab between the two is as wide as their gap at the most, so this is no proof that
            // they are nearer unless it is below zero
            v.check(there > -slack, || {
                format!("they are {there} apart at {value}, and nothing was said before {last}")
            });
        }
        if self.moves() {
            self.check_least(&mut v, last, least - slack);
        }
        v
    }

    fn moves(&self) -> bool {
        !(self.first.moves.is_empty() && self.second.moves.is_empty())
    }

    /// Compares the solids themselves, whose gap is exact in one position
    fn check_least(&self, v: &mut MechanismVerdict, last: f64, least: f64) {
        for k in 0..LOOKS / 10 {
            let value = last * f64::from(k) / f64::from(LOOKS / 10);
            let one = self.first.after(self.slowed(value));
            let two = self.second.after(value);
            let solid =
                |p: Placed| block(p.size, BoxPosition::Corner(v3(0.0, 0.0, 0.0)))?.moved(p.at);
            let (Ok(one), Ok(two)) = (solid(one), solid(two)) else {
                continue;
            };
            let gap = one.closest_points(&two).expect("nobody stops it").distance;
            v.check(gap >= least, || {
                format!("they are {gap} apart at {value}, and not {least}")
            });
        }
    }
}

fn name_of(e: &MotionError) -> String {
    match e {
        MotionError::Unproven { value, .. } => format!("unproven {}", hash_of([*value])),
        MotionError::BadPath { .. } => "path".into(),
        e => e.to_string(),
    }
}
