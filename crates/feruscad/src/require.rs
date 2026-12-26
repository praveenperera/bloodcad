//! What a design asks of its parts

mod side;

use std::fmt;

use feruscad_kernel::REACH;
use feruscad_units::{Clearance, Density, Length, Mass, Positive, Typed, Volume};

use crate::digest::{Digested, Digester};
use crate::displacement::StillRule;
use crate::fault::{Fault, FaultCode, Result};
use crate::group::RigidGroup;
use crate::hardware::{FastenerInstall, SpringInstall};
use crate::holding::{Holding, StrengthRule};
use crate::item::PartItem;
use crate::joints::latch::LatchRule;
use crate::measure::MaterialDensity;
use crate::motion::order::AssemblyOrder;
use crate::motion::play::PartPlay;
use crate::motion::rule::MotionRule;
use crate::name::Name;
use crate::part::{Body, Part};
use crate::piece::Piece;
use crate::place::Direction;
use crate::point::Point3;
use crate::printer::{Fit, Gap, Printer};
use crate::report::{Answer, AnswerKey, Detail, Subject};
use crate::text::{point_text, tidy, way_id};
use crate::tolerance::ToleranceStack;

pub use side::FitSide;

/// How far a measured gap may be off, in mm, which facets of curves take up
pub(crate) const GAP_WITHIN: f64 = 0.02;

/// A slide is measured to this, in mm
pub(crate) const SLIDE_ERROR: f64 = 0.001;

/// What an answer measures, without the limits for it. A design asks each of them once
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Question {
    subject: Subject,
    parts: Vec<(Name, Option<usize>)>,
    /// What tells two questions of one subject about the same parts apart, as an ID has it
    detail: String,
}

impl From<AnswerKey> for Question {
    fn from(key: AnswerKey) -> Self {
        Self {
            subject: key.subject,
            parts: key.parts.into_iter().map(|name| (name, None)).collect(),
            detail: key.detail.map(|d| d.to_string()).unwrap_or_default(),
        }
    }
}

impl fmt::Display for Question {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<String> = self
            .parts
            .iter()
            .map(|(name, body)| match body {
                Some(row) => format!("{name} body {}", row + 1),
                None => name.to_string(),
            })
            .collect();
        write!(f, "{} of {}", self.subject.as_str(), parts.join(", "))
    }
}

/// Where the gap of a clearance is measured
///
/// The closest place alone cannot tell whether a lid sits in the middle of its box. On a side, the
/// second part slides that way until it meets the first one, so along a slanted wall the way is
/// longer than the gap
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sides {
    /// Only where the two parts are closest
    #[default]
    Closest,
    /// There, and both ways along a direction
    Along(Direction),
    /// There, and the four ways at right angles to a direction. For a world axis they run along the
    /// other two
    Around(Direction),
}

impl Digested for Sides {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Closest => d.text("closest"),
            Self::Along(way) => {
                d.text("along");
                way.digest_into(d);
            }
            Self::Around(axis) => {
                d.text("around");
                axis.digest_into(d);
            }
        }
    }
}

/// How a part rests on another one
///
/// ```
/// use feruscad::{Direction, RestOptions};
///
/// // a shelf that hangs on its bracket by a hook leans on it to the side too
/// let aside = RestOptions { down: Direction::X, ..RestOptions::default() };
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RestOptions {
    /// The way its weight pulls it in the finished object. Straight down unless you say otherwise
    pub down: Direction,
    /// How far it may still go that way before it meets the other one, 0 or more. It is measured to
    /// 0.001 mm, and is 0.05 mm unless you say otherwise
    pub within: Length,
}

impl Default for RestOptions {
    fn default() -> Self {
        Self {
            down: -Direction::Z,
            within: Length::mm(0.05),
        }
    }
}

/// How two parts of the finished object meet
///
/// Contact, clearance and press fit are separate, so a gap of zero is never a kind of clearance. A part
/// that nobody prints can have a [seat](Self::seats) of its own size
#[derive(Clone, Debug, PartialEq)]
pub struct PartFit {
    pub(crate) first: FitSide,
    pub(crate) second: FitSide,
    pub(crate) rule: FitRule,
}

/// What a fit asks for
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum FitRule {
    Clearance {
        gap: Gap,
        within: Clearance,
        pull: Point3,
        in_round_hole: bool,
        sides: Sides,
    },
    /// The overlap that the printer needs
    Press {
        in_round_hole: bool,
        pull: Point3,
    },
    /// An overlap that the design chose
    PressBy {
        overlap: Positive<Length>,
        within: Clearance,
        in_round_hole: bool,
    },
    RestsOn(RestOptions),
    /// The two touch, also on several sides, as a bearing does in a seat of its own size
    Seats,
}

impl Digested for PartFit {
    fn digest_into(&self, d: &mut Digester) {
        let Self {
            first,
            second,
            rule,
        } = self;
        d.all(&[first, second, rule]);
    }
}

