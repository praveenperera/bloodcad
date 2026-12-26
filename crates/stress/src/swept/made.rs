//! Random prisms, holes, posts, bent paths, threads, drafts, sums and laps

use std::f64::consts::PI;

use feruscad_kernel::trig::{sin_cos, sin_cos_degrees};
use feruscad_kernel::{
    Affine, Affine2, BoxPosition, CornerJoin, Direction, Drawing, ExtrudeOptions, FaceReach,
    Halves, Hand, HullError, InspectError, LapError, LapGaps, LapPieces, LapSpec, Loop, ORIGIN,
    OffsetError, Plane, PointId, Profile, PunchOptions, RidgeOptions, RingOptions, RoundOptions,
    ScaleLaw, ShapeError, Sheet, Solid, SweepError, SweepFrame, SweepOptions, Table, ThreadOptions,
    ThreadSize, Tolerance, TurnOptions, V3, Wire, block, cylinder, extrude_beveled, extrude_shaped,
    sphere, sweep, thread_cutter, thread_ridge, threaded_rod, v3,
};

use super::cases::mixed_outline;
use crate::dice::Dice;

/// A family of random shapes that no judge measures. Both engines have to agree on them
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    /// Prisms that twist, lean and change their size, and beveled ones
    Prisms,
    /// Holes with leaning walls in a block
    Punches,
    /// Prisms that end on a ball or on a block that leans
    Posts,
    /// Bars along bent paths, paths of functions and screw lines
    Paths,
    /// Rods, cutters and ridges
    Threads,
    /// Blocks and posts whose sides lean for a mold
    Drafts,
    /// Minkowski sums, hulls, halves and polyhedra
    Sums,
    /// Flat and bent walls in two pieces
    Laps,
}

impl Made {
    /// All families
    pub const ALL: [Self; 8] = [
        Self::Prisms,
        Self::Punches,
        Self::Posts,
        Self::Paths,
        Self::Threads,
        Self::Drafts,
        Self::Sums,
        Self::Laps,
    ];

    /// What the command line calls it
    pub fn name(self) -> &'static str {
        match self {
            Self::Prisms => "prisms",
            Self::Punches => "punches",
            Self::Posts => "posts",
            Self::Paths => "paths",
            Self::Threads => "threads",
            Self::Drafts => "drafts",
            Self::Sums => "sums",
            Self::Laps => "laps",
        }
    }

    /// The shapes of a seed, one after the other, or why a step refuses one
    pub fn shapes(self, seed: u64) -> Result<Vec<Result<Solid, Refusal>>, Refusal> {
        let mut dice = Dice::new(seed);
        let dice = &mut dice;
        match self {
            Self::Prisms => prisms(dice),
            Self::Punches => punches(dice),
            Self::Posts => posts(dice),
            Self::Paths => paths(dice),
            Self::Threads => Ok(threads(dice)),
            Self::Drafts => drafts(dice),
            Self::Sums => sums(dice),
            Self::Laps => laps(dice),
        }
    }
}

/// Why a step refuses
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// A shape of the core
    Shape(ShapeError),
    /// A sweep, thread or post
    Sweep(SweepError),
    /// A draft
    Offset(OffsetError),
    /// A hull or a sum
    Hull(HullError),
    /// A lap
    Lap(LapError),
    /// A face that is not where it should be
    Faces,
}

impl From<ShapeError> for Refusal {
    fn from(e: ShapeError) -> Self {
        Self::Shape(e)
    }
}

impl From<SweepError> for Refusal {
    fn from(e: SweepError) -> Self {
        Self::Sweep(e)
    }
}

impl From<OffsetError> for Refusal {
    fn from(e: OffsetError) -> Self {
        Self::Offset(e)
    }
}

impl From<HullError> for Refusal {
    fn from(e: HullError) -> Self {
        Self::Hull(e)
    }
}

impl From<LapError> for Refusal {
    fn from(e: LapError) -> Self {
        Self::Lap(e)
    }
}

impl From<InspectError> for Refusal {
    fn from(_: InspectError) -> Self {
        Self::Faces
    }
}

type Shapes = Result<Vec<Result<Solid, Refusal>>, Refusal>;

/// A value for one in two seeds, and another one for the rest
fn sometimes(dice: &mut Dice, low: f64, high: f64, plain: f64) -> f64 {
    let is_used = dice.one_in(2);
    let drawn = dice.between(low, high);
    if is_used { drawn } else { plain }
}

