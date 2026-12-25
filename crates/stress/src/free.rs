//! Families of free surfaces: grids of points and of control points, patches across loops, lofts
//! with guides, tips and directions, and the skins of sweeps

mod judge;
mod lofts;
mod patches;
mod sweeps;

use std::f64::consts::TAU;

use feruscad_kernel::trig::sin_cos_degrees;
use feruscad_kernel::{
    ControlOptions, FreePatch, FreeSurface, FreeformError, LineEnds, ORIGIN, Plane, PlaneName,
    ShapeError, Solid, SurfaceOptions, SurfaceSpot, SurfaceSweepError, Tolerance, V3, WallSide, v3,
};

use crate::dice::Dice;

pub use judge::{FreeVerdict, free_judge};
pub use lofts::{LoftPlan, Slice};
pub use patches::{Bowl, PatchPlan};
pub use sweeps::SweepPlan;

/// Facets for these shapes, in mm. Coarse, so that every place can be compared with each of them
pub const FREE_CHORD: f64 = 0.05;
/// How high the plane lies that blocks stand on
const FLOOR: f64 = -60.0;

/// A family of free surfaces
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Free {
    /// An open sheet through points
    Sheet,
    /// A tube through points, open at both ends
    Ring,
    /// Rings that end in one point
    Dome,
    /// A ring of rings
    Torus,
    /// Control points of random degrees and weights, open or closed
    Pulled,
    /// A loop of lines, arcs and splines, with points inside
    Patch,
    /// A loop on a bowl or a saddle that the patch has to go on with
    Meeting,
    /// Outlines above each other, with guides, tips and directions
    Loft,
    /// Outlines along paths of every kind
    Swept,
    /// Outlines that change on their way, with every frame and kind of size
    Changing,
    /// Outlines that reach out to paths beside the way
    Guided,
}

impl Free {
    /// All of them
    pub const ALL: [Self; 11] = [
        Self::Sheet,
        Self::Ring,
        Self::Dome,
        Self::Torus,
        Self::Pulled,
        Self::Patch,
        Self::Meeting,
        Self::Loft,
        Self::Swept,
        Self::Changing,
        Self::Guided,
    ];

    /// The word for it on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Sheet => "sheet",
            Self::Ring => "ring",
            Self::Dome => "dome",
            Self::Torus => "torus",
            Self::Pulled => "pulled",
            Self::Patch => "patch",
            Self::Meeting => "meeting",
            Self::Loft => "loft",
            Self::Swept => "swept",
            Self::Changing => "changing",
            Self::Guided => "guided",
        }
    }

    /// What the shape of a seed is made from. Fails where the random numbers give no outline
    pub fn plan(self, d: &mut Dice) -> Result<Plan, ShapeError> {
        Ok(match self {
            Self::Sheet => Plan::Grid(GridPlan::through(Net::Sheet, d)),
            Self::Ring => Plan::Grid(GridPlan::through(Net::Tube, d)),
            Self::Dome => Plan::Grid(GridPlan::through(Net::Dome, d)),
            Self::Torus => Plan::Grid(GridPlan::through(Net::Torus, d)),
            Self::Pulled => Plan::Grid(GridPlan::pulled(d)),
            Self::Patch => Plan::Patch(PatchPlan::new(d)?),
            Self::Meeting => Plan::Patch(PatchPlan::on_a_bowl(d)?),
            Self::Loft => Plan::Loft(LoftPlan::new(d)?),
            Self::Swept => Plan::Sweep(SweepPlan::plain(d.roll())?),
            Self::Changing => Plan::Sweep(SweepPlan::changing(d.roll())?),
            Self::Guided => Plan::Sweep(SweepPlan::guided(d.roll())?),
        })
    }

    /// How thick the walls of this family may be, in mm
    fn thickness(self) -> [f64; 2] {
        match self {
            Self::Sheet | Self::Ring | Self::Dome | Self::Torus | Self::Pulled => [0.4, 6.0],
            Self::Patch | Self::Meeting => [0.4, 4.0],
            Self::Loft | Self::Swept | Self::Changing | Self::Guided => [0.4, 2.0],
        }
    }
}