impl Digested for FitRule {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::Clearance {
                gap,
                within,
                pull,
                in_round_hole,
                sides,
            } => {
                // a clearance without sides has the digest that it had before there were any
                let has_sides = *sides != Sides::Closest;
                d.text(if has_sides {
                    "clearance on sides"
                } else {
                    "clearance"
                });
                d.all(&[gap, &within.gap(), pull, in_round_hole]);
                if has_sides {
                    sides.digest_into(d);
                }
            }
            // the digest that it had before it could be in a round hole or pulled
            Self::Press {
                in_round_hole,
                pull,
            } => {
                if *in_round_hole {
                    d.text("press in a round hole");
                } else {
                    d.text("press");
                }
                if *pull != Point3::ORIGIN {
                    d.text("pulled");
                    pull.digest_into(d);
                }
            }
            Self::PressBy {
                overlap,
                within,
                in_round_hole,
            } => {
                d.text("press by");
                d.all(&[&overlap.get(), &within.gap(), in_round_hole]);
            }
            // straight down has the digest that it had before there were other ways
            Self::RestsOn(options) if *options == RestOptions::default() => d.text("rests on"),
            Self::RestsOn(RestOptions { down, within }) => {
                d.text("rests on, towards");
                d.all(&[down, within]);
            }
            Self::Seats => d.text("seats"),
        }
    }
}

/// The gap of a fit on one printer, in mm. Parts that touch are never within the limits of a
/// clearance. For a press fit it is zero or below, unless a round hole prints so much smaller that
/// the model has a gap
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GapLimits {
    /// With the allowance
    pub(crate) gap: f64,
    /// What of it is for a round hole that prints too small
    pub(crate) allowance: f64,
    pub(crate) within: f64,
}

impl GapLimits {
    /// Fails for a gap that is not larger than what it may be off, as no gap at all would pass then
    pub(crate) fn new(gap: f64, allowance: f64, within: f64) -> Result<Self> {
        Self::with_bias(gap, allowance, within, 0.0)
    }

    /// The limits for a requested gap on this printer, with any hole allowance and material bias
    pub(crate) fn for_gap(
        printer: &Printer,
        wanted: Gap,
        bias: Length,
        allowance: f64,
        within: f64,
    ) -> Result<Self> {
        let gap = printer.gap_with(wanted, bias).in_mm() + allowance;
        let bias = match wanted {
            Gap::Fit(_) => bias.in_mm(),
            Gap::Exact(_) => 0.0,
        };
        Self::with_bias(gap, allowance, within, bias)
    }

    fn with_bias(gap: f64, allowance: f64, within: f64, bias: f64) -> Result<Self> {
        let limits = Self {
            gap,
            allowance,
            within,
        };
        if limits.least() > 0.0 {
            return Ok(limits);
        }
        let mm = |x: f64| Length::mm(tidy(x));
        let reason = if gap <= 0.0 && allowance < 0.0 && gap > allowance {
            "the hole allowance of the printer leaves nothing of the gap".into()
        } else if gap <= 0.0 && bias < 0.0 {
            "the clearance bias of the printer for the filament leaves nothing of the gap".into()
        } else {
            format!(
                "the gap of {} may be off by {}, so parts that touch would pass",
                mm(gap),
                mm(within)
            )
        };
        let fault = Fault::new(FaultCode::NoGap, "clearance", reason);
        let minimum = (within - bias - allowance).max(0.0);
        Err(fault.hint(format!("ask for more than {}", mm(minimum))))
    }

    /// The least that may be measured, as a report rounds it
    pub(crate) fn least(&self) -> f64 {
        tidy(self.gap - self.within)
    }

    /// The most that may be measured, as a report rounds it
    pub(crate) fn most(&self) -> f64 {
        tidy(self.gap + self.within)
    }
}

impl PartFit {
    fn between(first: FitSide, second: FitSide, rule: FitRule) -> Result<Self> {
        first.differs_from(&second)?;
        Ok(Self {
            first,
            second,
            rule,
        })
    }

    /// Fails unless both sides are something else in the parts of a design, which may not be those
    /// that the fit was made with. Gives both sides resolved against those parts
    pub(crate) fn is_about(&self, parts: &[Part]) -> Result<[FitSide; 2]> {
        if !self.sides().into_iter().any(FitSide::is_inside_part) {
            return Ok([self.first.clone(), self.second.clone()]);
        }
        let own = |side: &FitSide| {
            let part = parts.iter().find(|p| p.name() == side.part());
            part.map_or(Ok(side.clone()), |part| side.of(part))
        };
        let (first, second) = (own(&self.first)?, own(&self.second)?);
        first.differs_from(&second)?;
        Ok([first, second])
    }

