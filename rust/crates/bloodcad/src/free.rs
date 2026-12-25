//! Free-form surfaces, and the solids that they become

use bloodcad_kernel::{
    self as kernel, ControlOptions, FreeformError, FreeformErrorKind, LOFT_BULGE, SurfaceOptions,
    SurfaceSweepError, Tolerance, V3, WallSide,
};
use bloodcad_units::{Angle, Length};

use crate::drawing::Loop;
use crate::fault::{Fault, FaultCode, FaultPlace, Result, coded};
use crate::place::{Direction, Plane};
use crate::point::Point3;
use crate::solid::Solid;
use crate::sweep::{DrawingAt, SweepFrame, SweepSize, SweepTwist};
use crate::wire::{Wire, copied, in_mm};

/// A smooth surface from points or curves. It has no thickness, so it is no solid yet
///
/// The front is the side from which each row runs to the right and the rows follow upward. A loft
/// has it outside
#[derive(Clone, Debug)]
pub struct FreeSurface(pub(crate) kernel::FreeSurface);

/// A smooth surface across a closed loop of curves, like a skin on a wire
///
/// Seen from the front, the loop runs counterclockwise
#[derive(Clone, Debug)]
pub struct FreePatch(kernel::FreePatch);

/// A place on a free surface, and the direction in front of it
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceSpot {
    /// The place
    pub at: Point3,
    /// The direction away from the front
    pub front: Direction,
}

/// How a loft leaves its first outline, or arrives at its last one
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoftEnd {
    /// As the outlines nearby suggest
    #[default]
    Free,
    /// In this direction everywhere, pointing onward along the loft
    Along(Direction),
    /// Leaning outward by this angle from the way square to the outline. A negative one narrows
    Leaning(Angle),
    /// A sharp tip beyond the outline
    Point(Point3),
    /// A tip beyond the outline that is smooth and level, as on a dome
    Round(Point3),
}

/// How a loft begins, ends and runs in between
#[derive(Clone, Debug, PartialEq)]
pub struct GuidedLoft {
    /// How it leaves the first outline
    pub start: LoftEnd,
    /// How it arrives at the last one
    pub end: LoftEnd,
    /// How far the direction at the start reaches. 2 keeps it about twice as long as 1
    pub start_pull: f64,
    /// The same at the end
    pub end_pull: f64,
    /// Smooth curves from end to end that it follows. Each has to touch every outline
    pub guides: Vec<Wire>,
    /// How far it may swell or swing past its outlines. Nothing is refused where there are guides
    pub bulge: Length,
}

impl Default for GuidedLoft {
    fn default() -> Self {
        Self {
            start: LoftEnd::Free,
            end: LoftEnd::Free,
            start_pull: 1.0,
            end_pull: 1.0,
            guides: Vec::new(),
            bulge: Length::mm(LOFT_BULGE),
        }
    }
}

/// What the skin of an outline does on its way along a path, as [`SweepOptions`](crate::SweepOptions)
/// say it for a solid
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceSweep {
    /// How it turns with the path
    pub frame: SweepFrame,
    /// Its y points this way at the start, as nearly as the path allows. Its x then points to the
    /// left of the way, seen with this up
    pub up: Direction,
    /// How it turns on top of that
    pub twist: SweepTwist,
    /// How it grows
    pub size: SweepSize,
    /// How far the sides between different outlines may swing past them, before any size or twist
    pub bulge: Length,
}

impl Default for SurfaceSweep {
    fn default() -> Self {
        Self {
            frame: SweepFrame::default(),
            up: Direction::Z,
            twist: SweepTwist::default(),
            size: SweepSize::default(),
            bulge: Length::mm(LOFT_BULGE),
        }
    }
}

/// What a patch follows inside of its loop
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PatchOptions {
    /// Points that it goes through
    pub points: Vec<Point3>,
    /// Curves that it follows. They may end on the loop
    pub guides: Vec<Wire>,
    /// The side from which it is seen, where the loop does not tell
    pub facing: Option<Direction>,
}

