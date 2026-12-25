//! A ball on a stem that snaps into a socket with fingers

use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use super::shape::{boxed, every_way, held, shifted, slide_in};
use super::size::{
    JOINT_EIGHTH, JOINT_FACET, JOINT_GAP, JOINT_SLANT, JOINT_WALL, joined, lathe, size_between,
    size_from,
};
use super::spring::{Drawn, Made, Spring, SpringShape, bent};
use super::{Gives, Joint, JointError, JointForced, JointHalf, JointSwing, Moves};
use crate::affine::Affine;
use crate::gear::polar;
use crate::path::Path;
use crate::plane::Direction;
use crate::profile::Profile;
use crate::sweep::revolve;
use crate::tolerance::Tolerance;
use crate::trig::{acos, asin, atan2, cos, sin};
use crate::vector::{V2, v2, v3};

/// The sizes of a ball and its stem, and what the material takes
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallJointSizes {
    /// Diameter of the ball
    pub ball: f64,
    /// Diameter of the stem
    pub stem: f64,
    /// How far the rim of the socket reaches over the ball, all around
    pub grip: f64,
    /// How far the stem reaches from the middle of the ball
    pub reach: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
}

/// A ball on a stem that snaps into a socket with fingers
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BallJointSpec {
    /// Diameter of the ball
    pub ball: f64,
    /// Diameter of the stem. A thinner one swings farther
    pub stem: f64,
    /// How far the rim of the socket reaches over the ball, all around
    pub grip: f64,
    /// How far the stem reaches from the middle of the ball
    pub reach: f64,
    /// The share by which the material may stretch for a moment, from its data sheet. 0.02 is 2
    /// percent
    pub allowed_strain: f64,
    /// The wall of the socket
    pub wall: f64,
    /// The socket is slit into this many fingers. More of them bend more easily
    pub fingers: usize,
    /// The least gap between ball and socket
    pub clearance: f64,
}

impl BallJointSpec {
    /// Eight fingers of 1.6 mm and a gap of 0.2 mm
    pub fn new(sizes: BallJointSizes) -> Self {
        Self {
            ball: sizes.ball,
            stem: sizes.stem,
            grip: sizes.grip,
            reach: sizes.reach,
            allowed_strain: sizes.allowed_strain,
            wall: 1.6,
            fingers: 8,
            clearance: 0.2,
        }
    }
}

/// Where the slits of the socket start, and the ball stands on the bed, from the middle down in
/// degrees. Below, the ball would hang over
const BALL_LOW: f64 = 45.0;

/// The least angle in degrees by which a ball joint has to swing
const LEAST_SWING: f64 = 5.0;