    /// Asks for a gap between two parts, measured as the shortest distance: a class such as
    /// [`Fit::Sliding`], or a [`Clearance`]
    ///
    /// The measured gap may be off by 0.02 mm, which facets of curves take up. A length has to be
    /// larger than that, or parts that touch would pass. [`Design::new`](crate::Design::new) knows
    /// the printer, and refuses a class whose gap is too small. [`Part::body_at`] gives one body of
    /// a part that prints in place, and [`Part::piece`] and [`Part::pin`] give what a split part
    /// comes apart into
    pub fn clearance(
        first: impl Into<FitSide>,
        second: impl Into<FitSide>,
        gap: impl Into<Gap>,
    ) -> Result<Self> {
        let (first, second, gap) = (first.into(), second.into(), gap.into());
        if gap == Gap::Fit(Fit::Press) {
            let subject = format!("{}, {}", first.item(), second.item());
            let fault = Fault::new(
                FaultCode::NoGap,
                subject,
                "a press fit has no gap that a clearance could measure",
            );
            return Err(fault.hint(
                "use `press` for a tight fit, `of_class` where the class is an input, or `rests_on` for a part that lies on another one",
            ));
        }
        let within = Clearance::new(Length::mm(GAP_WITHIN))?;
        let fit = Self::between(
            first,
            second,
            FitRule::Clearance {
                gap,
                within,
                pull: Point3::ORIGIN,
                in_round_hole: false,
                sides: Sides::Closest,
            },
        )?;
        fit.leaves_room()
    }

    /// The same, unless its gap is a length that is too small for any printer, or has to be closer
    /// on its sides than they can be measured
    fn leaves_room(self) -> Result<Self> {
        if let FitRule::Clearance { within, sides, .. } = self.rule
            && sides != Sides::Closest
            && within.gap().in_mm() < SLIDE_ERROR
        {
            let finest = Length::mm(SLIDE_ERROR);
            let reason = format!(
                "the gap on a side is measured to {finest}, so it may not have to be closer than that"
            );
            let fault = Fault::new(FaultCode::OutOfRange, "clearance", reason);
            return Err(self.names(fault.measured(within.gap(), finest)));
        }
        if let FitRule::Clearance {
            gap: Gap::Exact(gap),
            within,
            ..
        } = self.rule
        {
            GapLimits::new(gap.gap().in_mm(), 0.0, within.gap().in_mm())
                .map_err(|e| self.names(e))?;
        }
        Ok(self)
    }

    /// The gap that it asks for on a printer, below zero for an overlap. None for parts that rest on
    /// each other. The `bias` is what the filaments of both parts add to a class of fit
    pub(crate) fn limits(&self, printer: &Printer, bias: Length) -> Result<Option<GapLimits>> {
        let allowance = |in_round_hole| match in_round_hole {
            true => printer.hole(Length::ZERO).in_mm() / 2.0,
            false => 0.0,
        };
        match self.rule {
            FitRule::Clearance {
                gap,
                within,
                in_round_hole,
                ..
            } => {
                let allowance = allowance(in_round_hole);
                GapLimits::for_gap(printer, gap, bias, allowance, within.gap().in_mm())
                    .map(Some)
                    .map_err(|e| self.names(e))
            }
            FitRule::PressBy {
                overlap,
                within,
                in_round_hole,
            } => {
                let allowance = allowance(in_round_hole);
                Ok(Some(GapLimits {
                    gap: allowance - overlap.get().in_mm(),
                    allowance,
                    within: within.gap().in_mm(),
                }))
            }
            FitRule::Press { in_round_hole, .. } => {
                let allowance = allowance(in_round_hole);
                Ok(Some(GapLimits {
                    gap: printer.gap_with(Fit::Press.into(), bias).in_mm() + allowance,
                    allowance,
                    within: GAP_WITHIN,
                }))
            }
            FitRule::Seats => Ok(Some(GapLimits {
                gap: 0.0,
                allowance: 0.0,
                within: GAP_WITHIN,
            })),
            FitRule::RestsOn(_) => Ok(None),
        }
    }

    /// The fault with both parts in it
    fn names(&self, fault: Fault) -> Fault {
        let [first, second] = self.sides().map(FitSide::item);
        fault.about(format!("{first}, {second}"))
    }

    /// What a class of fit asks for, such as one that is an input of a model
    ///
    /// A press fit asks for [`PartFit::press`], and any other class for a clearance with the second
    /// part `pulled` before the gap is measured. Parts that press sit tight in place, so it makes no
    /// difference to them
    pub fn of_class(
        first: impl Into<PartItem>,
        second: impl Into<PartItem>,
        class: Fit,
        pulled: impl Into<Point3>,
    ) -> Result<Self> {
        let (first, second) = (first.into(), second.into());
        match class {
            Fit::Press => Self::press(first, second),
            Fit::Snug | Fit::Sliding | Fit::Loose => {
                Self::clearance(first, second, class)?.pulled(pulled)
            }
        }
    }

