//! Joints that a printer makes: hinges, snap fits, slides, latches and pockets for bought parts

mod fault;
mod hinges;
pub(crate) mod latch;
mod pockets;
mod slides;
mod snaps;

use feruscad_kernel::{self as kernel, JointHalf, PartMove};
use feruscad_units::{Angle, Length};

use crate::assembly::Assembly;
use crate::fault::{Fault, Result};
use crate::gears::in_place;
use crate::motion::{Drive, Motion};
use crate::place::{Direction, Move};
use crate::solid::Solid;

pub use hinges::{
    BoxHingeOptions, BoxHingeSizes, FlatHingeOptions, FlatHingeRange, FlatHingeSizes, HingeOptions,
    HingePin, HingeSizes,
};
pub use latch::{SnapLatch, SnapLatchOptions, SnapLatchSizes, SpringMaterial};
pub use pockets::{
    BearingOptions, InsertOptions, InsertSizes, NutOptions, NutShape, NutSizes, NutWay, Pocket,
};
pub use slides::{
    BayonetOptions, BayonetSizes, BoltLatchOptions, BoltLatchSizes, DovetailOptions, DovetailSizes,
    ScrewLidOptions, ScrewLidSizes,
};
pub use snaps::{
    BallJointOptions, BallJointSizes, SnapFitOptions, SnapFitSizes, SnapRingOptions, SnapRingSizes,
    SnapTongue, SnapTongueOptions, SnapTongueSizes,
};

/// Two halves that move against each other or hold each other
///
/// Both lie the way they print, on z = 0, and need no supports. Only the flat roofs of small holes
/// bridge a gap. Add your own parts with [`join_first`](Self::join_first) and its like, and call
/// [`check`](Self::check) once all of them are there
#[derive(Clone, Debug)]
pub struct JointPair {
    /// What the faults call it
    kind: &'static str,
    made: kernel::Joint,
}

/// One movement of the second half, by an [`Angle`] or a [`Length`]
#[derive(Clone, Debug, PartialEq)]
pub struct JointWay<D: Drive> {
    range: [D; 2],
    made: kernel::JointTravel,
}

/// A movement of the second half
#[derive(Clone, Debug, PartialEq)]
pub enum JointTravel {
    /// It turns, and may slide along with that
    Turns(JointWay<Angle>),
    /// It slides
    Slides(JointWay<Length>),
}

/// A second half on a ball, which leans to every side and turns around its own stem at the same time
///
/// [`JointPair::check`] proves all of that at once, also for your own parts
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointSwing(kernel::JointSwing);

/// How a second half on a ball stands
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct JointLean {
    /// How far the stem leans
    pub lean: Angle,
    /// To which side it leans, from x over y
    pub toward: Angle,
    /// How far the half has turned around its own stem, from x over y
    pub turned: Angle,
}

impl JointSwing {
    /// How far the stem leans to each side
    pub fn most(&self) -> Angle {
        Angle::degrees(self.0.most)
    }

    /// Where the second half is in the first
    pub fn at(&self, at: JointLean) -> Move {
        let at = kernel::JointLean {
            lean: at.lean.in_degrees(),
            toward: at.toward.in_degrees(),
            turned: at.turned.in_degrees(),
        };
        Move(self.0.at(at).map())
    }

    /// One of the swings, for a picture: from one side over the middle to the other side. It is not
    /// all that the joint does
    pub fn toward(&self, side: Angle) -> JointWay<Angle> {
        JointWay::of(&self.0.toward(side.in_degrees()))
    }
}

/// A third part that stays with the first half, such as the pin of a hinge
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct JointExtra {
    /// The part, the way it prints
    pub solid: Solid,
    /// Its place in the first half
    pub place: Move,
    /// How it goes in once both halves are together, if it does
    pub way_in: Option<JointTravel>,
}

/// A direction in which the second half cannot leave the first
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct JointHold {
    /// The way that is closed
    pub along: Direction,
    /// Less than this far until it is stopped
    pub play: Length,
}

