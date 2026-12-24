//! A round knob with a key that turns or slides in a hole between thin posts
//!
//! Round parts have no simple truth, so the judge of finished files says how far the knob gets. It
//! shares no code with the kernel

use bloodcad_kernel::{
    Affine, Axis, Direction, MotionError, PartMove, Play, RingOptions, RoundOptions, ShapeError,
    Solid, Tolerance, V3, cylinder, placement_at, play_of, sphere, v3,
};

use super::{Bar, play_text, slide};
use crate::dice::Dice;
use crate::mechanisms::MechanismVerdict;
use crate::mechanisms::gears::{Move, Placed};

/// How far before a stop the way is free, and how far after it the parts are in each other for
/// sure, in mm of the way at the farthest place of the knob. A ball that the judge looks for fits
/// only a little later where a round side meets a round side
const EARLY: f64 = 0.03;
const LATE: f64 = 0.3;

/// The largest radius of a ball in a skin that parts may share, in mm
const SHALLOW: f64 = 0.0095;

/// A thin thing beside the way of the key
#[derive(Clone, Copy, Debug)]
enum Post {
    Bar(Bar),
    Pin { radius: f64, foot: V3, tall: f64 },
    Ball { radius: f64, center: V3 },
}

#[derive(Debug)]
pub(in super::super) struct KnobCase {
    radius: f64,
    height: f64,
    gap: f64,
    /// How closely the facets of knob and hole follow the round side
    chords: [f64; 2],
    key: Post,
    posts: Vec<Post>,
    going: PartMove,
    /// The farthest place of the knob from its axis
    reach: f64,
}

fn round(chord: f64) -> RoundOptions {
    RoundOptions {
        tolerance: Tolerance::new(chord, 15.0).expect("a chord within limits"),
        ..RoundOptions::default()
    }
}

impl Post {
    fn solid(self) -> Result<Solid, ShapeError> {
        match self {
            Self::Bar(bar) => bar.solid(),
            Self::Pin { radius, foot, tall } => cylinder(
                radius,
                tall,
                RoundOptions {
                    at: foot,
                    ..round(0.01)
                },
            ),
            Self::Ball { radius, center } => sphere(
                radius,
                RingOptions {
                    at: center,
                    tolerance: Tolerance::new(0.02, 20.0)?,
                    ..RingOptions::default()
                },
            ),
        }
    }
}

impl Dice {
    /// Something between two heights and two distances from the axis
    fn post(&mut self, [near, far]: [f64; 2], [low, high]: [f64; 2]) -> Post {
        let kind = self.pick(3);
        let (thin, at) = (self.tiny(-1.6, 0.0), self.between(near, far - 0.2));
        let degrees = self.between(20.0, 340.0);
        let (out, tall) = (self.between(0.2, far - at), high - low);
        let middle = Affine::turn_z(degrees).point(v3(at, 0.0, low));
        match kind {
            0 => Post::Bar(Bar {
                low: v3(at, -thin / 2.0, low),
                high: v3(at + out, thin / 2.0, high),
                degrees,
            }),
            1 => Post::Pin {
                radius: thin.max(0.05),
                foot: middle,
                tall,
            },
            _ => Post::Ball {
                radius: tall / 2.0 + thin,
                center: middle + v3(0.0, 0.0, tall / 2.0),
            },
        }
    }
}

impl KnobCase {
    pub(in super::super) fn new(seed: u64) -> Self {
        let mut d = Dice::new(seed);
        let (radius, height) = (d.between(2.0, 12.0), d.between(4.0, 10.0));
        let is_snug = d.one_in(3);
        let gap = d.tiny(-1.4, -0.3);
        // facets of a snug knob would turn into those of its hole
        let chords = if is_snug {
            [0.002; 2]
        } else {
            [d.tiny(-2.3, -1.6), d.tiny(-2.3, -1.6)]
        };
        let far = radius + d.between(1.5, 8.0);
        let is_bar = d.one_in(2);
        let (thin, level) = (d.tiny(-1.4, 0.3), height + 1.5);
        let key = if is_bar {
            let half = thin / 2.0;
            Post::Bar(Bar::new(
                v3(0.0, -half, height),
                v3(far, half, height + 3.0),
            ))
        } else {
            Post::Ball {
                radius: 1.0,
                center: v3(far - 1.0, 0.0, level),
            }
        };
        let count = 1 + d.pick(4);
        // the plate is as thick as the knob is high, less the room under the key
        let top = height - d.between(0.05, 0.5);
        let posts = (0..count)
            .map(|_| {
                let up = d.between(-0.5, 4.0);
                d.post(
                    [radius + 0.7, far + 1.0],
                    [top - 0.3, height + up.max(-0.1)],
                )
            })
            .collect();
        let sign = d.sign();
        let going = match d.pick(5) {
            0 => slide(Direction::Z, 1.0),
            1 => slide(Direction::Z, -1.0),
            _ => PartMove::Turn {
                around: Axis {
                    through: v3(0.0, 0.0, 0.0),
                    direction: Direction::Z,
                },
                ratio: sign,
            },
        };
        Self {
            radius,
            height,
            gap: if is_snug { 0.0 } else { gap },
            chords,
            key,
            posts,
            going,
            reach: far,
        }
    }