impl FreeSurface {
    /// Goes through every point of a grid, row by row
    ///
    /// A first or last row that is one point again and again closes the surface there, as at the top
    /// of a dome
    pub fn through(rows: &[Vec<Point3>], ends: SurfaceOptions) -> Result<Self> {
        kernel::FreeSurface::through(&grid(rows), ends)
            .free("surface")
            .map(Self)
    }

    /// Goes through the points that a function gives for each place
    ///
    /// The function gets how far along a row and how far up from row to row it is, both from 0 to 1.
    /// A ring stops one step before 1
    pub fn along(
        rows: usize,
        columns: usize,
        ends: SurfaceOptions,
        point: impl Fn(f64, f64) -> Point3,
    ) -> Result<Self> {
        let point = |along: f64, up: f64| point(along, up).into();
        kernel::FreeSurface::along(rows, columns, ends, point)
            .free("surface")
            .map(Self)
    }

    /// Stays within a distance of measured points and leaves out their noise
    ///
    /// It bends as little as that allows, so take a little more than the points are off
    pub fn near(rows: &[Vec<Point3>], within: Length, ends: SurfaceOptions) -> Result<Self> {
        kernel::FreeSurface::near_points(&grid(rows), within.in_mm(), ends)
            .free("surface near points")
            .map(Self)
    }

    /// Follows a grid of control points as a NURBS surface does. It reaches the corners of an open
    /// grid, and the other points pull it
    pub fn from_controls(controls: &[Vec<Point3>], options: &ControlOptions) -> Result<Self> {
        kernel::FreeSurface::from_controls(&grid(controls), options)
            .free("surface from control points")
            .map(Self)
    }

    /// Goes smoothly through outlines, one after the other. All of them are closed, or none is
    ///
    /// One that swells past its outlines by more than `bulge` is refused with the place, so that a
    /// size in the model stays the size of the part
    pub fn loft(outlines: &[Wire], how: &GuidedLoft) -> Result<Self> {
        let options = kernel::GuidedLoftOptions {
            start: how.start.into(),
            end: how.end.into(),
            start_pull: how.start_pull,
            end_pull: how.end_pull,
            guides: copied(&how.guides),
            bulge: how.bulge.in_mm(),
        };
        kernel::FreeSurface::loft(outlines.iter().map(|w| &w.0), &options)
            .map(Self)
            .map_err(|e| match e.kind {
                FreeformErrorKind::Bulges { by } => {
                    of_free("loft", e).measured(Length::mm(by), how.bulge)
                }
                _ => of_free("loft", e),
            })
    }

    /// The skin of an outline that follows a path, with its origin on the path and square to it
    ///
    /// The path has to be smooth, so give its corners an arc with [`Wire::bent`]. A closed path
    /// makes a ring, and then the outline has to arrive as it left. A bend that is too tight shows
    /// when the surface becomes a solid
    pub fn sweep(outline: &Loop, path: &Wire, how: &SurfaceSweep) -> Result<Self> {
        kernel::FreeSurface::sweep(&outline.0.loops()[0], &path.0, &how.into())
            .map(Self)
            .map_err(|e| of_skin("skin of a sweep", e, path, how))
    }

    /// The same for an outline that changes from stop to stop on its way
    ///
    /// The stops have to rise from 0 to 1. Their outlines join as in [`loft`](Self::loft), and holes
    /// are left out. The path cannot be closed
    pub fn sweep_between(stops: &[DrawingAt], path: &Wire, how: &SurfaceSweep) -> Result<Self> {
        let step = "skin of a sweep between drawings";
        let stops = stops
            .iter()
            .map(|stop| stop.in_kernel(step))
            .collect::<Result<Vec<_>>>()?;
        kernel::FreeSurface::sweep_between(&stops, &path.0, &how.into())
            .map(Self)
            .map_err(|e| of_skin(step, e, path, how))
    }

    /// The place this far along the rows and up the columns, both from 0 to 1
    pub fn spot(&self, along: f64, up: f64) -> Result<SurfaceSpot> {
        self.0.spot(along, up).free("spot").map(SurfaceSpot::from)
    }

