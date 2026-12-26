//! Joints between two halves: how they go together, move against each other and hold

mod ball;
mod bayonet;
mod bend;
mod box_hinge;
mod check;
mod fault;
mod flat_hinge;
mod hinge;
mod latch;
mod lid;
mod outside;
mod pin;
mod pocket;
mod shape;
mod size;
mod slide;
mod snap;
mod spring;
mod swing;
mod tongue;

use std::sync::Arc;

use crate::assembly::{Assembly, AssemblyError};
use crate::error::{ShapeError, ShapeErrorKind};
use crate::motion::{Motion, MotionError, PartMove, map_of};
use crate::placement::Placement;
use crate::plane::Direction;
use crate::solid::Solid;
use latch::Latched;
use pin::PinHold;
use spring::Spring;

pub use ball::{BallJointSizes, BallJointSpec, ball_joint};
pub use bayonet::{BayonetSizes, BayonetSpec, bayonet};
pub use box_hinge::{BoxHingeSizes, BoxHingeSpec, box_hinge};
pub use fault::JointFault;
pub use flat_hinge::{FlatHingeRange, FlatHingeSizes, FlatHingeSpec, flat_hinge};
pub use hinge::{HingeSizes, HingeSpec, pin_hinge, print_in_place_hinge};
pub use latch::{
    LatchChange, SnapLatch, SnapLatchSizes, SnapLatchSpec, SpringMaterial, snap_latch,
};
pub use lid::{ScrewLidSizes, ScrewLidSpec, screw_lid};
pub use pin::HingePin;
pub use pocket::{
    BearingSpec, InsertSizes, InsertSpec, NutShape, NutSizes, NutSpec, NutWay, Pocket,
    bearing_seat, insert_pocket, nut_pocket, split_bearing_seat,
};
pub use size::JointError;
pub(crate) use size::{
    JOINT_EIGHTH, JOINT_FACET, JOINT_GAP, JOINT_HOLD, JOINT_OPEN, JOINT_SLANT, JOINT_WALL, lathe,
    overlap, size_between, size_from,
};
pub use slide::{BoltLatchSizes, BoltLatchSpec, DovetailSizes, DovetailSpec, bolt_latch, dovetail};
pub use snap::{SnapFitSizes, SnapFitSpec, SnapRingSizes, SnapRingSpec, snap_fit, snap_ring};
pub use spring::JointBend;
pub use swing::{JointLean, JointSwing};
pub use tongue::{SnapTongue, SnapTongueSizes, SnapTongueSpec, snap_tongue};

/// One half of a joint
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointHalf {
    /// The one that stays
    First,
    /// The one that moves
    Second,
}

/// One movement of the second half
#[derive(Clone, Debug, PartialEq)]
pub struct JointTravel {
    /// Where the second half is in the first when the drive is at 0
    pub place: Placement,
    /// Where the drive starts
    pub from: f64,
    /// Where the drive ends, which may be lower
    pub to: f64,
    /// How the second half follows the drive, in degrees or mm
    pub moves: Vec<PartMove>,
}

impl JointTravel {
    /// Where the second half is at a value of the drive
    pub fn at(&self, value: f64) -> Placement {
        Placement::of_rigid(self.place.map().then(map_of(&self.moves, value)))
    }

    /// The same movement over another range
    #[must_use]
    pub fn with_range(self, from: f64, to: f64) -> Self {
        Self { from, to, ..self }
    }
}

/// The shapes of both halves while they are forced together: bent, stretched or melted
#[derive(Clone, Debug)]
pub struct JointForced {
    /// The half that stays
    pub first: Arc<Solid>,
    /// The half that moves
    pub second: Arc<Solid>,
}

/// What the halves do on their way in
#[derive(Clone, Debug)]
enum Gives {
    /// Both keep their shape
    Nothing,
    /// One of them gives way, and springs back in the end
    Springs { forced: JointForced, spring: Spring },
    /// The first one melts, and the second one stays pressed into it
    Melts(JointForced),
}

impl Gives {
    fn forced(&self) -> Option<&JointForced> {
        match self {
            Self::Nothing => None,
            Self::Springs { forced, .. } | Self::Melts(forced) => Some(forced),
        }
    }