    /// Parts that go together with force. They may overlap by what the printer needs, but nowhere
    /// deeper. Only whole parts press, as nobody pushes the bodies of one together
    ///
    /// Depth is the width of the widest ball that fits into what the two share. The answer gives the
    /// deepest place that was found, and it is proven that no other one is deeper than the limit. A
    /// deeper place is never passed over in silence. Three things follow from this:
    ///
    /// - A rib or tooth no wider than the allowed overlap passes, whatever its height. One of 0.3 mm
    ///   that is only 0.05 mm wide counts as 0.05 mm deep. At its foot on a pressed wall it is a
    ///   little deeper, so there it has to be narrower: with 0.12 mm allowed, on a wall that is 0.1 mm
    ///   deep, up to 0.09 mm wide
    /// - Pressed walls leave room for a wider ball in the corner where they meet. When both are as
    ///   deep as the limit and meet at a right angle, that is up to 18 percent more, and up to 28
    ///   percent more for three walls. For two walls at 60 degrees it is up to 34 percent, and up to 40
    ///   percent where a floor meets them. Sharper corners count in full, and so does the point of a
    ///   spike. A corner that is left out passes while each wall on its own is within the limit, and the
    ///   answer names it and how deep it is at most
    /// - The proof has a budget of steps. When it runs out, the answer is not clear and names the place
    ///   that is left
    pub fn press(first: impl Into<PartItem>, second: impl Into<PartItem>) -> Result<Self> {
        let rule = FitRule::Press {
            in_round_hole: false,
            pull: Point3::ORIGIN,
        };
        Self::between(first.into().into(), second.into().into(), rule)
    }

    /// The same with an overlap that no printer changes, such as one that a test print showed to hold
    ///
    /// The measured overlap may be off by 0.02 mm to either side, or by what [`PartFit::within`]
    /// says. It has to be larger than that, or parts that only touch would pass as pressed. The answer
    /// is about the deepest place, and [`PartFit::press`] says what counts as deep
    ///
    /// ```
    /// use feruscad::{Part, PartFit, Point3, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let block = |x: f64| {
    ///     let center = Point3::new(mm(x), mm(0.0), mm(0.0));
    ///     Solid::block(mm(10.0), mm(10.0), mm(10.0), center)
    /// };
    /// let (left, right) = (Part::new("left", &block(0.0)?)?, Part::new("right", &block(9.95)?)?);
    /// PartFit::press_by(&left, &right, mm(0.05))?;
    /// assert!(PartFit::press_by(&left, &right, mm(0.01)).is_err());
    /// # Ok(())
    /// # }
    /// ```
    pub fn press_by(
        first: impl Into<PartItem>,
        second: impl Into<PartItem>,
        overlap: Length,
    ) -> Result<Self> {
        let (first, second) = (first.into(), second.into());
        let names = format!("{first}, {second}, overlap");
        let chosen = Positive::new(overlap).map_err(|e| Fault::from(e).about(names.clone()))?;
        if overlap.in_mm() > REACH {
            let fault = Fault::new(FaultCode::OutOfRange, names, "it is out of reach");
            return Err(fault.measured(overlap, Length::mm(REACH)));
        }
        let rule = FitRule::PressBy {
            overlap: chosen,
            within: Clearance::new(Length::mm(GAP_WITHIN))?,
            in_round_hole: false,
        };
        Self::between(first.into(), second.into(), rule)?.leaves_overlap()
    }

    /// The same, unless parts that only touch would pass as pressed
    fn leaves_overlap(self) -> Result<Self> {
        if let FitRule::PressBy {
            overlap, within, ..
        } = self.rule
            && tidy(overlap.get().in_mm()) <= tidy(within.gap().in_mm())
        {
            let reason = format!(
                "the overlap of {} may be off by {}, so parts that only touch would pass",
                overlap.get(),
                within.gap()
            );
            let fault = Fault::new(FaultCode::OutOfRange, "press", reason)
                .hint("ask for a larger overlap, or for the one that the printer needs");
            // the next one that a person types, as the same one is refused too
            let works = Length::mm(tidy(within.gap().in_mm() + 0.001));
            return Err(self.names(fault.measured(overlap.get(), works)));
        }
        Ok(self)
    }

    /// The first part lies on the second one, or a body of a part that prints in place on another one
    pub fn rests_on(upper: impl Into<FitSide>, lower: impl Into<FitSide>) -> Result<Self> {
        Self::rests_on_with(upper, lower, RestOptions::default())
    }

    /// The same with another way that its weight pulls it, or another limit for how far it may still
    /// go
    pub fn rests_on_with(
        upper: impl Into<FitSide>,
        lower: impl Into<FitSide>,
        options: RestOptions,
    ) -> Result<Self> {
        // without a negative zero, which would be another digest for the same wish
        let within = Length::mm(options.within.in_mm() + 0.0);
        let rule = FitRule::RestsOn(RestOptions { within, ..options });
        let fit = Self::between(upper.into(), lower.into(), rule)?;
        if (0.0..=REACH).contains(&within.in_mm()) {
            return Ok(fit);
        }
        let reason = "how far it may still go down is 0 or more, and in reach";
        let fault = Fault::new(FaultCode::OutOfRange, "rests on", reason);
        let limit = if within.in_mm() > REACH { REACH } else { 0.0 };
        Err(fit.names(fault.measured(within, Length::mm(limit))))
    }

