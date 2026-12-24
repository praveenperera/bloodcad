//! Two joined parts whose moves are the same, nearly the same, or the same at round places only

use bloodcad_kernel::trig::sin;
use bloodcad_kernel::{Affine, Axis, Direction, Motion, MotionError, PartMove, PartPath, V3, v3};
use std::f64::consts::PI;

use super::{Bar, MechanismVerdict};
use crate::dice::Dice;

/// Joined parts may move against each other by so much, in mm
const SLIP: f64 = 0.02;

/// A path is right to within this, in mm
const PATH: f64 = 0.004;

enum Way {
    /// The first turns by these degrees for each unit, and the second one a little more or less
    Turns { ratio: f64, more: f64 },
    /// The same with a slide
    Slides { more: f64 },
    /// The second goes along a path that turns evenly but for a wave that is as high as that, in
    /// degrees, with so many waves
    Waves { ratio: f64, high: f64, count: u32 },
}

pub(in super::super) struct JoinCase {
    first: Bar,
    second: Bar,
    way: Way,
    long: f64,
    /// Where on the x axis the parts turn
    axis: f64,
}

impl JoinCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let bar = |d: &mut Dice| {
            let low = v3(d.between(-20.0, 5.0), d.between(-20.0, 5.0), 0.0);
            let size = v3(d.tiny(-0.5, 1.3), d.tiny(-0.5, 1.3), d.tiny(-0.5, 1.3));
            Bar::new(low, low + size)
        };
        let (first, second) = (bar(&mut d), bar(&mut d));
        let long = [1.0, 90.0, 360.0][d.row(3)];
        let ratio = d.between(-3.0, 3.0);
        // so many degrees in all move something 20 mm away by about the slip
        let little = d.tiny(-2.5, 0.0);
        let way = match d.row(6) {
            0 => Way::Turns { ratio, more: 0.0 },
            1 => Way::Turns {
                ratio,
                more: little / long,
            },
            // whole turns between places that somebody may look at
            2 => {
                let turns = [1.0, 7.0, 10.0, 100.0, 120.0, 1000.0, 2000.0][d.row(7)];
                Way::Turns {
                    ratio,
                    more: turns * 360.0 / long,
                }
            }
            3 => Way::Slides {
                more: [0.0, d.tiny(-3.0, 1.0) / long][d.row(2)],
            },
            _ => Way::Waves {
                ratio,
                high: [0.0, little][d.row(2)],
                count: 1 + d.pick(20) as u32,
            },
        };
        Self {
            first,
            second,
            way,
            long,
            axis: d.between(-5.0, 5.0),
        }
    }

    fn turn(&self, ratio: f64) -> PartMove {
        PartMove::Turn {
            around: Axis {
                through: v3(self.axis, 0.0, 0.0),
                direction: Direction::Z,
            },
            ratio,
        }
    }

    fn run(&self) -> Result<(), MotionError> {
        let m = Motion::new(0.0, self.long)?;
        let (one, two) = (self.first.solid()?, self.second.solid()?);
        let along = |ratio| PartMove::Slide {
            along: Direction::Y,
            ratio,
        };
        let m = match self.way {
            // the same turn in two steps, so that no list of moves is like the other
            Way::Turns { ratio, more } => m.with_part("one", one, &[self.turn(ratio)])?.with_part(
                "two",
                two,
                &[self.turn(ratio / 2.0), self.turn(ratio / 2.0 + more)],
            )?,
            Way::Slides { more } => m.with_part("one", one, &[along(0.3)])?.with_part(
                "two",
                two,
                &[along(0.1), along(0.2 + more)],
            )?,
            Way::Waves { ratio, high, count } => {
                let back = Affine::shift(v3(self.axis, 0.0, 0.0));
                let there = Affine::shift(v3(-self.axis, 0.0, 0.0));
                let path = PartPath::new(0.0, self.long, two.bounds(), |x| {
                    let wave = high * sin(2.0 * PI * f64::from(count) * x / self.long);
                    there.then(Affine::turn_z(ratio * x + wave)).then(back)
                })?;
                m.with_part("one", one, &[self.turn(ratio)])?
                    .with_path("two", two, path)?
            }
        };
        m.with_joined("one", "two").map(|_| ())
    }

    /// How far a point gets from its place on the other part at most
    fn slip(&self, p: V3) -> f64 {
        let far = (p - v3(self.axis, 0.0, p.z)).len();
        let by = |degrees: f64| 2.0 * far * sin(degrees.abs().min(180.0) * PI / 360.0);
        match self.way {
            Way::Turns { more, .. } => by(more * self.long),
            Way::Slides { more } => more.abs() * self.long,
            Way::Waves { high, .. } => by(high),
        }
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let corners = |b: Bar| {
            [b.low.x, b.high.x]
                .into_iter()
                .flat_map(move |x| [b.low.y, b.high.y].map(|y| v3(x, y, 0.0)))
        };
        let farthest = |b: Bar| corners(b).map(|p| self.slip(p)).fold(0.0, f64::max);
        // for sure on one of the parts, and at most in a box around both
        let sure = farthest(self.first).max(farthest(self.second));
        let (a, b) = (self.first, self.second);
        let most = farthest(Bar::new(
            v3(a.low.x.min(b.low.x), a.low.y.min(b.low.y), 0.0),
            v3(a.high.x.max(b.high.x), a.high.y.max(b.high.y), 0.0),
        ));
        let off = if matches!(self.way, Way::Waves { .. }) {
            PATH
        } else {
            1e-6
        };
        match self.run() {
            Ok(()) => v.check(sure <= SLIP + off, || {
                format!("they slip by {sure}, and count as joined")
            }),
            Err(MotionError::Torn { .. }) => v.check(most >= SLIP - off, || {
                format!("they slip by {most} at most, and count as torn")
            }),
            Err(e @ MotionError::Unproven { .. }) => v.refused = Some(e.to_string()),
            Err(e) => v.faults.push(e.to_string()),
        }
        v
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.run() {
            Ok(()) => "joined".into(),
            Err(MotionError::Torn { .. }) => "torn".into(),
            Err(e) => format!("refused {e}"),
        }
    }
}
