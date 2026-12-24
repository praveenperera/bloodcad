//! Outlines that follow a path

mod fault;

use bloodcad_kernel as kernel;
use bloodcad_units::{Angle, Length};

use crate::drawing::Drawing;
use crate::fault::{Fault, FaultCode, Result};
use crate::place::Direction;
use crate::solid::Solid;
use crate::wire::Wire;

pub(crate) use fault::SweptStep;

/// How a drawing turns while it follows a path
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepFrame {
    /// Never turns around the path more than it has to. The right choice for pipes and handles
    #[default]
    Steady,
    /// Follows the bend of the path, as a screw thread does. A straight part keeps the turn before
    /// it
    Bending,
    /// Keeps y of the drawing as close to a fixed direction as the path allows
    Upright(Direction),
    /// Keeps x of the drawing pointing at a second path, at the same part of the way along both
    Toward(Wire),
}

/// How far a drawing has turned at one place on its way
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwistAt {
    /// The part of the way, from 0 to 1
    pub part: f64,
    /// How far it has turned there
    pub angle: Angle,
}

/// How a drawing turns around its path, on top of its frame. Counterclockwise seen from the end
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepTwist {
    /// Not at all
    #[default]
    None,
    /// So far over the whole path, at an even rate
    Total(Angle),
    /// So far over the whole path, slowly at both ends
    Eased(Angle),
    /// One full turn over each such length, and clockwise for one below zero
    TurnEvery(Length),
    /// Runs smoothly from stop to stop, and never past one. The stops rise from 0 to 1
    Stops(Vec<TwistAt>),
    /// Turns at an even rate from each stop to the next, so the rate changes at once at a stop
    EvenStops(Vec<TwistAt>),
}

/// The size of a drawing at one place on its way. Both factors are along its own axes, before it
/// twists
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeAt {
    /// The part of the way, from 0 to 1
    pub part: f64,
    /// The factor along x of the drawing
    pub x: f64,
    /// The factor along y of the drawing
    pub y: f64,
}

/// Paths beside the way of a drawing, each on its own side of it, that the drawing reaches
///
/// Between two that face each other the drawing is stretched and moved to touch both. With one of
/// them it is stretched away from the way, and without any it keeps its size there
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SweepGuides {
    /// Where the largest x of the drawing goes
    pub right: Option<Wire>,
    /// Where the smallest x goes
    pub left: Option<Wire>,
    /// Where the largest y goes
    pub top: Option<Wire>,
    /// Where the smallest y goes
    pub bottom: Option<Wire>,
}

/// How a drawing grows and shrinks on its way
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepSize {
    /// Not at all
    #[default]
    Same,
    /// The size of the end compared with the start, reached at an even rate
    To(f64),
    /// The size of the end compared with the start, reached slowly at both ends
    EasedTo(f64),
    /// Runs smoothly from stop to stop, and never past one. The stops rise from 0 to 1
    Stops(Vec<SizeAt>),
    /// Changes at an even rate from each stop to the next, which can leave an edge at a stop
    EvenStops(Vec<SizeAt>),
    /// Stretches the drawing along its x until its largest x lies on a second path
    ///
    /// Measured where that path crosses the plane square to the first one. The x of the drawing has
    /// to look at that side, so set `up` or the frame
    WidthTo(Wire),
    /// The same with one factor for x and y
    ReachTo(Wire),
    /// Stretches and moves the drawing until its sides lie on the paths given
    Guides(SweepGuides),
}

/// What a sweep leaves of the inside
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SweepWall {
    /// All of it
    #[default]
    Solid,
    /// A tube with this wall inside the outline, open at both ends
    ///
    /// The thickness is measured square to the surface, also where the outline grows, twists or
    /// bends. Corners stay sharp
    Inside(Length),
    /// A tube with this wall around the outline, which gives the size of the passage
    Outside(Length),
}