    /// A bought part and the seat that has its size: a bearing in its bore, a rail in its groove, a motor on
    /// its flange. The two touch, on one side or on many
    ///
    /// They have to come closer than 0.02 mm somewhere, and may nowhere be deeper than that in each
    /// other. The facets of two round walls of one size are a little in each other, and without this that
    /// is an overlap already. Any deeper place still is one.
    /// [`Design::new`](crate::Design::new) refuses it for two parts that both print, since printed parts of
    /// the same size do not go together
    ///
    /// It says nothing about force, so a motion does not take one of them along with the other
    ///
    /// ```
    /// use feruscad::{Part, PartFit, Point3, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let round = |radius: f64| Solid::cylinder(mm(radius), mm(7.0), Point3::ORIGIN);
    /// let bearing = Part::reference("bearing", &round(11.0)?)?;
    /// let ring = Part::new("ring", &round(15.0)?.cut(&round(11.0)?)?)?;
    /// PartFit::seats(&bearing, &ring)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn seats(first: impl Into<PartItem>, second: impl Into<PartItem>) -> Result<Self> {
        Self::between(first.into().into(), second.into().into(), FitRule::Seats)
    }

    /// Fails for a seat between two parts that both print
    pub(crate) fn check_seat(&self, parts: &[Part]) -> Result<()> {
        let is_bought = |name: &Name| parts.iter().any(|p| p.name() == name && p.is_reference());
        if self.rule != FitRule::Seats || self.parts().into_iter().any(is_bought) {
            return Ok(());
        }
        let reason = "both parts print, and printed parts of the same size do not go together";
        let fault = self.names(Fault::new(FaultCode::BadOptions, "seats", reason));
        Err(fault.hint(
            "ask for a `clearance`, a `press` or `rests_on`, or make the bought one a `reference`",
        ))
    }

    /// The same, with the second part moved before the gap is measured
    ///
    /// The gap between parts that rest on each other is zero. Give the way the part comes off, far
    /// enough to clear its seat and short enough to stay in the gap. Other fits than a clearance
    /// have no such way
    pub fn pulled(mut self, by: impl Into<Point3>) -> Result<Self> {
        let FitRule::Clearance { pull, .. } = &mut self.rule else {
            return Err(self.only_for_clearance("pulled"));
        };
        *pull = by.into();
        Ok(self)
    }

    /// The same, with another limit for how far the measured gap may be off, which has to be
    /// smaller than the gap, or than the overlap that a press fit says. On a side it is 0.001 mm or
    /// more, as closer is not measured there
    pub fn within(mut self, most: Clearance) -> Result<Self> {
        match &mut self.rule {
            FitRule::Clearance { within, .. } | FitRule::PressBy { within, .. } => *within = most,
            FitRule::Press { .. } | FitRule::RestsOn(_) | FitRule::Seats => {
                return Err(self.only_with_number("within"));
            }
        }
        self.leaves_room()?.leaves_overlap()
    }

    /// The same for a gap in a round hole with a diameter from
    /// [`Printer::hole`](crate::Printer::hole), which adds half of the allowance to it
    ///
    /// An overlap is the one after printing. In the model it is smaller by that half, down to a gap
    pub fn in_round_hole(mut self) -> Result<Self> {
        match &mut self.rule {
            FitRule::Clearance { in_round_hole, .. }
            | FitRule::Press { in_round_hole, .. }
            | FitRule::PressBy { in_round_hole, .. } => {
                *in_round_hole = true;
                Ok(self)
            }
            FitRule::RestsOn(_) | FitRule::Seats => {
                let reason = "`in_round_hole` is only for a clearance or a press fit";
                Err(self.names(Fault::new(FaultCode::BadOptions, "fit", reason)))
            }
        }
    }

    /// The same, with the gap measured on these sides too. Each has to keep the same limits as the
    /// closest place, and one where the parts never meet has no gap and fails
    ///
    /// ```
    /// use feruscad::{Direction, Fit, Part, PartFit, Point3, Sides, Solid, mm};
    ///
    /// # fn main() -> feruscad::Result<()> {
    /// let size = Point3::new(mm(9.0), mm(9.0), mm(9.0));
    /// let part = |name| Part::new(name, &Solid::block(size.x, size.y, size.z, Point3::ORIGIN)?);
    /// let (cup, lid) = (part("cup")?, part("lid")?);
    /// // the lid rests on the rim, and its lip has the same gap to the left, right, front and back
    /// let up = Point3::new(mm(0.0), mm(0.0), mm(1.0));
    /// let fit = PartFit::clearance(&cup, &lid, Fit::Sliding)?.pulled(up)?;
    /// fit.on_sides(Sides::Around(Direction::Z))?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn on_sides(mut self, measured: Sides) -> Result<Self> {
        let FitRule::Clearance { sides, .. } = &mut self.rule else {
            let is_press = matches!(self.rule, FitRule::Press { .. } | FitRule::PressBy { .. });
            if is_press && measured != Sides::Closest {
                let reason = "parts of a press fit have no gap on their sides";
                return Err(self.names(Fault::new(FaultCode::NoGap, "press", reason)));
            }
            return Err(self.only_for_clearance("on_sides"));
        };
        *sides = measured;
        self.leaves_room()
    }

    fn only_for_clearance(&self, what: &str) -> Fault {
        let reason = format!("`{what}` is only for a clearance");
        self.names(Fault::new(FaultCode::BadOptions, "fit", reason))
    }

    fn only_with_number(&self, what: &str) -> Fault {
        let reason = format!(
            "`{what}` is only for a clearance, or for a press fit that says how far it overlaps"
        );
        self.names(Fault::new(FaultCode::BadOptions, "fit", reason))
    }

    /// Whether the two hold each other by force
    pub(crate) fn is_press(&self) -> bool {
        matches!(self.rule, FitRule::Press { .. } | FitRule::PressBy { .. })
    }

    /// What the answer to it is about
    pub(crate) fn subject(&self) -> Subject {
        match self.rule {
            FitRule::RestsOn(_) => Subject::RestsOn,
            FitRule::Clearance { .. }
            | FitRule::Press { .. }
            | FitRule::PressBy { .. }
            | FitRule::Seats => Subject::Clearance,
        }
    }

    /// What tells its answer from those of other fits between the same parts
    pub(crate) fn detail(&self) -> Option<Detail> {
        self.detail_with_way(None)
    }

    /// The same with a side direction that the check measures
    pub(crate) fn detail_with_way(&self, way: Option<Direction>) -> Option<Detail> {
        let sides = [self.first.inside(), self.second.inside()];
        let (pull, way) = match self.rule {
            FitRule::Clearance { pull, .. } | FitRule::Press { pull, .. } => {
                ((pull != Point3::ORIGIN).then_some(pull), way)
            }
            FitRule::PressBy { .. } | FitRule::Seats => (None, way),
            FitRule::RestsOn(options) => (
                None,
                way.or_else(|| (way_id(options.down.0) != "-z").then_some(options.down)),
            ),
        };
        Detail::fit(sides, pull, way)
    }

    /// What it measures, with `sides` resolved against the design's parts. The gap between two
    /// parts or bodies is the same from both sides
    pub(crate) fn question(&self, sides: &[FitSide; 2]) -> Question {
        let subject = self.subject();
        let (pull, down) = match self.rule {
            FitRule::Clearance { pull, .. } | FitRule::Press { pull, .. } => (pull, None),
            FitRule::PressBy { .. } | FitRule::Seats => (Point3::ORIGIN, None),
            FitRule::RestsOn(options) => (Point3::ORIGIN, Some(options.down)),
        };
        let first = (sides[0].item().name(), sides[0].row());
        let second = (sides[1].item().name(), sides[1].row());
        let (first, second, pull) = if subject == Subject::Clearance && second < first {
            (second, first, -pull)
        } else {
            (first, second, pull)
        };
        Question {
            subject,
            parts: vec![first, second],
            detail: match down {
                Some(down) => way_id(down.0),
                None => point_text(pull.into()),
            },
        }
    }
    /// The names of both parts, which are the same for two bodies of one part
    pub fn parts(&self) -> [&Name; 2] {
        [self.first.part(), self.second.part()]
    }

    /// The largest adjustment for the filaments on both sides
    pub(crate) fn bias<'a>(
        &self,
        printer: &Printer,
        pieces: impl Iterator<Item = &'a Piece>,
    ) -> Length {
        let sides = self.sides();
        let bodies = pieces
            .filter(|piece| sides.iter().any(|side| *side.item() == piece.item))
            .flat_map(|piece| &piece.bodies);
        printer.bias_for(bodies.map(Body::filament))
    }

    /// Both parts, or the bodies of them that it is about
    pub fn sides(&self) -> [&FitSide; 2] {
        [&self.first, &self.second]
    }
}