/// What a random free shape is made from
#[derive(Clone, Debug)]
pub enum Plan {
    /// Rows of points
    Grid(GridPlan),
    /// A loop
    Patch(PatchPlan),
    /// Outlines
    Loft(LoftPlan),
    /// Outlines and a path
    Sweep(SweepPlan),
}

impl Plan {
    /// The surface of this plan
    pub fn skin(&self) -> Result<Skin, SurfaceSweepError> {
        Ok(match self {
            Self::Grid(plan) => Skin::Surface(plan.surface()?),
            Self::Patch(plan) => Skin::Patch(plan.patch()?),
            Self::Loft(plan) => Skin::Surface(plan.surface()?),
            Self::Sweep(plan) => Skin::Surface(plan.surface()?),
        })
    }
}

/// A free surface of either kind. Both give the same solids
#[derive(Clone, Debug)]
pub enum Skin {
    /// One with rows and columns
    Surface(FreeSurface),
    /// One across a loop
    Patch(FreePatch),
}

impl Skin {
    /// A wall along it
    pub fn wall(&self, wall: Wall) -> Result<Solid, FreeformError> {
        let Wall { thickness, side } = wall;
        match self {
            Self::Surface(s) => s.with_thickness(thickness, side, tolerance()),
            Self::Patch(p) => p.with_thickness(thickness, side, tolerance()),
        }
    }

    /// A block under it
    pub fn block(&self) -> Result<Solid, FreeformError> {
        let floor = Plane::named(PlaneName::Xy, FLOOR)?;
        match self {
            Self::Surface(s) => s.down_to(floor, tolerance()),
            Self::Patch(p) => p.down_to(floor, tolerance()),
        }
    }

    /// The solid inside of it
    pub fn filled(&self) -> Result<Solid, FreeformError> {
        match self {
            Self::Surface(s) => s.filled(tolerance()),
            Self::Patch(p) => p.filled(tolerance()),
        }
    }
}

/// The facets of all solids here
pub fn tolerance() -> Tolerance {
    Tolerance::new(FREE_CHORD, 20.0).expect("both numbers are in range")
}

/// The sizes of a wall
#[derive(Clone, Copy, Debug)]
pub struct Wall {
    /// How thick it is
    pub thickness: f64,
    /// On which side of the surface it lies
    pub side: WallSide,
}

impl Wall {
    /// The wall of a seed, drawn after its plan
    pub fn new(family: Free, d: &mut Dice) -> Self {
        let [least, most] = family.thickness();
        let thickness = d.between(least, most);
        let side = match d.pick(3) {
            0 => WallSide::Front,
            1 => WallSide::Back,
            _ => WallSide::Middle,
        };
        // the inside of a loft or a sweep is where its bends are tight
        let side = match family {
            Free::Loft | Free::Swept | Free::Changing | Free::Guided => WallSide::Back,
            _ => side,
        };
        Self { thickness, side }
    }

    /// Where its back and its front lie at a spot of the surface
    fn faces_at(self, spot: SurfaceSpot) -> [V3; 2] {
        let low = match self.side {
            WallSide::Front => 0.0,
            WallSide::Back => -self.thickness,
            WallSide::Middle => -self.thickness / 2.0,
        };
        [low, low + self.thickness].map(|by| spot.at + spot.front.vector() * by)
    }
}

/// The shape that the bumps of a grid are put on
#[derive(Clone, Copy, PartialEq, Eq)]
enum Net {
    Sheet,
    Tube,
    Dome,
    Torus,
}

impl Net {
    fn ends(self) -> SurfaceOptions {
        let [rows, columns] = match self {
            Self::Sheet => [LineEnds::Open, LineEnds::Open],
            Self::Tube | Self::Dome => [LineEnds::Ring, LineEnds::Open],
            Self::Torus => [LineEnds::Ring, LineEnds::Ring],
        };
        SurfaceOptions { rows, columns }
    }
}

/// How control points pull
#[derive(Clone, Debug)]
pub struct Pull {
    /// The degree within a row
    pub along: usize,
    /// The degree from row to row
    pub up: usize,
    /// The weight of each point
    pub weights: Vec<Vec<f64>>,
}

