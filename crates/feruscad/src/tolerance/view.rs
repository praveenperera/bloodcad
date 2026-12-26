//! What a stack measures on two solids: as modeled, over all tolerances, and in one combination

use std::sync::Arc;

use feruscad_kernel::trig::hypot;
use feruscad_kernel::{
    self as kernel, Affine, Limit, ORIGIN, Plane, SPECK, ShapeError, Solid, V3, check_budget, v3,
};

use super::facets::Facets;
use super::geometric::{Own, Which};
use super::range::Range;
use super::report::{BoundMethod, NotProvenReason};
use super::sample::{Choice, Value};
use super::solids::{Apart, MEETING, Support, apart, beside, support, up_of};
use super::source::{OnSolid, Ways};
use crate::fault::{Fault, FaultCode, Result};
use crate::name::Name;
use crate::part::Part;

/// Why a stack gets no bound
pub(super) enum Missed {
    Over(String),
    Meet(V3),
    Overlap(V3),
    Shape(String),
    /// Nobody knows how far the facets of this part are off
    Curve(Name),
}

impl From<Limit> for Missed {
    fn from(limit: Limit) -> Self {
        Self::Over(limit.to_string())
    }
}

impl From<ShapeError> for Missed {
    fn from(e: ShapeError) -> Self {
        Fault::of_shape("tolerance stack", e).into()
    }
}

impl From<Fault> for Missed {
    fn from(fault: Fault) -> Self {
        if fault.code == FaultCode::OverBudget {
            Self::Over(fault.reason.clone())
        } else {
            Self::Shape(fault.to_string())
        }
    }
}

impl From<Missed> for NotProvenReason {
    fn from(missed: Missed) -> Self {
        match missed {
            Missed::Over(limit) => Self::OverBudget(limit),
            Missed::Meet(_) | Missed::Overlap(_) => Self::PartsMeet,
            Missed::Shape(why) => Self::NoShape(why),
            Missed::Curve(part) => Self::UnknownCurve(part),
        }
    }
}

/// Both parts where the finished object has them
pub(super) struct Pair {
    pub(super) solids: [Arc<Solid>; 2],
    pub(super) facets: [Arc<Facets>; 2],
    /// Which way was up while each one printed
    pub(super) ups: [Option<V3>; 2],
}

impl Pair {
    pub(super) fn of(parts: [&Part; 2]) -> std::result::Result<Self, Missed> {
        check_budget()?;
        let solids = [parts[0].placed_whole()?, parts[1].placed_whole()?];
        Ok(Self {
            facets: solids.each_ref().map(|s| Arc::new(Facets::of(s))),
            ups: parts.map(up_of),
            solids,
        })
    }

    /// The error of all facets together
    pub(super) fn error(&self) -> f64 {
        self.facets.iter().map(|own| own.most()).sum()
    }
}

/// A solid, or what lies on one side of the top of its first layer
#[derive(Clone)]
pub(super) struct Slice {
    solid: Arc<Solid>,
    facets: Arc<Facets>,
    /// How far the cut may have moved its corners
    cut: f64,
    /// Whether all of it is the first layer
    is_low: bool,
}

impl Slice {
    fn whole(pair: &Pair, side: Which) -> Self {
        Self {
            solid: Arc::clone(side.of(&pair.solids)),
            facets: Arc::clone(side.of(&pair.facets)),
            cut: 0.0,
            is_low: false,
        }
    }

    /// What tells the first layer of a part from the rest of it: each is a solid of its own, so that a
    /// tolerance of the first layer moves all of the one and nothing of the other
    fn parted(solid: &Solid, up: V3, height: f64) -> std::result::Result<Vec<Self>, Missed> {
        let each = solid.points().iter().map(|p| p.dot(up));
        let bed = each.fold(f64::INFINITY, f64::min);
        let top = Plane::facing(up * (bed + height), kernel::Direction::new(up)?)?;
        let halves = solid.halved(top)?;
        let slice = |solid: Solid, is_low: bool| Self {
            facets: Arc::new(Facets::of(&solid)),
            solid: Arc::new(solid),
            cut: SPECK,
            is_low,
        };
        let low = halves.back.map(|s| slice(s, true));
        let rest = halves.front.map(|s| slice(s, false));
        Ok(low.into_iter().chain(rest).collect())
    }

