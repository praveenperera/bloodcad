//! Values that change along a path: how an outline turns, grows and moves on its way

use super::error::SweepError;
use super::guides::SweepGuides;
use crate::trig::hypot;
use crate::wire::Wire;

/// The most that an outline may turn on the way, in degrees
const MOST_TURN: f64 = 360_000.0;

/// The largest factor by which an outline may grow
const MOST_GROWTH: f64 = 1e3;

/// How far the profile has turned at a share of the way along the path, from 0 to 1
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwistStop {
    /// The share of the way
    pub at: f64,
    /// How far it has turned there
    pub degrees: f64,
}

/// How the profile turns around the path, on top of its frame. Counterclockwise seen from the end
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepTwist {
    /// Not at all
    #[default]
    None,
    /// Degrees over the whole path, at an even rate
    Total(f64),
    /// Degrees over the whole path, slowly at both ends
    Eased(f64),
    /// Degrees for each mm of the path
    PerMm(f64),
    /// Runs smoothly from stop to stop, and never past one. The stops rise from 0 to 1
    Stops(Vec<TwistStop>),
    /// Turns at an even rate from each stop to the next, so the rate changes at once at a stop
    EvenStops(Vec<TwistStop>),
}

/// The size of the profile at a share of the way along the path, from 0 to 1
///
/// Both factors are along the axes of the sketch, before it twists
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeStop {
    /// The share of the way
    pub at: f64,
    /// The factor along sketch x
    pub x: f64,
    /// The factor along sketch y
    pub y: f64,
}

/// How the profile grows and shrinks around the path
#[derive(Clone, Debug, Default, PartialEq)]
pub enum SweepSize {
    /// Not at all
    #[default]
    Same,
    /// Size of the end compared with the start, reached at an even rate
    To(f64),
    /// Size of the end compared with the start, reached slowly at both ends
    EasedTo(f64),
    /// Runs smoothly from stop to stop, and never past one. The stops rise from 0 to 1
    Stops(Vec<SizeStop>),
    /// Changes at an even rate from each stop to the next, which can leave an edge at a stop
    EvenStops(Vec<SizeStop>),
    /// Stretches the profile along sketch x until its largest x lies on a second path
    ///
    /// Measured where that path crosses the plane square to the first one. Sketch x has to look at
    /// that side, so set `up` or the frame
    WidthTo(Wire),
    /// The same with one factor for x and y
    ReachTo(Wire),
    /// Stretches and moves the profile until its sides lie on the paths given
    Guides(SweepGuides),
}

/// How fast something changes and how sharply that rate changes, at most
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Motion {
    pub(super) rate: f64,
    pub(super) bend: f64,
}

impl Motion {
    /// The larger of both
    pub(super) fn or(self, b: Self) -> Self {
        Self {
            rate: self.rate.max(b.rate),
            bend: self.bend.max(b.bend),
        }
    }
}

/// A value at a share of the path, and how fast it changes before and after it. They differ at a
/// corner
#[derive(Clone, Copy, Debug)]
pub(super) struct LawKnot {
    pub(super) at: f64,
    pub(super) value: f64,
    arrive: f64,
    leave: f64,
}

impl LawKnot {
    fn smooth(at: f64, value: f64, slope: f64) -> Self {
        Self {
            at,
            value,
            arrive: slope,
            leave: slope,
        }
    }

    pub(super) fn is_corner(self) -> bool {
        self.arrive != self.leave
    }
}

/// A value that changes along the path in cubic pieces from knot to knot
#[derive(Clone, Debug)]
pub(super) struct SweepLaw {
    /// Two or more, the first at 0 and the last at 1
    knots: Vec<LawKnot>,
}

/// The slope at an end from the first two pieces, without leaving the range of the first one
fn end_slope([h0, h1]: [f64; 2], near: f64, next: f64) -> f64 {
    let slope = ((2.0 * h0 + h1) * near - h0 * next) / (h0 + h1);
    if slope * near <= 0.0 {
        0.0
    } else if near * next <= 0.0 && slope.abs() > 3.0 * near.abs() {
        3.0 * near
    } else {
        slope
    }
}

