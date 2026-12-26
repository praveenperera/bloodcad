//! Parts that move and parts that go together, as something that a design has to hold

use feruscad::{
    Angle, AssemblyOrder, Axis, Direction, Drive, Fault, FaultCode, Follow, Length, Motion, Part,
    PartPlay, Pushed, Reach, Requirement, Result, Solid,
};

use super::{Describe, Member, way};
use crate::asks::{About, Sort};
use crate::host::{List, Opaque, Registry, Value};

/// A motion with the parts of a design that are in it, as a run follows each requirement by the parts that it is about
#[derive(Clone)]
pub struct Moving<D: Drive> {
    motion: Motion<D>,
    range: [D; 2],
    parts: Vec<Part>,
}

/// Parts that move by the angle of one drive
pub type TurnMotion = Moving<Angle>;
/// Parts that move by the way of one drive
pub type SlideMotion = Moving<Length>;

/// How a part follows a drive that turns
#[derive(Clone, Copy, Debug)]
pub struct TurnMove(Follow);

/// How a part follows a drive that slides
#[derive(Clone, Copy, Debug)]
pub struct SlideMove(Pushed);

/// What a motion moves: a part of the design, or a solid with a name that the design does not have
#[derive(Clone)]
pub enum MotionPart {
    /// One that the design has too
    Own(Part),
    /// One such as a screw that you buy
    Other(String, Solid),
}

/// One way up in which the finished object is used
#[derive(Clone, Debug)]
pub struct WayUp {
    name: String,
    up: Direction,
}

/// How far a part goes. A step still has to check that a slide has a length and a turn an angle
#[derive(Clone, Copy, Debug)]
pub enum PlayLimit {
    /// Of a slide
    Slide(Length),
    /// Of a turn
    Turn(Angle),
}

/// A step of an assembly order with its part
#[derive(Clone)]
pub struct InsertStep {
    step: feruscad::InsertStep,
    part: Part,
}

impl From<TurnMove> for Follow {
    fn from(own: TurnMove) -> Self {
        own.0
    }
}

impl From<SlideMove> for Pushed {
    fn from(own: SlideMove) -> Self {
        own.0
    }
}

/// A drive with the moves that a model can write for it
trait Driven: Drive {
    /// How a part follows it
    type Move: Opaque + Into<Self::Follow>;
}

impl Driven for Angle {
    type Move = TurnMove;
}

impl Driven for Length {
    type Move = SlideMove;
}

impl<D: Drive> Moving<D> {
    fn new(from: D, to: D) -> Result<Self> {
        Ok(Self {
            motion: Motion::new(from, to)?,
            range: [from, to],
            parts: Vec::new(),
        })
    }

    fn with(mut self, part: MotionPart, moves: &[D::Follow]) -> Result<Self> {
        self.motion = match &part {
            MotionPart::Own(own) => self.motion.with_part(own, moves)?,
            MotionPart::Other(name, solid) => self.motion.with_moving(name, solid, moves)?,
        };
        if let MotionPart::Own(own) = part {
            self.parts.push(own);
        }
        Ok(self)
    }

    /// The same parts with another motion of them
    fn changed(self, by: impl FnOnce(Motion<D>) -> Result<Motion<D>>) -> Result<Self> {
        let motion = by(self.motion)?;
        Ok(Self { motion, ..self })
    }

    fn asks(
        &self,
        sort: Sort,
        by: impl FnOnce(&Motion<D>) -> Result<Requirement>,
    ) -> Result<About<Requirement>> {
        Ok(About::new(by(&self.motion)?, sort, &self.parts))
    }
}

impl<D: Drive> Describe for Moving<D> {
    fn describe(&self) -> String {
        let [from, to] = self.range;
        let names: Vec<&str> = self.parts.iter().map(|own| own.name().as_str()).collect();
        format!("Motion(from {from} to {to}, parts: {})", names.join(", "))
    }
}

impl Describe for TurnMove {
    fn describe(&self) -> String {
        format!("{:?}", self.0)
    }
}

impl Describe for SlideMove {
    fn describe(&self) -> String {
        format!("{:?}", self.0)
    }
}