    /// A wall of the same thickness everywhere, square to the surface
    ///
    /// The back is the start of its sweep and the front the end, for names of faces. Where it bends
    /// too tightly for the wall, the fault says which one fits
    pub fn with_thickness(&self, wall: Length, side: WallSide) -> Result<Solid> {
        self.0
            .with_thickness(wall.in_mm(), side, Tolerance::STANDARD)
            .map(Solid::from_kernel)
            .map_err(|e| of_wall(e, wall, side))
    }

    /// A block between the surface and a plane below it, with upright sides
    pub fn down_to(&self, floor: Plane) -> Result<Solid> {
        self.0
            .down_to(floor.0, Tolerance::STANDARD)
            .free("block under a surface")
            .map(Solid::from_kernel)
    }

    /// The solid inside a closed surface, with flat lids on its open ends
    pub fn filled(&self) -> Result<Solid> {
        self.0
            .filled(Tolerance::STANDARD)
            .free("filled surface")
            .map(Solid::from_kernel)
    }
}

impl FreePatch {
    /// Closes a loop, which may have any number of sides and need not be flat. It bends as little as
    /// it can
    pub fn across(outline: &Wire, options: &PatchOptions) -> Result<Self> {
        kernel::FreePatch::across(&outline.0, &options.into())
            .free("patch")
            .map(Self)
    }

    /// Closes a loop and goes on from the surface around it without an edge
    ///
    /// `front` gives the direction in front of that surface at a point of the loop
    pub fn meeting(
        outline: &Wire,
        options: &PatchOptions,
        front: impl Fn(Point3) -> Direction,
    ) -> Result<Self> {
        let front = |p: V3| front(p.into()).0;
        kernel::FreePatch::meeting(&outline.0, &options.into(), front)
            .free("patch")
            .map(Self)
    }

    /// The place on the patch in line with a point, seen square to the patch as a whole
    pub fn spot(&self, at: impl Into<Point3>) -> Result<SurfaceSpot> {
        let spot = self.0.spot(at.into().into());
        spot.free("spot").map(SurfaceSpot::from)
    }

    /// A wall of the same thickness everywhere, square to the patch
    pub fn with_thickness(&self, wall: Length, side: WallSide) -> Result<Solid> {
        self.0
            .with_thickness(wall.in_mm(), side, Tolerance::STANDARD)
            .map(Solid::from_kernel)
            .map_err(|e| of_wall(e, wall, side))
    }

    /// A block between the patch and a plane below it, with upright sides
    pub fn down_to(&self, floor: Plane) -> Result<Solid> {
        self.0
            .down_to(floor.0, Tolerance::STANDARD)
            .free("block under a patch")
            .map(Solid::from_kernel)
    }

    /// The solid between the patch and its loop, which has to be flat. Join it to a flat face with
    /// the same outline, and the face becomes a cap
    pub fn filled(&self) -> Result<Solid> {
        self.0
            .filled(Tolerance::STANDARD)
            .free("filled patch")
            .map(Solid::from_kernel)
    }
}

impl From<kernel::SurfaceSpot> for SurfaceSpot {
    fn from(s: kernel::SurfaceSpot) -> Self {
        Self {
            at: s.at.into(),
            front: Direction(s.front),
        }
    }
}

impl From<LoftEnd> for kernel::LoftEnd {
    fn from(end: LoftEnd) -> Self {
        match end {
            LoftEnd::Free => Self::Free,
            LoftEnd::Along(way) => Self::Along(way.0),
            LoftEnd::Leaning(angle) => Self::Leaning(angle.in_degrees()),
            LoftEnd::Point(tip) => Self::Point(tip.into()),
            LoftEnd::Round(tip) => Self::Round(tip.into()),
        }
    }
}

impl From<&SurfaceSweep> for kernel::SurfaceSweepOptions {
    fn from(how: &SurfaceSweep) -> Self {
        Self {
            frame: (&how.frame).into(),
            up: how.up.0,
            twist: (&how.twist).into(),
            size: (&how.size).into(),
            bulge: how.bulge.in_mm(),
            tolerance: Tolerance::STANDARD,
        }
    }
}