/// What a drawing does on its way along a path
#[derive(Clone, Debug, PartialEq)]
pub struct SweepOptions {
    /// How it turns with the path
    pub frame: SweepFrame,
    /// Its y points this way at the start, as nearly as the path allows. Its x then points to the
    /// left of the way, seen with this up
    pub up: Direction,
    /// How it turns on top of that
    pub twist: SweepTwist,
    /// How it grows
    pub size: SweepSize,
    /// Leaves only a wall, for ducts and hoses. It works for a drawing without holes
    pub wall: SweepWall,
}

impl Default for SweepOptions {
    fn default() -> Self {
        Self {
            frame: SweepFrame::default(),
            up: Direction::Z,
            twist: SweepTwist::default(),
            size: SweepSize::default(),
            wall: SweepWall::default(),
        }
    }
}

/// A drawing at one place on the way of [`Solid::sweep_between`] or of
/// [`FreeSurface::sweep_between`](crate::FreeSurface::sweep_between)
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingAt {
    /// The part of the way, from 0 to 1
    pub part: f64,
    /// The drawing there, which has one area
    pub drawing: Drawing,
}

impl DrawingAt {
    pub(crate) fn in_kernel(&self, step: &str) -> Result<kernel::SweepStop> {
        Ok(kernel::SweepStop {
            profile: self.drawing.only_area(step)?.clone(),
            at: self.part,
        })
    }
}

/// How a drawing changes between two stops of [`Solid::sweep_between`]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SweepChange {
    /// On smooth curves through the outlines of all stops
    Smooth {
        /// How far they may swing past the outlines, before any size or twist
        bulge: Length,
    },
    /// Straight from stop to stop, with a crease at each
    Straight,
    /// Slowly near every stop. Two equal drawings leave a straight piece between them, such as a
    /// collar for a hose
    Eased,
}

impl Default for SweepChange {
    /// On smooth curves that may swing past the outlines by 0.1 mm
    fn default() -> Self {
        Self::Smooth {
            bulge: Length::mm(kernel::LOFT_BULGE),
        }
    }
}

impl From<&SweepFrame> for kernel::SweepFrame {
    fn from(frame: &SweepFrame) -> Self {
        match frame {
            SweepFrame::Steady => Self::Steady,
            SweepFrame::Bending => Self::Bending,
            SweepFrame::Upright(up) => Self::Upright(up.0),
            SweepFrame::Toward(aim) => Self::Toward(aim.0.clone()),
        }
    }
}

impl From<&SweepTwist> for kernel::SweepTwist {
    fn from(twist: &SweepTwist) -> Self {
        let stops = |stops: &[TwistAt]| {
            let stop = |s: &TwistAt| kernel::TwistStop {
                at: s.part,
                degrees: s.angle.in_degrees(),
            };
            stops.iter().map(stop).collect()
        };
        match twist {
            SweepTwist::None => Self::None,
            SweepTwist::Total(angle) => Self::Total(angle.in_degrees()),
            SweepTwist::Eased(angle) => Self::Eased(angle.in_degrees()),
            SweepTwist::TurnEvery(length) => Self::PerMm(360.0 / length.in_mm()),
            SweepTwist::Stops(all) => Self::Stops(stops(all)),
            SweepTwist::EvenStops(all) => Self::EvenStops(stops(all)),
        }
    }
}

impl From<&SweepSize> for kernel::SweepSize {
    fn from(size: &SweepSize) -> Self {
        let stops = |stops: &[SizeAt]| {
            let stop = |&SizeAt { part, x, y }: &SizeAt| kernel::SizeStop { at: part, x, y };
            stops.iter().map(stop).collect()
        };
        let guide = |wire: &Option<Wire>| wire.as_ref().map(|w| w.0.clone());
        match size {
            SweepSize::Same => Self::Same,
            SweepSize::To(end) => Self::To(*end),
            SweepSize::EasedTo(end) => Self::EasedTo(*end),
            SweepSize::Stops(all) => Self::Stops(stops(all)),
            SweepSize::EvenStops(all) => Self::EvenStops(stops(all)),
            SweepSize::WidthTo(path) => Self::WidthTo(path.0.clone()),
            SweepSize::ReachTo(path) => Self::ReachTo(path.0.clone()),
            SweepSize::Guides(guides) => Self::Guides(kernel::SweepGuides {
                right: guide(&guides.right),
                left: guide(&guides.left),
                top: guide(&guides.top),
                bottom: guide(&guides.bottom),
            }),
        }
    }
}