    fn solids(&self) -> Result<[Solid; 2], ShapeError> {
        let [own, other] = self.chords;
        let knob =
            cylinder(self.radius, self.height + 1.0, round(own))?.union(&self.key.solid()?)?;
        let wide = self.reach + 4.0;
        let plate = Bar::new(v3(-wide, -wide, -1.0), v3(wide, wide, self.height - 0.5));
        let mut plate = plate.solid()?;
        for post in &self.posts {
            plate = plate.union(&post.solid()?)?;
        }
        let hole = cylinder(
            self.radius + self.gap,
            self.height + 20.0,
            RoundOptions {
                at: v3(0.0, 0.0, -10.0),
                ..round(other)
            },
        )?;
        Ok([knob, plate.cut(&hole)?])
    }

    pub(in super::super) fn digest(&self) -> String {
        match self.solids() {
            Ok([knob, plate]) => play_text(&play_of(&knob, &[("plate", &plate)], self.going)),
            Err(e) => format!("refused {e}"),
        }
    }

    pub(in super::super) fn judge(&self) -> MechanismVerdict {
        let mut v = MechanismVerdict::default();
        let made = self.solids().map_err(MotionError::from);
        let run = made.and_then(|[knob, plate]| {
            let play = play_of(&knob, &[("plate", &plate)], self.going)?;
            Ok((knob, plate, play))
        });
        let (knob, plate, play) = match run {
            Ok(run) => run,
            Err(e) => {
                v.refused = Some(e.to_string());
                return v;
            }
        };
        let parts = Placed::of(&[("knob", &knob), ("plate", &plate)]);
        for (fact, wanted) in self.facts(&play) {
            match parts.clone().measure(&fact) {
                Ok(told) if !told.untold.is_empty() => v.refused = Some(told.told),
                Ok(told) if wanted && self.is_shallow([&knob, &plate], &told.told) => {
                    v.refused = Some(format!("no more than a skin: {}", told.told));
                }
                Ok(told) => v.check(told.holds() == wanted, || {
                    format!("{play:?}, and {fact} is {}: {}", !wanted, told.told)
                }),
                Err(e) => v.check(false, || e),
            }
        }
        v
    }

    /// Whether the parts share so little where the judge saw them meet that it counts for the judge
    /// alone. It stops at a ball of 0.01 mm, and the kernel at one of 0.02 mm
    fn is_shallow(&self, [knob, plate]: [&Solid; 2], told: &str) -> bool {
        let after = told.split_once("runs into plate after ");
        let number = after.and_then(|(_, rest)| rest.split_once(' '));
        let Some(value) = number.and_then(|(x, _)| x.parse::<f64>().ok()) else {
            return false;
        };
        // where a flat side comes closer the ball grows slowly
        let shared = placement_at(&[self.going], value)
            .ok()
            .and_then(|there| knob.moved(there.map()).ok())
            .and_then(|there| there.intersect(plate).ok());
        shared.is_some_and(|s| s.widest_ball(SHALLOW, 1.0).is_none())
    }

    /// What has to hold when the knob goes so far, and what must not
    fn facts(&self, play: &Play) -> Vec<(String, bool)> {
        let each = match self.going {
            PartMove::Slide { .. } => 1.0,
            PartMove::Turn { .. } => self.reach * std::f64::consts::PI / 180.0,
        };
        let way = |value: f64| {
            let way = Move::of("knob", &[self.going], value).expect("its axis is upright");
            format!("free {}\n", way.written(1.0))
        };
        if play.stop.is_none() {
            return vec![(way(play.travel), true)];
        }
        let before = play.travel - EARLY / each;
        let after = (way(play.travel + LATE / each), false);
        if before > 0.0 {
            vec![(way(before), true), after]
        } else {
            vec![after]
        }
    }
}