    fn with(
        self,
        change: impl FnOnce(JointForced) -> Result<JointForced, ShapeError>,
    ) -> Result<Self, ShapeError> {
        Ok(match self {
            Self::Nothing => Self::Nothing,
            Self::Springs { forced, spring } => Self::Springs {
                forced: change(forced)?,
                spring,
            },
            Self::Melts(f) => Self::Melts(change(f)?),
        })
    }
}

/// How the second half moves once it is in place
#[derive(Clone, Debug)]
enum Moves {
    /// It stays
    No,
    /// Along a way. Round halves look the same again after `repeats` of the drive, so the check
    /// ends there
    Free {
        travel: JointTravel,
        repeats: Option<f64>,
    },
    /// To every side, and around itself
    Swings(JointSwing),
    /// Along a way, at whose end latches hold it
    Latched {
        travel: JointTravel,
        latched: Latched,
    },
}

/// A third part that stays with the first half, such as the pin of a hinge
#[derive(Clone, Debug)]
pub struct JointExtra {
    /// The part as it prints
    pub solid: Arc<Solid>,
    /// Its place in the first half
    pub place: Placement,
    /// How it goes in after both halves are together, if it does
    pub way_in: Option<JointTravel>,
    kept: Kept,
}

/// What keeps the third part in its place
#[derive(Clone, Debug)]
enum Kept {
    /// Glue, screws or something else that no shape tells about
    Unproven,
    /// Both halves around it, and what stops it on its way
    Held(Box<Held>),
}

#[derive(Clone, Debug)]
struct Held {
    around: PinHold,
    by: HeldBy,
}

/// What stops a third part on its way
#[derive(Clone, Debug)]
enum HeldBy {
    /// Its own shape. `on_way` is what it looks like as it goes in: bent, or not yet melted
    Shape { on_way: Arc<Solid> },
    /// It has cut or pressed itself into the first half
    Bite {
        /// What it takes from there on its way
        room: Arc<Solid>,
        /// What holds it
        grip: Arc<Solid>,
        /// Its hole there, which has to be open before
        core: Arc<Solid>,
    },
}

impl JointExtra {
    /// What it looks like as it goes in, which differs from [`solid`](Self::solid) if it bends or
    /// melts
    pub fn on_way(&self) -> &Arc<Solid> {
        match self.held_by() {
            Some(HeldBy::Shape { on_way }) => on_way,
            Some(HeldBy::Bite { .. }) | None => &self.solid,
        }
    }

    /// What stops it on its way, unless nothing tells
    fn held_by(&self) -> Option<&HeldBy> {
        match &self.kept {
            Kept::Unproven => None,
            Kept::Held(held) => Some(&held.by),
        }
    }
}

/// A direction in which the second half cannot leave the first
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointHold {
    /// The way that is closed
    pub along: Direction,
    /// It moves less than this far until it is stopped, in mm
    pub play: f64,
}

/// Two halves that move against each other or hold each other
///
/// All solids are given the way they print: they stand on z = 0, and need no support in that
/// direction. Only the flat roofs of small holes have to bridge a gap. [`join`](Self::join) and
/// [`cut`](Self::cut) add your own parts, and keep what [`check`](Self::check) knows about the
/// joint right
#[derive(Clone, Debug)]
pub struct Joint {
    first: Arc<Solid>,
    second: Arc<Solid>,
    place: Placement,
    in_place: bool,
    extra: Option<JointExtra>,
    way_in: Vec<JointTravel>,
    gives: Gives,
    bend: Option<JointBend>,
    moves: Moves,
    holds: Vec<JointHold>,
    clearance: f64,
    own: OwnParts,
}

/// Your own parts on both halves, the way these print
#[derive(Clone, Debug, Default)]
struct OwnParts {
    first: Vec<Arc<Solid>>,
    second: Vec<Arc<Solid>>,
}

impl OwnParts {
    fn of(&self, half: JointHalf) -> &[Arc<Solid>] {
        match half {
            JointHalf::First => &self.first,
            JointHalf::Second => &self.second,
        }
    }

    fn changed(&self, half: JointHalf, with: &Solid, how: Change) -> Result<Self, ShapeError> {
        let own = self.of(half).iter();
        let own = match how {
            Change::Join => own.cloned().chain([Arc::new(with.clone())]).collect(),
            Change::Cut => own
                .filter_map(|part| some_of(part.cut(with)).transpose())
                .map(|part| part.map(Arc::new))
                .collect::<Result<_, _>>()?,
        };
        let both = self.clone();
        Ok(match half {
            JointHalf::First => Self { first: own, ..both },
            JointHalf::Second => Self {
                second: own,
                ..both
            },
        })
    }
}