fn prisms(dice: &mut Dice) -> Shapes {
    let holed = dice.one_in(4);
    let profile = mixed_outline(dice, 16.0, holed)?;
    let down = dice.one_in(4);
    let height = dice.between(4.0, 40.0);
    let options = ExtrudeOptions {
        twist: sometimes(dice, -300.0, 300.0, 0.0),
        end_scale: sometimes(dice, 0.3, 2.0, 1.0),
        law: if dice.one_in(2) {
            ScaleLaw::SCurve
        } else {
            ScaleLaw::Linear
        },
        taper: sometimes(dice, -20.0, 20.0, 0.0),
        back: sometimes(dice, 0.0, 10.0, 0.0),
        tolerance: Tolerance::STANDARD,
    };
    let bevel = dice.between(0.1, 2.5);
    let shaped = extrude_shaped(&profile, if down { -height } else { height }, &options);
    let beveled = extrude_beveled(&profile, height, bevel, Tolerance::STANDARD);
    Ok(vec![
        shaped.map_err(Refusal::from),
        beveled.map_err(Refusal::from),
    ])
}

/// A random drawing on a plane, with one or two outlines
fn sheet(dice: &mut Dice, size: f64, plane: Plane) -> Result<Sheet, ShapeError> {
    let holed = dice.one_in(4);
    let first = mixed_outline(dice, size, holed)?;
    let second = mixed_outline(dice, size, false)?;
    let second = second.moved(Affine2::shift(2.0 * size, 0.0))?;
    let one: Drawing = first.into();
    let both = if dice.one_in(3) {
        one.join(&second.into())?
    } else {
        one
    };
    Ok(both.on(plane))
}

fn punches(dice: &mut Dice) -> Shapes {
    let size = v3(80.0, 60.0, dice.between(4.0, 25.0));
    let whole = block(size, BoxPosition::Corner(v3(-25.0, -30.0, 0.0)))?;
    let lean = dice.between(-0.2, 0.2);
    let top = Plane::new(
        v3(0.0, 0.0, size.z + dice.between(0.0, 3.0)),
        Direction::X,
        Direction::new(v3(0.0, lean, 1.0))?,
    )?;
    let sheet = sheet(dice, 14.0, top)?;
    let through = dice.one_in(2);
    let depth = dice.between(1.0, 15.0);
    let options = PunchOptions {
        depth: (!through).then_some(depth),
        draft: sometimes(dice, -25.0, 25.0, 0.0),
        join: [CornerJoin::Round, CornerJoin::Bevel, CornerJoin::Miter][dice.row(3)],
        tolerance: Tolerance::STANDARD,
    };
    Ok(vec![whole.punch(&sheet, &options).map_err(Refusal::from)])
}

fn posts(dice: &mut Dice) -> Shapes {
    let place = dice.turn();
    let over = Affine::shift(v3(
        dice.between(-5.0, 5.0),
        dice.between(-5.0, 5.0),
        dice.between(35.0, 60.0),
    ));
    let roof = if dice.one_in(2) {
        sphere(dice.between(14.0, 34.0), RingOptions::default())?
    } else {
        block(v3(50.0, 40.0, 24.0), BoxPosition::Center(ORIGIN))?
    };
    let roof = roof.moved(place.then(over))?;
    let ground = Plane::new(ORIGIN, Direction::X, Direction::Z)?;
    let sheet = sheet(dice, 7.0, ground)?;
    let into = dice.between(-1.0, 1.0);
    let made = sheet.extrude_to(&roof, into, Tolerance::STANDARD);
    Ok(vec![made.map_err(Refusal::from)])
}

fn paths(dice: &mut Dice) -> Shapes {
    let bar = Profile::new(Loop::circle(dice.between(1.0, 4.0))?)?;
    let options = SweepOptions::default();
    let along = |path: Result<Wire, Refusal>| {
        path.and_then(|path| sweep(&bar, &path, &options).map_err(Refusal::from))
    };
    let mut corners = vec![ORIGIN];
    for _ in 0..2 + dice.row(4) {
        let by = dice.shift(30.0);
        corners.push(corners[corners.len() - 1] + by);
    }
    if dice.one_in(4) {
        corners.push(ORIGIN);
    }
    let bent = Wire::bent(&corners, dice.between(2.0, 12.0)).map_err(Refusal::from);
    let (wide, high, turns) = (
        dice.between(5.0, 30.0),
        dice.between(20.0, 80.0),
        dice.between(0.2, 2.0),
    );
    let drawn = Wire::along(0.0, 1.0, Tolerance::STANDARD, |t| {
        let (s, c) = sin_cos(2.0 * PI * turns * t);
        v3(wide * c, wide * s * (1.0 + t), high * t * t)
    });
    let (pitch, radius) = (dice.between(6.0, 20.0), dice.between(5.0, 30.0));
    let hand = if dice.one_in(2) {
        Hand::Left
    } else {
        Hand::Right
    };
    let climb = pitch * dice.between(0.3, 3.0);
    let helix = Wire::helix(pitch, climb, radius, hand, TurnOptions::default());
    let ramp = helix.map_err(Refusal::from).and_then(|path| {
        let upright = SweepOptions {
            frame: SweepFrame::Upright(Direction::Z),
            ..SweepOptions::default()
        };
        sweep(&bar, &path, &upright).map_err(Refusal::from)
    });
    Ok(vec![along(bent), along(drawn.map_err(Refusal::from)), ramp])
}