impl Describe for MotionPart {
    fn describe(&self) -> String {
        match self {
            Self::Own(part) => format!("MotionPart({})", part.name()),
            Self::Other(name, _) => format!("MotionPart({name}, not of the design)"),
        }
    }
}

impl Describe for WayUp {
    fn describe(&self) -> String {
        format!("WayUp({:?}, {})", self.name, way(self.up))
    }
}

impl Describe for PlayLimit {
    fn describe(&self) -> String {
        match self {
            Self::Slide(far) => far.to_string(),
            Self::Turn(far) => far.to_string(),
        }
    }
}

impl Describe for InsertStep {
    fn describe(&self) -> String {
        let (name, by) = (self.step.part_name(), self.step.distance());
        let toward = way(self.step.approach_direction());
        format!("InsertStep({name}, {toward} by {by})")
    }
}

pub(super) fn register(all: &mut Registry) {
    motions::<Angle>(all);
    motions::<Length>(all);
    moves(all);
    plays(all);
    orders(all);
}

fn motions<D: Driven + Value>(all: &mut Registry)
where
    Moving<D>: Opaque,
    List<D::Move>: Value,
    Option<List<D::Move>>: Value,
{
    all.function(
        "motion",
        "parts that move together, because one drive moves all of them from one place to another. An angle turns, as in `motion(0deg, 90deg)`, and a length slides. Every part is where the finished object has it when the drive is at 0",
        ["from", "to"],
        |from: D, to: D| Moving::new(from, to),
    )
    .in_order();
    all.function(
        "with_fixed",
        "with a part that stays where it is",
        ["motion", "part"],
        |motion: Moving<D>, part: MotionPart| motion.with(part, &[]),
    );
    all.function(
        "with_moving",
        "with a part that makes all of these moves, one after the other. The axis of a later one does not follow the earlier ones",
        ["motion", "part", "moves"],
        |motion: Moving<D>, part: MotionPart, moves: List<D::Move>| {
            motion.with(part, &follows::<D>(moves))
        },
    );
    all.function(
        "with_part",
        "with a part of the design, which makes all of these `moves` and stays where it is without any",
        ["motion", "part", "moves"],
        |motion: Moving<D>, part: Part, moves: Option<List<D::Move>>| {
            let moves = moves.map(follows::<D>).unwrap_or_default();
            motion.with(MotionPart::Own(part), &moves)
        },
    );
    all.function(
        "with_touching",
        "lets two parts touch as they move, and go up to `deep` into each other, as parts do that slide on each other. Without a depth they only touch",
        ["motion", "first", "second", "!deep"],
        |motion: Moving<D>, first: Member, second: Member, deep: Option<Length>| {
            let deep = deep.unwrap_or(Length::ZERO);
            motion.changed(|own| own.with_touching(first.name(), second.name(), deep))
        },
    )
    .in_order();
    all.function(
        "with_joined",
        "makes two parts one, as glue or a screw does. They have to move alike. The parts of a `press` fit are one already",
        ["motion", "first", "second"],
        |motion: Moving<D>, first: Member, second: Member| {
            motion.changed(|own| own.with_joined(first.name(), second.name()))
        },
    )
    .in_order();
    all.function(
        "keeps_clear",
        "asks that all parts that move against each other keep this gap. It is proven for the whole range and not for some places of it",
        ["motion", "gap"],
        |motion: Moving<D>, gap: Length| motion.asks(Sort::KeepsClear, |own| own.keeps_clear(gap)),
    );
    all.function(
        "stays_down",
        "asks that every loose part lies on another one over the whole range, and climbs by no more than `climb`. A hand, a table or a screw holds those in `held`, and `ways` has each way up in which the object is used",
        ["motion", "held", "ways", "climb"],
        |motion: Moving<D>, held: List<Member>, ways: List<WayUp>, climb: Length| {
            let held: Vec<&str> = held.0.iter().map(Member::name).collect();
            let ways: Vec<(&str, Direction)> =
                ways.0.iter().map(|own| (&*own.name, own.up)).collect();
            motion.asks(Sort::StaysDown, |own| own.stays_down(&held, &ways, climb))
        },
    );
    all.function(
        "skips_rest",
        "leaves out how the parts rest, and puts the reason as a warning into the report, as for planets that roll",
        ["motion", "reason"],
        |motion: Moving<D>, reason: String| {
            motion.asks(Sort::SkipsRest, |own| own.skips_rest(&reason))
        },
    );
}