    /// How far any place of its shape is from its facets
    fn error(&self) -> f64 {
        self.facets.most() + self.cut
    }

    /// Whether a tolerance that moves a surface in these ways moves that of this slice
    fn is_moved(&self, ways: Ways) -> bool {
        self.is_low || !matches!(ways, Ways::FirstLayer(..))
    }

    fn moved(&self, taken: Option<Affine>) -> Result<Arc<Solid>> {
        let Some(taken) = taken else {
            return Ok(Arc::clone(&self.solid));
        };
        let what = "moved by its tolerances";
        let moved = self.solid.moved(taken);
        Ok(Arc::new(moved.map_err(|e| Fault::of_shape(what, e))?))
    }

    /// How far it reaches along a direction after a turn and a shift
    fn reach(&self, taken: Option<Affine>, way: V3) -> Support {
        let own = match taken {
            None => support(&self.solid, &self.facets, way),
            Some(taken) => {
                // that is how far it reached the way that turns into this one
                let [x, y, z, origin] = taken.columns();
                let back = v3(x.dot(way), y.dot(way), z.dot(way));
                let own = support(&self.solid, &self.facets, back);
                Support {
                    at: taken.point(own.at),
                    ..own.farther(origin.dot(way))
                }
            }
        };
        Support {
            least: own.least - self.cut,
            most: own.most + self.cut,
            ..own
        }
    }
}

/// What is measured, as modeled
pub(super) enum Seen {
    /// Between the nearest points of the two
    Gap { first: V3, second: V3 },
    /// Of the ends of an axis from a line
    Offset { line: kernel::Axis, ends: [V3; 2] },
    /// Between the farthest points along a direction
    Step { along: V3, tops: [Support; 2] },
}

/// A stack with everything that its bound and its samples need
pub(super) struct View<'a> {
    pub(super) own: &'a [Own],
    pub(super) pair: &'a Pair,
    pub(super) choices: &'a [OnSolid],
    pub(super) seen: Seen,
    /// How far each tolerance can take any point
    pub(super) most: Vec<f64>,
    slices: [Slices; 2],
}

/// One part in one piece, and in two where a tolerance is about its first layer alone
struct Slices {
    whole: Slice,
    parted: Vec<Slice>,
}

/// A proven range, with what each tolerance adds to it
pub(super) struct Bounded {
    pub(super) bound: Range,
    pub(super) method: BoundMethod,
    pub(super) effects: Vec<Range>,
}

/// One combination that was tried
pub(super) struct Sample {
    /// What the facets give. It is wider than one length where only a range is known, and has no end
    /// where nothing is
    pub(super) length: Range,
    /// What the shape behind them can give
    pub(super) range: Range,
    pub(super) place: Option<V3>,
    clear: bool,
    /// The trial establishes shared material even after allowing for surface error.
    pub(super) overlaps: bool,
}

impl Sample {
    /// Whether every contributing slice pair was resolved
    pub(super) fn is_clear(&self) -> bool {
        self.clear
    }

    /// The shorter of two gaps between pieces of the same two parts
    fn or_shorter(self, other: Self) -> Self {
        let least = |a: Range, b: Range| Range::new(a.low.min(b.low), a.high.min(b.high));
        Self {
            length: least(self.length, other.length),
            range: least(self.range, other.range),
            clear: self.clear && other.clear,
            overlaps: self.overlaps || other.overlaps,
            place: if other.overlaps || (!self.overlaps && other.length.high < self.length.high) {
                other.place
            } else {
                self.place
            },
        }
    }
}

fn largest_offset(line: kernel::Axis, ends: [V3; 2]) -> (f64, V3) {
    let far = ends.map(|p| beside(p - line.through, line.direction.vector()).len());
    if far[1] > far[0] {
        (far[1], ends[1])
    } else {
        (far[0], ends[0])
    }
}

/// How much of a move of a surface counts along a direction
fn share_of(ways: Ways, way: V3) -> f64 {
    match ways {
        Ways::Every => 1.0,
        Ways::Across(up) | Ways::FirstLayer(up, _) => beside(way, up).len().min(1.0),
        Ways::Along(up) => way.dot(up).abs().min(1.0),
    }
}

