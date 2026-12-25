//! The exact way of the center of a ball that rolls along two solids, without their facets

use std::f64::consts::PI;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{Nearby, Solid, V3, v3};
use rayon::prelude::*;

use super::ball::Crotch;
use super::verdict::nan_max;

/// How many centers go around a post
const AROUND: usize = 7200;
/// Every which of them has to find its round
const LOOKED_AT: usize = 20;
/// How far a facet may lie off its surface: the chord of the usual tolerance, and what cleaning
/// moves
const CHORD: f64 = 0.0101;
/// The most that a round may be off, however narrow the crotch is, in mm
const MOST: f64 = 0.06;

/// Two solids whose ball has a known way
#[derive(Clone, Copy, Debug)]
pub enum BallWay {
    /// Around an arm that leans by some degrees on a pipe along x
    Arm {
        /// The radius of the pipe
        pipe: f64,
        /// The radius of the arm
        arm: f64,
        /// How far it leans from upright, in degrees
        lean: f64,
    },
    /// Around an upright post beside the wall at x = 0, on the round between it and the floor
    Post {
        /// The radius of the post
        post: f64,
        /// The radius of the round
        round: f64,
        /// How far the axis of the post is from the wall
        x: f64,
    },
}

/// A ball that touches both solids
#[derive(Clone, Copy, Debug)]
struct Ball {
    center: V3,
    /// The directions to where it touches them
    touching: [V3; 2],
}

/// How a round lies beside the way of its ball
#[derive(Clone, Copy, Debug)]
pub struct BesideWay {
    /// The largest distance of a place from its ball, in mm
    pub off: f64,
    /// How many places there are
    pub places: usize,
    /// The largest share of what a place may be off there. More than 1 is wrong
    pub share: f64,
}

impl BesideWay {
    /// What is wrong with it
    pub fn fault(self) -> Option<String> {
        let Self { off, places, share } = self;
        // written so that a share that is no number is a fault
        let is_right = share <= 1.0;
        if places == 0 {
            Some("has no round".into())
        } else if is_right {
            None
        } else {
            Some(format!(
                "{off} mm off the way of the ball, {share} times what it may"
            ))
        }
    }
}

impl BallWay {
    /// The balls of a radius, all around or from one end to the other
    fn balls(self, radius: f64) -> Vec<Ball> {
        let turns = (0..=AROUND).map(|i| (i as f64 / AROUND as f64 * 2.0 - 1.0) * PI);
        match self {
            Self::Arm { pipe, arm, lean } => {
                let lean = lean * PI / 180.0;
                let level = v3(cos(lean), 0.0, -sin(lean));
                let axis = v3(sin(lean), 0.0, cos(lean));
                let (far, wide) = (pipe + radius, arm + radius);
                turns
                    .map(|t| {
                        let out = level * cos(t) + v3(0.0, sin(t), 0.0);
                        let across = out * wide;
                        let z = (far * far - across.y * across.y).sqrt();
                        Ball {
                            center: across + axis * ((z - across.z) / axis.z),
                            touching: [v3(0.0, -across.y, -z).unit(), -out],
                        }
                    })
                    .collect()
            }
            Self::Post { post, round, x } => {
                let (wide, curl) = (post + radius, round - radius);
                let mut out: Vec<Ball> = turns
                    .map(|t| (cos(t), sin(t)))
                    .filter(|&(c, _)| x + wide * c >= radius)
                    .map(|(c, s)| {
                        let at = x + wide * c;
                        // from the axis of the round, which ends where the floor is flat
                        let aside = (at - round).min(0.0);
                        let down = (curl * curl - aside * aside).sqrt();
                        Ball {
                            center: v3(at, wide * s, round - down),
                            touching: [v3(aside, 0.0, -down).unit(), v3(-c, -s, 0.0)],
                        }
                    })
                    .collect();
                if out.len() <= AROUND {
                    // the post stands in the wall, and the ball goes up between both
                    let y = (wide * wide - (radius - x) * (radius - x)).sqrt();
                    let up = |y: f64, z: f64| Ball {
                        center: v3(radius, y, z),
                        touching: [v3(-1.0, 0.0, 0.0), v3((x - radius) / wide, -y / wide, 0.0)],
                    };
                    out.splice(0..0, [up(-y, 100.0), up(-y, round)]);
                    out.extend([up(y, round), up(y, 100.0)]);
                }
                out
            }
        }
    }
}

/// The distance of a point from a row of centers, and the ball at the closest one
fn closest_on(way: &[Ball], p: V3) -> (f64, Ball) {
    let on = |w: &[Ball]| {
        let (a, along) = (w[0].center, w[1].center - w[0].center);
        let share = (p - a).dot(along) / along.dot(along);
        // two centers at the same place have no way between them
        let at = if share.is_nan() {
            a
        } else {
            a + along * share.clamp(0.0, 1.0)
        };
        (at.distance_to(p), w[0])
    };
    way.windows(2)
        .map(on)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("a way has many centers")
}

/// How far a place on a ball may be off, that touches its solids this way
///
/// A facet that is off by its chord pushes the ball out of a narrow crotch by more than that
fn room_at([a, b]: [V3; 2]) -> f64 {
    let half = ((1.0 + a.dot(b)) / 2.0).max(0.0).sqrt();
    (CHORD + CHORD / half).min(MOST)
}

impl Crotch {
    /// Judges a round by the exact way of its ball, if there is one
    ///
    /// Each point of the round has to be as far from the way as the radius, and the middle of the
    /// round has to be there at all places of the way that the solids reach
    pub fn beside_way(&self, made: &Solid, radius: f64) -> Option<BesideWay> {
        let way = self.way?.balls(radius);
        let walls = [self.ground.nearby(), self.stem.nearby()];
        let surface = made.nearby();
        let points: Vec<V3> = made.points().iter().copied().collect();
        let on_points = points.par_iter().filter_map(|&p| {
            // points at the rim of the round lie on one of the solids and tell nothing
            let gap = |w: &Nearby<'_>| w.nearest(p).distance_to(p);
            if walls.iter().map(gap).fold(f64::INFINITY, f64::min) < 0.02 + 0.002 * radius {
                return None;
            }
            let (far, ball) = closest_on(&way, p);
            Some(((far - radius).abs(), room_at(ball.touching)))
        });
        let on_way = way.par_iter().step_by(LOOKED_AT).filter_map(|ball| {
            let Ball { center, touching } = *ball;
            let reaches = |w: &Nearby<'_>| w.nearest(center).distance_to(center) < radius + CHORD;
            if !walls.iter().all(reaches) {
                return None;
            }
            let middle = center + (touching[0] + touching[1]).unit() * radius;
            let off = surface.nearest(middle).distance_to(middle);
            Some((off, room_at(touching)))
        });
        let worst = on_points
            .chain(on_way)
            .map(|(off, room)| BesideWay {
                off,
                places: 1,
                share: off / room,
            })
            .reduce(
                || BesideWay {
                    off: 0.0,
                    places: 0,
                    share: 0.0,
                },
                |a, b| BesideWay {
                    off: nan_max(a.off, b.off),
                    places: a.places + b.places,
                    share: nan_max(a.share, b.share),
                },
            );
        Some(worst)
    }
}