/// How your own part changes a half
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Join,
    Cut,
}

impl Change {
    fn of(self, solid: &Solid, with: &Solid) -> Result<Solid, ShapeError> {
        match self {
            Self::Join => solid.union(with),
            Self::Cut => solid.cut(with),
        }
    }

    /// The bent shape of a half after a change
    fn of_bent(
        self,
        half: &Solid,
        bent: &Arc<Solid>,
        with: &Solid,
    ) -> Result<Arc<Solid>, ShapeError> {
        let own = match self {
            // a part may cover some of the half that bends or melts away, and must not bring that
            // back
            Self::Join => with.cut(half),
            // the bent half may be where the real one leaves room, and a cut there removes nothing
            Self::Cut => with.intersect(half),
        };
        match some_of(own)? {
            Some(own) => Ok(Arc::new(self.of(bent, &own)?)),
            None => Ok(Arc::clone(bent)),
        }
    }
}

/// What is left of a shape, if anything
fn some_of(made: Result<Solid, ShapeError>) -> Result<Option<Solid>, ShapeError> {
    match made {
        Ok(solid) => Ok(Some(solid)),
        Err(e) if e.kind == ShapeErrorKind::Nothing => Ok(None),
        Err(e) => Err(e),
    }
}

impl Joint {
    /// Two halves that nothing is known about but their place and the least gap between them
    fn of(first: Solid, second: Solid, place: Placement, clearance: f64) -> Self {
        Self {
            first: Arc::new(first),
            second: Arc::new(second),
            place,
            in_place: false,
            extra: None,
            way_in: Vec::new(),
            gives: Gives::Nothing,
            bend: None,
            own: OwnParts::default(),
            moves: Moves::No,
            holds: Vec::new(),
            clearance,
        }
    }

    /// One of the halves, the way it prints
    pub fn half(&self, half: JointHalf) -> &Arc<Solid> {
        match half {
            JointHalf::First => &self.first,
            JointHalf::Second => &self.second,
        }
    }

    /// The half that stays
    pub fn first(&self) -> &Arc<Solid> {
        &self.first
    }

    /// The half that moves
    pub fn second(&self) -> &Arc<Solid> {
        &self.second
    }

    /// Where the second half goes in the first when they are together
    pub fn place(&self) -> Placement {
        self.place
    }

    /// Whether both halves print at once, already together. [`place`](Self::place) does not move
    /// the second half then
    pub fn is_in_place(&self) -> bool {
        self.in_place
    }

    /// The third part, such as the pin of a hinge
    pub fn extra(&self) -> Option<&JointExtra> {
        self.extra.as_ref()
    }

    /// How the second half gets to its place, one movement after the other
    ///
    /// The first one starts outside of the first half with all that you joined to it
    pub fn way_in(&self) -> &[JointTravel] {
        &self.way_in
    }

    /// Both halves in their most bent state on the way in, if the joint has to be forced together
    pub fn forced(&self) -> Option<&JointForced> {
        self.gives.forced()
    }

    /// How far something bends or widens on the way in, if it does: a hook, the rim of a socket or
    /// the prongs of a pin. For a latch on a hinge, its own [`Joint`] tells
    pub fn bend(&self) -> Option<JointBend> {
        self.bend
    }

    /// How the second half moves once it is in place, if it goes along one way. That way is all that
    /// the joint does. One that leans to every side has a [`swing`](Self::swing) instead
    pub fn travel(&self) -> Option<&JointTravel> {
        match &self.moves {
            Moves::No | Moves::Swings(_) => None,
            Moves::Free { travel, .. } | Moves::Latched { travel, .. } => Some(travel),
        }
    }

    /// How the second half moves if it leans to every side and turns around itself, as on a ball
    pub fn swing(&self) -> Option<&JointSwing> {
        match &self.moves {
            Moves::Swings(swing) => Some(swing),
            Moves::No | Moves::Free { .. } | Moves::Latched { .. } => None,
        }
    }