impl<'a> View<'a> {
    pub(super) fn new(
        own: &'a [Own],
        pair: &'a Pair,
        choices: &'a [OnSolid],
        seen: Seen,
        most: Vec<f64>,
    ) -> Self {
        Self {
            slices: [Which::First, Which::Second].map(|side| Slices {
                whole: Slice::whole(pair, side),
                parted: Vec::new(),
            }),
            own,
            pair,
            choices,
            seen,
            most,
        }
    }

    /// Splits the solids that need a separate first layer for sampling.
    pub(super) fn part_layers(&mut self, parts: &[Name; 2]) -> std::result::Result<(), Missed> {
        if matches!(self.seen, Seen::Offset { .. }) {
            return Ok(());
        }
        for (index, side) in [Which::First, Which::Second].into_iter().enumerate() {
            let layer = self
                .own
                .iter()
                .zip(self.choices)
                .find_map(|(own, on)| match *on {
                    OnSolid::Grow {
                        by,
                        ways: Ways::FirstLayer(up, height),
                    } if own.side == side && by != Range::ZERO => Some((up, height)),
                    _ => None,
                });
            if let Some((up, height)) = layer {
                let slices = &mut self.slices[index];
                let parted = Slice::parted(&slices.whole.solid, up, height)?;
                if parted.iter().any(|slice| !slice.error().is_finite()) {
                    return Err(Missed::Curve(parts[index].clone()));
                }
                slices.parted = parted;
            }
        }
        Ok(())
    }

    pub(super) fn nominal(&self) -> f64 {
        match &self.seen {
            Seen::Gap { first, second } => first.distance_to(*second),
            Seen::Offset { line, ends } => largest_offset(*line, *ends).0,
            Seen::Step { tops, .. } => tops[1].reach - tops[0].reach,
        }
    }

    pub(super) fn place(&self) -> V3 {
        match &self.seen {
            Seen::Gap { first, second } => (*first + *second) * 0.5,
            Seen::Offset { line, ends } => largest_offset(*line, *ends).1,
            Seen::Step { tops, .. } => tops[1].at,
        }
    }

    /// How far a tolerance moves the surface of its part along a direction
    fn along(&self, i: usize, way: V3) -> Range {
        match self.choices[i] {
            // a part that leans takes its layers along, so then any direction may count in full
            OnSolid::Grow { by, .. } if self.leans(self.own[i].side) => by,
            OnSolid::Grow { by, ways } => by.times(share_of(ways, way)),
            OnSolid::Shift { along, by } => by.times(along.dot(way)),
            OnSolid::Disc { around, radius } => {
                Range::around_zero(radius * beside(way, around).len())
            }
            OnSolid::Turn { .. } => Range::around_zero(self.most[i]),
        }
    }

    /// Whether a part can turn
    fn leans(&self, side: Which) -> bool {
        let is_turn = |on: &OnSolid| matches!(on, OnSolid::Turn { .. });
        let mut each = self.own.iter().zip(self.choices);
        each.any(|(own, on)| own.side == side && is_turn(on))
    }

    fn effects(&self, each: impl Fn(usize) -> Range) -> Vec<Range> {
        (0..self.own.len()).map(each).collect()
    }

    pub(super) fn bounded(&self) -> Bounded {
        let total =
            |start: Range, effects: &[Range]| effects.iter().fold(start, |all, &own| all.plus(own));
        match &self.seen {
            Seen::Gap { first, second } => self.gap_bounded(*first, *second),
            Seen::Step { along, tops } => {
                let effects =
                    self.effects(|i| self.along(i, *along).times(self.own[i].side.sign()));
                let start = Range::new(tops[1].least - tops[0].most, tops[1].most - tops[0].least);
                Bounded {
                    bound: total(start, &effects),
                    method: BoundMethod::IntervalSum,
                    effects,
                }
            }
            Seen::Offset { line, .. } => {
                let way = line.direction.vector();
                let has_turn = self
                    .choices
                    .iter()
                    .any(|on| matches!(on, OnSolid::Turn { .. }));
                let effects = self.effects(|i| match self.choices[i] {
                    OnSolid::Grow { .. } => Range::ZERO,
                    // along two lines that stay parallel, a shift changes nothing
                    OnSolid::Shift { along, by } if !has_turn => {
                        Range::around_zero(by.most() * beside(along, way).len())
                    }
                    OnSolid::Shift { .. } | OnSolid::Disc { .. } | OnSolid::Turn { .. } => {
                        Range::around_zero(self.most[i])
                    }
                });
                let bound = total(Range::only(self.nominal()), &effects);
                Bounded {
                    // an offset has no sign
                    bound: Range::new(bound.low.max(0.0), bound.high),
                    method: BoundMethod::TriangleInequality,
                    effects,
                }
            }
        }
    }