/// A ball joint
///
/// The socket prints with its opening up and the ball on its flat end, with the stem up. The stem
/// swings to every side as far as [`Joint::swing`] tells, and turns around itself meanwhile.
/// [`Joint::check`] proves all of that, also for the parts that you join to the end of the stem and
/// to the foot of the socket, whatever their shape
///
/// [`Joint::bend`] takes each finger as a beam as thick as the wall and its curve together. That
/// is more than a real finger stretches
pub fn ball_joint(spec: BallJointSpec) -> Result<Joint, JointError> {
    let (c, wall, r) = (spec.clearance, spec.wall, spec.ball / 2.0);
    size_from("clearance", c, JOINT_GAP)?;
    size_from("wall", wall, JOINT_WALL)?;
    size_from("ball", spec.ball, 4.0)?;
    size_from("stem", spec.stem, 2.0 * JOINT_WALL)?;
    joined(spec.grip)?;
    // facets of both round shapes come together from two sides here
    let hole = r + c + 2.0 * JOINT_FACET;
    let mouth = r - spec.grip;
    size_between("grip", spec.grip, 0.0, r * 0.3)?;
    let lip = acos(mouth / hole);
    let outer = hole + wall;

    if !(3..=60).contains(&spec.fingers) {
        return Err(JointError::BadCount {
            name: "fingers",
            count: spec.fingers,
            least: 3,
            most: 60,
            is_odd: false,
        });
    }
    let slit = JOINT_WALL;
    let share = PI / spec.fingers as f64;
    let finger = 2.0 * mouth * share - slit;
    size_from("width of a finger", finger, 2.0 * JOINT_WALL)?;
    let low = BALL_LOW * PI / 180.0;
    let long = hole * (lip + low);
    let give = spec.grip + c;
    // a curved finger is as stiff as a thicker flat one
    let strain = 1.5 * (wall + outer * (1.0 - cos(share))) * give / (long * long);
    let bend = bent(give, strain, spec.allowed_strain)?;

    // the stem leans until it comes to the rim
    let aside = (spec.stem / 2.0 + c + JOINT_FACET) / hole;
    let swing = (FRAC_PI_2 - lip - asin(aside.min(1.0))) * 180.0 / PI;
    let swings = swing >= LEAST_SWING;
    if !swings {
        let widest = hole * cos(lip + LEAST_SWING * PI / 180.0) - c - JOINT_FACET;
        return Err(JointError::TooLarge {
            name: "stem",
            size: spec.stem,
            most: 2.0 * widest,
        });
    }
    size_from("reach", spec.reach, outer + JOINT_WALL)?;

    // the socket is a round shell with a foot, whose sides lean by 45 degrees
    let up = hole * sin(lip);
    let slope = outer / JOINT_SLANT;
    let mut shell = Path::start(v2(0.0, 0.0))?;
    let rim = asin((up / outer).min(1.0));
    let center = v2(0.0, outer);
    let inside = (lip - FRAC_PI_2) / 2.0;
    shell
        .line_to(v2(outer * JOINT_EIGHTH, 0.0))?
        .line_to(v2(slope, outer - slope))?
        .arc_through(
            polar(outer, (rim - low) / 2.0) + center,
            polar(outer, rim) + center,
        )?
        .line_to(v2(mouth, outer + up))?
        .arc_through(polar(hole, inside) + center, v2(0.0, outer - hole))?;
    let profile = Profile::new(shell.close()?)?;
    let mut first = revolve(&profile, 360.0, Tolerance::STANDARD)?;
    let gap = boxed(
        v3(outer + 1.0, slit, outer + up),
        v3(0.0, -slit / 2.0, outer - hole * sin(low)),
    )?;
    for k in 0..spec.fingers {
        let turned = Affine::turn_z(k as f64 * 360.0 / spec.fingers as f64);
        first = first.cut(&gap.moved(turned)?)?;
    }
    // the fingers bend out from the end of the slits, and the rim by all of it
    let spread = |p: V2| {
        let share = (atan2(p.y - outer, p.x) + low) / (lip + low);
        v2(p.x + give * share.clamp(0.0, 1.0), p.y)
    };
    let region = profile.region(Tolerance::STANDARD)?;
    let rest = region.loops()[0].clone();
    let spread: Vec<V2> = rest.iter().map(|&p| spread(p)).collect();

    let flat = r * sin(low);
    let end = acos(spec.stem / 2.0 / r);
    let center = v2(0.0, flat);
    let mut side = Path::start(v2(0.0, 0.0))?;
    side.line_to(v2(r * cos(low), 0.0))?
        .arc_through(polar(r, (end - low) / 2.0) + center, polar(r, end) + center)?
        .line_to(v2(spec.stem / 2.0, flat + spec.reach))?
        .line_to(v2(0.0, flat + spec.reach))?;
    let ball = Profile::new(side.close()?)?;
    let second = revolve(&ball, 360.0, Tolerance::STANDARD)?;

    let place = shifted(0.0, 0.0, outer - flat);
    // up, the ball moves until it comes to the rim
    let play = (up - (r * r - mouth * mouth).sqrt()).max(2.0 * c) + 0.05;
    let still = Joint::of(first, second, place, c);
    Ok(Joint {
        way_in: vec![slide_in(place, Direction::Z.reversed(), 2.0 * r)],
        gives: Gives::Springs {
            forced: JointForced {
                first: Arc::new(lathe(&spread)?),
                second: Arc::clone(&still.second),
            },
            spring: Spring {
                half: JointHalf::First,
                shape: SpringShape::Drawn(Drawn {
                    rest,
                    bent: spread,
                    made: Made::Turned,
                    root: outer - hole * sin(low),
                }),
            },
        },
        bend: Some(bend),
        moves: Moves::Swings(JointSwing {
            place,
            middle: v3(0.0, 0.0, outer),
            most: swing,
        }),
        holds: held(every_way(), play),
        ..still
    })
}