/// Something that has to hold for a part or for parts that move, beside what every part needs to
/// print
///
/// [`Motion::keeps_clear`](crate::Motion::keeps_clear) and
/// [`Motion::stays_down`](crate::Motion::stays_down) make those for parts that move,
/// [`Motion::keeps_clear_with_play`](crate::Motion::keeps_clear_with_play) and
/// [`Requirement::clearance_with_play`] for parts that are off by play or a load,
/// [`PartPlay`](crate::PartPlay) for how far a part can go,
/// [`AssemblyOrder`](crate::AssemblyOrder) for how the parts go together, and
/// [`SnapLatch::in_part`](crate::SnapLatch::in_part) for the force that opens a latch.
/// [`FastenerInstall`](crate::FastenerInstall) is one for a screw and
/// [`SpringInstall`](crate::SpringInstall) for a spring
#[derive(Clone, Debug, PartialEq)]
pub struct Requirement(Asked);

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Part(PartRule),
    Motion(Box<MotionRule>),
    Play(PartPlay),
    Order(AssemblyOrder),
    Latch(LatchRule),
    /// Parts that stand still, each with its play
    Still(Box<StillRule>),
    Fastener(Box<FastenerInstall>),
    Spring(Box<SpringInstall>),
    Stack(Box<ToleranceStack>),
}

/// What has to hold for one part
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartRule {
    pub(crate) part: Name,
    pub(crate) rule: Rule,
}

/// What a requirement asks for
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Rule {
    VolumeAtMost(Positive<Volume>),
    VolumeAtLeast(Positive<Volume>),
    MassAtMost {
        limit: Positive<Mass>,
        density: MaterialDensity,
    },
    /// Along x, y and z
    FitsIn([Positive<Length>; 3]),
    Holds(Box<StrengthRule>),
}