/// Fails unless the shares rise from 0 to 1
pub(super) fn check_shares(at: &[f64]) -> Result<(), SweepError> {
    let spans = matches!(at, [first, .., last] if *first == 0.0 && *last == 1.0);
    if spans && at.windows(2).all(|w| w[1] > w[0]) {
        Ok(())
    } else {
        Err(SweepError::Mismatch)
    }
}

impl SweepLaw {
    /// From one value to another at an even rate
    pub(super) fn even(from: f64, to: f64) -> Self {
        Self {
            knots: vec![
                LawKnot::smooth(0.0, from, to - from),
                LawKnot::smooth(1.0, to, to - from),
            ],
        }
    }

    fn eased(from: f64, to: f64) -> Self {
        Self {
            knots: vec![
                LawKnot::smooth(0.0, from, 0.0),
                LawKnot::smooth(1.0, to, 0.0),
            ],
        }
    }

    /// The smooth curve through values at rising shares that never leaves the range between two
    /// neighbors
    ///
    /// Fritsch and Butland's slopes: a value that turns around stands still there
    fn through(at: &[f64], values: &[f64]) -> Self {
        let n = at.len();
        let step: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let rise: Vec<f64> = values
            .windows(2)
            .zip(&step)
            .map(|(w, h)| (w[1] - w[0]) / h)
            .collect();
        let slope = |i: usize| {
            if n == 2 {
                rise[0]
            } else if i == 0 {
                end_slope([step[0], step[1]], rise[0], rise[1])
            } else if i == n - 1 {
                end_slope([step[i - 1], step[i - 2]], rise[i - 1], rise[i - 2])
            } else if rise[i - 1] * rise[i] <= 0.0 {
                0.0
            } else {
                let (h0, h1) = (step[i - 1], step[i]);
                let (w0, w1) = (2.0 * h1 + h0, h1 + 2.0 * h0);
                (w0 + w1) / (w0 / rise[i - 1] + w1 / rise[i])
            }
        };
        Self {
            knots: (0..n)
                .map(|i| LawKnot::smooth(at[i], values[i], slope(i)))
                .collect(),
        }
    }

    /// The same with a corner at some of the values, where the curve before says nothing about the
    /// one after
    pub(super) fn with_corners(
        at: &[f64],
        values: &[f64],
        is_corner: impl Fn(usize) -> bool,
    ) -> Self {
        let last = at.len() - 1;
        let mut knots: Vec<LawKnot> = Vec::with_capacity(at.len());
        let mut from = 0;
        for i in (1..=last).filter(|&i| i == last || is_corner(i)) {
            let piece = Self::through(&at[from..=i], &values[from..=i]).knots;
            match knots.last_mut() {
                Some(corner) => corner.leave = piece[0].leave,
                None => knots.push(piece[0]),
            }
            knots.extend(&piece[1..]);
            from = i;
        }
        Self { knots }
    }

    /// Through the stops that a caller gave, smoothly or at an even rate from each to the next
    fn of_stops(at: &[f64], values: &[f64], even: bool) -> Result<Self, SweepError> {
        check_shares(at)?;
        Ok(if even {
            // a piece between two corners is straight
            Self::with_corners(at, values, |_| true)
        } else {
            Self::through(at, values)
        })
    }

    pub(super) fn knots(&self) -> &[LawKnot] {
        &self.knots
    }

    /// Where the value changes its rate at once. The seam of a closed path is at 0 and 1
    pub(super) fn creases(&self, closed: bool) -> Vec<f64> {
        let end = self.knots.len() - 1;
        let mut out: Vec<f64> = self.knots[1..end]
            .iter()
            .filter(|k| k.is_corner())
            .map(|k| k.at)
            .collect();
        if closed && self.knots[end].arrive != self.knots[0].leave {
            out.extend([0.0, 1.0]);
        }
        out
    }