fn threads(dice: &mut Dice) -> Vec<Result<Solid, Refusal>> {
    let pitch = dice.between(0.8, 4.0);
    let size = ThreadSize {
        diameter: pitch * dice.between(3.0, 12.0),
        pitch,
        length: pitch * dice.between(0.8, 6.0),
        clearance: dice.between(0.0, 0.5),
    };
    let hand = if dice.one_in(2) {
        Hand::Left
    } else {
        Hand::Right
    };
    let own_depth = dice.one_in(3);
    let depth = pitch * dice.between(0.2, 0.7);
    let options = ThreadOptions {
        crest: dice.between(0.05, 0.3),
        root: dice.between(0.05, 0.3),
        depth: own_depth.then_some(depth),
        hand,
        lead_in: dice.one_in(2),
        tolerance: Tolerance::STANDARD,
    };
    let is_plain = dice.one_in(2);
    let half_width = pitch * dice.between(0.1, 0.35);
    let ridge = RidgeOptions {
        depth: own_depth.then_some(depth),
        half_width: (!is_plain).then_some(half_width),
        crest: dice.between(0.0, 0.1) * pitch,
        hand,
        inward: dice.one_in(2),
        tolerance: Tolerance::STANDARD,
    };
    vec![
        threaded_rod(size, &options).map_err(Refusal::from),
        thread_cutter(size, &options).map_err(Refusal::from),
        thread_ridge(size.diameter / 2.0, pitch, size.length, &ridge).map_err(Refusal::from),
    ]
}

fn drafts(dice: &mut Dice) -> Shapes {
    let size = v3(
        dice.between(20.0, 50.0),
        dice.between(20.0, 50.0),
        dice.between(5.0, 20.0),
    );
    let base = block(
        size,
        BoxPosition::Corner(v3(-size.x / 2.0, -size.y / 2.0, 0.0)),
    )?;
    let radius = dice.between(3.0, 9.0);
    let options = RoundOptions {
        at: v3(0.0, 0.0, size.z / 2.0),
        ..RoundOptions::default()
    };
    let part = if dice.one_in(3) {
        base.cut(&cylinder(radius, size.z, options)?)?
    } else {
        base.union(&cylinder(radius, size.z, options)?)?
    };
    let low = size.z / 4.0;
    let sides = [
        v3(size.x / 2.0, 0.0, low),
        v3(-size.x / 2.0, 0.0, low),
        v3(0.0, size.y / 2.0, low),
        v3(0.0, -size.y / 2.0, low),
    ];
    let count = 1 + dice.row(4);
    let faces = part.faces_at(&sides[..count], FaceReach::Smooth)?;
    let neutral = Plane::new(
        v3(0.0, 0.0, dice.between(0.0, size.z)),
        Direction::X,
        Direction::Z,
    )?;
    let degrees = dice.between(-20.0, 20.0);
    Ok(vec![
        part.draft(&faces, neutral, degrees).map_err(Refusal::from),
    ])
}

/// A block or a coarse cylinder that points anywhere
fn any_shape(dice: &mut Dice, large: f64) -> Result<Solid, ShapeError> {
    let place = dice.turn();
    let options = RoundOptions {
        tolerance: Tolerance::new(0.3, 30.0)?,
        ..RoundOptions::default()
    };
    let s = if dice.one_in(2) {
        block(
            v3(large, large * dice.between(0.3, 1.0), large * 0.4),
            BoxPosition::Center(ORIGIN),
        )?
    } else {
        cylinder(large / 2.0, large * dice.between(0.3, 1.0), options)?
    };
    s.moved(place)
}