impl Digested for Requirement {
    fn digest_into(&self, d: &mut Digester) {
        let Self(asked) = self;
        match asked {
            // this has no name of its own, as it was the only kind once
            Asked::Part(PartRule { part, rule }) => d.all(&[part, rule]),
            Asked::Motion(motion) => {
                d.text("motion");
                motion.digest_into(d);
            }
            Asked::Play(play) => {
                d.text("play");
                play.digest_into(d);
            }
            Asked::Order(order) => {
                d.text("assembly order");
                order.digest_into(d);
            }
            Asked::Latch(rule) => {
                d.text("latch");
                rule.digest_into(d);
            }
            Asked::Still(rule) => {
                d.text("clearance with play");
                rule.digest_into(d);
            }
            Asked::Fastener(install) => {
                d.text("fastener");
                install.digest_into(d);
            }
            Asked::Spring(install) => {
                d.text("spring");
                install.digest_into(d);
            }
            Asked::Stack(stack) => {
                d.text("tolerance stack");
                stack.digest_into(d);
            }
        }
    }
}

impl Digested for Rule {
    fn digest_into(&self, d: &mut Digester) {
        match self {
            Self::VolumeAtMost(most) => {
                d.text("volume at most");
                most.digest_into(d);
            }
            Self::VolumeAtLeast(least) => {
                d.text("volume at least");
                least.digest_into(d);
            }
            Self::MassAtMost { limit, density } => {
                d.text("mass at most");
                d.all(&[limit, &density.get()]);
            }
            Self::FitsIn(room) => {
                d.text("fits in");
                room.digest_into(d);
            }
            Self::Holds(holding) => {
                d.text("holds");
                holding.digest_into(d);
            }
        }
    }
}

/// A limit of a requirement. Nothing can be told of a part from one that is no number, and none holds
/// at zero or below
fn limit<Q: Typed>(part: &Part, what: &str, value: Q) -> Result<Positive<Q>> {
    Positive::new(value).map_err(|e| Fault::from(e).about(format!("part {}, {what}", part.name())))
}

impl PartRule {
    pub(crate) fn key(&self) -> AnswerKey {
        AnswerKey {
            subject: self.subject(),
            parts: vec![self.part.clone()],
            detail: None,
        }
    }

    /// What the answer to it is about
    pub(crate) fn subject(&self) -> Subject {
        match self.rule {
            Rule::VolumeAtMost(_) => Subject::VolumeAtMost,
            Rule::VolumeAtLeast(_) => Subject::VolumeAtLeast,
            Rule::MassAtMost { .. } => Subject::MassAtMost,
            Rule::FitsIn(_) => Subject::Size,
            Rule::Holds(_) => Subject::Strength,
        }
    }
}

/// Every limit has to be a finite number above zero
impl Requirement {
    fn of(part: &Part, rule: Rule) -> Self {
        Self(Asked::Part(PartRule {
            part: part.name().clone(),
            rule,
        }))
    }

    pub(crate) fn of_motion(rule: MotionRule) -> Self {
        Self(Asked::Motion(Box::new(rule)))
    }

    pub(crate) fn of_play(play: PartPlay) -> Self {
        Self(Asked::Play(play))
    }

    pub(crate) fn of_order(order: AssemblyOrder) -> Self {
        Self(Asked::Order(order))
    }

    pub(crate) fn of_latch(rule: LatchRule) -> Self {
        Self(Asked::Latch(rule))
    }

    pub(crate) fn of_still(rule: StillRule) -> Self {
        Self(Asked::Still(Box::new(rule)))
    }

    pub(crate) fn of_fastener(install: FastenerInstall) -> Self {
        Self(Asked::Fastener(Box::new(install)))
    }

    pub(crate) fn of_spring(install: SpringInstall) -> Self {
        Self(Asked::Spring(Box::new(install)))
    }

    /// Bind each question to the design before any findings can be combined
    pub(crate) fn bind(
        &self,
        parts: &[Part],
        fits: &[PartFit],
        groups: &[RigidGroup],
    ) -> Result<Vec<AnswerKey>> {
        let key = match &self.0 {
            Asked::Part(rule) => rule.key(),
            Asked::Motion(motion) => {
                motion.check_parts(parts)?;
                for group in groups {
                    motion.check_bound(group)?;
                }
                motion.check_loose(parts, fits, groups)?;
                return Ok(motion.keys(parts));
            }
            Asked::Play(play) => {
                for group in groups {
                    play.check_bound(group)?;
                }
                return Ok(play.keys());
            }
            Asked::Order(order) => {
                for group in groups {
                    order.check_bound(group)?;
                }
                order.key()
            }
            Asked::Still(rule) => {
                rule.check_fits(fits)?;
                rule.key()
            }
            Asked::Stack(stack) => {
                stack.check()?;
                stack.key()
            }
            Asked::Latch(rule) => rule.key(),
            Asked::Fastener(install) => return Ok(install.keys()),
            Asked::Spring(install) => install.key(),
        };
        Ok(vec![key])
    }

    /// A length stays within its limits over all of its tolerances. A design has one stack of a name
    /// about the same parts
    pub fn tolerance_stack(stack: impl Into<ToleranceStack>) -> Self {
        Self(Asked::Stack(Box::new(stack.into())))
    }

