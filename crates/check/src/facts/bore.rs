//! Holes and posts: whether the wall is where a line says, all around and between which heights

mod rim;

use std::f64::consts::PI;
use std::iter::once;

use super::asked::{Bore, Frame, Heights, Outline, Range};
use super::cut::{Loop, Ring};
use super::found::{Finding, end_named};
use super::shape::{SPECK, Shape, Span, air_of, upward};
use crate::point::Point;
use crate::text::{brief, fixed, spot};
use crate::trig::atan2;
use rim::{Rim, Spots};

/// Where to look how wide a wall is, as shares of its height
const LEAN_LOOKS: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// The two ends of a wall
#[derive(Clone, Copy, PartialEq, Eq)]
enum End {
    Lower,
    Upper,
}

impl End {
    /// Where a piece of the wall ends on this side
    fn of(self, s: Span) -> f64 {
        match self {
            Self::Lower => s.from,
            Self::Upper => s.to,
        }
    }

    /// 1 when farther out is up, and -1 when it is down
    fn sign(self) -> f64 {
        match self {
            Self::Lower => -1.0,
            Self::Upper => 1.0,
        }
    }

    /// The one that is met first, coming from the wall
    fn first(self, a: f64, b: f64) -> f64 {
        match self {
            Self::Lower => a.max(b),
            Self::Upper => a.min(b),
        }
    }

    fn way(self) -> &'static str {
        match self {
            Self::Lower => "down",
            Self::Upper => "up",
        }
    }
}

/// How much of the edge has a wall at one height
#[derive(Clone)]
struct Seen {
    /// The piece of the wall at this height, for each place of the edge
    walls: Vec<Option<Span>>,
    /// The longest piece of the edge without a break: how much of a turn, where it starts and how many places it has
    degrees: f64,
    from: usize,
    count: usize,
}

impl Seen {
    /// The numbers of the places in the piece, in their order around
    fn places(&self) -> impl Iterator<Item = usize> {
        (0..self.count).map(|k| (self.from + k) % self.walls.len())
    }

    /// The wall at each place of the piece
    fn hits(&self) -> impl Iterator<Item = (usize, Span)> {
        self.places()
            .filter_map(|at| self.walls[at].map(|w| (at, w)))
    }

    /// Where the wall ends, over all of the piece
    fn reach(&self, end: End) -> Span {
        self.hits()
            .fold(Span::NOTHING, |all, (_, w)| all.with(end.of(w)))
    }

    fn told(&self, end: End) -> String {
        let r = self.reach(end);
        if r.long() < 0.02 {
            brief((r.from + r.to) / 2.0)
        } else {
            format!("{}..{}", brief(r.from), brief(r.to))
        }
    }
}

/// A wall without the places at its two sides that end too early, and the first step that is met in them
struct Sides {
    rest: Seen,
    step: Option<f64>,
}

/// How the end of a wall is wrong
enum Wrong {
    Step(String),
    Height(String),
}

/// A height at which the wall is looked for
#[derive(Clone, Copy)]
enum Where {
    Between(Range),
    /// At the place of the line itself
    Here,
    Anywhere,
}

/// All that is asked about the wall on one line
struct Probe<'a> {
    shape: &'a Shape<'a>,
    bore: &'a Bore,
    rim: &'a [Rim],
    f: Frame,
    at: Where,
}

/// Looks for the wall on every line and at every height that a fact names
pub(super) fn bores(shape: &Shape, bore: &Bore, lines: &[(Frame, Heights)]) -> Vec<Finding> {
    let rim = Rim::around(&bore.outline, bore.within, bore.arc);
    let look = |f: &Frame, at| {
        Probe {
            shape,
            bore,
            rim: &rim,
            f: *f,
            at,
        }
        .look_twice()
    };
    lines
        .iter()
        .flat_map(|(f, heights)| match heights {
            Heights::Ranges(all) => all.iter().map(|&r| look(f, Where::Between(r))).collect(),
            Heights::Here => vec![look(f, Where::Here)],
            Heights::Anywhere => vec![look(f, Where::Anywhere)],
        })
        .collect()
}

