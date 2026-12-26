//! A spline along the curve where two surfaces cross, such as the rim of a cross hole in a shaft
//!
//! No simple formula describes such a curve. CAD programs write a spline next to it, and so does
//! this, with as many pieces as it takes to stay as close to both surfaces as any other edge

use feruscad_kernel::trig::atan2;
use feruscad_kernel::{EdgeCurve, EdgeSpline, V3};

use super::EXACT;
use super::curves::{Fitted, Sweep, gap_from, settled, shares};
use super::net::SheetSurface;

/// Most pieces of one spline
const MOST_PIECES: usize = 4_000;

/// The shortest piece in mm. Knots that are closer are one for some programs
const SHORTEST: f64 = 1e-3;

/// How close to the end of a curve a point can be behind it, in mm
const NEAR_END: f64 = 0.5;

/// A sine of the angle between two surfaces below which nobody can tell where they cross
const LEAST_ANGLE: f64 = 1e-3;

/// A place on the curve with the way that the curve goes there
#[derive(Clone, Copy)]
struct Stop {
    at: V3,
    way: V3,
}

/// The part of a curve between two stops, as a cubic that starts and ends along it
#[derive(Clone, Copy)]
struct Piece {
    from: Stop,
    to: Stop,
    /// How long it is. The knots of the spline are as far apart
    long: f64,
}

impl Stop {
    /// None where the surfaces only touch, or where they cross at a right angle to `along`
    fn on(sides: [&SheetSurface; 2], at: V3, along: V3) -> Option<Self> {
        let [a, b] = sides.map(|s| s.gap(at));
        let way = a?.way.cross(b?.way);
        let turned = way.dot(along);
        (way.len() >= LEAST_ANGLE && turned != 0.0).then(|| Self {
            at,
            way: way.unit() * turned.signum(),
        })
    }
}

impl Piece {
    /// None when the curve turns by more than about a third of a turn between the stops
    fn between(from: Stop, to: Stop) -> Option<Self> {
        let chord = to.at - from.at;
        let goes_on = |s: Stop| s.way.dot(chord) > 0.1 * chord.len();
        // an arc of a circle is longer than its chord by the half angle over its sine
        let half = atan2(from.way.cross(to.way).len(), from.way.dot(to.way)) / 2.0;
        let sine = (from.way - to.way).len() / 2.0;
        let more = if sine > 1e-6 { half / sine } else { 1.0 };
        (goes_on(from) && goes_on(to)).then(|| Self {
            from,
            to,
            long: chord.len() * more,
        })
    }

    /// The two controls between the ends
    fn inner(&self) -> [V3; 2] {
        let third = self.long / 3.0;
        [
            self.from.at + self.from.way * third,
            self.to.at - self.to.way * third,
        ]
    }

    fn at(&self, t: f64) -> V3 {
        let [b, c] = self.inner();
        let s = 1.0 - t;
        self.from.at * (s * s * s)
            + b * (3.0 * s * s * t)
            + c * (3.0 * s * t * t)
            + self.to.at * (t * t * t)
    }

    /// Adds the pieces that stay on both surfaces from the start to the end of this one
    fn split(self, sides: [&SheetSurface; 2], out: &mut Vec<Self>) -> Option<()> {
        let is_close = (1..8).all(|i| gap_from(&sides, self.at(f64::from(i) / 8.0)) <= EXACT / 2.0);
        if is_close {
            out.push(self);
            return (out.len() <= MOST_PIECES).then_some(());
        }
        if self.long < 2.0 * SHORTEST {
            return None;
        }
        let at = settled(&sides, self.at(0.5))?;
        let middle = Stop::on(sides, at, self.to.at - self.from.at)?;
        Self::between(self.from, middle)?.split(sides, out)?;
        Self::between(middle, self.to)?.split(sides, out)
    }
}

/// Where a row of points gets a stop, with the number of its point
///
/// Points that are too close to the last stop have none, and neither have those behind it. A corner
/// goes to where all of its surfaces meet, and can pass points of a border that lie close to it
fn stops(sides: [&SheetSurface; 2], places: &[V3], is_closed: bool) -> Option<Vec<(usize, Stop)>> {
    let end = places.len() - 1;
    let far_from = |p: V3, some: &[V3]| {
        let ways = some.iter().map(|&q| q - p);
        ways.max_by(|a, b| a.len().total_cmp(&b.len()))
    };
    let few = end.min(4);
    let first = Stop::on(sides, places[0], far_from(places[0], &places[1..=few])?)?;
    let last = if is_closed {
        first
    } else {
        let away = far_from(places[end], &places[end - few..end])?;
        Stop::on(sides, places[end], away * -1.0)?
    };
    let mut out = vec![(0, first)];
    for (i, &p) in places.iter().enumerate().take(end).skip(1) {
        let (_, before) = out[out.len() - 1];
        let (along, left) = (p - before.at, last.at - p);
        let is_far = along.len().min(left.len()) >= SHORTEST;
        // a closed curve starts where it ends, so the first points look as if they were behind it
        let is_past =
            (!is_closed || 2 * i > end) && left.len() < NEAR_END && left.dot(last.way) <= 0.0;
        if is_far && along.dot(before.way) > 0.0 && !is_past {
            out.push((i, Stop::on(sides, p, along)?));
        }
    }
    out.push((end, last));
    Some(out)
}

/// The spline on both surfaces that a row of points follows, as [`fitted`](super::curves::fitted)
/// takes them
pub(super) fn crossing(
    sides: [&SheetSurface; 2],
    points: &[V3],
    is_closed: bool,
) -> Option<Fitted> {
    let mut places = Vec::with_capacity(points.len() + 1);
    for (i, &p) in points.iter().enumerate() {
        let is_end = i == 0 || !is_closed && i + 1 == points.len();
        let at = if is_end { p } else { settled(&sides, p)? };
        places.push(at);
    }
    if is_closed {
        places.push(places[0]);
    }
    let all_stops = stops(sides, &places, is_closed)?;
    let mut pieces = Vec::new();
    for s in all_stops.windows(2) {
        let ((from, a), (to, b)) = (s[0], s[1]);
        let piece = Piece::between(a, b)?;
        let is_behind: Vec<bool> = places[from + 1..to]
            .iter()
            .map(|p| p.distance_to(b.at) < p.distance_to(a.at))
            .collect();
        for (p, share) in places[from + 1..to].iter_mut().zip(shares(&is_behind)) {
            *p = settled(&sides, piece.at(share))?;
        }
        piece.split(sides, &mut pieces)?;
    }
    places.truncate(points.len());
    let mut looks: Vec<V3> = pieces
        .iter()
        .flat_map(|p| [0.0, 0.25, 0.5, 0.75].map(|t| p.at(t)))
        .collect();
    looks.extend(pieces.last().map(|p| p.to.at));
    Some(Fitted {
        curve: spline(&pieces)?,
        places,
        sweep: Sweep::along(&looks),
    })
}

/// The pieces as one curve without a kink. Its inner knots count twice, once less than a kink needs
fn spline(pieces: &[Piece]) -> Option<EdgeCurve> {
    let (first, last) = (pieces.first()?, pieces.last()?);
    let mut controls = vec![first.from.at];
    let mut knots = vec![0.0; 4];
    let mut along = 0.0;
    for piece in pieces {
        controls.extend(piece.inner());
        along += piece.long;
        knots.extend([along; 2]);
    }
    controls.push(last.to.at);
    knots.extend([along; 2]);
    EdgeSpline::new(3, controls, &knots)
        .ok()
        .map(EdgeCurve::Spline)
}
