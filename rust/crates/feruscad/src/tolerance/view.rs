//! What a stack measures on two solids: as modeled, over all tolerances, and in one combination

use std::sync::Arc;

use feruscad_kernel::trig::hypot;
use feruscad_kernel::{
    self as kernel, Affine, Limit, ORIGIN, ShapeError, Solid, V3, check_budget, v3,
};

use super::geometric::{Own, Which};
use super::range::Range;
use super::report::{BoundMethod, NotProvenReason};
use super::sample::{Choice, Value};
use super::solids::{Apart, Facets, Support, apart, beside, support, up_of};
use super::source::{OnSolid, Ways};
use crate::fault::{Fault, FaultCode, Result};
use crate::part::Part;

/// Why a stack gets no bound
pub(super) enum Missed {
    Over(String),
    Meet(V3),
    Shape(String),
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
            Missed::Meet(_) => Self::PartsMeet,
            Missed::Shape(why) => Self::NoShape(why),
        }
    }
}

/// Both parts where the finished object has them
pub(super) struct Pair {
    pub(super) solids: [Arc<Solid>; 2],
    pub(super) facets: [Facets; 2],
    /// Which way was up while each one printed
    pub(super) ups: [Option<V3>; 2],
}

impl Pair {
    pub(super) fn of(parts: [&Part; 2]) -> std::result::Result<Self, Missed> {
        check_budget()?;
        let solids = [parts[0].placed_whole()?, parts[1].placed_whole()?];
        Ok(Self {
            facets: solids.each_ref().map(|s| Facets::of(s)),
            ups: parts.map(up_of),
            solids,
        })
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
}

/// A proven range, with what each tolerance adds to it
pub(super) struct Bounded {
    pub(super) bound: Range,
    pub(super) method: BoundMethod,
    pub(super) effects: Vec<Range>,
}

/// One combination that was tried
pub(super) struct Sample {
    /// What the facets give, or none where only a range is known
    pub(super) length: Option<f64>,
    /// What the shape behind them can give
    pub(super) range: Range,
    pub(super) place: Option<V3>,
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

impl View<'_> {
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

