//! Compression springs from a data sheet, and whether they buckle

use feruscad_kernel::{self as kernel, V3, v3};
use feruscad_units::Length;

use super::lines::{Lines, Stretch, ways};
use super::size::checked;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::place::{Direction, Plane};
use crate::point::Point3;
use crate::report::{Answer, AnswerKey, Basis, Detail, Limits, Subject, Verdict};
use crate::require::Requirement;
use crate::solid::Solid;
use crate::spring::{CompressionSpring, SpringRise, SpringWire};
use crate::text::{plain, tidy};

/// The most turns of the coil that a spring may be long without something that guides it
const MOST_SLENDER: f64 = 4.0;

/// How many heights and ways a guide is looked for at
const HEIGHTS: usize = 40;
const WAYS: usize = 12;

/// How many ways around the axis are looked along for something in the room of the coil
const COIL_WAYS: usize = 48;

/// How far something may reach into the room of the coil, in mm, which facets of curves take up. The
/// face that the spring stands on may be off by as much
const SKIN: f64 = 0.05;

/// The share of the coil that has to meet a flat face for the face to be a seat for the end of the
/// spring
const LEAST_SEAT: f64 = 0.75;

/// A compression spring of round wire with closed and ground ends, by the numbers of its data sheet
///
/// It stands on the ground around the z axis
///
/// ```
/// use feruscad::{StandardSpring, mm};
///
/// let spring = StandardSpring::new(mm(6.0), mm(0.6), mm(30.0), 10.0)?;
/// assert_eq!(spring.mean_diameter(), mm(5.4));
/// assert!(spring.needs_guide());
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandardSpring {
    outer: Length,
    wire: Length,
    free_length: Length,
    active_turns: f64,
}

impl StandardSpring {
    /// A spring by its outer diameter, its wire, its length without a load and its turns that move
    ///
    /// Each closed end adds one more turn. A spring that would have no way to go is refused
    pub fn new(
        outer: Length,
        wire: Length,
        free_length: Length,
        active_turns: f64,
    ) -> Result<Self> {
        let step = "standard spring";
        checked(step, outer)?;
        checked(step, wire)?;
        checked(step, free_length)?;
        let own = Self {
            outer,
            wire,
            free_length,
            active_turns,
        };
        if own.inner_diameter() <= Length::ZERO {
            let reason = "the wire is so thick that nothing is left inside of the coil";
            let fault = Fault::new(FaultCode::OutOfRange, step, reason);
            return Err(fault.measured(wire, outer * 0.5));
        }
        // the coil has the last word on turns and lengths that do not go together
        own.coil().wind()?;
        Ok(own)
    }

    fn coil(self) -> CompressionSpring {
        CompressionSpring::new(
            SpringWire::Round(self.wire),
            self.mean_diameter(),
            self.active_turns,
            SpringRise::Length(self.free_length),
        )
    }

    /// Around the outside of the coil
    pub fn outer_diameter(self) -> Length {
        self.outer
    }

    /// The diameter of the wire
    pub fn wire(self) -> Length {
        self.wire
    }

    /// The length without a load
    pub fn free_length(self) -> Length {
        self.free_length
    }

    /// The turns that move
    pub fn active_turns(self) -> f64 {
        self.active_turns
    }

    /// From the middle of the wire to the middle of the wire
    pub fn mean_diameter(self) -> Length {
        self.outer - self.wire
    }

    /// The widest post that fits inside
    pub fn inner_diameter(self) -> Length {
        self.outer - self.wire * 2.0
    }

    /// The length once all coils touch: the turns that move and one for each end
    pub fn solid_height(self) -> Length {
        self.wire * (self.active_turns + 2.0)
    }

    /// The free length over the mean diameter
    pub fn slenderness(self) -> f64 {
        self.free_length / self.mean_diameter()
    }

    /// Whether it bends out to the side when it is pushed, unless a post or a channel guides it. That
    /// is so above a slenderness of 4
    pub fn needs_guide(self) -> bool {
        self.slenderness() > MOST_SLENDER
    }

    /// The spring as one body
    pub fn solid(self) -> Result<Solid> {
        self.coil().wind()?.solid()
    }
}

/// A spring in its place in the finished object, which has to stay straight
///
/// A slender one needs a post inside or a channel around it. The check looks for either in all parts
/// of the design, and counts only the longest piece of the spring that has neither. No part may lie in
/// the room of the coil itself. Only a flat face may end it, such as a cover that holds the spring
/// under load, as long as the coils do not touch there
///
/// ```
/// # use feruscad::{Direction, Part, Point3, Requirement, Solid, SpringInstall, StandardSpring, mm};
/// # let base = Part::new("base", &Solid::block(mm(20.0), mm(20.0), mm(4.0), Point3::ORIGIN)?)?;
/// let spring = StandardSpring::new(mm(8.0), mm(0.8), mm(20.0), 6.0)?;
/// let foot = Point3::new(mm(0.0), mm(0.0), mm(2.0));
/// let rule: Requirement = SpringInstall::new(spring, foot, Direction::Z, &base).into();
/// # Ok::<(), feruscad::Fault>(())
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct SpringInstall {
    spring: StandardSpring,
    at: Point3,
    up: Direction,
    on: Name,
    play: Length,
    /// Parts that are not in the way, such as the spring itself
    without: Vec<Name>,
}

