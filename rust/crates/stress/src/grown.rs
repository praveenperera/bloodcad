//! Families of parts that come from fields: offsets, shells, joints on a grid, implicit shapes,
//! lattices, sweeps, repaired meshes, thin bars and blends

mod judge;

use std::f64::consts::PI;

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{
    Affine, Axis, Blend, BoxPosition, FieldError, Graded, Implicit, LatticeSurface, LatticeWall,
    Mesh, ORIGIN, PathEnds, Ramp, RingOptions, RoundOptions, Sampling, Solid, ThinParts, V3, block,
    cone, cylinder, sphere, v3, voxel_cut, voxel_intersect, voxel_union,
};

use crate::dice::Dice;
use crate::truth::Truth;

pub use judge::{GrownVerdict, Wrong, grown_judge};

/// A family of such parts
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grown {
    /// Turned solids grown, shrunk and hollowed
    Offsets,
    /// Two turned solids joined, cut and kept on a grid
    Mixes,
    /// Formulas of a few shapes, joined and cut with and without a smooth seam
    Formulas,
    /// Walls and struts that repeat, inside of a solid
    Lattices,
    /// Profiles along a path with corners
    Sweeps,
    /// The triangles of two solids that cross, as one broken mesh
    Repairs,
    /// Bars of any thickness in any direction on a block or cut out of it
    Bars,
    /// Solids joined with a filled seam
    Blends,
}

/// What an operation gave, and what it should have given
#[derive(Debug)]
pub struct Trial {
    /// The word for the operation
    pub name: &'static str,
    /// What came out
    pub made: Result<Solid, FieldError>,
    /// The exact shape, if the judge knows it
    pub truth: Option<Truth>,
}

impl Grown {
    /// All of them
    pub const ALL: [Self; 8] = [
        Self::Offsets,
        Self::Mixes,
        Self::Formulas,
        Self::Lattices,
        Self::Sweeps,
        Self::Repairs,
        Self::Bars,
        Self::Blends,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Offsets => "offsets",
            Self::Mixes => "mixes",
            Self::Formulas => "formulas",
            Self::Lattices => "lattices",
            Self::Sweeps => "sweeps",
            Self::Repairs => "repairs",
            Self::Bars => "bars",
            Self::Blends => "blends",
        }
    }

    /// Makes the parts of a seed. Fails where the kernel refuses what goes in
    pub fn trials(self, seed: u64) -> Result<Vec<Trial>, FieldError> {
        let mut d = Dice::new(seed);
        match self {
            Self::Offsets => offsets(&mut d),
            Self::Mixes => mixes(&mut d),
            Self::Formulas => formulas(&mut d),
            Self::Lattices => lattices(&mut d),
            Self::Sweeps => sweeps(&mut d),
            Self::Repairs => repairs(&mut d),
            Self::Bars => bars(&mut d),
            Self::Blends => blends(&mut d),
        }
    }
}

/// A box, cylinder, ball or cone of random size around the origin. Whole sizes let some faces lie
/// in one plane
fn some_solid(d: &mut Dice, whole: bool) -> Result<Solid, FieldError> {
    let (a, b, c) = (
        d.between(4.0, 14.0),
        d.between(4.0, 14.0),
        d.between(4.0, 20.0),
    );
    let even = |x: f64| if whole { 2.0 * (x / 2.0).round() } else { x };
    let (a, b, c) = (even(a), even(b), even(c));
    let centered = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    Ok(match d.pick(4) {
        0 => block(v3(a, b, c), BoxPosition::Center(ORIGIN))?,
        1 => cylinder(a / 2.0, c, centered)?,
        2 => sphere(a / 2.0 + 1.0, RingOptions::default())?,
        _ => cone(a / 2.0 + 1.0, b / 4.0, c, centered)?,
    })
}

fn turned_solid(d: &mut Dice) -> Result<Solid, FieldError> {
    let s = some_solid(d, false)?;
    Ok(s.moved(d.turn())?)
}

fn cells(size: f64) -> Result<Sampling, FieldError> {
    Sampling::cell(size)
}

