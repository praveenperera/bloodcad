//! The exact curve where two surfaces meet, found from the points that a solid has there

use std::f64::consts::PI;

use feruscad_kernel::trig::{atan2, cos, cosh, hypot, ln, sin, sin_cos_degrees, sinh};
use feruscad_kernel::{Axis, Direction, EdgeCurve, EdgeSpline, Surface, V3};

use super::EXACT;
use super::crossing::crossing;
use super::net::SheetSurface;

/// Steps between which a curve is held against both surfaces
const LOOKS: u32 = 32;

/// Tries to move a point onto all of some surfaces. A few steps are enough where they cross clearly
const MOST_STEPS: usize = 20;

/// The part of a vector at a right angle to another of length one
fn beside(v: V3, along: V3) -> V3 {
    v - along * v.dot(along)
}

fn gap_of(s: &SheetSurface, p: V3) -> f64 {
    s.distance(p)
}

/// How far a place is from the farthest of some surfaces
pub(super) fn gap_from(all: &[&SheetSurface], p: V3) -> f64 {
    all.iter().fold(0.0, |most, s| gap_of(s, p).max(most))
}

/// The place nearest to `p` that lies on all of the surfaces, up to [`EXACT`]. None where they have
/// none in common nearby
pub(super) fn settled(all: &[&SheetSurface], p: V3) -> Option<V3> {
    let mut at = p;
    for _ in 0..MOST_STEPS {
        if gap_from(all, at) <= EXACT / 10.0 {
            return Some(at);
        }
        // the shortest step that puts it on the tangent planes of all of them. Each new one moves it
        // along the part of its normal that the ones before leave free
        let mut step = V3::default();
        let mut free: Vec<V3> = Vec::with_capacity(3);
        for gap in all.iter().filter_map(|s| s.gap(at)) {
            let own = free.iter().fold(gap.way, |v, &e| beside(v, e));
            // two surfaces that only touch give no direction of their own
            if own.len() < 1e-4 {
                continue;
            }
            let own = own.unit();
            step = step + own * ((-gap.off - gap.way.dot(step)) / gap.way.dot(own));
            free.push(own);
        }
        if !step.is_finite() {
            return None;
        }
        at = at + step;
    }
    (gap_from(all, at) <= EXACT / 10.0).then_some(at)
}

