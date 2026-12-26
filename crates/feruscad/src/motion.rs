//! Parts that move, with proof that nothing is in their way

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use feruscad_kernel::{self as kernel, MotionError, MotionReport, PartMove, PartPath};
use feruscad_units::{Angle, Length, Quantity};

use crate::assembly::{Assembly, Carried};
use crate::fault::{Fault, FaultCode, FaultPlace, Result};
use crate::gears::Follow;
use crate::place::{Axis, Direction, Move};
use crate::point::Point3;
use crate::solid::Solid;

pub(crate) mod order;
pub(crate) mod play;
pub(crate) mod playback;
pub(crate) mod rule;

pub use rule::MotionCertification;

mod sealed {
    use super::rule::AnyMotion;
    use super::{Angle, Drive, Length, Motion, PartMove};

    /// What the kernel counts for a drive
    pub trait Counted: Copy {
        /// In degrees or mm
        fn count(self) -> f64;
        fn of_count(count: f64) -> Self;
        /// The motion without its drive in the type
        fn any(m: Motion<Self>) -> AnyMotion
        where
            Self: Drive;
    }

    impl Counted for Angle {
        fn count(self) -> f64 {
            self.in_degrees()
        }

        fn of_count(count: f64) -> Self {
            Self::degrees(count)
        }

        fn any(m: Motion<Self>) -> AnyMotion {
            AnyMotion::Turns(m)
        }
    }

    impl Counted for Length {
        fn count(self) -> f64 {
            self.in_mm()
        }

        fn of_count(count: f64) -> Self {
            Self::mm(count)
        }

        fn any(m: Motion<Self>) -> AnyMotion {
            AnyMotion::Slides(m)
        }
    }

    /// The move for each degree or mm of the drive
    pub trait PerCount: Copy {
        fn per_count(self) -> PartMove;
    }
}

/// What drives a [`Motion`]: an [`Angle`], such as that of a crank, or a [`Length`], such as the way
/// of a slider
pub trait Drive: sealed::Counted + PartialEq + fmt::Debug + fmt::Display + Into<Quantity> {
    /// How a part goes along with it
    type Follow: sealed::PerCount;
}

impl Drive for Angle {
    type Follow = Follow;
}

impl Drive for Length {
    type Follow = Pushed;
}

impl sealed::PerCount for Follow {
    fn per_count(self) -> PartMove {
        match self {
            Self::Turn { around, ratio } => PartMove::Turn {
                around: around.into(),
                ratio,
            },
            Self::Slide { along, per_turn } => PartMove::Slide {
                along: along.0,
                ratio: per_turn.in_mm() / 360.0,
            },
        }
    }
}

/// How a part follows something that slides
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pushed {
    /// It slides too
    Slide {
        /// The way that it goes
        along: Direction,
        /// How many mm for each mm of the drive. Below zero it goes the other way
        ratio: f64,
    },
    /// It turns, counterclockwise as seen from the tip of the axis
    Turn {
        /// The axis, which stays where it is
        around: Axis,
        /// How far the drive slides for one whole turn. Below zero it turns the other way
        per_turn: Length,
    },
}

impl sealed::PerCount for Pushed {
    fn per_count(self) -> PartMove {
        match self {
            Self::Slide { along, ratio } => PartMove::Slide {
                along: along.0,
                ratio,
            },
            Self::Turn { around, per_turn } => PartMove::Turn {
                around: around.into(),
                ratio: 360.0 / per_turn.in_mm(),
            },
        }
    }
}

impl Follow {
    /// Turns as fast as the drive, such as a lid by the angle of its hinge
    pub fn around(axis: impl Into<Axis>) -> Self {
        Self::Turn {
            around: axis.into(),
            ratio: 1.0,
        }
    }
}

impl Pushed {
    /// Slides as far as the drive
    pub fn along(way: Direction) -> Self {
        Self::Slide {
            along: way,
            ratio: 1.0,
        }
    }
}