fn follows<D: Driven>(moves: List<D::Move>) -> Vec<D::Follow> {
    moves.0.into_iter().map(Into::into).collect()
}

fn moves(all: &mut Registry) {
    all.widening(MotionPart::Own);
    all.function(
        "not_in_design",
        "a solid with a name for a motion, for something that the design does not have, such as a screw that you buy. The report names it",
        ["name", "solid"],
        |name: String, solid: Solid| MotionPart::Other(name, solid),
    );
    all.function(
        "turn_around",
        "a part turns with a drive that turns, counterclockwise as seen from the tip of the axis. `ratio` counts its turns for each turn of the drive, 1 unless you say otherwise, and below zero it turns the other way",
        ["axis", "ratio"],
        |axis: Axis, ratio: Option<f64>| {
            TurnMove(Follow::Turn {
                around: axis,
                ratio: ratio.unwrap_or(1.0),
            })
        },
    );
    all.function(
        "slide_along",
        "a part slides by so much for each whole turn of a drive that turns. With `turn_around` before it, that is a screw",
        ["direction", "per_turn"],
        |direction: Direction, per_turn: Length| {
            TurnMove(Follow::Slide {
                along: direction,
                per_turn,
            })
        },
    );
    all.function(
        "pushed_slide",
        "a part slides with a drive that slides. `ratio` is how many mm it goes for each mm of the drive, 1 unless you say otherwise, and below zero it goes the other way",
        ["direction", "ratio"],
        |direction: Direction, ratio: Option<f64>| {
            SlideMove(Pushed::Slide {
                along: direction,
                ratio: ratio.unwrap_or(1.0),
            })
        },
    );
    all.function(
        "pushed_turn",
        "a part turns once around the axis whenever a drive that slides has gone so far, as a pinion does on its rack. Below zero it turns the other way",
        ["axis", "per_turn"],
        |axis: Axis, per_turn: Length| {
            SlideMove(Pushed::Turn {
                around: axis,
                per_turn,
            })
        },
    );
    all.function(
        "way_up",
        "one way up in which the finished object is used, as in `way_up(\"on its back\", up: Y)`. `up` points away from the ground",
        ["name", "up"],
        |name: String, up: Direction| WayUp { name, up },
    );
}

/// Which way a call lets a part go
enum Way {
    Along(Direction),
    Around(Axis),
}

/// What a call asks of the way of a part
#[derive(Clone, Copy)]
enum Wish {
    AtMost(PlayLimit),
    AtLeast(PlayLimit),
    Locked(PlayLimit),
    Free,
}

fn plays(all: &mut Registry) {
    all.widening(PlayLimit::Slide);
    all.widening(PlayLimit::Turn);
    all.function(
        "slides_free",
        "asks that nothing stops a part that slides along a direction, so that it comes out of the object. Parts in `without` were taken out before, such as screws, and those in `together_with` go along",
        ["part", "along", "!together_with", "!without"],
        |part: Part, along: Direction, together_with: Option<List<Part>>, without: Option<List<Part>>| {
            played(part, Way::Along(along), Wish::Free, together_with, without)
        },
    );
    all.function(
        "stops_at",
        "asks that something stops a part before it has gone farther than `limit`: a length `along` a direction, or an angle `around` an axis",
        ["part", "limit", "!along", "!around", "!together_with", "!without"],
        |part: Part, limit: PlayLimit, along: Option<Direction>, around: Option<Axis>, together_with: Option<List<Part>>, without: Option<List<Part>>| {
            let way = way_of(&part, along, around)?;
            played(part, way, Wish::AtMost(limit), together_with, without)
        },
    );
    all.function(
        "part_play",
        "asks how far a part goes `along` a direction or `around` an axis until another one stops it: `at_most` so far, `at_least` so far, or `locked` to so much both ways. Without any of these it comes free. The others stay where they are",
        ["part", "!along", "!around", "!at_most", "!at_least", "!locked", "!together_with", "!without"],
        |part: Part, along: Option<Direction>, around: Option<Axis>, at_most: Option<PlayLimit>, at_least: Option<PlayLimit>, locked: Option<PlayLimit>, together_with: Option<List<Part>>, without: Option<List<Part>>| {
            let way = way_of(&part, along, around)?;
            let wish = match (at_most, at_least, locked) {
                (None, None, None) => Wish::Free,
                (Some(most), None, None) => Wish::AtMost(most),
                (None, Some(least), None) => Wish::AtLeast(least),
                (None, None, Some(most)) => Wish::Locked(most),
                _ => {
                    let reason = "it takes one of `at_most`, `at_least` and `locked`";
                    return Err(options(&part, reason).hint("take a second `part_play` for the other one"));
                }
            };
            played(part, way, wish, together_with, without)
        },
    );
}

