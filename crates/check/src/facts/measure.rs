//! Sizes, places, cuts, threads and teeth

use std::f64::consts::PI;

use super::asked::{Axis, Cut, Line, Screw, Teeth};
use super::found::{Finding, Found, Verdict, axis_of, end_named, listed};
use super::shape::{SPECK, Shape, Span, air_of, upward};
use crate::point::Point;
use crate::text::{brief, spot};
use crate::trig::{atan2, sin, sin_cos, tan};

const AXES: [&str; 3] = ["x", "y", "z"];

fn is_near_or_out(x: f64, wish: f64, near: f64) -> bool {
    if wish.is_finite() {
        (x - wish).abs() <= near
    } else {
        x == wish
    }
}

fn told(s: &Span) -> String {
    format!("{} to {}", end_named(s.from), end_named(s.to))
}

/// Something that is either material or air
fn name_of(is_solid: bool) -> &'static str {
    if is_solid { "material" } else { "air" }
}

/// One word for one thing, and another one for more
fn counted(n: u32, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// How far and where a face is
type Reached = (f64, Point);

impl Shape<'_> {
    /// Material or air between two places of a line
    pub(super) fn stretch(&self, is_solid: bool, l: &Line, within: f64) -> Finding {
        let f = &l.frame;
        let material = self.material(f.at, f.way);
        let there = if is_solid {
            material.clone()
        } else {
            air_of(&material)
        };
        let kind = name_of(is_solid);
        let along = if axis_of(f.way).is_none() {
            format!(" along {}", spot(f.way))
        } else {
            String::new()
        };
        let line = format!("on the line at {}{along}", f.show(f.at));
        let near = within + SPECK;
        let mut said = Vec::new();
        for r in &l.ranges {
            let (low, high) = (r.low(), r.high());
            let fits =
                |m: &&Span| is_near_or_out(m.from, low, near) && is_near_or_out(m.to, high, near);
            if let Some(m) = there.iter().rfind(fits) {
                said.push(told(m));
                continue;
            }
            let out = format!(
                "{line}, {kind} does not go from {} to {}. ",
                end_named(low),
                end_named(high)
            );
            // the one that shares the most with what was asked
            let mut nearest: Option<(f64, &Span)> = None;
            for m in &there {
                let shared = m.to.min(high) - m.from.max(low);
                let shared = if shared.is_nan() { 0.0 } else { shared };
                if nearest.is_none_or(|(most, _)| shared > most) {
                    nearest = Some((shared, m));
                }
            }
            let Some((_, m)) = nearest else {
                return Finding::Wrong(format!("{out}There is only {}", name_of(!is_solid)));
            };
            let more = if material.len() > 1 {
                let all: Vec<String> = material.iter().map(told).collect();
                format!(", and all material on this line from {}", all.join(", "))
            } else {
                String::new()
            };
            return Finding::Wrong(format!(
                "{out}The nearest {kind} goes from {}{more}",
                told(m)
            ));
        }
        Finding::Right(format!("{line} from {}", said.join(", ")))
    }

    pub(super) fn place(&self, is_solid: bool, p: Point) -> Finding {
        if self.holds(p) == is_solid {
            return Finding::Right(format!("at {}", spot(p)));
        }
        let n = self.nearest(p);
        Finding::Wrong(format!(
            "there is {} at {}. The surface is {} mm away, at {}",
            name_of(!is_solid),
            spot(p),
            brief(n.far),
            spot(n.at)
        ))
    }

    pub(super) fn corners(&self, low: Point, high: Point, within: f64) -> Found {
        let mut notes = Vec::new();
        for (k, name) in AXES.iter().enumerate() {
            let ends = [
                ("lowest", self.bounds.low, low),
                ("highest", self.bounds.high, high),
            ]
            .map(|(s, a, b)| (s, a.part(k), b.part(k)));
            for (side, got, wish) in ends {
                if (got - wish).abs() > within + SPECK {
                    notes.push(format!(
                        "its {side} {name} is {}, not {}",
                        brief(got),
                        brief(wish)
                    ));
                }
            }
        }
        let said = format!("{} to {}", spot(self.bounds.low), spot(self.bounds.high));
        Found {
            verdict: Verdict::of(notes.is_empty()),
            said,
            notes,
        }
    }

    pub(super) fn size(&self, size: Point, within: f64) -> Found {
        let own = self.bounds.size();
        let mut notes = Vec::new();
        for (k, name) in AXES.iter().enumerate() {
            let (got, wish) = (own.part(k), size.part(k));
            if (got - wish).abs() > within + SPECK {
                notes.push(format!(
                    "it is {} mm along {name}, not {}",
                    brief(got),
                    brief(wish)
                ));
            }
        }
        Found {
            verdict: Verdict::of(notes.is_empty()),
            said: spot(own),
            notes,
        }
    }

    pub(super) fn cut(&self, c: &Cut) -> Found {
        let f = c.axis.frame();
        let loops = self.loops(&f, c.at);
        let k = c.axis.number();
        let Some(first) = loops.first() else {
            return Found::wrong(format!(
                "the cut goes through nothing. The part reaches from {} {} to {}",
                c.axis.name(),
                brief(self.bounds.low.part(k)),
                brief(self.bounds.high.part(k))
            ));
        };
        let (mut sum, mut outer, mut inner) = (0.0, 0_u32, 0_u32);
        let (mut low, mut high) = (first.low, first.high);
        for l in &loops {
            sum += l.area;
            if l.area > 0.0 {
                outer += 1;
            } else {
                inner += 1;
            }
            low = [low[0].min(l.low[0]), low[1].min(l.low[1])];
            high = [high[0].max(l.high[0]), high[1].max(l.high[1])];
        }
        let near = c.within + SPECK;
        let holds = c.area.is_none_or(|a| a.holds(sum))
            && c.outlines.is_none_or(|n| n == outer)
            && c.holes.is_none_or(|n| n == inner)
            && c.reach.is_none_or(|(u, v)| {
                [
                    (low[0], u.low()),
                    (high[0], u.high()),
                    (low[1], v.low()),
                    (high[1], v.high()),
                ]
                .iter()
                .all(|(got, wish)| (got - wish).abs() <= near)
            });
        let said = format!(
            "{} mm2, {}, {}, from {}, {} to {}, {}",
            brief(sum),
            counted(outer, "outline", "outlines"),
            counted(inner, "hole", "holes"),
            brief(low[0]),
            brief(low[1]),
            brief(high[0]),
            brief(high[1])
        );
        let mut notes = Vec::new();
        if !holds {
            if self.has_face_at(c.axis, c.at) {
                notes.push(
                    "the cut lies in a face of the part. A little beside it, it tells more"
                        .to_owned(),
                );
            }
            let holes: Vec<String> = loops
                .iter()
                .filter(|l| l.is_hole())
                .map(|l| l.describe(&f))
                .collect();
            if c.holes.is_some() && !holes.is_empty() {
                notes.push(format!("its holes: {}", listed(&holes, 6)));
            }
        }
        Found {
            verdict: Verdict::of(holds),
            said,
            notes,
        }
    }

    /// Whether a flat face of the part lies in this plane
    fn has_face_at(&self, axis: Axis, at: f64) -> bool {
        let k = axis.number();
        let is_at = |x: f64| (x - at).abs() < 1e-4;
        self.triangles()
            .any(|t| is_at(t.bounds.low.part(k)) && is_at(t.bounds.high.part(k)))
    }

    /// How far the surface is from an axis between two heights. Both ends have the tolerance too, so a face that ends
    /// what is asked may lie a little farther in
    pub(super) fn reach(&self, is_far: bool, radius: f64, l: &Line, within: f64) -> Finding {
        let f = &l.frame;
        let side = if is_far { "farthest" } else { "nearest" };
        let mut said = String::new();
        for r in &l.ranges {
            let look =
                |shorter: f64| self.farthest(l, r.low() + shorter, r.high() - shorter, is_far);
            let tell = |(d, p): Reached| format!("r {} at {}", brief(d), spot(p));
            let fits = |(d, _): &Reached| (d - radius).abs() <= within + SPECK;
            let (Some(all), Some(inner)) = (
                look(2.0 * SPECK),
                look((within + SPECK).min((r.high() - r.low()) / 4.0)),
            ) else {
                let at = f.show(f.at);
                let (low, high) = (brief(r.low()), brief(r.high()));
                return Finding::Wrong(format!(
                    "there is no surface around {at} from {low} to {high}"
                ));
            };
            match [all, inner].into_iter().find(fits) {
                Some(found) => said = tell(found),
                None => {
                    let wish = brief(radius);
                    return Finding::Wrong(format!(
                        "the {side} surface is {}, not at r {wish}",
                        tell(all)
                    ));
                }
            }
        }
        Finding::Right(said)
    }

    /// The place of the surface between two heights that is farthest from the axis or nearest to it
    fn farthest(&self, l: &Line, low: f64, high: f64, is_far: bool) -> Option<Reached> {
        let f = &l.frame;
        let mut best: Option<Reached> = None;
        for t in self.triangles() {
            // as places beside the axis and along it
            let own =
                t.at.map(|p| p - f.at)
                    .map(|p| Point::new(p.dot(f.u), p.dot(f.v), p.dot(f.way)));
            let up = own.map(|p| p.z);
            if up[0].max(up[1]).max(up[2]) < low || up[0].min(up[1]).min(up[2]) > high {
                continue;
            }
            // what lies between the heights
            let mut piece = own.to_vec();
            for (height, side) in [(low, 1.0), (high, -1.0)] {
                let mut kept = Vec::with_capacity(piece.len() + 1);
                for (k, &p) in piece.iter().enumerate() {
                    let q = piece[(k + 1) % piece.len()];
                    let (a, b) = ((p.z - height) * side, (q.z - height) * side);
                    if a >= 0.0 {
                        kept.push(p);
                    }
                    if (a >= 0.0) != (b >= 0.0) {
                        kept.push(p.along(q - p, a / (a - b)));
                    }
                }
                piece = kept;
            }
            let mut around: f64 = 0.0;
            for (k, &p) in piece.iter().enumerate() {
                let q = piece[(k + 1) % piece.len()];
                let way = q - p;
                let long = way.x * way.x + way.y * way.y;
                // the nearest place of a side may lie between its ends
                let share = if is_far || long == 0.0 {
                    0.0
                } else {
                    (-(p.x * way.x + p.y * way.y) / long).clamp(0.0, 1.0)
                };
                let at = p.along(way, share);
                around += atan2(p.x * q.y - p.y * q.x, p.x * q.x + p.y * q.y);
                let d = (at.x * at.x + at.y * at.y).sqrt();
                if best.is_none_or(|(x, _)| if is_far { d > x } else { d < x }) {
                    best = Some((d, f.at.along(f.u, at.x).along(f.v, at.y).along(f.way, at.z)));
                }
            }
            // the axis goes through this triangle
            if !is_far && piece.len() >= 3 && around.abs() > PI {
                let n = t.cross();
                best = Some((
                    0.0,
                    f.at.along(f.way, (t.at[0] - f.at).dot(n) / f.way.dot(n)),
                ));
            }
        }
        best
    }

    pub(super) fn thread(&self, w: &Screw, l: &Line) -> Finding {
        let f = &l.frame;
        let side = f.way.cross(f.u);
        let near = w.within + SPECK;
        let there = format!("at r {} around {}", brief(w.radius), f.show(f.at));
        for r in &l.ranges {
            let (low, high) = (r.low(), r.high());
            let sides: Vec<Vec<Ridge>> = (0..LINES)
                .map(|i| {
                    let (a, b) = sin_cos(i as f64 / LINES as f64 * 2.0 * PI);
                    let at = f.at.along(f.u, w.radius * b).along(side, w.radius * a);
                    let cut = |m: &Span| Span {
                        from: m.from.max(low),
                        to: m.to.min(high),
                    };
                    let own = self.material(at, f.way);
                    own.iter()
                        .map(cut)
                        .filter(|s| s.long() > SPECK)
                        .map(Ridge::of)
                        .collect()
                })
                .collect();
            let ridges = Ridges {
                sides,
                step: w.rise / LINES as f64,
                near,
                wide: w.wide,
            };
            let middle = (low + high) / 2.0;
            // the ridge nearest to the middle that is as wide as it should be, and the nearest of all
            let (mut start, mut any): (Option<(usize, Ridge)>, Option<Ridge>) = (None, None);
            for (i, own) in ridges.sides.iter().enumerate() {
                for g in own {
                    let is_nearer =
                        |x: &Ridge| (g.middle - middle).abs() < (x.middle - middle).abs();
                    if any.as_ref().is_none_or(is_nearer) {
                        any = Some(*g);
                    }
                    if (g.wide - w.wide).abs() <= near
                        && start.as_ref().is_none_or(|(_, x)| is_nearer(x))
                    {
                        start = Some((i, *g));
                    }
                }
            }
            let Some((from, first)) = start else {
                return Finding::Wrong(any.map_or_else(
                    || format!("there is only air {there}"),
                    |g| {
                        let (wish, wide) = (brief(w.wide), brief(g.wide));
                        format!(
                            "{there} no ridge is {wish} mm wide. The one nearest to the middle is {wide} mm wide"
                        )
                    },
                ));
            };
            let turn = if w.is_left { -1.0 } else { 1.0 };
            let starts = f64::from(w.starts);
            let apart = w.rise / starts;
            let needed = w
                .turns
                .map_or((high - low - w.wide - w.rise / 3.0).max(ridges.step), |n| {
                    n * w.rise
                });
            let climb_of_start = |n: u32| {
                let base = first.middle + f64::from(n) * w.rise / starts;
                // the same ridge may be found one turn lower
                let shift = if base > middle + w.rise / 2.0 {
                    -w.rise
                } else {
                    0.0
                };
                ridges.climb(from, base + shift, turn)
            };
            let least = (0..w.starts)
                .map(climb_of_start)
                .fold(f64::INFINITY, f64::min);
            // another ridge between those asked for
            for g in &ridges.sides[from] {
                let steps = (g.middle - first.middle) / apart;
                if (g.wide - w.wide).abs() <= near
                    && (steps - steps.round()).abs() * w.rise / starts > 2.0 * near
                {
                    return Finding::Wrong(format!(
                        "{there} more ridges run side by side than {}, as ones at {} and {} along the axis",
                        w.starts,
                        brief(first.middle),
                        brief(g.middle)
                    ));
                }
            }
            // the lines may miss up to one step at each end
            if least + 2.0 * ridges.step < needed {
                let is_other = ridges.climb(from, first.middle, -turn) > least + 4.0 * ridges.step;
                let hint = if is_other {
                    ". It climbs the other way round"
                } else {
                    ""
                };
                return Finding::Wrong(format!(
                    "{there} the ridge climbs evenly over {} mm only, and {} mm are asked{hint}",
                    brief(least),
                    brief(needed)
                ));
            }
            if l.ranges.len() == 1 {
                return Finding::Right(format!("{there}, evenly over {} mm", brief(least)));
            }
        }
        Finding::Right(format!("at {}", f.show(f.at)))
    }

    /// Evenly spaced teeth on a circle, at three heights between two
    pub(super) fn teeth(&self, t: &Teeth, l: &Line) -> Finding {
        let f = &l.frame;
        let near = t.within + SPECK;
        let pitch = 2.0 * PI / f64::from(t.count);
        let there = format!("at r {} around {}", brief(t.radius), f.show(f.at));
        let counterclockwise = super::asked::Frame {
            v: f.way.cross(f.u),
            ..*f
        };
        for r in &l.ranges {
            // how far each tooth is from its even place, and how wide the teeth are
            let (mut base, mut phases) = (None, Span::NOTHING);
            let mut widths = Span {
                from: f64::INFINITY,
                to: 0.0,
            };
            for share in [0.05, 0.5, 0.95] {
                let up = r.low() + (r.high() - r.low()) * share;
                let mut sides: Vec<Side> = self
                    .loops(&counterclockwise, up)
                    .iter()
                    .flat_map(|o| sides_of(&o.points, t.radius))
                    .collect();
                sides.sort_by(|a, b| upward(a.at, b.at));
                if sides.len() != 2 * t.count as usize {
                    return Finding::Wrong(format!(
                        "{there} are {} teeth at {} along the axis, not {}",
                        sides.len() / 2,
                        brief(up),
                        t.count
                    ));
                }
                for (k, s) in sides.iter().enumerate().filter(|(_, s)| s.is_start) {
                    let from = s.at;
                    let to = sides
                        .get(k + 1)
                        .map_or(sides[0].at + 2.0 * PI, |next| next.at);
                    widths = widths.with((to - from) * t.radius);
                    // slanted teeth lie farther on with each mm up
                    let turned = tan(t.lean * PI / 180.0) * (up - r.low()) / t.radius;
                    let phase = (from + to) / 2.0 - turned;
                    let base = *base.get_or_insert(phase);
                    phases = phases
                        .with((phase - base - pitch * ((phase - base) / pitch).round()) * t.radius);
                }
            }
            if phases.long() / 2.0 > near {
                return Finding::Wrong(format!(
                    "{there} the {} teeth are up to {} mm away from even places with a lean of {} degrees",
                    t.count,
                    brief(phases.long() / 2.0),
                    brief(t.lean)
                ));
            }
            let (from, to) = (brief(widths.from), brief(widths.to));
            if let Some(w) = t
                .wide
                .filter(|w| (widths.from - w).abs() > near || (widths.to - w).abs() > near)
            {
                let w = brief(w);
                return Finding::Wrong(format!(
                    "{there} the teeth are {from} to {to} mm wide, not {w}"
                ));
            }
            if l.ranges.len() == 1 {
                return Finding::Right(format!("{there}, {from} to {to} mm wide"));
            }
        }
        Finding::Right(there)
    }

    /// What hangs more than some degrees from upright, and what lies on the bed, with a way up for each solid
    pub(super) fn hanging(&self, ups: &[Point], degrees: f64) -> Hanging {
        let each = || {
            self.solids
                .iter()
                .zip(ups)
                .flat_map(|(s, &up)| s.mesh.triangles().iter().map(move |t| (t, up)))
        };
        let floor = each()
            .flat_map(|(t, up)| t.at.map(|p| p.dot(up)))
            .fold(f64::INFINITY, f64::min);
        let steep = -sin(degrees * PI / 180.0);
        let mut out = Hanging {
            hangs: 0.0,
            lies: 0.0,
            largest: None,
        };
        let mut most = 0.0;
        for (t, up) in each() {
            let n = t.cross();
            let (size, down) = (n.len(), n.dot(up));
            if size == 0.0 || down >= 0.0 {
                continue;
            }
            // the first layer needs nothing below it
            let top =
                t.at.iter()
                    .map(|p| p.dot(up))
                    .fold(f64::NEG_INFINITY, f64::max);
            if top < floor + 0.05 {
                out.lies -= down / 2.0;
                continue;
            }
            if down / size >= steep {
                continue;
            }
            out.hangs += size / 2.0;
            if size > most {
                most = size;
                out.largest = Some((t.at[0] + t.at[1] + t.at[2]) * (1.0 / 3.0));
            }
        }
        out
    }
}