/// Parts that move together, because one drive moves all of them
///
/// Add every part where it is when the drive is at zero. [`Motion::check`] proves the whole range
/// and not only some places of it, so a thin part never slips through a thin wall. Parts are rigid
#[derive(Clone, Debug)]
pub struct Motion<D: Drive> {
    made: kernel::Motion,
    range: [D; 2],
    bent: Vec<rule::Bent>,
}

/// Where two parts of a [`Motion`] come nearest to each other
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Approach<D> {
    /// The name of one part
    pub first: String,
    /// The name of the other one
    pub second: String,
    /// Between them, which is zero where they meet
    pub gap: Length,
    /// Where the drive is then
    pub at: D,
    /// The middle between their nearest points
    pub place: Point3,
}

/// What a loose part of a [`Motion`] does once nothing but the others holds it up
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Rest<D> {
    /// The name of the part
    pub part: String,
    /// How far it goes down from where it is modeled, at the deepest
    pub sinks: Length,
    /// What it lies on then
    pub onto: String,
    /// How much higher something lifts it on the way
    pub climbs: Length,
    /// Where the drive is when it is highest
    pub at: D,
    /// What it lies on there
    pub over: String,
    /// Where the two touch then
    pub place: Point3,
}

/// How far a part can go one way
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Play<D> {
    /// Until something stops it. Without a stop, a slide has left all others behind after so much,
    /// and a turn has gone all around
    pub travel: D,
    /// What stops it. None if it comes free
    pub stop: Option<Stop>,
}

/// What a part ran into
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Stop {
    /// The name of the other part
    pub part: String,
    /// Where the two meet
    pub place: Point3,
}

/// The moves that somebody gave to a part or a group
struct NamedWay<'a, D: Drive> {
    name: &'a str,
    moves: &'a [D::Follow],
}

impl<D: Drive> Motion<D> {
    /// Moves the drive from one place to another, such as from `degrees(0.0)` to `degrees(90.0)`,
    /// or from `mm(0.0)` to `mm(25.0)`
    pub fn new(from: D, to: D) -> Result<Self> {
        let made = kernel::Motion::new(from.count(), to.count());
        let made = made.map_err(|_| {
            let reason =
                "the drive needs a way to go, and both ends within 1 km or a million degrees";
            Fault::new(FaultCode::OutOfRange, "motion", reason)
        })?;
        Ok(Self {
            made,
            range: [from, to],
            bent: Vec::new(),
        })
    }

    pub(crate) fn of_kernel(made: kernel::Motion, range: [D; 2]) -> Self {
        Self {
            made,
            range,
            bent: Vec::new(),
        }
    }

    pub(crate) fn kernel(&self) -> &kernel::Motion {
        &self.made
    }

    /// Both ends of the drive, in degrees or mm
    pub(crate) fn ends(&self) -> [f64; 2] {
        self.range.map(sealed::Counted::count)
    }

    /// Adds a part that makes all of these moves, one after the other
    ///
    /// The axis of a later move does not follow the earlier ones. A planet of a gear turns around
    /// its own axis first, and then around the sun
    pub fn with_moving(self, name: &str, part: &Solid, moves: &[D::Follow]) -> Result<Self> {
        let moves: Vec<PartMove> = moves
            .iter()
            .map(|&m| sealed::PerCount::per_count(m))
            .collect();
        self.changed(|m| m.with_part(name, Arc::clone(&part.0), &moves))
    }

    /// Adds a part that stays where it is
    pub fn with_still(self, name: &str, part: &Solid) -> Result<Self> {
        self.with_moving(name, part, &[])
    }