/// Rows of points with random bumps
#[derive(Clone, Debug)]
pub struct GridPlan {
    /// The points
    pub points: Vec<Vec<V3>>,
    /// Which lines are rings
    pub ends: SurfaceOptions,
    /// How the points pull the surface, which otherwise goes through them
    pub pull: Option<Pull>,
}

/// How many points a grid has and how far apart and how wild they are
struct Bumps {
    rows: usize,
    columns: usize,
    gap: f64,
    is_wild: bool,
}

impl Bumps {
    fn new(d: &mut Dice) -> Self {
        Self {
            rows: 3 + d.row(6),
            columns: 4 + d.row(7),
            gap: d.between(4.0, 15.0),
            is_wild: d.one_in(3),
        }
    }

    fn height(&self, calm: f64, d: &mut Dice) -> f64 {
        let [least, most] = if self.is_wild { [0.2, 0.6] } else { [0.0, 0.2] };
        self.gap * calm * d.between(least, most)
    }

    fn points(&self, net: Net, bump: f64, d: &mut Dice) -> Vec<Vec<V3>> {
        (0..self.rows)
            .map(|r| {
                (0..self.columns)
                    .map(|c| {
                        let free = d.shift(bump);
                        let shift = match net {
                            // it stands flat, so that it can get a lid, and ends in one point
                            Net::Dome if r == 0 => v3(free.x, free.y, 0.0),
                            Net::Dome if r + 1 == self.rows => ORIGIN,
                            _ => free,
                        };
                        self.place(net, r, c) + shift
                    })
                    .collect()
            })
            .collect()
    }

    /// A point of the grid without its bump
    fn place(&self, net: Net, r: usize, c: usize) -> V3 {
        let (row, column) = (r as f64, c as f64);
        let (rows, columns) = (self.rows as f64, self.columns as f64);
        let radius = self.gap * columns / TAU;
        let (s, k) = sin_cos_degrees(360.0 * column / columns);
        let up = row / (rows - 1.0);
        match net {
            Net::Sheet => v3(self.gap * column, self.gap * row, 0.0),
            // narrower at the top, so that it can stand on a block
            Net::Tube => {
                let wide = radius * (1.0 - 0.5 * up);
                v3(wide * k, wide * s, 0.5 * self.gap * row)
            }
            Net::Dome => {
                let (h, w) = sin_cos_degrees(15.0 + 75.0 * up);
                v3(radius * w * k, radius * w * s, radius * h)
            }
            Net::Torus => {
                let (h, w) = sin_cos_degrees(360.0 * row / rows);
                let tube = 0.45 * radius;
                v3((radius + tube * w) * k, (radius + tube * w) * s, tube * h)
            }
        }
    }
}

impl GridPlan {
    fn through(net: Net, d: &mut Dice) -> Self {
        let bumps = Bumps::new(d);
        // the points of a dome crowd together at its tip
        let calm = if net == Net::Dome { 0.3 } else { 1.0 };
        let bump = bumps.height(calm, d);
        Self {
            points: bumps.points(net, bump, d),
            ends: net.ends(),
            pull: None,
        }
    }

    fn pulled(d: &mut Dice) -> Self {
        let bumps = Bumps::new(d);
        let bump = bumps.height(1.0, d);
        let net = if d.one_in(2) { Net::Tube } else { Net::Sheet };
        let points = bumps.points(net, bump, d);
        let is_heavy = d.one_in(2);
        let mut weight = |_| if is_heavy { d.between(0.3, 3.0) } else { 1.0 };
        let weights = (0..bumps.rows)
            .map(|_| (0..bumps.columns).map(&mut weight).collect())
            .collect();
        Self {
            points,
            ends: net.ends(),
            pull: Some(Pull {
                along: 2 + d.row(2),
                up: 2 + d.row((bumps.rows - 2).min(3)),
                weights,
            }),
        }
    }

    /// The surface through or near the points
    pub fn surface(&self) -> Result<FreeSurface, FreeformError> {
        let Some(pull) = &self.pull else {
            return FreeSurface::through(&self.points, self.ends);
        };
        let options = ControlOptions {
            degree_along: pull.along,
            degree_up: pull.up,
            weights: Some(pull.weights.clone()),
            ends: self.ends,
            ..ControlOptions::default()
        };
        FreeSurface::from_controls(&self.points, &options)
    }
}