    /// The part has at most this much material
    ///
    /// Volumes and masses are those of the facets that print. The facets of a round hole leave a
    /// little more material than its circle, and those of a ball a little less than the ball
    ///
    /// Bodies of a [reference](crate::Part::reference) part may be in each other, and what they share counts
    /// once
    pub fn volume_at_most(part: &Part, most: Volume) -> Result<Self> {
        let most = limit(part, "most volume", most)?;
        Ok(Self::of(part, Rule::VolumeAtMost(most)))
    }

    /// The part has at least this much material, counted as in [`volume_at_most`](Self::volume_at_most)
    pub fn volume_at_least(part: &Part, least: Volume) -> Result<Self> {
        let least = limit(part, "least volume", least)?;
        Ok(Self::of(part, Rule::VolumeAtLeast(least)))
    }

    /// The part weighs at most this much, printed without hollows. A [reference](crate::Part::reference) part
    /// counts as solid as its model
    ///
    /// The density is above 0 and at most 100 g/cm³
    pub fn mass_at_most(part: &Part, most: Mass, density: Density) -> Result<Self> {
        let rule = Rule::MassAtMost {
            limit: limit(part, "most mass", most)?,
            density: MaterialDensity::new(format!("part {}, density", part.name()), density)?,
        };
        Ok(Self::of(part, rule))
    }

    /// The part as modeled is no larger than this along x, y and z
    pub fn fits_in(part: &Part, size: impl Into<Point3>) -> Result<Self> {
        let Point3 { x, y, z } = size.into();
        let room = [
            limit(part, "room along x", x)?,
            limit(part, "room along y", y)?,
            limit(part, "room along z", z)?,
        ];
        Ok(Self::of(part, Rule::FitsIn(room)))
    }

    /// The part holds a load, in the filament that it prints with. That needs a profile, which
    /// [`Filament::with_profile`](crate::Filament::with_profile) gives it
    ///
    /// The answer comes from a model that nobody has compared with broken parts yet. It takes from
    /// seconds to minutes
    pub fn holds(part: &Part, what: Holding) -> Result<Self> {
        let what = what.bind(part)?;
        Ok(Self::of(part, Rule::Holds(Box::new(what))))
    }

    /// The name of the part, or none for a motion, an assembly order, a screw, a tolerance stack, or a clearance with play, which are about several
    pub fn part(&self) -> Option<&Name> {
        match &self.0 {
            Asked::Part(rule) => Some(&rule.part),
            Asked::Play(play) => Some(play.part()),
            Asked::Latch(rule) => Some(&rule.part),
            Asked::Spring(install) => Some(install.on()),
            Asked::Motion(_)
            | Asked::Stack(_)
            | Asked::Order(_)
            | Asked::Still(_)
            | Asked::Fastener(_) => None,
        }
    }

    /// All parts that a design needs for it
    pub(crate) fn names(&self) -> Vec<&Name> {
        match &self.0 {
            Asked::Play(play) => play.names().collect(),
            Asked::Still(rule) => rule.names().iter().collect(),
            Asked::Order(order) => order.names().collect(),
            Asked::Fastener(install) => install.names().collect(),
            Asked::Spring(install) => install.names().collect(),
            Asked::Stack(stack) => stack.parts(),
            _ => self.part().into_iter().collect(),
        }
    }

    /// The answers that need more than one part at rest, such as those about parts that move
    pub(crate) fn moving_answers(
        &self,
        parts: &[Part],
        fits: &[PartFit],
        groups: &[RigidGroup],
        printer: &Printer,
    ) -> Vec<Answer> {
        match &self.0 {
            Asked::Part(_) => Vec::new(),
            Asked::Motion(motion) => motion.answers(parts, fits, groups),
            Asked::Play(play) => play.answers(parts, fits),
            Asked::Order(order) => vec![order.answer(parts, fits)],
            Asked::Latch(rule) => vec![rule.answer()],
            Asked::Still(rule) => vec![rule.answer(parts, fits)],
            Asked::Fastener(install) => install.answers(parts),
            Asked::Spring(install) => vec![install.answer(parts)],
            Asked::Stack(stack) => vec![
                stack
                    .key()
                    .apply(stack.report(parts, printer).into_answer()),
            ],
        }
    }

    /// The tolerance stack that it asks for, if it is one
    pub fn stack(&self) -> Option<&ToleranceStack> {
        match &self.0 {
            Asked::Stack(stack) => Some(stack),
            _ => None,
        }
    }

    pub(crate) fn rule(&self) -> Option<&PartRule> {
        match &self.0 {
            Asked::Part(rule) => Some(rule),
            _ => None,
        }
    }

    pub(crate) fn motion(&self) -> Option<&MotionRule> {
        match &self.0 {
            Asked::Motion(motion) => Some(motion),
            _ => None,
        }
    }

    pub(crate) fn order(&self) -> Option<&AssemblyOrder> {
        match &self.0 {
            Asked::Order(order) => Some(order),
            _ => None,
        }
    }
}