    /// The directions in which the second half cannot leave the first
    pub fn holds(&self) -> &[JointHold] {
        &self.holds
    }

    /// The least gap between the halves in mm
    pub fn clearance(&self) -> f64 {
        self.clearance
    }

    /// Adds your own part to a half. It has to overlap that half, the way it prints
    pub fn join(&self, half: JointHalf, part: &Solid) -> Result<Self, ShapeError> {
        self.changed(half, part, Change::Join)
    }

    /// Cuts a shape out of a half, such as a hole for a screw
    pub fn cut(&self, half: JointHalf, shape: &Solid) -> Result<Self, ShapeError> {
        self.changed(half, shape, Change::Cut)
    }

    fn changed(&self, half: JointHalf, with: &Solid, how: Change) -> Result<Self, ShapeError> {
        let own = self.half(half);
        let changed = Arc::new(how.of(own, with)?);
        let gives = self.gives.clone().with(|f| {
            Ok(match half {
                JointHalf::First => JointForced {
                    first: how.of_bent(own, &f.first, with)?,
                    ..f
                },
                JointHalf::Second => JointForced {
                    second: how.of_bent(own, &f.second, with)?,
                    ..f
                },
            })
        })?;
        let moves = match &self.moves {
            Moves::No => Moves::No,
            Moves::Swings(swing) => Moves::Swings(*swing),
            // a half with something on one side no longer looks the same after a part of a turn
            Moves::Free { travel, .. } => Moves::Free {
                travel: travel.clone(),
                repeats: None,
            },
            Moves::Latched { travel, latched } => Moves::Latched {
                travel: travel.clone(),
                latched: match half {
                    JointHalf::First => Latched {
                        pulled: how.of_bent(own, &latched.pulled, with)?,
                        rest: Arc::new(how.of(&latched.rest, with)?),
                        latches: latched.latches.clone(),
                    },
                    JointHalf::Second => latched.clone(),
                },
            },
        };
        let mut new = Self {
            gives,
            moves,
            own: self.own.changed(half, with, how)?,
            ..self.clone()
        };
        match half {
            JointHalf::First => new.first = changed,
            JointHalf::Second => new.second = changed,
        }
        Ok(new.starting_outside())
    }

    /// The joint in motion, with the parts `first`, `second` and `extra`
    ///
    /// Add your own parts to see whether they stay clear too. It covers this one movement and no
    /// other, so for a joint that swings to every side only [`check`](Self::check) tells about all of
    /// it. A latch is at rest here, and in the way of its lid
    pub fn motion(&self, travel: &JointTravel) -> Result<Motion, MotionError> {
        motion_of(&self.first, &self.second, self.extra.as_ref(), travel)
    }

    /// Both halves in place, as an assembly that also knows how they print
    ///
    /// Its parts have the name of the joint before their own, such as `lid-first`, `lid-second` and
    /// `lid-extra`, so that several joints go into one assembly
    pub fn assembly(&self, name: &str) -> Result<Assembly, AssemblyError> {
        let first = Assembly::new(&format!("{name}-first"))?.with_shape(Arc::clone(&self.first));
        let second = Assembly::new(&format!("{name}-second"))?
            .with_shape(Arc::clone(&self.second))
            .with_placement(self.place);
        let whole = Assembly::new(name)?.with_child(first)?.with_child(second)?;
        let Some(e) = &self.extra else {
            return Ok(whole);
        };
        whole.with_child(
            Assembly::new(&format!("{name}-extra"))?
                .with_shape(Arc::clone(&e.solid))
                .with_placement(e.place),
        )
    }
}

/// Two parts in motion, and a third one that stays with the first
fn motion_of(
    first: &Arc<Solid>,
    second: &Solid,
    extra: Option<&JointExtra>,
    t: &JointTravel,
) -> Result<Motion, MotionError> {
    let m = Motion::new(t.from, t.to)?
        .with_part("first", Arc::clone(first), &[])?
        .with_part("second", second.moved(t.place.map())?, &t.moves)?;
    let Some(e) = extra else { return Ok(m) };
    let m = m.with_part("extra", e.solid.moved(e.place.map())?, &[])?;
    match e.held_by() {
        Some(HeldBy::Bite { .. }) => m.with_joined("first", "extra"),
        Some(HeldBy::Shape { .. }) | None => Ok(m),
    }
}
