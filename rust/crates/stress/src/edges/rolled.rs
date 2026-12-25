//! Arms on pipes, posts on rounds and posts that are cut off, with the balls that roll along them

use std::f64::consts::PI;

use feruscad_kernel::trig::{cos, hypot, sin, tan};
use feruscad_kernel::{
    Affine, Axis, BoxPosition, Direction, FilletRoom, Loop, ORIGIN, Profile, RidgeOptions,
    RoundOptions, ShapeError, Solid, SweepChange, SweepOptions, SweepStop, Tolerance, V3, Wire,
    block, cylinder, sweep_between, thread_ridge, v3,
};

use super::ball::Crotch;
use super::way::BallWay;
use super::{CaseError, EdgeCase, EdgeWork};
use crate::dice::Dice;

/// The random numbers of the reference tests for these shapes, so that a seed has the same sizes
/// there (Lehmer)
#[derive(Clone, Debug)]
struct OldDice(u64);

impl OldDice {
    const PRIME: u64 = 2_147_483_647;

    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self.0 * 48_271 % Self::PRIME;
        low + (high - low) * self.0 as f64 / Self::PRIME as f64
    }
}

/// A pipe along x and an arm that leans over by some degrees from upright, by their widths
pub fn arm_on_pipe(
    pipe: f64,
    arm: f64,
    degrees: f64,
    tolerance: Tolerance,
) -> Result<Crotch, CaseError> {
    let options = RoundOptions {
        tolerance,
        ..RoundOptions::default()
    };
    let ground = RoundOptions {
        centered: true,
        axis: Direction::X,
        ..options
    };
    let lean = Affine::turn(
        degrees,
        Axis {
            through: ORIGIN,
            direction: Direction::Y,
        },
    );
    let crotch = Crotch::between(
        format!("pipe {pipe} arm {arm} lean {degrees}"),
        cylinder(pipe / 2.0, 320.0, ground)?,
        cylinder(arm / 2.0, 140.0, options)?.moved(lean)?,
    )?;
    let way = BallWay::Arm {
        pipe: pipe / 2.0,
        arm: arm / 2.0,
        lean: degrees,
    };
    Ok(Crotch {
        way: Some(way),
        ..crotch
    })
}

/// Arms of any size that lean by `low` to `high` degrees
#[derive(Clone, Copy, Debug)]
pub struct Arms {
    /// How many a seed has
    pub count: usize,
    /// The least lean
    pub low: f64,
    /// The most
    pub high: f64,
}

/// An arm, and the radii that it is asked for, from the smallest on until one is refused
#[derive(Clone, Debug)]
pub struct Arm {
    /// The arm on its pipe
    pub crotch: Crotch,
    /// The radii
    pub radii: Vec<f64>,
}

impl Arms {
    /// The arms of a seed
    pub fn row(self, seed: u64) -> Result<Vec<Arm>, CaseError> {
        let mut d = OldDice(seed);
        (0..self.count)
            .map(|_| {
                let pipe = d.between(16.0, 40.0);
                let arm = pipe * d.between(0.3, 0.9);
                let lean = d.between(self.low, self.high);
                let first = d.between(0.6, 1.2);
                let next = |r: &f64| Some(r * 1.6);
                Ok(Arm {
                    crotch: arm_on_pipe(pipe, arm, lean, Tolerance::STANDARD)?,
                    radii: std::iter::successors(Some(first), next)
                        .take_while(|&r| r < 9.0)
                        .collect(),
                })
            })
            .collect()
    }
}

/// A floor with a wall at x = 0 and a round between them, and a screw post `x` away from the wall
pub fn post_on_round(x: f64, post: f64, round: f64) -> Result<Crotch, CaseError> {
    let corner = v3(-4.0, -30.0, -4.0);
    let at_corner = |size| block(size, BoxPosition::Corner(corner));
    let bare = at_corner(v3(60.0, 60.0, 4.0))?.union(&at_corner(v3(4.0, 60.0, 24.0))?)?;
    let ground = bare.fillet(&bare.edges_at(&[ORIGIN])?, round, Tolerance::STANDARD)?;
    let options = RoundOptions {
        at: v3(x, 0.0, -2.0),
        ..RoundOptions::default()
    };
    // the side away from the wall may still stand on the round
    let on = (round - x - post).max(0.0);
    let height = round - (round * round - on * on).sqrt();
    Ok(Crotch {
        name: format!("post {post} round {round} x {x}"),
        ground,
        stem: cylinder(post, 17.0, options)?,
        places: vec![v3(x + post, 0.0, height)],
        way: Some(BallWay::Post { post, round, x }),
    })
}