fn sums(dice: &mut Dice) -> Shapes {
    let (one, other, tool) = (
        any_shape(dice, 20.0)?,
        any_shape(dice, 14.0)?,
        any_shape(dice, 3.0)?,
    );
    let other = other.moved(Affine::shift(dice.shift(8.0)))?;
    let rough = one.union(&other)?;
    let way = Direction::new(dice.shift(1.0) + v3(0.0, 0.0, 1.5))?;
    let by = Plane::new(dice.shift(6.0), Direction::X, way)?;
    let Halves { front, back } = rough.halved(by)?;
    let corners: Table<PointId, V3> = [
        v3(0.0, 0.0, 0.0),
        v3(12.0, 0.0, 0.0),
        v3(12.0, 5.0, 0.0),
        v3(5.0, 5.0, 0.0),
        v3(5.0, 11.0, 0.0),
        v3(0.0, 11.0, 0.0),
    ]
    .into_iter()
    .collect();
    let height = v3(dice.between(-2.0, 2.0), 1.0, dice.between(2.0, 9.0));
    let points: Table<PointId, V3> = corners
        .iter()
        .copied()
        .chain(corners.iter().map(|&p| p + height))
        .collect();
    let ids: Vec<PointId> = points.ids().collect();
    let mut faces = vec![ids[..6].iter().rev().copied().collect(), ids[6..].to_vec()];
    faces.extend((0..6).map(|i| {
        let next = (i + 1) % 6;
        vec![ids[i], ids[next], ids[next + 6], ids[i + 6]]
    }));
    let mut out = vec![
        one.minkowski(&tool).map_err(Refusal::from),
        rough.minkowski(&tool).map_err(Refusal::from),
        Solid::hull_of([&one, &other]).map_err(Refusal::from),
        Solid::polyhedron(&points, &faces, 1e-4).map_err(Refusal::from),
    ];
    out.extend([front, back].into_iter().flatten().map(Ok));
    Ok(out)
}

/// The plane through the z axis at an angle, which looks the way that angles grow
fn radial(degrees: f64) -> Result<Plane, ShapeError> {
    let (s, c) = sin_cos_degrees(degrees);
    Plane::new(ORIGIN, Direction::Z, Direction::new(v3(-s, c, 0.0))?)
}

fn laps(dice: &mut Dice) -> Shapes {
    let wall = dice.between(2.0, 5.0);
    let long = dice.between(4.0, 14.0);
    let thickness = wall * dice.between(0.3, 0.5);
    let gaps = LapGaps {
        clearance: dice.between(0.1, 0.3),
        cut: dice.between(0.1, 0.5),
        tip: dice.between(0.1, 0.5),
    };
    let is_other_side = dice.one_in(2);
    let is_flat = dice.one_in(2);
    let radius = dice.between(15.0, 50.0);
    let (part, place, at, end) = if is_flat {
        let part = block(
            v3(60.0, 20.0, wall),
            BoxPosition::Corner(v3(-30.0, -10.0, 0.0)),
        )?;
        let across = |x: f64| Plane::new(v3(x, 0.0, 0.0), Direction::Z, Direction::X);
        let face = v3(3.0, 2.0, if is_other_side { 0.0 } else { wall });
        (part, face, across(0.0)?, across(long)?)
    } else {
        let height = 12.0;
        let tall = RoundOptions {
            at: v3(0.0, 0.0, -1.0),
            ..RoundOptions::default()
        };
        let tube = cylinder(radius, height, RoundOptions::default())?;
        let tube = tube.cut(&cylinder(radius - wall, height + 2.0, tall)?)?;
        let front = v3(4.0 * radius, 2.0 * radius, 20.0);
        let corner = BoxPosition::Corner(v3(-2.0 * radius, 0.0, -1.0));
        let part = tube.intersect(&block(front, corner)?)?;
        let turn = long / radius * 180.0 / PI;
        let face = if is_other_side { radius } else { radius - wall };
        // facets lie up to 0.01 mm inside of a circle
        let (sine, cosine) = sin_cos_degrees(60.0);
        let on_face = v3((face - 0.005) * cosine, (face - 0.005) * sine, height / 2.0);
        (part, on_face, radial(70.0)?, radial(70.0 + turn)?)
    };
    let faces = part.faces_at(&[place], FaceReach::Smooth)?;
    let made = part.split_lap(&LapSpec {
        at,
        end,
        faces: &faces,
        thickness,
        gaps,
        tolerance: Tolerance::STANDARD,
    });
    Ok(match made {
        Ok(LapPieces { back, front }) => vec![Ok(back), Ok(front)],
        Err(e) => vec![Err(e.into())],
    })
}