/// How far a joint gives way as it goes together
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct JointBend {
    /// How far the hook of a beam or the rim of a socket moves out of the way, on each side. Each
    /// prong of a pin moves by this
    pub by: Length,
    /// The share by which the material stretches there, by a formula for a straight beam or a thin
    /// ring. How often a print takes that is not promised
    pub strain: f64,
}

impl<D: Drive> JointWay<D> {
    /// Where the drive starts and ends. The end may be lower
    pub fn range(&self) -> [D; 2] {
        self.range
    }

    /// Where the second half is in the first when the drive is there
    pub fn at(&self, drive: D) -> Move {
        Move(self.made.at(drive.count()).map())
    }

    /// The same movement over another range, such as a lid that opens less far
    #[must_use]
    pub fn between(self, from: D, to: D) -> Self {
        Self {
            range: [from, to],
            made: self.made.with_range(from.count(), to.count()),
        }
    }

    fn of(made: &kernel::JointTravel) -> Self {
        Self {
            range: [made.from, made.to].map(D::of_count),
            made: made.clone(),
        }
    }
}

impl JointTravel {
    fn of(made: &kernel::JointTravel) -> Self {
        // what turns counts in degrees, also if it slides at the same time
        let turns = |m: &PartMove| matches!(m, PartMove::Turn { .. });
        if made.moves.iter().any(turns) {
            Self::Turns(JointWay::of(made))
        } else {
            Self::Slides(JointWay::of(made))
        }
    }

    /// The movement if it is a turn
    pub fn turn(self) -> Option<JointWay<Angle>> {
        match self {
            Self::Turns(way) => Some(way),
            Self::Slides(_) => None,
        }
    }

    /// The movement if it only slides
    pub fn slide(self) -> Option<JointWay<Length>> {
        match self {
            Self::Slides(way) => Some(way),
            Self::Turns(_) => None,
        }
    }

    /// Where the second half is in the first at the start and at the end
    pub fn ends(&self) -> [Move; 2] {
        match self {
            Self::Turns(way) => way.range.map(|x| way.at(x)),
            Self::Slides(way) => way.range.map(|x| way.at(x)),
        }
    }
}

impl JointPair {
    fn of(
        kind: &'static str,
        made: std::result::Result<kernel::Joint, kernel::JointError>,
    ) -> Result<Self> {
        match made {
            Ok(made) => Ok(Self { kind, made }),
            Err(e) => Err(Fault::of_joint(kind, e)),
        }
    }

    /// The half that stays
    pub fn first(&self) -> Solid {
        Solid(self.made.first().clone())
    }

    /// The half that moves
    pub fn second(&self) -> Solid {
        Solid(self.made.second().clone())
    }

    /// Where the second half goes in the first when they are together
    pub fn place(&self) -> Move {
        Move(self.made.place().map())
    }

    /// Whether both halves print at once, already together
    pub fn is_in_place(&self) -> bool {
        self.made.is_in_place()
    }

    /// The third part, such as the pin of a hinge
    pub fn extra(&self) -> Option<JointExtra> {
        self.made.extra().map(|e| JointExtra {
            solid: Solid(e.solid.clone()),
            place: Move(e.place.map()),
            way_in: e.way_in.as_ref().map(JointTravel::of),
        })
    }

    /// How the second half gets to its place, one movement after the other
    pub fn way_in(&self) -> Vec<JointTravel> {
        self.made.way_in().iter().map(JointTravel::of).collect()
    }

    /// How the second half moves once it is in place, if it goes along one way. That is all that the
    /// joint does. A ball joint has a [`swing`](Self::swing) instead
    pub fn travel(&self) -> Option<JointTravel> {
        self.made.travel().map(JointTravel::of)
    }

    /// How the second half moves if it leans to every side and turns around itself, as on a ball
    pub fn swing(&self) -> Option<JointSwing> {
        self.made.swing().copied().map(JointSwing)
    }

    /// The directions in which the second half cannot leave the first
    pub fn holds(&self) -> Vec<JointHold> {
        let holds = self.made.holds().iter();
        holds
            .map(|h| JointHold {
                along: Direction(h.along),
                play: Length::mm(h.play),
            })
            .collect()
    }

    /// The least gap between the halves
    pub fn clearance(&self) -> Length {
        Length::mm(self.made.clearance())
    }