    /// Adds a part that no even turn or slide moves, such as the rod between a crank and a slider
    ///
    /// `place` gives where the part is for a place of the drive, starting from where it is modeled.
    /// It is looked at in 4,000 even steps of the range, and in more where it bends. The part is
    /// followed to within 0.004 mm at those places, and a jump is refused
    ///
    /// Decided clearance and rest answers that rely on this path carry sampled evidence.
    /// A bump that is shorter than
    /// 1/1000 of the range, such as 0.1 mm of 100 mm, may stay unseen. Give such a stretch a motion
    /// of its own over a shorter range
    pub fn with_path(self, name: &str, part: &Solid, place: impl Fn(D) -> Move) -> Result<Self> {
        let [from, to] = self.range.map(sealed::Counted::count);
        let bounds = part.kernel().bounds();
        self.changed(|m| {
            let path = PartPath::new(from, to, bounds, |x| place(D::of_count(x)).0)?;
            m.with_path(name, Arc::clone(&part.0), path)
        })
    }

    /// Adds all parts of an assembly where they are, with the names that they have there. Those in
    /// `moving` follow the drive, and the others stay
    ///
    /// The name of a group moves all parts in it, unless one has moves of its own. A
    /// [`RigidGroup`](crate::RigidGroup) moves as a whole, whichever part of it is named, and its parts
    /// are joined as in [`Motion::with_group`]
    ///
    /// What moves as one goes one way. Where `moving` names it twice, such as by two parts of one rigid
    /// group, both have to say the same, or the fault is [`FaultCode::Torn`]
    pub fn with_assembly(self, all: &Assembly, moving: &[(&str, &[D::Follow])]) -> Result<Self> {
        let (nodes, placed) = (all.carried(), all.placed()?);
        let ways = self.ways_of(all, &nodes, &placed, moving)?;
        let added = nodes.iter().try_fold(self, |m, node| {
            let Some((name, solid)) = placed.iter().find(|(name, _)| name == node.name) else {
                return Ok(m);
            };
            // the nearest one that has a way says the most about the part
            let own = node.by.iter().find_map(|body| ways.get(body));
            m.with_moving(name, solid, own.map_or(&[], |way| way.moves))
        })?;
        all.bound()
            .try_fold(added, |m, names| m.with_all_joined(&names))
    }