/// How a part hangs and lies as it prints, in mm2
pub(super) struct Hanging {
    pub hangs: f64,
    pub lies: f64,
    /// The middle of the largest piece that hangs
    pub largest: Option<Point>,
}

/// Lines around the axis that look for the ridge of a thread
const LINES: usize = 72;

/// A place on a line where it goes through a ridge
#[derive(Clone, Copy)]
struct Ridge {
    middle: f64,
    wide: f64,
}

impl Ridge {
    fn of(s: Span) -> Self {
        Self {
            middle: (s.from + s.to) / 2.0,
            wide: s.long(),
        }
    }
}

/// The ridges on all lines around the axis, and which of them are looked for
struct Ridges {
    sides: Vec<Vec<Ridge>>,
    /// How far a ridge climbs from one line to the next
    step: f64,
    near: f64,
    wide: f64,
}

impl Ridges {
    /// How far a ridge climbs evenly from a place on line `from`, both ways together
    fn climb(&self, from: usize, base: f64, turn: f64) -> f64 {
        let mut climb = 0.0;
        for way in [1.0, -1.0] {
            let mut at = from;
            for k in 1..100_000 {
                let due = base + way * f64::from(k) * self.step;
                at = if way * turn > 0.0 {
                    (at + 1) % LINES
                } else {
                    (at + LINES - 1) % LINES
                };
                let fits = |g: &Ridge| {
                    (g.wide - self.wide).abs() <= self.near && (g.middle - due).abs() <= self.near
                };
                if !self.sides[at].iter().any(fits) {
                    break;
                }
                climb += self.step;
            }
        }
        climb
    }
}

/// Where a circle goes into or out of the material of a cut
struct Side {
    /// The angle in radians
    at: f64,
    is_start: bool,
}

/// All places where a circle around the origin crosses a closed line
fn sides_of(points: &[super::cut::Spot], radius: f64) -> Vec<Side> {
    let mut out = Vec::new();
    for (k, p) in points.iter().enumerate() {
        let q = points[(k + 1) % points.len()];
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let (a, b) = (dx * dx + dy * dy, p[0] * dx + p[1] * dy);
        let c = p[0] * p[0] + p[1] * p[1] - radius * radius;
        let root = b * b - a * c;
        if a == 0.0 || root <= 0.0 {
            continue;
        }
        for t in [(-b - root.sqrt()) / a, (-b + root.sqrt()) / a] {
            if (0.0..1.0).contains(&t) {
                let (x, y) = (p[0] + dx * t, p[1] + dy * t);
                // material lies to the left of an outline, and the circle runs counterclockwise
                out.push(Side {
                    at: atan2(y, x),
                    is_start: dx * x + dy * y > 0.0,
                });
            }
        }
    }
    out
}