impl From<&PatchOptions> for kernel::PatchOptions {
    fn from(o: &PatchOptions) -> Self {
        Self {
            points: in_mm(&o.points),
            guides: copied(&o.guides),
            facing: o.facing.map(|d| d.0),
        }
    }
}

fn grid(rows: &[Vec<Point3>]) -> Vec<Vec<V3>> {
    rows.iter().map(|r| in_mm(r)).collect()
}

pub(crate) trait InFreeStep<T> {
    fn free(self, step: &str) -> Result<T>;
}

impl<T> InFreeStep<T> for std::result::Result<T, FreeformError> {
    fn free(self, step: &str) -> Result<T> {
        self.map_err(|e| of_free(step, e))
    }
}

/// The fault for a wall, with the thickest one that the bend takes
fn of_wall(e: FreeformError, wall: Length, side: WallSide) -> Fault {
    let fault = of_free("wall along a surface", e);
    let FreeformErrorKind::TooThick { radius } = e.kind else {
        return fault;
    };
    let layers = match side {
        WallSide::Front | WallSide::Back => 1.0,
        WallSide::Middle => 2.0,
    };
    fault.at_most(wall, Length::mm(kernel::MOST_OF_BEND * layers * radius))
}

/// The fault for the skin of a sweep
fn of_skin(step: &str, e: SurfaceSweepError, path: &Wire, how: &SurfaceSweep) -> Fault {
    match e {
        SurfaceSweepError::Sweep(e) => Fault::of_sweep(step, e, Some(&path.0)),
        SurfaceSweepError::Surface(e) => match e.kind {
            FreeformErrorKind::Bulges { by } => {
                let fault = Fault::new(FaultCode::Bulges, step, e.kind.to_string())
                    .measured(Length::mm(by), how.bulge)
                    .hint("add an outline there, or allow more with `bulge`");
                match e.place {
                    Some(p) => fault.at(FaultPlace::Space(p.into())),
                    None => fault,
                }
            }
            _ => of_free(step, e),
        },
    }
}

fn of_free(step: &str, e: FreeformError) -> Fault {
    use FreeformErrorKind as Kind;
    let plain = |code: FaultCode| Fault::new(code, step, e.kind.to_string());
    let fault = match e.kind {
        Kind::Shape(kind) => {
            let (code, hint) = coded(kind);
            hint.into_iter().fold(plain(code), Fault::hint)
        }
        Kind::Uneven | Kind::Doubled => plain(FaultCode::BadRows),
        Kind::TooFine => plain(FaultCode::TooFine),
        Kind::BadDegree | Kind::BadKnots | Kind::BadWeight => plain(FaultCode::BadControls),
        Kind::BadSize => plain(FaultCode::BadSize),
        Kind::Pinched => plain(FaultCode::Pinched),
        Kind::Creased => {
            plain(FaultCode::Creased).hint("make a wall of each smooth piece and join them")
        }
        Kind::TooThick { .. } => plain(FaultCode::BendTooTight),
        Kind::Crosses => plain(FaultCode::Tangled),
        Kind::Overhang | Kind::Overlaps => plain(FaultCode::Overhangs)
            .hint("lay the plane so that the whole surface is seen from it, or give it a wall"),
        Kind::BelowFloor => plain(FaultCode::BelowFloor).hint("move the plane down"),
        Kind::Outside | Kind::Crowded => plain(FaultCode::StrayPoint),
        Kind::Askew => plain(FaultCode::Askew),
        Kind::Astray => plain(FaultCode::StrayGuide),
        Kind::Bulges { .. } => plain(FaultCode::Bulges)
            .hint("add an outline there, give a direction at the end, or allow it with `bulge`"),
        Kind::NotClosed => plain(FaultCode::OpenSurface),
    };
    match e.place {
        Some(p) => fault.at(FaultPlace::Space(p.into())),
        None => fault,
    }
}