/// What the parts of a design leave for the coil of a spring
enum Room {
    /// It reaches up to this height, in mm, which is the free length or a flat face below that
    Open(f64),
    /// A part reaches into the coil, or ends it where the coils touch already
    Blocked {
        by: Name,
        /// How far up from the foot it begins, in mm
        height: f64,
        at: V3,
    },
}

impl SpringInstall {
    /// A spring that stands on a part. `at` is the middle of its foot and `up` the way to its other
    /// end
    pub fn new(spring: StandardSpring, at: impl Into<Point3>, up: Direction, on: &Part) -> Self {
        Self {
            spring,
            at: at.into(),
            up,
            on: on.name().clone(),
            play: spring.mean_diameter() * 0.1,
            without: Vec::new(),
        }
    }

    /// The same without parts that do not count, such as the spring itself where the design has it as
    /// a part. The part that it stands on always counts
    pub fn without(mut self, parts: &[&Part]) -> Result<Self> {
        for part in parts {
            if self.names().any(|own| own == part.name()) {
                let reason = "it is named twice for one spring";
                let name = part.name().as_str();
                return Err(Fault::new(FaultCode::NameTaken, name, reason));
            }
            self.without.push(part.name().clone());
        }
        Ok(self)
    }

    /// The same with another gap that a post or a channel may leave on each side and still guide. A
    /// tenth of the mean diameter unless you say otherwise
    pub fn with_play(self, play: Length) -> Result<Self> {
        checked("play of a spring", play)?;
        Ok(Self { play, ..self })
    }

    /// The part that it stands on
    pub(crate) fn on(&self) -> &Name {
        &self.on
    }

    /// All parts that it names
    pub(crate) fn names(&self) -> impl Iterator<Item = &Name> {
        std::iter::once(&self.on).chain(&self.without)
    }

    pub(crate) fn key(&self) -> AnswerKey {
        AnswerKey {
            subject: Subject::Spring,
            parts: vec![self.on.clone()],
            detail: Some(Detail::Placed {
                at: self.at,
                way: self.up,
                ask: None,
            }),
        }
    }

    pub(crate) fn answer(&self, parts: &[Part]) -> Answer {
        let answer = self.looked(parts).unwrap_or_else(|fault| {
            Answer::new(Subject::Spring, Verdict::NotClear, fault.to_string())
        });
        self.key().apply(Answer {
            place: answer.place.or(Some(self.at)),
            ..answer
        })
    }

    /// The answer from the parts around the spring
    fn looked(&self, parts: &[Part]) -> Result<Answer> {
        let frame = Plane::facing(self.at, self.up)?.0;
        let free = self.spring.free_length.in_mm();
        let far = self.spring.outer.in_mm() / 2.0;
        let mut around = Vec::new();
        for part in parts {
            if !self.without.contains(part.name()) {
                let solid = part.placed_whole()?;
                around.push((part.name(), Lines::new(&solid, frame, [0.0, free], far)));
            }
        }
        Ok(match self.room(&around) {
            Room::Open(length) => self.judged(self.unguided(&around, length), length),
            Room::Blocked { by, height, at } => {
                let place = kernel::Affine::onto(frame).point(at);
                self.blocked(&by, height, place)
            }
        })
    }

    fn blocked(&self, by: &Name, height: f64, place: V3) -> Answer {
        let least = self.spring.solid_height();
        let text = format!(
            "of room for the coil, and then {by} is in it. The coil takes the room from {} to {} around its axis. Its coils touch at {least}",
            self.spring.inner_diameter(),
            self.spring.outer,
        );
        Answer {
            measured: Some(Length::mm(tidy((height * 1e4).round() / 1e4)).into()),
            place: Some(place.into()),
            assumptions: vec![format!(
                "measured along {COIL_WAYS} ways around the axis, so a rib between them is not seen"
            )],
            ..Answer::new(Subject::Spring, Verdict::Fails(Basis::Sampled), text)
        }
    }