impl Probe<'_> {
    fn range(&self) -> Option<Range> {
        if let Where::Between(r) = self.at {
            Some(r)
        } else {
            None
        }
    }

    fn near(&self) -> f64 {
        self.bore.within + SPECK
    }

    fn name(&self) -> &'static str {
        if self.bore.is_hole { "hole" } else { "post" }
    }

    fn told(&self) -> String {
        self.range().map_or_else(
            || "anywhere".to_owned(),
            |r| format!("{} to {}", end_named(r.from), end_named(r.to)),
        )
    }

    /// The width at both ends of a wall that is asked to widen, and the range
    fn cone(&self) -> Option<(f64, f64, Range)> {
        match (self.bore.outline, self.bore.end, self.range()) {
            (Outline::Circle { across }, Some(end), Some(r)) => Some((across, end, r)),
            _ => None,
        }
    }

    /// Where a line beside the wall is in material, in mm along the axis. `off` is how far outside of the outline it runs
    fn material(&self, r: &Rim, off: f64) -> Vec<Span> {
        let f = &self.f;
        let Some((across, end, range)) = self.cone() else {
            return self.shape.material(
                f.at.along(f.u, r.x + r.nx * off)
                    .along(f.v, r.y + r.ny * off),
                f.way,
            );
        };
        // beside a cone the line leans with it, and lies `off` mm away measured square to it
        let (long, more) = (range.to - range.from, (end - across) / 2.0);
        let slanted = (long * long + more * more).sqrt();
        let radius = across / 2.0 + off * slanted / long.abs();
        let from =
            f.at.along(f.way, range.from)
                .along(f.u, r.nx * radius)
                .along(f.v, r.ny * radius);
        let way = (f.way * (long / slanted))
            .along(f.u, r.nx * more / slanted)
            .along(f.v, r.ny * more / slanted);
        let up = |x: f64| range.from + x * long / slanted;
        let all = self.shape.material(from, way).into_iter();
        if long > 0.0 {
            all.map(|m| Span {
                from: up(m.from),
                to: up(m.to),
            })
            .collect()
        } else {
            all.rev()
                .map(|m| Span {
                    from: up(m.to),
                    to: up(m.from),
                })
                .collect()
        }
    }

    /// Where the wall is on one line along it: with air on one side of the surface and material on the other
    fn walls(&self, r: &Rim, off: f64) -> Vec<Span> {
        let (inner, outer) = (self.material(r, -off), self.material(r, off));
        let (air, solid) = if self.bore.is_hole {
            (air_of(&inner), outer)
        } else {
            (air_of(&outer), inner)
        };
        let both = |a: &Span, m: &Span| Span {
            from: a.from.max(m.from),
            to: a.to.min(m.to),
        };
        air.iter()
            .flat_map(|a| solid.iter().map(move |m| both(a, m)))
            .filter(|s| s.long() > SPECK)
            .collect()
    }

    /// The longest piece of the edge that has a wall at a height
    fn seen(&self, walls: &[Vec<Span>], up: f64) -> Seen {
        let n = self.rim.len();
        let here: Vec<Option<Span>> = walls
            .iter()
            .map(|w| w.iter().rfind(|s| s.has(up)).copied())
            .collect();
        let has = |k: usize| here[k].is_some();
        let (mut degrees, mut from, mut count) = (0.0, 0, 0);
        let mut look = |start: usize| {
            // a piece may run on over the place where the list begins
            let long = (0..n).take_while(|k| has((start + k) % n)).count();
            let sum = (0..long).fold(0.0, |sum, k| sum + self.rim[(start + k) % n].degrees);
            if sum > degrees {
                (degrees, from, count) = (sum, start, long);
            }
            count
        };
        let mut best = 0;
        for start in 0..n {
            if has(start) && (start == 0 || !has(start - 1)) {
                best = look(start);
            }
        }
        // a piece that begins before the end of the list and goes on at its start
        if n > 0 && best < n && has(n - 1) && has(0) {
            let gap = (0..n).rfind(|&k| !has(k));
            look(gap.map_or(0, |k| k + 1));
        }
        Seen {
            walls: here,
            degrees,
            from,
            count,
        }
    }

    /// Whether enough of the edge is there. A piece of an edge may miss the places at its two ends
    fn is_enough(&self, seen: &Seen) -> bool {
        let arc = self.bore.arc;
        if arc >= 360.0 {
            return seen.count == self.rim.len();
        }
        let most = self.rim.iter().fold(0.0_f64, |most, r| most.max(r.degrees));
        seen.count > 0 && seen.degrees >= (arc - 2.0 * most).max(arc / 2.0)
    }

    /// The wall at its height. When it is not there, but one that leans is, the answer tells how to ask for that
    fn look_twice(&self) -> Finding {
        match self.look() {
            Finding::Wrong(said) => {
                Finding::Wrong(match self.range().and_then(|r| self.leaning(r)) {
                    Some(why) => format!("{said}. {why}"),
                    None => said,
                })
            }
            right => right,
        }
    }

    /// How wide a round wall is at both ends of a range, if it gets evenly wider or narrower, and which words check that
    fn leaning(&self, range: Range) -> Option<String> {
        let Outline::Circle { across } = self.bore.outline else {
            return None;
        };
        if self.bore.end.is_some() || !range.from.is_finite() || !range.to.is_finite() {
            return None;
        }
        let mut wide = [0.0; LEAN_LOOKS.len()];
        for (wide, share) in wide.iter_mut().zip(LEAN_LOOKS) {
            let mut best: Option<f64> = None;
            for l in self
                .shape
                .loops(&self.f, range.from + (range.to - range.from) * share)
            {
                if l.is_hole() != self.bore.is_hole || l.points.len() < 8 {
                    continue;
                }
                let Some(r) = Ring::of(&l.points) else {
                    continue;
                };
                let [x, y] = r.middle;
                if r.off > 0.03 * r.radius + 0.02 || (x * x + y * y).sqrt() > self.near() {
                    continue;
                }
                // the corners lie on the circle, and the flat pieces between them do not
                let d = l.points.iter().fold(0.0_f64, |d, p| {
                    d.max(2.0 * (p[0] * p[0] + p[1] * p[1]).sqrt())
                });
                // of rings around each other, the one that is most like it
                if best.is_none_or(|x| (d - across).abs() < (x - across).abs()) {
                    best = Some(d);
                }
            }
            *wide = best?;
        }
        let [start, .., end] = wide;
        let more = (end - start).signum();
        // a wall that goes straight up in some place is none that leans
        if wide
            .array_windows::<2>()
            .any(|[a, b]| (b - a) * more < 1e-3)
        {
            return None;
        }
        let slope = (end - start) / (LEAN_LOOKS[LEAN_LOOKS.len() - 1] - LEAN_LOOKS[0]);
        let bottom = start - slope * LEAN_LOOKS[0];
        let rounded = |x: f64| (x * 1e3).round() / 1e3;
        let (first, last) = (rounded(bottom), rounded(bottom + slope));
        let nearest = if self.bore.is_hole {
            "`nearest` instead of `hole` checks how narrow it gets"
        } else {
            "`farthest` instead of `post` checks how wide it gets"
        };
        let (from, to) = (brief(range.from), brief(range.to));
        if first > 0.0 && last > 0.0 {
            let bore = Bore {
                outline: Outline::Circle { across: first },
                end: Some(last),
                ..self.bore.clone()
            };
            let rim = Rim::around(&bore.outline, bore.within, bore.arc);
            let cone = Probe {
                bore: &bore,
                rim: &rim,
                ..*self
            };
            // it is only told when it holds
            if matches!(cone.look(), Finding::Right(_)) {
                let (first, last, name) = (brief(first), brief(last), self.name());
                return Some(format!(
                    "The wall is a cone there, from d {first} at {from} to d {last} at {to}. `{name} d {first} to \
                     {last}` checks that, and {nearest}"
                ));
            }
        }
        let (start, end) = (brief(start), brief(end));
        Some(format!(
            "The wall leans there, with d {start} near {from} and d {end} near {to}. {nearest}"
        ))
    }

    /// The height at which the wall has to be, if the line gives one
    fn height(&self) -> Option<f64> {
        let r = match self.at {
            Where::Here => return Some(0.0),
            Where::Anywhere => return None,
            Where::Between(r) => r,
        };
        let (low, high) = (r.low(), r.high());
        let step = (3.0 * self.near()).max(0.3);
        match (low.is_finite(), high.is_finite()) {
            (true, true) => Some((low + high) / 2.0),
            (true, false) => Some(low + step),
            (false, true) => Some(high - step),
            (false, false) => None,
        }
    }

    fn look(&self) -> Finding {
        let near = self.near();
        let walls: Vec<Vec<Span>> = self.rim.iter().map(|r| self.walls(r, near)).collect();
        let (seen, up) = match self.find(&walls) {
            Ok(found) => found,
            Err(why) => return Finding::Wrong(why),
        };
        let mut ends = [seen.told(End::Lower), seen.told(End::Upper)];
        let there = self.f.show(self.f.at);
        if let Some(r) = self.range()
            && let Some(why) = self.wrong_ends(&walls, &seen, up, r, &mut ends)
        {
            return Finding::Wrong(format!(
                "{} at {there}: {why}. (With `out` as an end, any end is right)",
                self.name()
            ));
        }
        if self.bore.is_hole
            && !self.bore.is_ring
            && self.bore.arc >= 360.0
            && let Some(p) = self.filled(&seen, up)
        {
            return Finding::Wrong(format!(
                "the hole at {there} is not empty, there is material at {}. (A groove around something is a `ring`)",
                spot(p)
            ));
        }
        if self.bore.is_through
            && let Some(p) = self.blocked()
        {
            return Finding::Wrong(format!(
                "the hole at {there} does not go through, there is material at {}",
                spot(p)
            ));
        }
        if self.bore.is_flat
            && let Some(r) = self.range()
            && let Some(why) = self.uneven(up, r)
        {
            return Finding::Wrong(format!("{} at {there}: {why}", self.name()));
        }
        Finding::Right(match self.at {
            Where::Here => format!("at {there}"),
            _ => format!("at {there} from {} to {}", ends[0], ends[1]),
        })
    }

    /// The wall and the height at which it was found, or what is wrong
    fn find(&self, walls: &[Vec<Span>]) -> Result<(Seen, f64), String> {
        let asked = self.height();
        let seen = self.seen(walls, asked.unwrap_or(0.0));
        if let Some(up) = asked
            && self.is_enough(&seen)
        {
            return Ok((seen, up));
        }
        // the heights at which a few places of the edge have a wall
        let mut best: Option<(Seen, f64)> = None;
        for w in (0..6).flat_map(|k| &walls[k * self.rim.len() / 6]) {
            let middle = (w.from + w.to) / 2.0;
            let other = self.seen(walls, middle);
            if best
                .as_ref()
                .is_none_or(|(b, _)| other.degrees > b.degrees + 1e-6)
            {
                best = Some((other, middle));
            }
        }
        let fitting = best.as_ref().filter(|(other, _)| self.is_enough(other));
        let Some(up) = asked else {
            return match (fitting, &best) {
                (Some(found), _) => Ok(found.clone()),
                (None, Some((other, middle))) => Err(self.missing(other, *middle)),
                (None, None) => Err(self.missing(&seen, self.middle_along())),
            };
        };
        if let Some((across, end, range)) = self.cone() {
            return Err(self.missing_cone(range, across, end));
        }
        match (self.at, fitting) {
            (Where::Between(_), Some((other, _))) => Err(format!(
                "no such {} at {} from {}. There is one from {} to {}",
                self.name(),
                self.f.show(self.f.at),
                self.told(),
                other.told(End::Lower),
                other.told(End::Upper)
            )),
            _ => Err(self.missing(&seen, up)),
        }
    }

    /// What is wrong with the ends of the wall, both at once so that both can be put right in one go. `ends` tells the
    /// lower and the upper one
    fn wrong_ends(
        &self,
        walls: &[Vec<Span>],
        seen: &Seen,
        up: f64,
        r: Range,
        ends: &mut [String; 2],
    ) -> Option<String> {
        let (mut steps, mut others) = (Vec::new(), Vec::new());
        let is_down = r.from > r.to;
        let sides = if is_down {
            [End::Upper, End::Lower]
        } else {
            [End::Lower, End::Upper]
        };
        for (end, wish) in sides.into_iter().zip([r.from, r.to]) {
            if !wish.is_finite() || self.goes_over(walls, seen, wish, end) {
                continue;
            }
            match self.wrong_end(walls, seen, up, wish, end, &mut ends[end as usize]) {
                Some(Wrong::Step(why)) => steps.push(why),
                Some(Wrong::Height(why)) => others.push(why),
                None => {}
            }
        }
        // a request may give only some of the height, while a post has to be asked for in full
        let wall = if self.bore.is_hole {
            "its wall"
        } else {
            "`from` and `to` are where the material really ends. Its wall"
        };
        if !steps.is_empty() {
            steps.append(&mut others);
            return Some(format!("{wall} {}", steps.join(". It ")));
        }
        if others.is_empty() {
            return None;
        }
        let [low, high] = ends;
        let (from, to) = if is_down { (high, low) } else { (low, high) };
        Some(format!(
            "{wall} goes from {from} to {to}, not from {}",
            self.told()
        ))
    }

    /// What is wrong with one end. `told` is how it is called, which changes when the sides of the wall do not count
    fn wrong_end(
        &self,
        walls: &[Vec<Span>],
        seen: &Seen,
        up: f64,
        wish: f64,
        end: End,
        told: &mut String,
    ) -> Option<Wrong> {
        let way = end.way();
        let height = |told: &str| {
            Some(Wrong::Height(format!(
                "goes {way} to {told}, not to {}",
                brief(wish)
            )))
        };
        // beyond the first end that is met, a part of the wall may go on
        let first_of = |s: Span| end.first(s.from, s.to);
        if !self.is_broken(seen, end) || (wish - first_of(seen.reach(end))).abs() <= self.near() {
            return if self.ends_at(walls, seen, up, wish, end) {
                None
            } else {
                height(&seen.told(end))
            };
        }
        let Sides { rest, step } = self.sides(seen, up, wish, end);
        // a side that leans is no step, so the first step is met beyond it
        if step.is_some() || self.is_broken(&rest, end) {
            let first = first_of(rest.reach(end));
            let first = brief(step.map_or(first, |x| end.first(first, x)));
            return Some(Wrong::Step(format!(
                "goes all the way around only {way} to {first}, not {}, and ends in a step there",
                brief(wish)
            )));
        }
        if !self.is_enough(&rest) {
            return Some(Wrong::Step(format!(
                "goes {way} to {} for only {} degrees in one piece of the {} asked",
                rest.told(end),
                fixed(rest.degrees, 0),
                brief(self.bore.arc)
            )));
        }
        *told = rest.told(end);
        if self.ends_at(walls, &rest, up, wish, end) {
            None
        } else {
            height(told)
        }
    }

    /// Whether the end of the wall jumps somewhere between two places next to each other. A slope or a curve goes on at
    /// least half as steep on one side, and a step does not
    fn is_broken(&self, seen: &Seen, end: End) -> bool {
        let near = self.near();
        let ends: Vec<f64> = seen.hits().map(|(_, w)| end.of(w)).collect();
        let n = ends.len();
        if n < 2 {
            return false;
        }
        let is_closed = n == self.rim.len();
        let jumps = if is_closed { n } else { n - 1 };
        let by: Vec<f64> = (0..jumps).map(|k| ends[(k + 1) % n] - ends[k]).collect();
        (0..jumps).any(|k| {
            if by[k].abs() <= 4.0 * near {
                return false;
            }
            let before = (is_closed || k > 0).then(|| by[(k + jumps - 1) % jumps]);
            let after = (is_closed || k + 1 < jumps).then(|| by[(k + 1) % jumps]);
            let goes_on = |x: &f64| x * by[k] > 0.0;
            let beside = [before, after]
                .into_iter()
                .flatten()
                .filter(goes_on)
                .fold(0.0_f64, |b, x| b.max(x.abs()));
            by[k].abs() > 2.0 * beside + 4.0 * near
        })
    }

    /// Tells the side of a wall from a step in its end. Beside a neck or a slot, a wall that widens or narrows gets
    /// longer or shorter around with the height, so its last places run into the side before they come to the end
    fn sides(&self, seen: &Seen, up: f64, wish: f64, end: End) -> Sides {
        let n = self.rim.len();
        let mut out = Sides {
            rest: seen.clone(),
            step: None,
        };
        if seen.count == n {
            return out;
        }
        let all = seen.reach(end);
        let near = self.near();
        let is_there = |w: Span| match end {
            End::Upper => w.to >= wish.min(all.to) - near,
            End::Lower => w.from <= wish.max(all.from) + near,
        };
        for is_last in [false, true] {
            let place = |k: usize| (seen.from + if is_last { seen.count - 1 - k } else { k }) % n;
            let is_early = |at: &usize| seen.walls[*at].is_some_and(|w| !is_there(w));
            let early: Vec<usize> = (0..seen.count).map(place).take_while(is_early).collect();
            let k = early.len();
            if k == 0 || k == seen.count {
                continue;
            }
            // the place before the first one has no wall, and the one after the last of them reaches the end
            let places: Vec<Rim> = (0..k + 2)
                .map(|j| {
                    self.rim[(seen.from
                        + if is_last {
                            seen.count + n - j
                        } else {
                            n + j - 1
                        })
                        % n]
                })
                .collect();
            if let Some(x) = self.step_in(&places, up, end) {
                out.step = Some(out.step.map_or(x, |y| end.first(x, y)));
            }
            out.rest.count = out.rest.count.saturating_sub(k);
            out.rest.degrees -= early
                .iter()
                .fold(0.0, |sum, &at| sum + self.rim[at].degrees);
            if !is_last {
                out.rest.from = (out.rest.from + k) % n;
            }
        }
        out
    }

    /// The height of the first step in the end of the wall, from a side of it on. Places are looked at as close together
    /// as the tolerance. Between two of them the end of a side that leans gets nearer the closer one looks, and a step
    /// stays. An end that goes back again is a notch
    fn step_in(&self, places: &[Rim], from: f64, end: End) -> Option<f64> {
        let near = self.near();
        let spots = Spots {
            outline: &self.bore.outline,
            places,
        };
        // upward is toward the end from here on
        let sign = end.sign();
        let (mut step, mut most) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut last: Option<[f64; 2]> = None;
        for (k, pair) in places.windows(2).enumerate() {
            let parts = (pair[0].distance(&pair[1]) / near).ceil().clamp(4.0, 200.0);
            for i in 1..=parts as u32 {
                let x = k as f64 + f64::from(i) / parts;
                let Some(own) = self.end_at(&spots.at(x), from, end) else {
                    // the wall has begun, and is missing once more
                    if let Some([_, y]) = last {
                        step = step.min(y);
                    }
                    continue;
                };
                let y = sign * own;
                if let Some(l) = last {
                    step = step.min(self.jump(&spots, from, end, l, [x, y]));
                }
                most = most.max(y);
                if most - y > near {
                    step = step.min(y);
                }
                last = Some([x, y]);
            }
        }
        step.is_finite().then_some(sign * step)
    }

    /// The least height from which the end of the wall jumps between two places, or infinity. Every part between them in
    /// which the end changes by more than the tolerance is halved until it is almost nothing wide
    fn jump(&self, spots: &Spots, from: f64, end: End, one: [f64; 2], other: [f64; 2]) -> f64 {
        let near = self.near();
        let mut step = f64::INFINITY;
        let mut open = vec![(one, other)];
        while let Some((a, c)) = open.pop() {
            let low = a[1].min(c[1]);
            // a lower step is known, or there is none
            if (a[1] - c[1]).abs() <= near || low >= step {
                continue;
            }
            if spots.at(a[0]).distance(&spots.at(c[0])) <= (near / 1000.0).max(2e-5) {
                step = low;
                continue;
            }
            let x = (a[0] + c[0]) / 2.0;
            let Some(own) = self.end_at(&spots.at(x), from, end) else {
                step = low;
                continue;
            };
            let middle = [x, end.sign() * own];
            open.push((a, middle));
            open.push((middle, c));
        }
        step
    }

    /// Where the wall that is there at one height ends at a place
    fn end_at(&self, r: &Rim, up: f64, end: End) -> Option<f64> {
        self.walls(r, self.near())
            .into_iter()
            .find(|w| w.has(up))
            .map(|w| end.of(w))
    }

    /// Whether the wall ends at a height. Where the part ends in a slope or a curve, the height lies between the
    /// lowest and the highest end
    fn ends_at(&self, walls: &[Vec<Span>], seen: &Seen, up: f64, wish: f64, end: End) -> bool {
        let near = self.near();
        // a wall that ends too early and begins once more has a window
        let has_window = seen.hits().any(|(at, own)| {
            walls[at].iter().any(|w| match end {
                End::Upper => w.from >= own.to && w.from < wish - near,
                End::Lower => w.to <= own.from && w.to > wish + near,
            })
        });
        if has_window {
            return false;
        }
        let holds = |r: Span| wish >= r.from - near && wish <= r.to + near;
        if holds(seen.reach(end)) {
            return true;
        }
        // beside a slanted end, the line next to the wall ends a little earlier or later than the wall itself. A second
        // line twice as far away tells how much
        let most = 4.0
            * near
            * self.cone().map_or(1.0, |(across, wide, r)| {
                (1.0 + 2.0 * (r.to - r.from).abs() / (wide - across).abs().max(1e-6)).min(20.0)
            });
        let all = seen.hits().fold(Span::NOTHING, |all, (at, own)| {
            let mut x = end.of(own);
            for w in self
                .walls(&self.rim[at], 2.0 * near)
                .into_iter()
                .filter(|w| w.has(up))
            {
                let y = end.of(w);
                if (x - y).abs() <= most {
                    x = 2.0 * x - y;
                }
            }
            all.with(x)
        });
        holds(all)
    }

    /// Whether a wall that is only asked in part goes on past its end, where there is more of it. So does the flat of a
    /// shaft, beside which the round part goes on
    fn goes_over(&self, walls: &[Vec<Span>], seen: &Seen, wish: f64, end: End) -> bool {
        if self.bore.arc >= 360.0 {
            return false;
        }
        let step = end.sign() * (3.0 * self.near()).max(0.3);
        self.seen(walls, wish - step).degrees >= seen.degrees - 1e-6
            && self.seen(walls, wish + step).degrees > seen.degrees + 10.0
    }

    /// How much of the first width is left at the narrowest place
    fn narrow(&self) -> f64 {
        match (self.bore.outline, self.bore.end) {
            (Outline::Circle { across }, Some(end)) => (end / across).min(1.0),
            _ => 1.0,
        }
    }

    /// Lines inside of the outline, from its middle outward to right beside the wall
    fn inner(&self) -> Vec<Point> {
        let f = &self.f;
        let of_ring = |(count, share): (usize, f64)| {
            (0..count).map(move |k| {
                let r = &self.rim[k * self.rim.len() / count];
                let long = (r.x * r.x + r.y * r.y).sqrt() * self.narrow();
                let by = share.min(1.0 - 2.0 * self.near() / long).max(0.0) * self.narrow();
                f.at.along(f.u, r.x * by).along(f.v, r.y * by)
            })
        };
        once(f.at)
            .chain([(12, 0.5), (24, 0.85)].into_iter().flat_map(of_ring))
            .collect()
    }

    /// Material inside of a hole, between the heights at which all of its wall is there
    fn filled(&self, seen: &Seen, up: f64) -> Option<Point> {
        let near = self.near();
        let (mut low, mut high) = (seen.reach(End::Lower).to, seen.reach(End::Upper).from);
        if let Some(r) = self.range() {
            low = low.max(r.low());
            high = high.min(r.high());
        }
        low += near;
        high -= near;
        if low > high {
            (low, high) = (up, up);
        }
        self.inner().into_iter().find_map(|p| {
            let own = self.shape.material(p, self.f.way);
            let m = own.iter().find(|m| m.to > low && m.from < high)?;
            Some(p.along(self.f.way, (m.from.max(low) + m.to.min(high)) / 2.0))
        })
    }

    /// The first material in the way of a hole
    fn blocked(&self) -> Option<Point> {
        let (f, near, by) = (&self.f, self.near(), self.narrow());
        let beside = |r: &Rim| {
            f.at.along(f.u, r.x * by - r.nx * near)
                .along(f.v, r.y * by - r.ny * near)
        };
        self.inner()
            .into_iter()
            .chain(self.rim.iter().map(beside))
            .find_map(|p| {
                let own = self.shape.material(p, f.way);
                own.first().map(|m| p.along(f.way, (m.from + m.to) / 2.0))
            })
    }

    /// Why the end of a hole or a post is not level all over
    fn uneven(&self, up: f64, range: Range) -> Option<String> {
        let (mut low, mut high) = (Span::NOTHING, Span::NOTHING);
        for p in self.inner() {
            let solid = self.shape.material(p, self.f.way);
            let own = if self.bore.is_hole {
                air_of(&solid)
            } else {
                solid
            };
            for x in own.iter().filter(|x| x.has(up)) {
                (low, high) = (low.with(x.from), high.with(x.to));
            }
        }
        if low.from > low.to {
            return Some("there is nothing in its middle that could end flat".to_owned());
        }
        let mut told = Vec::new();
        // which end is closed does not matter, but one has to be
        for (all, wish) in [(low, range.low()), (high, range.high())] {
            if all.from >= wish - self.bore.within - SPECK
                && all.to <= wish + self.bore.within + SPECK
            {
                return None;
            }
            told.push(if all.from.is_finite() && all.to.is_finite() {
                let (least, most, wish) = (brief(all.from), brief(all.to), brief(wish));
                format!("it lies from {least} to {most} in the middle where {wish} is asked")
            } else {
                format!("it is open at {}", end_named(wish))
            });
        }
        Some(format!("no end is flat all over. {}", told.join(", and ")))
    }

    fn middle_along(&self) -> f64 {
        (self.shape.bounds.middle() - self.f.at).dot(self.f.way)
    }

    /// The outlines of the kind that is looked for in a cut at a height, with how far away their middles are
    fn others(&self, up: f64) -> Vec<(f64, Loop)> {
        let away = |l: &Loop| {
            let [x, y] = l.middle();
            (x * x + y * y).sqrt()
        };
        let mut all: Vec<(f64, Loop)> = self
            .shape
            .loops(&self.f, up)
            .into_iter()
            .filter(|l| l.is_hole() == self.bore.is_hole)
            .map(|l| (away(&l), l))
            .collect();
        all.sort_by(|a, b| upward(a.0, b.0));
        all
    }

    /// What is missing at a height, and what there is instead
    fn missing(&self, seen: &Seen, up: f64) -> String {
        let (f, near) = (&self.f, self.near());
        let here = f.at.along(f.way, up);
        let height = self.range().map_or_else(String::new, |_| {
            format!(" in the middle of {}", self.told())
        });
        let out = format!("no such {} at {}{height}", self.name(), f.show(f.at));
        // where the surface beside the edge is, measured straight out from it
        let widen = self.cone().map_or(0.0, |(across, end, r)| {
            (end - across) / 2.0 * (up - r.from) / (r.to - r.from)
        });
        let size = self
            .rim
            .iter()
            .fold(0.0_f64, |s, r| s.max((r.x * r.x + r.y * r.y).sqrt()));
        let reach = (size * 0.6).max(2.0);
        let mut hits = Vec::new();
        for r in self.rim {
            let way = (f.u * r.nx).along(f.v, r.ny);
            let edge = here
                .along(f.u, r.x + r.nx * widen)
                .along(f.v, r.y + r.ny * widen);
            let mut best: Option<f64> = None;
            for m in self.shape.material(edge, way) {
                // a hole has its material outside, and a post inside
                let x = if self.bore.is_hole { m.from } else { m.to };
                if !(x < -reach.min(size) || x > reach || best.is_some_and(|y| y.abs() <= x.abs()))
                {
                    best = Some(x);
                }
            }
            hits.extend(best.map(|x| [r.x + r.nx * (widen + x), r.y + r.ny * (widen + x)]));
        }
        let is_round = matches!(self.bore.outline, Outline::Circle { .. });
        if is_round
            && hits.len() * 3 >= self.rim.len()
            && let Some(ring) = Ring::of(&hits)
            && ring.off < 0.1
        {
            let [x, y] = ring.middle;
            let part = if hits.len() < self.rim.len() {
                ", but not all around"
            } else {
                ""
            };
            let is_it = seen.degrees > 0.0
                && self.bore.arc >= 360.0
                && (ring.radius - size - widen).abs() < near
                && (x * x + y * y).sqrt() < near;
            let gap = if is_it {
                format!(". {}", self.gap(seen, here))
            } else {
                String::new()
            };
            return format!(
                "{out}. There is one of d {} at {}{part}{gap}",
                brief(2.0 * ring.radius),
                f.place(x, y)
            );
        }
        if seen.degrees > 40.0 {
            return format!("{out}. {}", self.gap(seen, here));
        }
        let all = self.others(up);
        if all.is_empty() {
            let what = if self.bore.is_hole {
                "holes"
            } else {
                "material"
            };
            return format!("{out}. A cut at this height shows no {what}");
        }
        let told: Vec<String> = all.iter().take(2).map(|(_, l)| l.describe(f)).collect();
        format!(
            "{out}. The nearest there {} {}",
            if all.len() > 1 { "are" } else { "is" },
            told.join(" and ")
        )
    }

    /// What a cut shows near both ends of a place where a hole should widen, and what it should show
    fn missing_cone(&self, range: Range, across: f64, end: f64) -> String {
        let mut out = format!(
            "no such {} at {} from {}",
            self.name(),
            self.f.show(self.f.at),
            self.told()
        );
        for share in [0.1, 0.9] {
            let up = range.from + (range.to - range.from) * share;
            let there = self
                .others(up)
                .first()
                .map_or_else(|| "none".to_owned(), |(_, l)| l.describe(&self.f));
            out += &format!(
                ". At {} it should be d {}, and there is {there}",
                brief(up),
                brief(across + (end - across) * share)
            );
        }
        out
    }

    /// How much of the edge there is, and a place where it is missing
    fn gap(&self, seen: &Seen, here: Point) -> String {
        let f = &self.f;
        let asked = if self.bore.arc < 360.0 {
            format!(" of the {} asked", brief(self.bore.arc))
        } else {
            String::new()
        };
        let out = format!(
            "Its edge is there for {} degrees in one piece{asked}",
            fixed(seen.degrees, 0)
        );
        if seen.count >= self.rim.len() {
            return out;
        }
        let r = &self.rim[(seen.from + seen.count) % self.rim.len()];
        format!(
            "{out}, but not at {}",
            spot(here.along(f.u, r.x).along(f.v, r.y))
        )
    }
}

/// How many degrees a part of a turn has that goes from one place to another
fn degrees_between(a: &Rim, b: &Rim) -> f64 {
    atan2(a.x * b.y - a.y * b.x, a.x * b.x + a.y * b.y) * 180.0 / PI
}