    /// Makes the end of a closed path the same as its start, unless it is another value
    pub(super) fn closed(mut self) -> Result<Self, SweepError> {
        let first = self.knots[0].value;
        let last = self.knots.len() - 1;
        // rounding must not leave a step
        if (self.knots[last].value - first).abs() > 1e-6 {
            return Err(SweepError::BadSize);
        }
        self.knots[last].value = first;
        Ok(self)
    }

    /// The piece that a share lies in, by the number of its first knot
    fn piece(&self, share: f64) -> usize {
        let after = self.knots.partition_point(|k| k.at <= share);
        after.saturating_sub(1).min(self.knots.len() - 2)
    }

    pub(super) fn at(&self, share: f64) -> f64 {
        let i = self.piece(share);
        let (a, b) = (self.knots[i], self.knots[i + 1]);
        let h = b.at - a.at;
        let t = ((share - a.at) / h).clamp(0.0, 1.0);
        let rise = b.value - a.value;
        // written as steps from the first value, so that a constant comes out exactly
        a.value
            + rise * t * t * (3.0 - 2.0 * t)
            + h * t * (1.0 - t) * (a.leave * (1.0 - t) - b.arrive * t)
    }

    /// The largest first and second derivative between two shares
    pub(super) fn motion(&self, from: f64, to: f64) -> Motion {
        let mut most = Motion::default();
        for i in self.piece(from)..self.knots.len() - 1 {
            let (a, b) = (self.knots[i], self.knots[i + 1]);
            if i > 0 && a.at >= to {
                break;
            }
            let h = b.at - a.at;
            let rise = (b.value - a.value) / h;
            // the second derivative runs straight from one end of the piece to the other
            let first = (6.0 * rise - 4.0 * a.leave - 2.0 * b.arrive) / h;
            let last = (4.0 * b.arrive + 2.0 * a.leave - 6.0 * rise) / h;
            let s = ((from - a.at) / h).clamp(0.0, 1.0);
            let e = ((to - a.at) / h).clamp(0.0, 1.0);
            // the first derivative is largest where the second one passes zero
            let still = (first != last)
                .then_some(first / (first - last))
                .filter(|&x| x > s && x < e);
            for t in [s, e].into_iter().chain(still) {
                most = most.or(Motion {
                    rate: (a.leave + h * t * (first + (last - first) * t / 2.0)).abs(),
                    bend: (first + (last - first) * t).abs(),
                });
            }
        }
        most
    }

    /// The largest value to either side of zero
    fn farthest(&self) -> f64 {
        self.knots
            .iter()
            .fold(0.0, |most, k| most.max(k.value.abs()))
    }

    /// The largest value, or zero if all are below
    fn most(&self) -> f64 {
        // no piece leaves the range between its ends
        self.knots.iter().fold(0.0, |most, k| most.max(k.value))
    }

    /// Fails for a factor that is no usable size
    fn checked_factor(self) -> Result<Self, SweepError> {
        let is_usable = |k: &LawKnot| k.value > 0.0 && k.value <= MOST_GROWTH;
        if self.knots.iter().all(is_usable) {
            Ok(self)
        } else {
            Err(SweepError::BadSize)
        }
    }
}

impl SweepTwist {
    /// The turn along a path of the given length, in degrees
    pub(super) fn law(&self, length: f64) -> Result<SweepLaw, SweepError> {
        let is_usable = |degrees: f64| degrees.abs() <= MOST_TURN;
        let of_stops = |stops: &[TwistStop], even: bool| {
            if !stops.iter().all(|s| is_usable(s.degrees)) {
                return Err(SweepError::BadAngle);
            }
            let at: Vec<f64> = stops.iter().map(|s| s.at).collect();
            let degrees: Vec<f64> = stops.iter().map(|s| s.degrees).collect();
            SweepLaw::of_stops(&at, &degrees, even)
        };
        let law = match self {
            Self::None => SweepLaw::even(0.0, 0.0),
            Self::Total(d) => SweepLaw::even(0.0, *d),
            Self::Eased(d) => SweepLaw::eased(0.0, *d),
            Self::PerMm(d) => SweepLaw::even(0.0, d * length),
            Self::Stops(stops) => of_stops(stops, false)?,
            Self::EvenStops(stops) => of_stops(stops, true)?,
        };
        if law.knots.iter().all(|k| is_usable(k.value)) {
            Ok(law)
        } else {
            Err(SweepError::BadAngle)
        }
    }
}