    /// The answer for a spring that is held at a length, with the longest piece that nothing guides
    fn judged(&self, longest: f64, held: f64) -> Answer {
        let mean = self.spring.mean_diameter().in_mm();
        let free = self.spring.free_length.in_mm();
        let most = Length::mm(tidy(MOST_SLENDER * mean));
        let is_right = longest <= most.in_mm() + 1e-9;
        let slender = plain((self.spring.slenderness() * 100.0).round() / 100.0);
        let start =
            format!("without a guide, as it is {slender} times as long as its coil is wide");
        let is_guided = longest < free - 1e-9;
        let text = match (is_right, is_guided) {
            (true, false) => format!("{start}, and stays straight on its own"),
            (true, true) => format!("{start}, and a post or a channel guides the rest"),
            (false, _) => format!(
                "{start}, so it buckles. Put a post of up to {} inside of it or a channel of {} or more around it",
                self.spring.inner_diameter(),
                self.spring.outer
            ),
        };
        let text = if held < free {
            let held = Length::mm(tidy((held * 100.0).round() / 100.0));
            format!("{text}. It is held at {held}, and counts with its free length")
        } else {
            text
        };
        let verdict = if is_right {
            Verdict::Holds(Basis::Sampled)
        } else {
            Verdict::Fails(Basis::Sampled)
        };
        Answer {
            measured: Some(Length::mm(tidy(longest)).into()),
            limits: Some(Limits::AtMost(most.into())),
            assumptions: vec![
                "both ends of the spring rest flat, and it is pushed along its axis".into(),
            ],
            ..Answer::new(Subject::Spring, verdict, text)
        }
    }

    /// How far the coil has room, from the foot up
    fn room(&self, around: &[(&Name, Lines)]) -> Room {
        let free = self.spring.free_length.in_mm();
        let wire = self.spring.wire.in_mm();
        let inside = self.spring.inner_diameter().in_mm() / 2.0;
        // the inner side of the coil, its middle and its outer side
        let off = SKIN.min(wire / 4.0);
        let radii = [inside + off, inside + wire / 2.0, inside + wire - off];
        let spots: Vec<V3> = ways(COIL_WAYS)
            .flat_map(|way| radii.map(|radius| v3(way.x * radius, way.y * radius, 0.0)))
            .collect();
        // where the first material begins above each spot
        let mut met: Vec<(f64, V3, &Name)> = Vec::new();
        for spot in &spots {
            let all = around.iter().flat_map(|(name, lines)| {
                let above = lines.upright(kernel::v2(spot.x, spot.y)).into_iter();
                let above = above.filter(|own| own.to > SKIN && own.from < free - SKIN);
                above.map(|own| (own.from.max(0.0), *spot, *name))
            });
            met.extend(all.min_by(|a, b| a.0.total_cmp(&b.0)));
        }
        let lowest = met.iter().min_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(height, spot, by)) = lowest else {
            return Room::Open(free);
        };
        let level = met.iter().filter(|own| own.0 <= height + SKIN).count();
        let is_seat = level as f64 >= LEAST_SEAT * spots.len() as f64;
        let has_play = height >= self.spring.solid_height().in_mm() - SKIN;
        if is_seat && has_play {
            return Room::Open(height);
        }
        Room::Blocked {
            by: by.clone(),
            height,
            at: v3(spot.x, spot.y, height),
        }
    }

    /// The longest piece of the spring that nothing guides, in mm of its free length, when it is held
    /// at a length
    fn unguided(&self, around: &[(&Name, Lines)], held: f64) -> f64 {
        let play = self.play.in_mm();
        let inside = self.spring.inner_diameter().in_mm() / 2.0;
        let outside = self.spring.outer.in_mm() / 2.0;
        // a wall counts from the coil to as far as it may stand off. The room of the coil is clear
        let guides = |found: &[Stretch]| {
            let has_wall =
                |from: f64, to: f64| found.iter().any(|own| own.within(from, to).is_some());
            [
                has_wall((inside - play).max(0.0), inside),
                has_wall(outside, outside + play),
            ]
        };
        let is_guided = |height: f64| {
            let mut all_around = [true; 2];
            for way in ways(WAYS) {
                let mut here = [false; 2];
                for (_, lines) in around {
                    let [post, channel] = guides(&lines.outward(way, height));
                    here = [here[0] || post, here[1] || channel];
                }
                all_around = [all_around[0] && here[0], all_around[1] && here[1]];
            }
            all_around[0] || all_around[1]
        };
        // each height stands for as much of the spring, also when it is held shorter
        let (mut longest, mut run) = (0, 0);
        for k in 0..HEIGHTS {
            let share = (k as f64 + 0.5) / HEIGHTS as f64;
            run = if is_guided(held * share) { 0 } else { run + 1 };
            longest = longest.max(run);
        }
        self.spring.free_length.in_mm() * f64::from(longest) / HEIGHTS as f64
    }
}

impl From<SpringInstall> for Requirement {
    fn from(install: SpringInstall) -> Self {
        Self::of_spring(install)
    }
}

impl Digested for StandardSpring {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            outer,
            wire,
            free_length,
            active_turns,
        } = self;
        d.all(&[outer, wire, free_length]);
        d.number(*active_turns);
    }
}

impl Digested for SpringInstall {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            spring,
            at,
            up,
            on,
            play,
            without,
        } = self;
        d.all(&[spring, at, up, on, play, without]);
    }
}