    /// The best of two ways to bound a gap from below, and of two from above
    fn gap_bounded(&self, first: V3, second: V3) -> Bounded {
        let gap = first.distance_to(second);
        let error = self.pair.error();
        // a surface that moves out takes at most that much from the gap, and one that moves in adds as
        // much at most
        let effects = self.effects(|i| match self.choices[i] {
            OnSolid::Grow { by, .. } => by.times(-1.0),
            OnSolid::Shift { .. } | OnSolid::Disc { .. } | OnSolid::Turn { .. } => {
                Range::around_zero(self.most[i])
            }
        });
        let start = Range::only(gap).widened(error);
        let bound = effects.iter().fold(start, |all, &own| all.plus(own));
        let mut best = Bounded {
            bound,
            method: BoundMethod::TriangleInequality,
            effects,
        };
        let nearest = (second - first).unit();
        let world = [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)];
        let ways = std::iter::once(nearest).chain(world.into_iter().flat_map(|w| [w, -w]));
        for way in ways {
            let ends = [
                support(&self.pair.solids[0], &self.pair.facets[0], way),
                support(&self.pair.solids[1], &self.pair.facets[1], -way),
            ];
            // the room between two planes at right angles to the way
            let room = -ends[1].most - ends[0].most;
            if room <= 0.0 {
                continue;
            }
            let effects = self.effects(|i| match self.own[i].side {
                Which::First => self.along(i, way).times(-1.0),
                Which::Second => self.along(i, -way).times(-1.0),
            });
            let low = effects
                .iter()
                .fold(Range::only(room), |all, &own| all.plus(own))
                .low;
            // rounding alone is no reason for another way to say the same
            if low > best.bound.low + 1e-9 {
                // the planes only say how short the gap can get. What makes it longer goes on as before
                let both = effects.iter().zip(&best.effects);
                best = Bounded {
                    bound: Range::new(low, best.bound.high),
                    method: BoundMethod::SeparatingPlane,
                    effects: both
                        .map(|(plane, points)| Range::new(plane.low, points.high))
                        .collect(),
                };
            }
        }
        // the two nearest points go with their parts, and a surface that stands back leaves one near
        // them, so the gap is no longer than what is then between them
        let (mut straight, mut aside, mut back) = (Range::only(gap), 0.0, 0.0);
        for (i, on) in self.choices.iter().enumerate() {
            let toward = nearest * -self.own[i].side.sign();
            let moved = match *on {
                OnSolid::Grow { by, .. } => {
                    back += -by.low;
                    continue;
                }
                OnSolid::Shift { along, by } => by.most() * beside(along, nearest).len(),
                OnSolid::Disc { .. } | OnSolid::Turn { .. } => self.most[i],
            };
            straight = straight.plus(self.along(i, toward).times(-1.0));
            aside += moved;
        }
        let high = (hypot(straight.most(), aside) + back) * (1.0 + 1e-12) + error;
        best.bound.high = best.bound.high.min(high);
        best
    }

    /// The values that each tolerance can have, with a circle spanned the way that matters
    pub(super) fn picks(&self) -> Vec<Choice> {
        let wanted = self.guide();
        let pick = |on: &OnSolid| match *on {
            OnSolid::Grow { by, .. } => Choice::Grow(by),
            OnSolid::Shift { along, by } => Choice::Shift { along, by },
            OnSolid::Disc { around, radius } => {
                let seen = beside(wanted, around);
                let first = if seen.len() > 1e-9 {
                    seen.unit()
                } else {
                    any_beside(around)
                };
                Choice::Disc {
                    sides: [first, around.cross(first)],
                    radius,
                }
            }
            OnSolid::Turn { degrees, .. } => Choice::Turn { degrees },
        };
        self.choices.iter().map(pick).collect()
    }

    /// The direction in which a move changes the length the most
    fn guide(&self) -> V3 {
        match &self.seen {
            Seen::Gap { first, second } => (*second - *first).unit(),
            Seen::Step { along, .. } => *along,
            Seen::Offset { line, ends } => {
                let way = line.direction.vector();
                let (far, end) = largest_offset(*line, *ends);
                if far > 1e-9 {
                    return beside(end - line.through, way).unit();
                }
                // two axes on one line may part to any side, so all go where the first one can
                let shift = self.choices.iter().find_map(|on| match on {
                    OnSolid::Shift { along, .. } => {
                        Some(beside(*along, way)).filter(|v| v.len() > 1e-9)
                    }
                    _ => None,
                });
                shift.map_or_else(|| any_beside(way), V3::unit)
            }
        }
    }

    /// How much a value moves the two parts toward each other, near the place that is measured
    pub(super) fn closing(&self, i: usize, value: Value) -> f64 {
        let guide = self.guide();
        let side = self.own[i].side;
        let toward = -side.sign();
        let at = match &self.seen {
            Seen::Gap { first, second } => *side.of(&[*first, *second]),
            Seen::Offset { line, ends } => largest_offset(*line, *ends).1,
            Seen::Step { tops, .. } => side.of(tops).at,
        };
        match value {
            Value::Grow(by) => match self.seen {
                Seen::Gap { .. } => by,
                Seen::Step { .. } | Seen::Offset { .. } => by * toward,
            },
            Value::Shift(by) => by.dot(guide) * toward,
            Value::Turn(degrees) => match self.choices[i] {
                OnSolid::Turn { axis, .. } => {
                    let arm = at - axis.through;
                    axis.direction.vector().cross(arm).dot(guide) * degrees * toward
                }
                OnSolid::Grow { .. } | OnSolid::Shift { .. } | OnSolid::Disc { .. } => 0.0,
            },
        }
    }

    /// Where a combination takes a part, or none if it stays
    fn taken(&self, side: Which, values: &[Value]) -> Option<Affine> {
        let of_side = || (0..values.len()).filter(|&i| self.own[i].side == side);
        let mut taken = None;
        for i in of_side() {
            if let (OnSolid::Turn { axis, .. }, Value::Turn(by)) = (self.choices[i], values[i])
                && by != 0.0
            {
                let turn = Affine::turn(by, axis);
                taken = Some(taken.map_or(turn, |t: Affine| t.then(turn)));
            }
        }
        let shift = of_side().fold(ORIGIN, |all, i| match values[i] {
            Value::Shift(by) => all + by,
            Value::Grow(_) | Value::Turn(_) => all,
        });
        if shift != ORIGIN {
            let shift = Affine::shift(shift);
            taken = Some(taken.map_or(shift, |t: Affine| t.then(shift)));
        }
        taken
    }

    /// The pieces of a part that these values move apart. It stays whole where its first layer goes with
    /// the rest
    fn slices(&self, side: Which, values: &[Value]) -> &[Slice] {
        let own = side.of(&self.slices);
        let grown = self.grown(side, values);
        let of_first_layer = grown.filter(|(ways, _)| matches!(ways, Ways::FirstLayer(..)));
        if of_first_layer.map(|(_, by)| by).sum::<f64>() == 0.0 || own.parted.is_empty() {
            std::slice::from_ref(&own.whole)
        } else {
            &own.parted
        }
    }

    /// How far the surface of a part moves out by each tolerance of its size
    fn grown<'v>(
        &self,
        side: Which,
        values: &'v [Value],
    ) -> impl Iterator<Item = (Ways, f64)> + use<'v, 'a> {
        let each = self.own.iter().zip(self.choices).zip(values);
        each.filter_map(move |((own, on), value)| match (on, value) {
            (OnSolid::Grow { ways, .. }, Value::Grow(by)) if own.side == side => Some((*ways, *by)),
            _ => None,
        })
    }

    pub(super) fn sample(&self, values: &[Value]) -> std::result::Result<Sample, Missed> {
        check_budget()?;
        let taken = [Which::First, Which::Second].map(|side| self.taken(side, values));
        match &self.seen {
            Seen::Gap { first, second } => self.gap_sample(values, taken, [*first, *second]),
            Seen::Offset { line, ends } => {
                let moved = |side: usize, p: V3| taken[side].map_or(p, |t| t.point(p));
                let through = moved(0, line.through);
                let way = taken[0].map_or(line.direction.vector(), |t| {
                    t.vector(line.direction.vector()).unit()
                });
                let far = ends.map(|p| moved(1, p));
                let offset = far.map(|p| beside(p - through, way).len());
                let row = usize::from(offset[1] > offset[0]);
                Ok(Sample {
                    length: Range::only(offset[row]),
                    range: Range::only(offset[row]),
                    place: Some(far[row]),
                    clear: true,
                    overlaps: false,
                })
            }
            Seen::Step { along, tops } => {
                let top = |side: Which| {
                    let taken = *side.of(&taken);
                    let slices = self.slices(side, values);
                    let each = slices.iter().map(|slice| {
                        let is_as_modeled = taken.is_none() && slices.len() == 1 && !slice.is_low;
                        let own = if is_as_modeled {
                            *side.of(tops)
                        } else {
                            slice.reach(taken, *along)
                        };
                        let grown = self.grown(side, values);
                        let grown = grown.filter(|(ways, _)| slice.is_moved(*ways));
                        let by =
                            grown.map(|(ways, by)| by * share_of(turned_ways(ways, taken), *along));
                        own.farther(by.sum())
                    });
                    each.reduce(Support::or_farther)
                        .expect("a part has a slice")
                };
                let (low, high) = (top(Which::First), top(Which::Second));
                Ok(Sample {
                    length: Range::only(high.reach - low.reach),
                    range: Range::new(high.least - low.most, high.most - low.least),
                    place: Some(high.at),
                    clear: true,
                    overlaps: false,
                })
            }
        }
    }

    /// The gap between two parts in one combination, which is the shortest one between their slices
    fn gap_sample(
        &self,
        values: &[Value],
        taken: [Option<Affine>; 2],
        nearest: [V3; 2],
    ) -> std::result::Result<Sample, Missed> {
        let slices = [Which::First, Which::Second].map(|side| self.slices(side, values));
        if let ([None, None], [[first], [second]]) = (taken, slices)
            && !first.is_low
            && !second.is_low
        {
            return Ok(self.grown_gap(values, taken, [first, second], nearest));
        }
        let moved = |side: usize| {
            let each = slices[side]
                .iter()
                .map(|own| Ok((own, own.moved(taken[side])?)));
            each.collect::<Result<Vec<_>>>()
        };
        let (firsts, seconds) = (moved(0)?, moved(1)?);
        let mut found: Option<Sample> = None;
        for (first, a) in &firsts {
            for (second, b) in &seconds {
                let both = [*first, *second];
                let own_apart = apart(a, b)?;
                let own = match own_apart {
                    Apart::Gap { first, second } => {
                        self.grown_gap(values, taken, both, [first, second])
                    }
                    Apart::Meet(at) | Apart::Overlap(at) => {
                        let overlaps = matches!(own_apart, Apart::Overlap(_));
                        // surfaces that stand back as well may still leave a gap
                        let back = self.shrunk(values, both);
                        let error = first.error() + second.error();
                        let meeting = if overlaps { 0.0 } else { MEETING };
                        Sample {
                            length: Range::new(0.0, back),
                            range: Range::new(0.0, back + error + meeting),
                            place: Some(at),
                            clear: true,
                            overlaps: overlaps && back == 0.0 && error == 0.0,
                        }
                    }
                    Apart::Unclear => Sample {
                        length: Range::new(0.0, f64::INFINITY),
                        range: Range::new(0.0, f64::INFINITY),
                        place: None,
                        clear: false,
                        overlaps: false,
                    },
                };
                found = Some(match found {
                    None => own,
                    Some(best) => best.or_shorter(own),
                });
            }
        }
        Ok(found.expect("each part has a slice"))
    }

    /// How far the surfaces of two slices stand back in a combination, all together
    fn shrunk(&self, values: &[Value], [first, second]: [&Slice; 2]) -> f64 {
        let of = |side: Which, slice: &Slice| -> f64 {
            let grown = self.grown(side, values);
            let own = grown.filter(|(ways, _)| slice.is_moved(*ways));
            own.map(|(_, by)| (-by).max(0.0)).sum()
        };
        of(Which::First, first) + of(Which::Second, second)
    }

    /// A gap that is left for certain: what lies between two planes at right angles to a direction
    fn room(
        &self,
        values: &[Value],
        taken: [Option<Affine>; 2],
        [first, second]: [&Slice; 2],
        way: V3,
    ) -> f64 {
        let reach = |side: Which, slice: &Slice, way: V3| {
            let taken = *side.of(&taken);
            let grown = self.grown(side, values);
            let own = grown.filter(|(ways, _)| slice.is_moved(*ways));
            let by = own.map(|(ways, by)| by * share_of(turned_ways(ways, taken), way));
            slice.reach(taken, way).most + by.sum::<f64>()
        };
        0.0 - reach(Which::Second, second, -way) - reach(Which::First, first, way)
    }

    /// The gap that is left between two nearest points as the surfaces around them move out or stand
    /// back
    fn grown_gap(
        &self,
        values: &[Value],
        taken: [Option<Affine>; 2],
        slices: [&Slice; 2],
        [first, second]: [V3; 2],
    ) -> Sample {
        let gap = second - first;
        // how the way from the first point to the second one changes
        let (mut back, mut out) = (ORIGIN, ORIGIN);
        let mut most_out = 0.0;
        for side in [Which::First, Which::Second] {
            let toward = gap.unit() * -side.sign();
            let grown = self.grown(side, values);
            for (ways, by) in grown.filter(|(ways, _)| side.of(&slices).is_moved(*ways)) {
                most_out += by.max(0.0);
                let step = match turned_ways(ways, *side.of(&taken)) {
                    Ways::Every => toward,
                    Ways::Along(up) => flat(up * up.dot(toward)),
                    Ways::Across(up) | Ways::FirstLayer(up, _) => flat(beside(toward, up)),
                };
                let change = step * (by * side.sign());
                if by < 0.0 {
                    back = back + change;
                } else {
                    out = out + change;
                }
            }
        }
        // a surface that moves out passes every place on its way, so the nearest of them counts
        let left = gap + back;
        let long = out.dot(out);
        let share = if long > 0.0 {
            (-left.dot(out) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let length = (left + out * share).len();
        let error = slices[0].error() + slices[1].error();
        let room = self.room(values, taken, slices, gap.unit());
        let least = (gap.len() - most_out - error).max(room);
        Sample {
            length: Range::only(length),
            range: Range::new(least.clamp(0.0, length + error), length + error),
            place: Some((first + second) * 0.5),
            clear: true,
            overlaps: false,
        }
    }
}

/// The same directions on a part that was turned
fn turned_ways(ways: Ways, taken: Option<Affine>) -> Ways {
    let turned = |up: V3| taken.map_or(up, |t| t.vector(up).unit());
    match ways {
        Ways::Every => Ways::Every,
        Ways::Across(up) => Ways::Across(turned(up)),
        Ways::Along(up) => Ways::Along(turned(up)),
        Ways::FirstLayer(up, height) => Ways::FirstLayer(turned(up), height),
    }
}

/// The way that a vector runs, or nothing for one that rounding left
fn flat(v: V3) -> V3 {
    if v.len() > 1e-9 { v.unit() } else { ORIGIN }
}

/// Some direction at right angles to another one
fn any_beside(way: V3) -> V3 {
    let least = if way.x.abs() <= way.y.abs() && way.x.abs() <= way.z.abs() {
        v3(1.0, 0.0, 0.0)
    } else if way.y.abs() <= way.z.abs() {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(0.0, 0.0, 1.0)
    };
    beside(least, way).unit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortest_slice_gap_stays_unclear_if_either_pair_is_unclear() {
        let clear = || Sample {
            length: Range::only(0.5),
            range: Range::new(0.4, 0.6),
            place: Some(ORIGIN),
            clear: true,
            overlaps: false,
        };
        let unclear = || Sample {
            length: Range::new(0.0, f64::INFINITY),
            range: Range::new(0.0, f64::INFINITY),
            place: None,
            clear: false,
            overlaps: false,
        };
        for sample in [clear().or_shorter(unclear()), unclear().or_shorter(clear())] {
            assert!(!sample.is_clear());
            assert_eq!(sample.range.high, 0.6);
            assert_eq!(sample.place, Some(ORIGIN));
        }
    }
}