impl From<SweepWall> for kernel::SweepWall {
    fn from(wall: SweepWall) -> Self {
        match wall {
            SweepWall::Solid => Self::Solid,
            SweepWall::Inside(wall) => Self::Inside(wall.in_mm()),
            SweepWall::Outside(wall) => Self::Outside(wall.in_mm()),
        }
    }
}

impl From<SweepChange> for kernel::SweepChange {
    fn from(change: SweepChange) -> Self {
        match change {
            SweepChange::Smooth { bulge } => Self::Smooth {
                bulge: bulge.in_mm(),
            },
            SweepChange::Straight => Self::Straight,
            SweepChange::Eased => Self::Eased,
        }
    }
}

impl From<&SweepOptions> for kernel::SweepOptions {
    fn from(options: &SweepOptions) -> Self {
        Self {
            frame: (&options.frame).into(),
            up: options.up.0,
            twist: (&options.twist).into(),
            size: (&options.size).into(),
            wall: options.wall.into(),
            tolerance: kernel::Tolerance::STANDARD,
        }
    }
}

impl Drawing {
    /// The only area, for a step that takes one at a time
    pub(crate) fn only_area(&self, step: &str) -> Result<&kernel::Profile> {
        match self.0.profiles() {
            [only] => Ok(only),
            all => Err(Fault::new(
                FaultCode::BadSections,
                step,
                format!(
                    "the drawing has {} areas, and this step takes one",
                    all.len()
                ),
            )
            .hint("make each area on its own, and join the solids")),
        }
    }

    /// Moves the drawing along a path, with its origin on the path and square to it
    ///
    /// The drawing has one area, which may have holes. Sharp corners of the path get a miter. A
    /// closed path gives a ring without ends. Then the drawing has to arrive the way it left, so
    /// its size is the same at both ends, and a twist turns it onto itself: any number of full
    /// turns, or a third of one for a triangle.
    ///
    /// A bend that is tighter than the drawing is wide is refused, and the fault says where it is
    /// and which radius works
    pub fn sweep(&self, path: &Wire, options: &SweepOptions) -> Result<Solid> {
        let step = "sweep";
        kernel::sweep(self.only_area(step)?, &path.0, &options.into()).along(step, &path.0)
    }
}

/// Sweeps
impl Solid {
    /// Moves along a path while the drawing changes from stop to stop
    ///
    /// The stops have to rise from 0 to 1. Outlines join as in [`Solid::loft`]. The path cannot be
    /// closed. Twist, size and wall come on top
    pub fn sweep_between(
        stops: &[DrawingAt],
        path: &Wire,
        change: SweepChange,
        options: &SweepOptions,
    ) -> Result<Self> {
        let step = "sweep between drawings";
        let stops = stops
            .iter()
            .map(|stop| stop.in_kernel(step))
            .collect::<Result<Vec<_>>>()?;
        let made = kernel::sweep_between(&stops, &path.0, change.into(), &options.into());
        made.map_err(|e| match (e, change) {
            (kernel::SweepError::Bulges { by, .. }, SweepChange::Smooth { bulge }) => {
                Fault::of_sweep(step, e, Some(&path.0)).measured(Length::mm(by), bulge)
            }
            (e, _) => Fault::of_sweep(step, e, Some(&path.0)),
        })
        .map(Self::from_kernel)
    }
}