    /// How far something bends or widens on the way in, if it does
    pub fn bend(&self) -> Option<JointBend> {
        self.made.bend().map(|b| JointBend {
            by: Length::mm(b.by),
            strain: b.strain,
        })
    }

    /// Both halves in their most bent state on the way in, if the joint has to be forced together
    pub fn forced(&self) -> Option<[Solid; 2]> {
        let forced = self.made.forced()?;
        Some([&forced.first, &forced.second].map(|s| Solid(s.clone())))
    }

    /// Adds your own part to the half that stays. It has to overlap that half, the way it prints
    pub fn join_first(&self, part: &Solid) -> Result<Self> {
        self.changed(|j| j.join(JointHalf::First, part.kernel()))
    }

    /// Adds your own part to the half that moves. It has to overlap that half, the way it prints
    pub fn join_second(&self, part: &Solid) -> Result<Self> {
        self.changed(|j| j.join(JointHalf::Second, part.kernel()))
    }

    /// Cuts a shape out of the half that stays, such as a hole for a screw
    pub fn cut_first(&self, shape: &Solid) -> Result<Self> {
        self.changed(|j| j.cut(JointHalf::First, shape.kernel()))
    }

    /// Cuts a shape out of the half that moves
    pub fn cut_second(&self, shape: &Solid) -> Result<Self> {
        self.changed(|j| j.cut(JointHalf::Second, shape.kernel()))
    }

    fn changed(
        &self,
        by: impl FnOnce(&kernel::Joint) -> std::result::Result<kernel::Joint, kernel::ShapeError>,
    ) -> Result<Self> {
        let made = by(&self.made).map_err(|e| Fault::of_shape(self.kind, e))?;
        Ok(Self { made, ..*self })
    }

    /// Adds a latch to the half that stays, which keeps the other half at the end of its travel,
    /// such as a lid that is shut
    ///
    /// `place` moves the latch from where [`SnapLatchOptions::make`] draws it to the front wall of
    /// your box. [`check`](Self::check) then also proves that the arm holds the lid, even when the
    /// lid has slid away from it as far as the joint lets it
    pub fn with_latch(&self, latch: &SnapLatch, place: impl Into<Move>) -> Result<Self> {
        let place = kernel::Placement::new(place.into().0).map_err(|e| {
            Fault::new(crate::FaultCode::BadPlace, "snap latch", e.to_string())
                .hint("turn and shift the latch, without a stretch or a mirror")
        })?;
        let made = self.made.with_latch(&latch.made, place);
        Self::of(self.kind, made)
    }

    /// Proves that the halves go together, move through their range with their clearance, and hold
    /// each other, with your own parts on them
    ///
    /// It covers every place on the way and not some of them, and for a ball joint every lean to every
    /// side with every turn of the stem. A hook, a rim or the arm of a latch
    /// has to find the room to spring aside. This takes about a second, and up to half a minute for
    /// a large round joint with parts of your own
    pub fn check(&self) -> Result<()> {
        self.made
            .check()
            .map_err(|e| Fault::of_joint_check(self, e))
    }

    /// The joint in motion, with the parts `first`, `second` and `extra`
    ///
    /// Add what is beside it to see whether it stays clear too. It covers `way` and nothing else that
    /// the joint may do, so for a ball joint join your parts to its halves and use
    /// [`check`](Self::check). A latch is at rest here, and in the way of its lid
    pub fn motion<D: Drive>(&self, way: &JointWay<D>) -> Result<Motion<D>> {
        self.made
            .motion(&way.made)
            .map(|m| Motion::of_kernel(m, way.range))
            .map_err(|e| Fault::of_motion::<D>(e, Length::ZERO))
    }

    /// All parts in place, named after the joint, such as `lid-first`, `lid-second` and `lid-extra`
    pub fn assembly(&self, name: &str) -> Result<Assembly> {
        let (first, second) = (self.first(), self.second());
        let extra = self.extra();
        let mut parts = vec![
            ("first", &first, Move::NONE),
            ("second", &second, self.place()),
        ];
        parts.extend(extra.as_ref().map(|e| ("extra", &e.solid, e.place)));
        in_place(name, &parts)
    }
}