fn options(part: &Part, reason: &str) -> Fault {
    let subject = format!("part {}", part.name());
    Fault::new(FaultCode::BadOptions, subject, reason)
}

fn way_of(part: &Part, along: Option<Direction>, around: Option<Axis>) -> Result<Way> {
    match (along, around) {
        (Some(way), None) => Ok(Way::Along(way)),
        (None, Some(axis)) => Ok(Way::Around(axis)),
        _ => Err(options(
            part,
            "it goes `along` one direction or `around` one axis, and a call says which",
        )),
    }
}

impl Wish {
    /// The same for a way of one kind, or none if its limit is for the other kind
    fn reach<D: Drive>(self, own: impl Fn(PlayLimit) -> Option<D>) -> Option<Reach<D>> {
        match self {
            Self::AtMost(far) => own(far).map(Reach::AtMost),
            Self::AtLeast(far) => own(far).map(Reach::AtLeast),
            Self::Locked(far) => own(far).map(Reach::Locked),
            Self::Free => Some(Reach::Free),
        }
    }
}

fn played(
    part: Part,
    way: Way,
    wish: Wish,
    together_with: Option<List<Part>>,
    without: Option<List<Part>>,
) -> Result<About<Requirement>> {
    let play = match way {
        Way::Along(way) => {
            let reach = wish.reach(|far| match far {
                PlayLimit::Slide(far) => Some(far),
                PlayLimit::Turn(_) => None,
            });
            let wrong = "it slides, so its limit is a length and no angle";
            PartPlay::along(&part, way, reach.ok_or_else(|| options(&part, wrong))?)?
        }
        Way::Around(axis) => {
            let reach = wish.reach(|far| match far {
                PlayLimit::Turn(far) => Some(far),
                PlayLimit::Slide(_) => None,
            });
            let wrong = "it turns, so its limit is an angle and no length";
            PartPlay::around(&part, axis, reach.ok_or_else(|| options(&part, wrong))?)?
        }
    };
    let list = |all: Option<List<Part>>| all.map(|own| own.0).unwrap_or_default();
    let (going, taken) = (list(together_with), list(without));
    let play = play
        .with(&going.iter().collect::<Vec<_>>())?
        .without(&taken.iter().collect::<Vec<_>>())?;
    let parts = [&part].into_iter().chain(&going).chain(&taken);
    Ok(About::new(play.into(), Sort::Play, parts))
}

fn orders(all: &mut Registry) {
    all.function(
        "insert_step",
        "one part that goes into its place, for an `assembly_order`. It starts `distance` before its place and goes straight along `approach_direction`, which is -Z for a lid that comes from above",
        ["part", "approach_direction", "distance"],
        |part: Part, approach_direction: Direction, distance: Length| {
            let step = feruscad::InsertStep::new(&part, approach_direction, distance)?;
            Ok(InsertStep { step, part })
        },
    );
    all.function(
        "assembly_order",
        "asks that the parts go together one after the other: those in `base` are there from the start, and each step slides one more into its place without a hit. It is proven for the whole way of each step",
        ["base", "steps"],
        |base: List<Part>, steps: List<InsertStep>| {
            let names: Vec<&Part> = base.0.iter().collect();
            let own = steps.0.iter().map(|own| own.step.clone()).collect();
            let order = AssemblyOrder::new(&names, own)?;
            let parts = names.into_iter().chain(steps.0.iter().map(|own| &own.part));
            let order = Requirement::from(order);
            Ok(About::new(order, Sort::AssemblyOrder, parts))
        },
    );
}