fn offsets(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let s = turned_solid(d)?;
    let cell = cells(d.between(0.4, 0.9))?;
    let out = d.between(0.3, 3.0);
    let less = d.between(0.3, 2.0);
    let wall = d.between(1.0, 2.5);
    let truth = Truth::solid(&s);
    Ok(vec![
        Trial {
            name: "same",
            made: s.to_field(cell).and_then(|f| f.to_solid()),
            truth: Some(truth.clone()),
        },
        Trial {
            name: "grown",
            made: s.voxel_offset(out, cell),
            truth: Some(truth.grown(out)),
        },
        Trial {
            name: "shrunk",
            made: s.voxel_offset(-less, cell),
            truth: Some(truth.grown(-less)),
        },
        Trial {
            name: "hollow",
            made: s.voxel_shell(wall, cell),
            truth: Some(truth.without(&truth.grown(-wall))),
        },
    ])
}

fn mixes(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let p = turned_solid(d)?;
    let q = turned_solid(d)?.moved(Affine::shift(d.shift(6.0)))?;
    let cell = cells(d.between(0.4, 0.9))?;
    let (in_p, in_q) = (Truth::solid(&p), Truth::solid(&q));
    Ok(vec![
        Trial {
            name: "union",
            made: voxel_union(&p, &q, cell),
            truth: Some(in_p.with(&in_q)),
        },
        Trial {
            name: "cut",
            made: voxel_cut(&p, &q, cell),
            truth: Some(in_p.without(&in_q)),
        },
        Trial {
            name: "intersect",
            made: voxel_intersect(&p, &q, cell),
            truth: Some(in_p.shared(&in_q)),
        },
    ])
}

/// A shape by its formula, and the same one by a formula of the judge
type Formula = (Implicit, Truth);

fn some_formula(d: &mut Dice) -> Result<Formula, FieldError> {
    let (a, b, c) = (
        d.between(4.0, 12.0),
        d.between(4.0, 12.0),
        d.between(4.0, 12.0),
    );
    let size = v3(a, b, c);
    Ok(match d.pick(7) {
        0 => (Implicit::sphere(a / 2.0)?, Truth::ball(a / 2.0)),
        1 => (Implicit::block(size)?, Truth::block(size)),
        2 => {
            let round = d.between(0.5, 1.5);
            let inner = size - v3(2.0 * round, 2.0 * round, 2.0 * round);
            (
                Implicit::rounded_block(size, round)?,
                Truth::block(inner).grown(round),
            )
        }
        3 => (
            Implicit::cylinder(a / 2.0, c)?,
            Truth::turned(&[
                [0.0, -c / 2.0],
                [a / 2.0, -c / 2.0],
                [a / 2.0, c / 2.0],
                [0.0, c / 2.0],
            ]),
        ),
        4 => {
            let from = d.shift(5.0);
            let to = d.shift(5.0);
            (
                Implicit::capsule(from, to, a / 4.0)?,
                Truth::path(&[from, to]).grown(a / 4.0),
            )
        }
        5 => (
            Implicit::torus(a / 2.0, b / 8.0)?,
            Truth::ring(a / 2.0).grown(b / 8.0),
        ),
        _ => (
            Implicit::cone(a / 2.0, c)?,
            Truth::turned(&[[0.0, -c / 2.0], [a / 2.0, -c / 2.0], [0.0, c / 2.0]]),
        ),
    })
}