/// The factors for x and y along the path, and how far the profile then moves within its plane, in
/// mm
#[derive(Clone, Debug)]
pub(super) struct SweepSizes {
    pub(super) x: SweepLaw,
    pub(super) y: SweepLaw,
    pub(super) right: SweepLaw,
    pub(super) up: SweepLaw,
}

impl SweepSizes {
    /// Around the path, without a move
    fn around(x: SweepLaw, y: SweepLaw) -> Self {
        Self {
            x,
            y,
            right: SweepLaw::even(0.0, 0.0),
            up: SweepLaw::even(0.0, 0.0),
        }
    }

    pub(super) fn all(&self) -> [&SweepLaw; 4] {
        [&self.x, &self.y, &self.right, &self.up]
    }

    /// The largest factor
    pub(super) fn most(&self) -> f64 {
        self.x.most().max(self.y.most())
    }

    /// How far an outline of the given reach gets from the path
    pub(super) fn reach(&self, own: f64) -> f64 {
        own * self.most() + hypot(self.right.farthest(), self.up.farthest())
    }
}

/// Which factors a guide on one side gives
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum GuideGrowth {
    /// Each axis has its own
    PerAxis,
    /// The one along x counts for y too
    Even,
}

/// Sizes along the path, or the guides that give them once the frames are known
pub(super) enum SizeLaws {
    Known(SweepSizes),
    Guided {
        guides: SweepGuides,
        growth: GuideGrowth,
    },
}

impl SizeLaws {
    /// The largest factor that is known without the frames, and at least 1
    pub(super) fn most(&self) -> f64 {
        match self {
            Self::Known(sizes) => sizes.most().max(1.0),
            Self::Guided { .. } => 1.0,
        }
    }
}

impl SweepSize {
    /// Whether paths beside the way decide the size
    pub(super) fn is_guided(&self) -> bool {
        matches!(self, Self::WidthTo(_) | Self::ReachTo(_) | Self::Guides(_))
    }

    pub(super) fn laws(&self) -> Result<SizeLaws, SweepError> {
        let same = |law: SweepLaw| (law.clone(), law);
        let of_stops = |stops: &[SizeStop], even: bool| {
            let at: Vec<f64> = stops.iter().map(|s| s.at).collect();
            let x: Vec<f64> = stops.iter().map(|s| s.x).collect();
            let y: Vec<f64> = stops.iter().map(|s| s.y).collect();
            Ok::<_, SweepError>((
                SweepLaw::of_stops(&at, &x, even)?,
                SweepLaw::of_stops(&at, &y, even)?,
            ))
        };
        let on_the_right = |guide: &Wire, growth| SizeLaws::Guided {
            guides: SweepGuides {
                right: Some(guide.clone()),
                ..SweepGuides::default()
            },
            growth,
        };
        let (x, y) = match self {
            Self::Same => same(SweepLaw::even(1.0, 1.0)),
            Self::To(end) => same(SweepLaw::even(1.0, *end)),
            Self::EasedTo(end) => same(SweepLaw::eased(1.0, *end)),
            Self::Stops(stops) => of_stops(stops, false)?,
            Self::EvenStops(stops) => of_stops(stops, true)?,
            Self::WidthTo(guide) => return Ok(on_the_right(guide, GuideGrowth::PerAxis)),
            Self::ReachTo(guide) => return Ok(on_the_right(guide, GuideGrowth::Even)),
            Self::Guides(guides) => {
                return Ok(SizeLaws::Guided {
                    guides: guides.clone(),
                    growth: GuideGrowth::PerAxis,
                });
            }
        };
        Ok(SizeLaws::Known(SweepSizes::around(
            x.checked_factor()?,
            y.checked_factor()?,
        )))
    }
}