    /// The error of all facets together
    fn facets(&self) -> f64 {
        self.pair.facets.iter().map(Facets::most).sum()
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
        let error = self.facets();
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
                best = Bounded {
                    bound: Range::new(low, best.bound.high),
                    method: BoundMethod::SeparatingPlane,
                    effects,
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

    pub(super) fn sample(&self, values: &[Value]) -> std::result::Result<Sample, Missed> {
        check_budget()?;
        let taken = [Which::First, Which::Second].map(|side| self.taken(side, values));
        let moved = |side: usize, p: V3| taken[side].map_or(p, |t| t.point(p));
        match &self.seen {
            Seen::Gap { first, second } => {
                if taken == [None, None] {
                    return Ok(self.grown_gap(values, taken, *first, *second));
                }
                let solids = [self.solid(0, taken[0])?, self.solid(1, taken[1])?];
                Ok(match apart(&solids[0], &solids[1])? {
                    Apart::Gap { first, second } => self.grown_gap(values, taken, first, second),
                    Apart::Meet(at) => {
                        // surfaces that stand back as well may still leave a gap
                        let back = shrunk(values);
                        Sample {
                            length: (back == 0.0).then_some(0.0),
                            range: Range::new(0.0, back + self.facets()),
                            place: Some(at),
                        }
                    }
                    Apart::Unclear => Sample {
                        length: None,
                        range: Range::new(0.0, f64::INFINITY),
                        place: None,
                    },
                })
            }
            Seen::Offset { line, ends } => {
                let through = moved(0, line.through);
                let way = taken[0].map_or(line.direction.vector(), |t| {
                    t.vector(line.direction.vector()).unit()
                });
                let far = ends.map(|p| moved(1, p));
                let offset = far.map(|p| beside(p - through, way).len());
                let row = usize::from(offset[1] > offset[0]);
                Ok(Sample {
                    length: Some(offset[row]),
                    range: Range::only(offset[row]),
                    place: Some(far[row]),
                })
            }
            Seen::Step { along, tops } => {
                let reach = |side: Which| match side.of(&taken) {
                    None => *side.of(tops),
                    Some(_) => self.reach(side, &taken, *along),
                };
                let (low, high) = (reach(Which::First), reach(Which::Second));
                let ends = [low.at, high.at];
                let (mut grown, mut maybe) = (0.0, Range::ZERO);
                for (i, value) in values.iter().enumerate() {
                    let (OnSolid::Grow { ways, .. }, Value::Grow(by)) = (self.choices[i], *value)
                    else {
                        continue;
                    };
                    let side = self.own[i].side;
                    let ways = turned_ways(ways, *side.of(&taken));
                    let by = by * share_of(ways, *along) * side.sign();
                    // a face above the first layer stays, but one in it may get past that
                    if let Ways::FirstLayer(..) = ways
                        && !self.is_in_first_layer(i, &taken, *side.of(&ends))
                    {
                        maybe = maybe.plus(Range::ZERO.holding(by));
                    } else {
                        grown += by;
                    }
                }
                let range = Range::new(high.least - low.most, high.most - low.least);
                Ok(Sample {
                    length: Some(high.reach - low.reach + grown),
                    range: range.plus(Range::only(grown)).plus(maybe),
                    place: Some(high.at),
                })
            }
        }
    }

    /// How far a part reaches along a direction after a turn and a shift
    fn reach(&self, side: Which, taken: &[Option<Affine>; 2], way: V3) -> Support {
        let solid: &Arc<Solid> = side.of(&self.pair.solids);
        let facets = side.of(&self.pair.facets);
        let Some(taken) = side.of(taken) else {
            return support(solid, facets, way);
        };
        // that is how far it reached the way that turns into this one
        let [x, y, z, origin] = taken.columns();
        let own = support(solid, facets, v3(x.dot(way), y.dot(way), z.dot(way)));
        let by = origin.dot(way);
        Support {
            at: taken.point(own.at),
            reach: own.reach + by,
            least: own.least + by,
            most: own.most + by,
        }
    }

    /// A gap that is left for certain: what lies between two planes at right angles to a direction
    fn room(&self, values: &[Value], taken: &[Option<Affine>; 2], way: V3) -> f64 {
        let first = self.reach(Which::First, taken, way).most;
        let second = self.reach(Which::Second, taken, -way).most;
        let mut room = 0.0 - second - first;
        for (i, value) in values.iter().enumerate() {
            if let (OnSolid::Grow { ways, .. }, Value::Grow(by)) = (self.choices[i], *value) {
                let ways = turned_ways(ways, *self.own[i].side.of(taken));
                // what only the first layer loses leaves the rest where it was
                let is_only_low = matches!(ways, Ways::FirstLayer(..)) && by < 0.0;
                if !is_only_low {
                    room -= by * share_of(ways, way);
                }
            }
        }
        room
    }

    fn solid(&self, side: usize, taken: Option<Affine>) -> Result<Arc<Solid>> {
        let own = &self.pair.solids[side];
        let Some(taken) = taken else {
            return Ok(Arc::clone(own));
        };
        let what = "moved by its tolerances";
        let moved = own.moved(taken).map_err(|e| Fault::of_shape(what, e))?;
        Ok(Arc::new(moved))
    }

    /// The gap that is left between two nearest points as the surfaces around them move out or stand
    /// back
    fn grown_gap(
        &self,
        values: &[Value],
        taken: [Option<Affine>; 2],
        first: V3,
        second: V3,
    ) -> Sample {
        let gap = second - first;
        let ends = [first, second];
        // how the way from the first point to the second one changes
        let (mut back, mut out) = (ORIGIN, ORIGIN);
        let mut most_out = 0.0;
        for (i, value) in values.iter().enumerate() {
            let (OnSolid::Grow { ways, .. }, Value::Grow(by)) = (self.choices[i], *value) else {
                continue;
            };
            most_out += by.max(0.0);
            let side = self.own[i].side;
            let toward = gap.unit() * -side.sign();
            let step = match turned_ways(ways, *side.of(&taken)) {
                Ways::Every => toward,
                Ways::Along(up) => flat(up * up.dot(toward)),
                Ways::Across(up) => flat(beside(toward, up)),
                Ways::FirstLayer(up, _) => {
                    if !self.is_in_first_layer(i, &taken, *side.of(&ends)) {
                        continue;
                    }
                    flat(beside(toward, up))
                }
            };
            let change = step * (by * side.sign());
            if by < 0.0 {
                back = back + change;
            } else {
                out = out + change;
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
        let error = self.facets();
        let least = (gap.len() - most_out - error).max(self.room(values, &taken, gap.unit()));
        Sample {
            length: Some(length),
            range: Range::new(least.clamp(0.0, length + error), length + error),
            place: Some((first + second) * 0.5),
        }
    }

    /// Whether a place on a part that was moved lies in what printed first
    fn is_in_first_layer(&self, i: usize, taken: &[Option<Affine>; 2], at: V3) -> bool {
        let OnSolid::Grow {
            ways: Ways::FirstLayer(up, height),
            ..
        } = self.choices[i]
        else {
            return false;
        };
        let side = self.own[i].side;
        let at = side.of(taken).map_or(at, |t| unmoved(t, at));
        let solid: &Arc<Solid> = side.of(&self.pair.solids);
        let lowest = support(solid, side.of(&self.pair.facets), -up);
        at.dot(up) + lowest.reach <= height
    }
}

/// How far the surfaces of a combination stand back, all together
fn shrunk(values: &[Value]) -> f64 {
    let each = values.iter().map(|value| match value {
        Value::Grow(by) => (-by).max(0.0),
        Value::Shift(_) | Value::Turn(_) => 0.0,
    });
    each.sum()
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

/// Where a point was before a turn and a shift
fn unmoved(taken: Affine, p: V3) -> V3 {
    let [x, y, z, origin] = taken.columns();
    let p = p - origin;
    v3(x.dot(p), y.dot(p), z.dot(p))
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