fn formulas(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let (mut shape, mut truth) = some_formula(d)?;
    for _ in 0..1 + d.pick(3) {
        let (other, true_other) = some_formula(d)?;
        let place = d.place(5.0);
        let (other, true_other) = (other.moved(place)?, true_other.moved(place));
        let blend = d.between(0.5, 3.0);
        (shape, truth) = match d.pick(6) {
            0 => (shape.union(&other), truth.with(&true_other)),
            1 => (
                shape.smooth_union(&other, blend)?,
                truth.smoothly_with(&true_other, blend),
            ),
            2 => (shape.cut(&other), truth.without(&true_other)),
            3 => (
                shape.smooth_cut(&other, blend)?,
                truth.smoothly_shared(&true_other.outside(), blend),
            ),
            4 => (shape.intersect(&other), truth.shared(&true_other)),
            _ => (
                shape.smooth_intersect(&other, blend)?,
                truth.smoothly_shared(&true_other, blend),
            ),
        };
    }
    let by = d.between(-1.0, 2.0);
    let half = d.between(0.6, 1.2);
    let cell = d.between(0.3, 0.7);
    let (shape, truth) = match d.pick(4) {
        0 => (shape.offset(by)?, truth.grown(by)),
        1 => (shape.onion(half)?, truth.skin(half)),
        _ => (shape, truth),
    };
    Ok(vec![
        Trial {
            name: "fine",
            made: shape.to_solid(cells(cell)?),
            truth: Some(truth.clone()),
        },
        Trial {
            name: "coarse",
            made: shape.to_solid(Sampling::across(24)?),
            truth: Some(truth),
        },
    ])
}

fn lattices(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let part = turned_solid(d)?;
    let surface = [
        LatticeSurface::Gyroid,
        LatticeSurface::SchwarzP,
        LatticeSurface::Diamond,
    ][d.row(3)];
    let period = d.between(5.0, 10.0);
    let cell = cells(d.between(0.3, 0.5))?;
    let skin = d.between(0.8, 1.6);
    let first = d.between(0.9, 1.6);
    let last = d.between(0.9, 1.6);
    let ramp = Ramp {
        from: -5.0,
        to: 5.0,
        first,
        last,
    };
    let wall = match d.pick(3) {
        0 => LatticeWall::mm(first)?,
        1 => LatticeWall::Thick(Graded::along(Axis::default(), ramp)?),
        _ => LatticeWall::Level(Graded::constant(first)?),
    };
    let level = match &wall {
        LatticeWall::Level(_) => Some(first),
        LatticeWall::Thick(_) => None,
    };
    let walls = Implicit::lattice(surface, &Graded::constant(period)?, &wall)?;
    let struts = Implicit::struts(period, &Graded::constant(last / 2.0)?)?;
    let truth = Truth::solid(&part);
    let bars = Truth::struts(period).grown(last / 2.0);
    let true_walls = level.map(|level| Truth::periodic(surface, period, level));
    Ok(vec![
        Trial {
            name: "walls",
            made: part.latticed(&walls, cell),
            truth: true_walls.as_ref().map(|walls| truth.shared(walls)),
        },
        Trial {
            name: "filled",
            made: part.infilled(&walls, skin, cell),
            truth: true_walls.map(|walls| truth.shared(&walls.with(&truth.grown(-skin).outside()))),
        },
        Trial {
            name: "struts",
            made: part.latticed(&struts, cell),
            truth: Some(truth.shared(&bars)),
        },
    ])
}

fn sweeps(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let count = 2 + d.pick(4);
    let path: Vec<V3> = (0..count).map(|_| d.shift(10.0)).collect();
    let ends = if d.pick(3) == 0 {
        PathEnds::Closed
    } else {
        PathEnds::Open
    };
    let radius = d.between(1.0, 2.5);
    let wide = d.between(2.0, 5.0);
    let high = d.between(2.0, 5.0);
    let cell = cells(d.between(0.4, 0.8))?;
    let mut line = path.clone();
    if ends == PathEnds::Closed {
        line.push(path[0]);
    }
    let with = |profile: Implicit| {
        Implicit::sweep(&path, &profile, ends).and_then(|swept| swept.to_solid(cell))
    };
    Ok(vec![
        Trial {
            name: "round",
            made: with(Implicit::sphere(radius)?),
            // the flat ends of an open path cut the ball off, which the judge leaves out
            truth: (ends == PathEnds::Closed).then(|| Truth::path(&line).grown(radius)),
        },
        Trial {
            name: "square",
            made: with(Implicit::block(v3(wide, high, 1.0))?),
            truth: None,
        },
    ])
}