/// Like [`settled`], and also resolves corners that sit on an exact patch corner or where a smooth
/// seam between two spline patches meets a third surface transversely
pub(super) fn settled_corner(all: &[&SheetSurface], p: V3, reach: f64) -> Option<V3> {
    // exact corners of an incident spline patch solve smooth 4-patch grid junctions directly
    for s in all {
        if let SheetSurface::Spline { spline, .. } = s {
            for corner in spline.corners() {
                if corner.distance_to(p) <= reach && gap_from(all, corner) <= EXACT / 10.0 {
                    return Some(corner);
                }
            }
        }
    }
    if let Some(at) = settled(all, p)
        && at.distance_to(p) <= reach
    {
        return Some(at);
    }
    // when two spline patches meet tangentially along a seam boundary and a third surface cuts
    // across that seam, trace 1D Newton along the shared boundary curve
    for (i, s) in all.iter().enumerate() {
        let SheetSurface::Spline { boundaries, .. } = s else {
            continue;
        };
        for curve in boundaries.iter() {
            let EdgeCurve::Spline(curve) = curve else {
                continue;
            };
            let (mut t, dist) = curve.closest(p);
            if dist > reach {
                continue;
            }
            let (low, high) = curve.domain();
            // verify this boundary is shared with another incident spline (or another surface)
            let on_other = |other: &SheetSurface| {
                let q = curve.evaluate(t);
                let dt = 1e-3 * (high - low);
                let t2 = if t + dt <= high { t + dt } else { t - dt };
                other.distance(q) <= reach && other.distance(curve.evaluate(t2)) <= reach
            };
            let shared = all
                .iter()
                .enumerate()
                .any(|(j, o)| j != i && matches!(o, SheetSurface::Spline { .. }) && on_other(o));
            if !shared {
                continue;
            }
            for _ in 0..MOST_STEPS {
                let q = curve.evaluate(t);
                if gap_from(all, q) <= EXACT / 10.0 {
                    return (q.distance_to(p) <= reach).then_some(q);
                }
                let tang = curve.tangent(t);
                if tang.len() <= 1e-12 {
                    break;
                }
                // pick the transverse incident surface with the largest slope along the curve
                let best = all
                    .iter()
                    .filter_map(|o| {
                        let g = o.gap(q)?;
                        let slope = g.way.dot(tang);
                        (slope.abs() > 1e-4 * tang.len()).then_some((slope.abs(), g.off / slope))
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                let Some((_, delta)) = best else {
                    break;
                };
                let next = (t - delta).clamp(low, high);
                if !next.is_finite() {
                    break;
                }
                t = next;
            }
            let q = curve.evaluate(t);
            if gap_from(all, q) <= EXACT / 10.0 && q.distance_to(p) <= reach {
                return Some(q);
            }
        }
    }
    None
}

/// The axis of a surface that turns around one
fn axis_of(s: Surface) -> Option<Axis> {
    match s {
        Surface::Cylinder { axis, .. }
        | Surface::Cone { axis, .. }
        | Surface::Torus { axis, .. } => Some(axis),
        _ => None,
    }
}

/// The axes around which circles can lie on both surfaces
fn common_axes(a: Surface, b: Surface) -> Vec<Axis> {
    let mut out: Vec<Axis> = [a, b].into_iter().filter_map(axis_of).collect();
    match (a, b) {
        (Surface::Sphere { center, .. }, Surface::Flat { outward, .. })
        | (Surface::Flat { outward, .. }, Surface::Sphere { center, .. }) => out.push(Axis {
            through: center,
            direction: outward,
        }),
        (Surface::Sphere { center, .. }, Surface::Sphere { center: other, .. }) => {
            if let Ok(direction) = Direction::new(other - center) {
                out.push(Axis {
                    through: center,
                    direction,
                });
            }
        }
        _ => {}
    }
    out
}

/// The circle around an axis through a point
fn circle_around(axis: Axis, p: V3) -> Option<EdgeCurve> {
    let way = axis.direction.vector();
    let center = axis.through + way * (p - axis.through).dot(way);
    let x = beside(p - center, way);
    (x.len() > EXACT).then(|| EdgeCurve::Ellipse {
        center,
        x,
        y: way.cross(x),
    })
}

/// The circle around the tube of a ring through a point
fn tube_circle(s: Surface, p: V3) -> Option<EdgeCurve> {
    let Surface::Torus {
        axis,
        ring_radius,
        tube_radius,
        ..
    } = s
    else {
        return None;
    };
    let way = axis.direction.vector();
    let away = beside(p - axis.through, way);
    if away.len() <= EXACT {
        return None;
    }
    let away = away.unit();
    let center = axis.through + away * ring_radius;
    let x = p - center;
    let y = away.cross(way).cross(x);
    (x.len() > EXACT && y.len() > EXACT).then(|| EdgeCurve::Ellipse {
        center,
        x,
        y: y.unit() * tube_radius,
    })
}

/// The ellipse or hyperbola of a plane that cuts a cylinder or a cone askew
fn slanted_cut(plane: Surface, round: Surface, p: V3) -> Option<EdgeCurve> {
    let Surface::Flat { through, outward } = plane else {
        return None;
    };
    let normal = outward.vector();
    let axis = axis_of(round)?;
    let way = axis.direction.vector();
    // down the plane, and level across it
    let down = beside(way, normal);
    if down.len() < 1e-9 {
        return None;
    }
    let (down, level) = (down.unit(), normal.cross(down).unit());
    match round {
        Surface::Cylinder { radius, .. } => {
            let lean = way.dot(normal);
            if lean.abs() < 1e-9 {
                return None;
            }
            let center = axis.through + way * ((through - axis.through).dot(normal) / lean);
            let x = down * (radius / beside(down, way).len());
            Some(EdgeCurve::Ellipse {
                center,
                x,
                y: level * radius,
            })
        }
        Surface::Cone { degrees, .. } => {
            // the two lines of the cone in the plane through its axis and the steepest way. Each
            // meets the plane in one end of the curve
            let across = beside(normal, way);
            if across.len() < 1e-9 {
                return None;
            }
            let (sin, cos) = sin_cos_degrees(degrees);
            let high = (through - axis.through).dot(normal);
            let across = across.unit();
            let mut ends = [V3::default(); 2];
            let mut radii = [0.0; 2];
            for ((end, radius), side) in ends.iter_mut().zip(&mut radii).zip([1.0, -1.0]) {
                let line = way * cos + across * (side * sin);
                let slope = line.dot(normal);
                // along one of its lines the cut has no end there, and is a parabola
                if slope.abs() < 1e-9 {
                    return None;
                }
                let t = high / slope;
                *end = axis.through + line * t;
                *radius = t * sin;
            }
            let center = (ends[0] + ends[1]) * 0.5;
            let x = ends[0] - center;
            let y = level * (radii[0] * radii[1]).abs().sqrt();
            Some(if radii[0] * radii[1] > 0.0 {
                EdgeCurve::Ellipse { center, x, y }
            } else {
                // the branch on the side of the point
                let x = if (p - center).dot(x) < 0.0 {
                    x * -1.0
                } else {
                    x
                };
                EdgeCurve::Hyperbola { center, x, y }
            })
        }
        _ => None,
    }
}

/// The curve where two round surfaces cross in one plane, as two holes of one size do
fn flat_crossing(sides: [Surface; 2], points: &[V3], is_closed: bool) -> Option<EdgeCurve> {
    if sides.iter().any(|s| matches!(s, Surface::Flat { .. })) {
        return None;
    }
    let count = points.len();
    let (between, last) = if is_closed {
        (count / 3, 2 * count / 3)
    } else {
        (count / 2, count - 1)
    };
    let wrapped = sides.map(SheetSurface::Plain);
    let refs = [&wrapped[0], &wrapped[1]];
    // the ends lie on both surfaces already, and a point in the middle of a facet may not
    let at = [0, between, last].map(|i| settled(&refs, points[i]));
    let [Some(a), Some(b), Some(c)] = at else {
        return None;
    };
    let plane = Surface::Flat {
        through: a,
        outward: Direction::new((b - a).cross(c - a)).ok()?,
    };
    sides.into_iter().find_map(|s| slanted_cut(plane, s, a))
}

/// How far along `way` a vector goes, in lengths of `way`
fn share(v: V3, way: V3) -> f64 {
    v.dot(way) / way.dot(way)
}

/// A curve with numbers along it
#[derive(Clone, Debug)]
pub(super) struct Way {
    pub(super) curve: EdgeCurve,
    /// Where a line starts and how far it goes. Nothing for the others
    line: [V3; 2],
}

impl Way {
    fn at(&self, t: f64) -> V3 {
        match self.curve {
            EdgeCurve::Ellipse { center, x, y } => center + x * cos(t) + y * sin(t),
            EdgeCurve::Hyperbola { center, x, y } => center + x * cosh(t) + y * sinh(t),
            _ => self.line[0] + self.line[1] * t,
        }
    }

    fn number(&self, p: V3) -> f64 {
        match self.curve {
            EdgeCurve::Ellipse { center, x, y } => {
                atan2(share(p - center, y), share(p - center, x))
            }
            EdgeCurve::Hyperbola { center, y, .. } => {
                let s = share(p - center, y);
                let up = ln(s.abs() + hypot(s, 1.0));
                if s < 0.0 { -up } else { up }
            }
            _ => share(p - self.line[0], self.line[1]),
        }
    }

    /// What the curve sweeps between two of its numbers. Two edges on one circle have to agree on
    /// this up to rounding, so the area comes from a formula
    fn sweep(&self, from: f64, to: f64, looks: &[V3]) -> Sweep {
        let straight = Sweep::along(looks);
        let area = match self.curve {
            EdgeCurve::Ellipse { center, x, y } | EdgeCurve::Hyperbola { center, x, y } => {
                let across = self.at(to) - self.at(from);
                (center.cross(across) + x.cross(y) * (to - from)) * 0.5
            }
            _ => straight.area,
        };
        Sweep { area, ..straight }
    }

    /// The same curve the other way
    fn turned(self) -> Self {
        let turned = |y: V3| y * -1.0;
        let curve = match self.curve {
            EdgeCurve::Ellipse { center, x, y } => EdgeCurve::Ellipse {
                center,
                x,
                y: turned(y),
            },
            EdgeCurve::Hyperbola { center, x, y } => EdgeCurve::Hyperbola {
                center,
                x,
                y: turned(y),
            },
            other => other,
        };
        Self { curve, ..self }
    }
}

/// A row of points of a solid on their exact curve
#[derive(Clone, Debug)]
pub(super) struct Fitted {
    pub(super) curve: EdgeCurve,
    /// Where each point goes. The ends stay where they were
    pub(super) places: Vec<V3>,
    pub(super) sweep: Sweep,
}

/// What the way from the origin to a point sweeps while the point goes along a curve
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Sweep {
    /// How far the point goes, nearly
    pub(super) long: f64,
    /// The swept area as a vector. All of them around a face make the area between its edges
    pub(super) area: V3,
}

impl Sweep {
    /// Along straight lines between places
    pub(super) fn along(places: &[V3]) -> Self {
        places.windows(2).fold(Self::default(), |sum, w| Self {
            long: sum.long + w[0].distance_to(w[1]),
            area: sum.area + w[0].cross(w[1]) * 0.5,
        })
    }
}

/// The numbers of the points along a curve that goes with them, at most once around. A closed row ends
/// with the number of its first point, one turn later
fn numbers(way: &Way, points: &[V3], is_closed: bool) -> Option<Vec<f64>> {
    let is_round = matches!(way.curve, EdgeCurve::Ellipse { .. });
    let mut out: Vec<f64> = Vec::with_capacity(points.len() + 1);
    for &p in points {
        let t = way.number(p);
        let t = match out.last() {
            // the nearest turn to the last one, so that short steps back show as such
            Some(&last) if is_round => t + 2.0 * PI * ((last - t) / (2.0 * PI)).round(),
            _ => t,
        };
        out.push(t);
    }
    // against the way of the points
    if out[out.len() - 1] <= out[0] {
        return None;
    }
    if is_closed && is_round {
        out.push(out[0] + 2.0 * PI);
    }
    let long = out[out.len() - 1] - out[0];
    if is_round && long > 2.0 * PI + 1e-9 {
        return None;
    }
    spread(&mut out);
    // a step of more than a third of a turn is no facet
    let is_far = is_round && out.windows(2).any(|w| w[1] - w[0] > 2.1 * PI / 3.0);
    (!is_far).then_some(out)
}

/// How far the points that lose their place go from the nearest one that keeps it, all of them
/// together, as a part of the way to the next one
const ASIDE: f64 = 1e-3;

/// Shares of the way between two points for some between them that have to be in order. `is_behind`
/// tells for each whether it belongs to the end of the way
pub(super) fn shares(is_behind: &[bool]) -> Vec<f64> {
    let count = is_behind.len();
    let turn = is_behind.iter().position(|&b| b).unwrap_or(count);
    let step = ASIDE / count.max(1) as f64;
    let share = |i: usize| {
        if i < turn {
            (i + 1) as f64 * step
        } else {
            1.0 - (count - i) as f64 * step
        }
    };
    (0..count).map(share).collect()
}

/// Puts numbers that are not between the ones beside them there, close to where they were
///
/// A corner goes to where all of its surfaces meet, and can pass points of a border that lie close to
/// it. How far a point goes for this is for the caller to look at
fn spread(row: &mut [f64]) {
    let end = row.len() - 1;
    let mut good = 0;
    for i in 1..=end {
        if i < end && !(row[i] > row[good] && row[i] < row[end]) {
            continue;
        }
        let (from, to) = (row[good], row[i]);
        let is_behind: Vec<bool> = row[good + 1..i].iter().map(|&t| t > from).collect();
        for (t, share) in row[good + 1..i].iter_mut().zip(shares(&is_behind)) {
            *t = from + (to - from) * share;
        }
        good = i;
    }
}

/// The curve on both surfaces that a row of points follows
///
/// The first and the last point lie on both already. A closed row has its first point once. The points
/// between may lie beside the curve as far as a straight cut through the facets puts them
pub(super) fn fitted(
    sides: [&SheetSurface; 2],
    points: &[V3],
    is_closed: bool,
    reach: f64,
) -> Option<Fitted> {
    let first = points[0];
    let last = points[points.len() - 1];
    let mut ideas: Vec<Way> = Vec::new();
    if !is_closed && first.distance_to(last) > EXACT {
        ideas.push(Way {
            curve: EdgeCurve::Line,
            line: [first, last - first],
        });
    }
    let round = |curve| Way {
        curve,
        line: [V3::default(); 2],
    };
    match (sides[0].plain(), sides[1].plain()) {
        (Some(a), Some(b)) => {
            ideas.extend(
                common_axes(a, b)
                    .into_iter()
                    .filter_map(|axis| circle_around(axis, first))
                    .map(round),
            );
            ideas.extend(
                [a, b]
                    .into_iter()
                    .filter_map(|s| tube_circle(s, first))
                    .map(round),
            );
            ideas.extend(
                [[a, b], [b, a]]
                    .into_iter()
                    .filter_map(|[s, r]| slanted_cut(s, r, first))
                    .map(round),
            );
            ideas.extend(flat_crossing([a, b], points, is_closed).map(round));
        }
        (Some(p), None) | (None, Some(p)) => {
            if let Some(axis) = axis_of(p)
                && let Some(c) = circle_around(axis, first)
            {
                ideas.push(round(c));
            }
            if let Some(c) = tube_circle(p, first) {
                ideas.push(round(c));
            }
        }
        (None, None) => {}
    }
    if let Some(found) = ideas
        .into_iter()
        .find_map(|way| follows(way, sides, points, is_closed))
    {
        return Some(found);
    }
    // try exact isoparametric boundary curves of any incident spline surface before general crossing
    if !is_closed {
        let mut best: Option<(f64, Fitted)> = None;
        for side in sides {
            if let SheetSurface::Spline { boundaries, .. } = side {
                for curve in boundaries.iter() {
                    match curve {
                        EdgeCurve::Spline(spline_curve) => {
                            if let Some((err, found)) =
                                follows_spline(spline_curve, sides, points, reach)
                                && best.as_ref().is_none_or(|(b, _)| err < *b)
                            {
                                best = Some((err, found));
                            }
                        }
                        EdgeCurve::Ellipse { .. } | EdgeCurve::Hyperbola { .. } => {
                            let way = Way {
                                curve: curve.clone(),
                                line: [V3::default(); 2],
                            };
                            if let Some(found) = follows(way, sides, points, false) {
                                return Some(found);
                            }
                        }
                        EdgeCurve::Line | EdgeCurve::Parabola { .. } => {}
                    }
                }
            }
        }
        if let Some((_, found)) = best {
            return Some(found);
        }
    } else {
        for side in sides {
            if let SheetSurface::Spline { boundaries, .. } = side {
                for curve in boundaries.iter() {
                    if matches!(curve, EdgeCurve::Ellipse { .. }) {
                        let way = Way {
                            curve: curve.clone(),
                            line: [V3::default(); 2],
                        };
                        if let Some(found) = follows(way, sides, points, true) {
                            return Some(found);
                        }
                    }
                }
            }
        }
    }
    crossing(sides, points, is_closed)
}

/// Whether an open spline boundary curve lies on both surfaces and runs along `points`
///
/// Returns the maximum distance from intermediate mesh points to the curve alongside the fitted edge
fn follows_spline(
    curve: &EdgeSpline,
    sides: [&SheetSurface; 2],
    points: &[V3],
    reach: f64,
) -> Option<(f64, Fitted)> {
    let end = points.len() - 1;
    let (mut t0, d0) = curve.closest(points[0]);
    let (mut t1, d1) = curve.closest(points[end]);
    if d0 > EXACT || d1 > EXACT || (t1 - t0).abs() <= 1e-9 {
        return None;
    }
    let oriented = if t1 < t0 {
        let rev = curve.reversed();
        (t0, t1) = (1.0 - t0, 1.0 - t1);
        rev
    } else {
        curve.clone()
    };
    let looks: Vec<V3> = (0..=LOOKS)
        .map(|i| oriented.evaluate(t0 + (t1 - t0) * f64::from(i) / f64::from(LOOKS)))
        .collect();
    if looks.iter().any(|&p| gap_from(&sides, p) > EXACT) {
        return None;
    }
    let mut ts = Vec::with_capacity(points.len());
    ts.push(t0);
    let mut max_err = 0.0_f64;
    if points.len() == 2 {
        let mid = (points[0] + points[1]) * 0.5;
        let curve_mid = oriented.evaluate(0.5 * (t0 + t1));
        let span = points[0].distance_to(points[1]);
        max_err = mid.distance_to(curve_mid);
        if max_err > span.max(EXACT) {
            return None;
        }
    } else {
        // a different intersection can share both ends. Leave it for crossing to trace
        let mut previous = t0;
        for &p in &points[1..end] {
            let (t, d) = oriented.closest(p);
            if !(previous < t && t < t1 && d <= reach) {
                return None;
            }
            previous = t;
            max_err = max_err.max(d);
            ts.push(t);
        }
    }
    ts.push(t1);
    let mut places: Vec<V3> = ts.iter().map(|&t| oriented.evaluate(t)).collect();
    places[0] = points[0];
    places[end] = points[end];
    Some((
        max_err,
        Fitted {
            sweep: Sweep::along(&looks),
            curve: EdgeCurve::Spline(oriented),
            places,
        },
    ))
}

/// Whether a curve lies on both surfaces and goes along the points
fn follows(way: Way, sides: [&SheetSurface; 2], points: &[V3], is_closed: bool) -> Option<Fitted> {
    let (way, numbers) = match numbers(&way, points, is_closed) {
        Some(numbers) => (way, numbers),
        None => {
            let back = way.turned();
            let numbers = numbers(&back, points, is_closed)?;
            (back, numbers)
        }
    };
    let (from, to) = (numbers[0], numbers[numbers.len() - 1]);
    let looks: Vec<V3> = (0..=LOOKS)
        .map(|i| way.at(from + (to - from) * f64::from(i) / f64::from(LOOKS)))
        .collect();
    if looks.iter().any(|&p| gap_from(&sides, p) > EXACT) {
        return None;
    }
    let on_way: Vec<V3> = numbers[..points.len()].iter().map(|&t| way.at(t)).collect();
    let off = |i: usize| points[i].distance_to(on_way[i]);
    let end = points.len() - 1;
    if off(0) > EXACT || !is_closed && off(end) > EXACT {
        return None;
    }
    let mut places = on_way;
    places[0] = points[0];
    if !is_closed {
        places[end] = points[end];
    }
    Some(Fitted {
        sweep: way.sweep(from, to, &looks),
        curve: way.curve,
        places,
    })
}

#[cfg(test)]
mod tests {
    use feruscad_kernel::{Direction, EdgeSpline, ORIGIN, Surface, v3};

    use super::{SheetSurface, follows_spline};

    #[test]
    fn boundary_must_follow_the_chain_between_its_ends() {
        let plane = SheetSurface::Plain(Surface::Flat {
            through: ORIGIN,
            outward: Direction::Z,
        });
        let at = |x| v3(x, 0.0, 0.0);
        let curve = EdgeSpline::new(1, vec![at(0.0), at(4.0)], &[0.0, 0.0, 1.0, 1.0]).unwrap();
        let follow = |points: &[_]| follows_spline(&curve, [&plane, &plane], points, 0.01);
        let (error, _) = follow(&[at(3.0), v3(2.0, 0.005, 0.0), at(1.0)]).unwrap();
        assert!((error - 0.005).abs() < 1e-10);
        assert!(follow(&[at(1.0), v3(2.0, 0.1, 0.0), at(3.0)]).is_none());
        assert!(follow(&[at(1.0), at(3.5), at(3.0)]).is_none());
        assert!(follow(&[at(1.0), at(2.5), at(2.0), at(3.0)]).is_none());
    }
}