    /// The one way of each body that `moving` names, by the name of the body
    ///
    /// It goes through the tree and not through `moving`, whose order tells nothing
    fn ways_of<'a>(
        &self,
        all: &Assembly,
        nodes: &[Carried<'a>],
        placed: &[(String, Solid)],
        moving: &[(&str, &'a [D::Follow])],
    ) -> Result<HashMap<&'a str, NamedWay<'a, D>>> {
        let is_known = |name: &str| nodes.iter().any(|node| node.name == name);
        if let Some((name, _)) = moving.iter().find(|(name, _)| !is_known(name)) {
            return Err(all.unknown(name));
        }
        let mut ways: HashMap<&str, NamedWay<'a, D>> = HashMap::new();
        for node in nodes {
            let body = node.body();
            for &(_, moves) in moving.iter().filter(|(name, _)| *name == node.name) {
                let way = NamedWay {
                    name: node.name,
                    moves,
                };
                let Some(known) = ways.get(body) else {
                    ways.insert(body, way);
                    continue;
                };
                let is_on =
                    |name: &str| nodes.iter().any(|n| n.name == name && n.by.contains(&body));
                let solids = placed.iter().filter(|(name, _)| is_on(name));
                let is_same = self.is_same_way(solids.map(|(_, solid)| solid), known.moves, moves);
                let (code, reason) = match is_same {
                    Ok(true) => continue,
                    Ok(false) => (FaultCode::Torn, "moves as one, and gets two ways to go"),
                    Err(MotionError::Unproven { .. }) => (
                        FaultCode::Undecided,
                        "moves as one and gets two ways to go, and nobody can tell whether they are the same",
                    ),
                    Err(e) => return Err(Fault::of_motion::<D>(e, Length::ZERO)),
                };
                let subject = if known.name == way.name {
                    way.name.to_owned()
                } else {
                    format!("{}, {}", known.name, way.name)
                };
                return Err(Fault::new(code, subject, format!("{body} {reason}"))
                    .hint("name it once, or give all that is bound together the same moves"));
            }
        }
        Ok(ways)
    }

    /// Whether solids go the same way by both over the whole range, also if that is written in two ways
    fn is_same_way<'a>(
        &self,
        solids: impl IntoIterator<Item = &'a Solid>,
        first: &[D::Follow],
        second: &[D::Follow],
    ) -> std::result::Result<bool, MotionError> {
        let [first, second] = [first, second].map(|moves| -> Vec<PartMove> {
            let each = moves.iter().map(|&m| sealed::PerCount::per_count(m));
            each.collect()
        });
        if first == second {
            return Ok(true);
        }
        let [from, to] = self.range.map(sealed::Counted::count);
        for solid in solids {
            let both = kernel::Motion::new(from, to)?
                .with_part("first", Arc::clone(&solid.0), &first)?
                .with_part("second", Arc::clone(&solid.0), &second)?;
            match both.with_joined("first", "second") {
                Ok(_) => {}
                Err(MotionError::Torn { .. }) => return Ok(false),
                Err(e) => return Err(e),
            }
        }
        Ok(true)
    }

    /// Lets two parts touch as they move, and go up to `deep` into each other
    ///
    /// This is for parts that slide on each other without a gap, and for a press fit. [`Motion::check`]
    /// proves for the whole range that no ball larger than `deep` fits into what both share, also when
    /// the two stand still or move alike. So something thinner than `deep`, such as a rib, is never
    /// too deep. Below 0.02 mm nothing is told apart from touching, since facets of round parts reach
    /// into each other
    pub fn with_touching(self, first: &str, second: &str, deep: Length) -> Result<Self> {
        self.changed(|m| m.with_touching(first, second, deep.in_mm()))
    }

    /// Makes two parts one, because glue, a screw or a press fit holds them together. They have to
    /// move alike
    pub fn with_joined(self, first: &str, second: &str) -> Result<Self> {
        self.changed(|m| m.with_joined(first, second))
    }

    /// Proves that all parts that move against each other keep this gap over the whole range, and
    /// that no others share material
    ///
    /// The gap is that of the facets, which lie up to 0.01 mm inside of round parts and up to
    /// 0.02 mm inside of balls and rings. It is compared exactly: only 0.000001 mm are left for
    /// rounding. With a gap of zero the parts only must not touch. A part that lies wholly inside
    /// another one is in its way too. Parts that move alike may touch, and share no more than a ball
    /// of 0.02 mm
    ///
    /// A proof is much faster where there is some more room than what is asked for
    pub fn check(&self, gap: Length) -> Result<()> {
        self.made
            .check_gap(gap.in_mm())
            .map_err(|e| Fault::of_motion::<D>(e, gap))
    }

    /// Certifies facet clearance over the full continuous range with independently checked planes.
    ///
    /// Supports a stationary part, one fixed-direction slide or one fixed-axis turn per part.
    /// Every pair must be separated, including co-moving and stationary parts. The proof is
    /// about convex hulls of modeled facets and cannot certify contact or bent shapes.
    pub fn certify_clearance(
        &self,
        gap: Length,
        options: kernel::motion_certificate::Options,
    ) -> kernel::motion_certificate::Outcome {
        use kernel::motion_certificate::{Outcome, Unsupported};
        if !self.bent.is_empty() {
            return Outcome::Unsupported(Unsupported::Bent);
        }
        self.made.certify_clearance(gap.in_mm(), options)
    }

    /// The smallest gap between two parts that move against each other, to within 0.01 mm, or the
    /// first place at which two parts meet. None when nothing moves against anything else
    pub fn closest(&self) -> Result<Option<Approach<D>>> {
        let report = self.made.check(0.01);
        Ok(
            match report.map_err(|e| Fault::of_motion::<D>(e, Length::ZERO))? {
                MotionReport::Collides(a) => Some(a.into()),
                MotionReport::Clear { closest } => closest.map(Approach::from),
            },
        )
    }

    /// Every pair of parts that meets, each with the first place at which it does
    pub fn collisions(&self) -> Result<Vec<Approach<D>>> {
        let met = self.made.collisions();
        let met = met.map_err(|e| Fault::of_motion::<D>(e, Length::ZERO))?;
        Ok(met.into_iter().map(Approach::from).collect())
    }

    /// Lets every part that nothing holds sink until it lies on another one, and proves that none
    /// climbs by more than `climb` on the way
    ///
    /// Loose parts close their gaps downward, and may then hit what they clear in the model. `held`
    /// names what a table, a hand or a screw keeps in place, and `up` points away from the ground.
    ///
    /// That is proven for the whole range: nothing lifts a part by more than `climb` above the deepest
    /// place that it ever had, and something is always under it, however narrow a hole or a rib is.
    /// Two parts count as lifted when they would be deeper in each other than [`Motion::with_touching`]
    /// allows them. Where the climb is too near to the limit to tell, the fault is
    /// [`FaultCode::Undecided`]
    ///
    /// The climb is that of the facets, and can be up to 10 mm. Each round part under or over another
    /// one puts it off by up to 0.01 mm, and a ball or a ring by up to 0.02 mm. Parts go straight
    /// down. They do not tilt or roll
    pub fn check_rest(&self, held: &[&str], up: Direction, climb: Length) -> Result<Vec<Rest<D>>> {
        let rests = self.made.at_rest(held, up.0, climb.in_mm());
        let rests: Vec<Rest<D>> = rests
            .map_err(|e| Fault::of_motion::<D>(e, Length::ZERO))?
            .into_iter()
            .map(Rest::from)
            .collect();
        match rests.iter().find(|r| r.climbs > climb) {
            None => Ok(rests),
            Some(r) => Err(Fault::new(
                FaultCode::Climbs,
                format!("{}, {}", r.part, r.over),
                format!(
                    "{} lies on {} and climbs over it when the drive is at {}",
                    r.part,
                    r.over,
                    D::of_count(rough(r.at.count()))
                ),
            )
            .at(FaultPlace::Space(r.place))
            .measured(r.climbs, climb)
            .hint("make the way under the part even, or give it a slope")),
        }
    }

    fn changed(
        self,
        by: impl FnOnce(kernel::Motion) -> std::result::Result<kernel::Motion, MotionError>,
    ) -> Result<Self> {
        let Self { made, range, bent } = self;
        match by(made) {
            Ok(made) => Ok(Self { made, range, bent }),
            Err(e) => Err(Fault::of_motion::<D>(e, Length::ZERO)),
        }
    }
}

impl<D: Drive> From<kernel::Approach> for Approach<D> {
    fn from(a: kernel::Approach) -> Self {
        Self {
            first: a.first,
            second: a.second,
            gap: Length::mm(a.gap),
            at: D::of_count(a.value),
            place: a.place.into(),
        }
    }
}

impl<D: Drive> From<kernel::PartRest> for Rest<D> {
    fn from(r: kernel::PartRest) -> Self {
        Self {
            part: r.name,
            sinks: Length::mm(r.sinks),
            onto: r.onto,
            climbs: Length::mm(r.climbs),
            at: D::of_count(r.value),
            over: r.over,
            place: r.place.into(),
        }
    }
}

impl Solid {
    /// How far this solid can slide before one of the others stops it
    ///
    /// Everything starts where it is, and the others stay there. The solid may slide along those
    /// that it touches. One that is 0.02 mm deep in another one from the start has a travel of zero
    pub fn play_along(&self, others: &[(&str, &Self)], way: Direction) -> Result<Play<Length>> {
        self.play(others, Pushed::along(way))
    }