fn repairs(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let p = turned_solid(d)?;
    let q = turned_solid(d)?.moved(Affine::shift(d.shift(6.0)))?;
    let cell = cells(d.between(0.5, 0.9))?;
    let both: Vec<[V3; 3]> = p.places().chain(q.places()).collect();
    let mesh = Mesh::from_places(&both)?;
    let truth = Truth::solid(&p).with(&Truth::solid(&q));
    Ok(vec![
        Trial {
            name: "refuse",
            made: mesh.voxel_repair(cell, ThinParts::Refuse),
            truth: Some(truth.clone()),
        },
        Trial {
            name: "leave-out",
            made: mesh.voxel_repair(cell, ThinParts::LeaveOut),
            truth: Some(truth),
        },
    ])
}

fn bars(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let cell = 0.8;
    let wide = cell * d.between(0.1, 3.0);
    let high = cell * d.between(0.1, 3.0);
    let turn = Affine::turn_y(d.between(0.0, 90.0));
    let turn = turn.then(Affine::turn_z(d.between(0.0, 360.0)));
    let turn = turn.then(Affine::shift(v3(
        d.between(0.0, 1.0),
        d.between(0.0, 1.0),
        0.0,
    )));
    let low = v3(-wide / 2.0, -high / 2.0, 0.0);
    let square = block(v3(wide, high, 13.0), BoxPosition::Corner(low))?.moved(turn)?;
    let round = cylinder(wide / 2.0, 13.0, RoundOptions::default())?.moved(turn)?;
    let body = block(v3(9.0, 9.0, 9.0), BoxPosition::Center(ORIGIN))?;
    let trial = |name, part: Result<Solid, _>| {
        let part: Result<Solid, FieldError> = part.map_err(FieldError::from);
        let truth = part.as_ref().ok().map(Truth::solid);
        let grid = cells(cell)?;
        Ok(Trial {
            name,
            made: part.and_then(|part| part.to_field(grid)?.to_solid()),
            truth,
        })
    };
    [
        trial("square-bar", body.union(&square)),
        trial("round-bar", body.union(&round)),
        trial("square-hole", body.cut(&square)),
        trial("round-hole", body.cut(&round)),
    ]
    .into_iter()
    .collect()
}

fn blends(d: &mut Dice) -> Result<Vec<Trial>, FieldError> {
    let is_turned = d.pick(2) == 0;
    let mut p = some_solid(d, !is_turned)?;
    let q = some_solid(d, !is_turned)?;
    let shift = d.shift(6.0);
    let (q, at) = if is_turned {
        p = p.moved(d.turn())?;
        (q.moved(d.turn())?, shift)
    } else {
        (q, v3(shift.x.round(), shift.y.round(), 0.0))
    };
    let q = q.moved(Affine::shift(at))?;
    // every other one gets an inner corner
    if d.pick(2) == 1 {
        let more = some_solid(d, !is_turned)?.moved(Affine::shift(v3(at.y, -at.x, 0.0)))?;
        p = p.union(&more)?;
    }
    let radius = d.between(1.5, 4.0);
    let how = Blend {
        cell: Some(radius / 5.0),
        ..Blend::of(radius)
    };
    Ok(vec![Trial {
        name: "blend",
        made: p.blend(&q, how),
        truth: Some(Truth::blend(&p, &q, radius)),
    }])
}

/// The number that a formula of a repeating surface has at a place, from its angles in radians
pub(crate) fn periodic_value(surface: LatticeSurface, period: f64, p: V3) -> f64 {
    let angle = |x: f64| sin_cos(2.0 * PI * x / period);
    let ((sx, cx), (sy, cy), (sz, cz)) = (angle(p.x), angle(p.y), angle(p.z));
    match surface {
        LatticeSurface::Gyroid => sx * cy + sy * cz + sz * cx,
        LatticeSurface::SchwarzP => cx + cy + cz,
        LatticeSurface::Diamond => sx * sy * sz + sx * cy * cz + cx * sy * cz + cx * cy * sz,
    }
}
