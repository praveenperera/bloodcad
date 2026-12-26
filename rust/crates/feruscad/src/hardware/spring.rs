//! Compression springs from a data sheet, and whether they buckle

use feruscad_units::Length;

use super::lines::{Lines, Stretch, ways};
use super::size::checked;
use crate::digest::{Digested, Digester};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;
use crate::place::{Direction, Plane};
use crate::point::Point3;
use crate::report::{Answer, Detail, Limits, Subject, Verdict};
use crate::require::Requirement;
use crate::solid::Solid;
use crate::spring::{CompressionSpring, SpringRise, SpringWire};
use crate::text::{plain, tidy};

/// The most turns of the coil that a spring may be long without something that guides it
const MOST_SLENDER: f64 = 4.0;

/// How many heights and ways a guide is looked for at
const HEIGHTS: usize = 40;
const WAYS: usize = 12;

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
/// of the design, and counts only the longest piece of the spring that has neither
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
        }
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

    pub(crate) fn answer(&self, parts: &[Part]) -> Answer {
        let answer = match self.unguided(parts) {
            Ok(longest) => self.judged(longest),
            Err(fault) => Answer::new(Subject::Spring, Verdict::NotClear, fault.to_string()),
        };
        Answer {
            parts: vec![self.on.clone()],
            detail: Some(Detail::Placed {
                at: self.at,
                way: self.up,
                ask: None,
            }),
            place: Some(self.at),
            ..answer
        }
    }

    fn judged(&self, longest: f64) -> Answer {
        let mean = self.spring.mean_diameter().in_mm();
        let free = self.spring.free_length.in_mm();
        let most = Length::mm(tidy(MOST_SLENDER * mean));
        let is_right = longest <= most.in_mm() + 1e-9;
        let slender = plain((self.spring.slenderness() * 100.0).round() / 100.0);
        let start =
            format!("without a guide, as it is {slender} times as long as its coil is wide");
        let text = match (is_right, longest < free) {
            (true, false) => format!("{start}, and stays straight on its own"),
            (true, true) => format!("{start}, and a post or a channel guides the rest"),
            (false, _) => format!(
                "{start}, so it buckles. Put a post of up to {} inside of it or a channel of {} or more around it",
                self.spring.inner_diameter(),
                self.spring.outer
            ),
        };
        let verdict = if is_right {
            Verdict::Holds
        } else {
            Verdict::Fails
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

    /// The longest piece of the spring that nothing guides, in mm
    fn unguided(&self, parts: &[Part]) -> Result<f64> {
        let frame = Plane::facing(self.at, self.up)?;
        let free = self.spring.free_length.in_mm();
        let play = self.play.in_mm();
        let inside = self.spring.inner_diameter().in_mm() / 2.0;
        let outside = self.spring.outer.in_mm() / 2.0;
        let mut lines = Vec::new();
        for part in parts {
            lines.push(Lines::new(
                &*part.placed_whole()?,
                frame.0,
                [0.0, free],
                0.0,
            ));
        }
        // a wall counts from the coil to as far as it may stand off
        let guides = |found: &[Stretch]| {
            let is_near = |own: &Stretch, from: f64, to: f64| own.within(from, to).is_some();
            [
                found
                    .iter()
                    .any(|own| is_near(own, (inside - play).max(0.0), inside)),
                found
                    .iter()
                    .any(|own| is_near(own, outside, outside + play)),
            ]
        };
        let is_guided = |height: f64| {
            let mut around = [true; 2];
            for way in ways(WAYS) {
                let mut here = [false; 2];
                for own in &lines {
                    let [post, channel] = guides(&own.outward(way, height));
                    here = [here[0] || post, here[1] || channel];
                }
                around = [around[0] && here[0], around[1] && here[1]];
            }
            around[0] || around[1]
        };
        let step = free / HEIGHTS as f64;
        let (mut longest, mut run) = (0.0_f64, 0.0);
        for k in 0..HEIGHTS {
            run = if is_guided(step * (k as f64 + 0.5)) {
                0.0
            } else {
                run + step
            };
            longest = longest.max(run);
        }
        Ok(longest)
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
        } = self;
        d.all(&[spring, at, up, on, play]);
    }
}