/// The ridge of a thread on a rod, with the edges along both of its flanks
pub fn ridge_on_rod(
    rod: f64,
    pitch: f64,
    [depth, half_width]: [f64; 2],
) -> Result<Crotch, CaseError> {
    let options = RidgeOptions {
        depth: Some(depth),
        half_width: Some(half_width),
        crest: 0.2 * half_width,
        ..RidgeOptions::default()
    };
    let up = Affine::shift(v3(0.0, 0.0, 6.0));
    // half a turn after its start the ridge is half a pitch higher
    let middle = 6.0 + 0.5 * pitch;
    Ok(Crotch {
        name: format!("ridge on {rod} pitch {pitch} half {half_width}"),
        ground: cylinder(rod, 12.0 + 2.0 * pitch, RoundOptions::default())?,
        stem: thread_ridge(rod, pitch, 2.0 * pitch, &options)?.moved(up)?,
        places: [-half_width, half_width]
            .map(|by| v3(-rod, 0.0, middle + by))
            .to_vec(),
        way: None,
    })
}

/// The way of a pipe that stands on a flange
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlangePipe {
    /// Straight up
    Straight,
    /// Around a bend
    Bent,
}

/// A pipe on a flange that begins round and ends as an oval, `narrow` by `wide`
pub fn oval_on_flange(
    round: f64,
    [narrow, wide]: [f64; 2],
    kind: FlangePipe,
) -> Result<Crotch, CaseError> {
    let stop = |x, y, at| -> Result<SweepStop, ShapeError> {
        let profile = Profile::new(Loop::ellipse(x, y)?)?;
        Ok(SweepStop { profile, at })
    };
    let path = match kind {
        FlangePipe::Straight => Wire::line(ORIGIN, v3(0.0, 0.0, 40.0))?,
        FlangePipe::Bent => {
            let bend = 4.0 * round;
            let half = bend * 0.5_f64.sqrt();
            Wire::arc_through(ORIGIN, v3(bend - half, 0.0, half), v3(bend, 0.0, bend))?
        }
    };
    let options = SweepOptions {
        up: Direction::Y,
        ..SweepOptions::default()
    };
    let stops = [stop(round, round, 0.0)?, stop(narrow, wide, 1.0)?];
    let flange = RoundOptions {
        at: v3(0.0, 0.0, -3.0),
        ..RoundOptions::default()
    };
    Ok(Crotch {
        name: format!("oval {round} to {narrow} by {wide}, {kind:?}"),
        ground: cylinder(round + 8.0, 3.0, flange)?,
        stem: sweep_between(&stops, &path, SweepChange::SMOOTH, &options)?,
        places: vec![v3(0.0, round, 0.0)],
        way: None,
    })
}

/// The feet of a seed in the reference: a post, a ridge and an oval pipe in turn
fn drawn_feet(seed: u64) -> impl Iterator<Item = (usize, [f64; 3], f64)> {
    let mut d = OldDice(seed);
    (0..12).map(move |i| {
        let sizes = [(); 3].map(|()| d.between(0.0, 1.0));
        (i, sizes, d.between(0.1, 0.5))
    })
}

/// Posts of any size on or beside the round between a floor and a wall, each with the radius of its
/// foot
pub fn stands(seed: u64) -> Result<Vec<(Crotch, f64)>, CaseError> {
    drawn_feet(seed)
        .filter(|(i, ..)| i % 3 == 0)
        .map(|(_, [a, b, c], share)| {
            let (post, round) = (2.0 + 3.0 * a, 3.0 + 5.0 * b);
            // cuts into the wall, or stands beside it, up to where the floor is flat
            let x = if c < 0.3 {
                (0.6 + 0.8 * c) * post
            } else {
                1.1 * post + (c - 0.3) * round
            };
            Ok((post_on_round(x, post, round)?, share * post))
        })
        .collect()
}

/// The ridges on rods and oval pipes on flanges of a seed, each with the radius of its foot
pub fn swept_stands(seed: u64) -> Result<Vec<(Crotch, f64)>, CaseError> {
    drawn_feet(seed)
        .filter(|(i, ..)| i % 3 != 0)
        .map(|(i, [a, b, c], share)| {
            if i % 3 == 1 {
                let pitch = 3.0 + 3.0 * a;
                let half = (0.2 + 0.1 * b) * pitch;
                let foot = ridge_on_rod(8.0 + 12.0 * c, pitch, [0.35 * pitch, half])?;
                return Ok((foot, 0.5 * share * pitch));
            }
            let round = 8.0 + 6.0 * a;
            let kind = if i % 2 == 0 {
                FlangePipe::Bent
            } else {
                FlangePipe::Straight
            };
            let ends = [(0.5 + 0.5 * b) * round, (1.0 + c) * round];
            Ok((oval_on_flange(round, ends, kind)?, 0.4 * share * round))
        })
        .collect()
}

impl Crotch {
    /// How far a round here may be off its ball
    ///
    /// A ball that is almost wedged in moves by a lot when facets are 0.01 mm off
    pub fn slack(&self, radius: f64) -> Result<f64, CaseError> {
        let wider = self.rounded(1.4 * radius, Tolerance::STANDARD);
        Ok(if wider.is_err() {
            0.06
        } else {
            0.025 + 0.004 * radius
        })
    }