    /// How far this solid can turn around an axis before one of the others stops it,
    /// counterclockwise as seen from the tip of the axis
    pub fn play_around(
        &self,
        others: &[(&str, &Self)],
        axis: impl Into<Axis>,
    ) -> Result<Play<Angle>> {
        self.play(others, Follow::around(axis))
    }

    fn play<D: Drive>(&self, others: &[(&str, &Self)], way: D::Follow) -> Result<Play<D>> {
        let others: Vec<_> = others.iter().map(|&(name, s)| (name, s.kernel())).collect();
        let went = kernel::play_of(self.kernel(), &others, sealed::PerCount::per_count(way));
        let went = went.map_err(|e| Fault::of_motion::<D>(e, Length::ZERO))?;
        Ok(Play {
            travel: D::of_count(went.travel),
            stop: went.stop.map(|s| Stop {
                part: s.part,
                place: s.place.into(),
            }),
        })
    }
}

/// A number of degrees or mm for a person to read, to a thousandth
pub(crate) fn rough(count: f64) -> f64 {
    (count * 1000.0).round() / 1000.0
}

impl Fault {
    /// `gap` is what the parts had to keep
    pub(crate) fn of_motion<D: Drive>(e: MotionError, gap: Length) -> Self {
        let pair = |a: &kernel::Approach| format!("{}, {}", a.first, a.second);
        let at = |count| D::of_count(rough(count));
        let motion = |code, reason: &str| Self::new(code, "motion", reason);
        match e {
            MotionError::Collision(a) => Self::new(
                FaultCode::Collides,
                pair(&a),
                format!(
                    "{} and {} meet when the drive is at {}",
                    a.first,
                    a.second,
                    at(a.value)
                ),
            )
            .at(FaultPlace::Space(a.place.into()))
            .hint("make room where they meet, or let the drive stop before"),
            MotionError::TooClose(a) => Self::new(
                FaultCode::TooClose,
                pair(&a),
                format!(
                    "{} and {} come closest when the drive is at {}",
                    a.first,
                    a.second,
                    at(a.value)
                ),
            )
            .at(FaultPlace::Space(a.place.into()))
            .measured(Length::mm(a.gap), gap)
            .hint("leave more room between them there"),
            MotionError::Unproven {
                first,
                second,
                value,
            } => Self::new(
                FaultCode::Undecided,
                format!("{first}, {second}"),
                format!(
                    "nothing is known about {first} and {second} from {} of the drive on, as they stay too close for too long",
                    at(value)
                ),
            )
            .hint("leave a wider gap between them, or let them touch with `with_touching`"),
            MotionError::CloseClimb { name, value } => Self::new(
                FaultCode::Undecided,
                &name,
                format!(
                    "{name} climbs by about as much as it may when the drive is at {}, which is too near to tell",
                    at(value)
                ),
            )
            .hint("allow a little more climb, or make the way under the part more even"),
            MotionError::Falls { name, value } => Self::new(
                FaultCode::Falls,
                &name,
                format!("nothing is under {name} when the drive is at {}", at(value)),
            )
            .hint("say that something holds it, or join it to a part that is held"),
            MotionError::Torn { first, second } => Self::new(
                FaultCode::Torn,
                format!("{first}, {second}"),
                "the parts are joined, and yet they move against each other",
            )
            .hint("give both the same moves"),
            MotionError::BadPath { value } => motion(
                FaultCode::BadMove,
                &format!(
                    "the path of a part jumps, stretches it or leaves the reach when the drive is at {}",
                    at(value)
                ),
            ),
            MotionError::BadRatio => motion(
                FaultCode::BadMove,
                "a part follows its drive by a ratio that is no number, or endless",
            ),
            MotionError::BadRange => motion(
                FaultCode::OutOfRange,
                "the drive goes from one place to another, within 1 km or a million degrees",
            ),
            MotionError::BadSize => motion(
                FaultCode::OutOfRange,
                "a gap is from 0 mm to 1 km, and a climb from 0.01 to 10 mm",
            ),
            MotionError::SameName { name } => Self::new(
                FaultCode::NameTaken,
                format!("part {name}"),
                "two parts of the motion have this name",
            ),
            MotionError::NoSuchPart { name } => Self::new(
                FaultCode::UnknownPart,
                format!("part {name}"),
                "the motion has no part with this name",
            )
            .hint("add the part before you name it"),
            MotionError::Shape(e) => Self::of_shape("motion", e),
        }
    }
}