    /// What is wrong with the refusal of a radius: it has to have a largest one that works, at a
    /// place on the edge
    pub fn room_faults(&self, radius: f64) -> Result<Vec<String>, CaseError> {
        let case = self.case(radius)?;
        let edges = case.solid.edges_at(&self.places)?;
        let room = case
            .solid
            .fillet_room(&edges, radius, Tolerance::STANDARD)?;
        let FilletRoom::Limited { radius: least, at } = room else {
            return Ok(vec!["refused although there is room".into()]);
        };
        let mut out = Vec::new();
        let away = self.ground.distance_to(at).max(self.stem.distance_to(at));
        if away.is_nan() || away > 0.02 {
            out.push(format!("no room at a place {away} mm off the edge"));
        }
        if least.is_nan() || least >= radius {
            out.push(format!("no room, but for {least}"));
        }
        self.rounded(least, Tolerance::STANDARD)?;
        let less = self.rounded(0.8 * least, Tolerance::STANDARD)?;
        let fault = match self.beside_way(&less, 0.8 * least) {
            Some(b) => b.fault(),
            None => {
                let (off, _) = self.off_the_ball(&less, 0.8 * least);
                (off > 0.06).then(|| format!("is {off} mm off its balls"))
            }
        };
        out.extend(fault.map(|f| format!("a round of 0.8 times {least} {f}")));
        Ok(out)
    }
}

/// A round post that is cut off by a flat wall, with a round at each of both
#[derive(Clone, Copy, Debug)]
pub struct CutPost {
    /// The radius of the post
    pub post: f64,
    /// Where the wall stands at the foot
    pub at: f64,
    /// How many degrees the wall leans over the foot, or away from it when negative
    pub lean: f64,
    /// The radius at the foot of the wall
    pub on_flat: f64,
    /// The radius at the foot of the post
    pub on_arc: f64,
}

/// How high the posts stand
const HEIGHT: f64 = 14.0;

impl CutPost {
    fn random(d: &mut Dice) -> Self {
        let post = d.between(4.0, 14.0);
        Self {
            post,
            at: post * d.between(-0.85, 0.85),
            lean: if d.one_in(2) {
                0.0
            } else {
                d.between(-20.0, 20.0)
            },
            on_flat: d.between(0.4, 4.0),
            on_arc: d.between(0.4, 4.0),
        }
    }

    /// The posts of a seed
    pub fn row(seed: u64, count: usize) -> Vec<Self> {
        let mut d = Dice::new(seed);
        (0..count).map(|_| Self::random(&mut d)).collect()
    }

    fn standing(&self) -> Result<Solid, ShapeError> {
        let post = cylinder(self.post, HEIGHT, RoundOptions::default())?;
        let wide = 200.0;
        let wall = block(
            v3(wide, wide, wide),
            BoxPosition::Center(v3(0.5 * wide, 0.0, 0.0)),
        )?
        .moved(
            Affine::turn(
                self.lean,
                Axis {
                    through: ORIGIN,
                    direction: Direction::Y,
                },
            )
            .then(Affine::shift(v3(self.at, 0.0, 0.0))),
        )?;
        let slab = block(v3(60.0, 60.0, 5.0), BoxPosition::Center(v3(0.0, 0.0, -2.5)))?;
        slab.union(&post.cut(&wall)?)
    }

    /// The post on its slab, with the rounds to make
    pub fn case(&self) -> Result<EdgeCase, CaseError> {
        Ok(EdgeCase {
            name: format!("{self:?}"),
            solid: self.standing()?,
            places: vec![v3(self.at, 0.0, 0.0), v3(-self.post, 0.0, 0.0)],
            work: EdgeWork::Each(vec![self.on_flat, self.on_arc]),
        })
    }

    /// Places of a result in the air over its foot or in the material below it, with how far they
    /// are off the exact surface in mm
    ///
    /// Both rounds are known exactly, and where they meet the lower one counts
    pub fn places_off(&self, made: &Solid) -> Vec<(V3, f64)> {
        made.places()
            .flat_map(|[a, b, c]| [a, b, c, (a + b + c) * (1.0 / 3.0)])
            .filter(|p| p.z > 1e-6 && p.z < HEIGHT - 0.01)
            .map(|p| {
                let flat = air_at_foot(p.x - self.at, p.z, self.lean, self.on_flat);
                let arc = air_at_foot(hypot(p.x, p.y) - self.post, p.z, 0.0, self.on_arc);
                (p, flat.max(arc).abs())
            })
            .collect()
    }
}

/// How far a place lies in the air between a floor and a wall that leans over it, with a round in
/// the corner. `x` counts from the foot of the wall
fn air_at_foot(x: f64, height: f64, lean: f64, radius: f64) -> f64 {
    let lean = lean * PI / 180.0;
    let (over, up) = (sin(lean), cos(lean));
    let from_wall = x * up - height * over;
    // the ball touches the floor and the wall this far from the corner
    let contact = radius / tan(PI / 4.0 - lean / 2.0);
    let along_wall = x * over + height * up;
    if x < contact && along_wall < contact {
        radius - hypot(contact - x, radius - height)
    } else {
        from_wall.min(height)
    }
}
