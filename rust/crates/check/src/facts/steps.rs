//! How far two solids can go on before somebody has to look again

use std::f64::consts::PI;

use super::asked::Travel;
use super::meet::Moved;
use crate::mesh::{DEEP, Triangle};
use crate::place::Place;
use crate::point::{Bounds, Point};
use crate::text::brief;
use crate::tree::{Inside, Tree};

/// The movement between two looks near a place where parts touch, or are as close as they may get, in mm. A contact that
/// lasts longer than this is seen
const STRIDE: f64 = 0.1;

/// How many pairs of faces one line compares before it looks at places twice as far apart, and says so
const MOST_WORK: u64 = 30_000_000;

/// How closely a line looks
pub(super) struct Pace {
    /// Grows when it takes too long
    pub stride: f64,
    work: u64,
    /// The longest movement between two looks near a place where parts were close
    pub passed: f64,
}

impl Pace {
    pub(super) const START: Self = Self {
        stride: STRIDE,
        work: 0,
        passed: 0.0,
    };

    /// Counts how many pairs of faces were compared
    pub(super) fn add(&mut self, work: u64) {
        self.work += work;
        // from then on, less is left for each stride
        if self.work > MOST_WORK {
            self.work = MOST_WORK / 4 * 3;
            self.stride *= 2.0;
        }
    }

    /// What a line has to say about its own answer
    pub(super) fn note(&self) -> String {
        if self.passed <= STRIDE * 1.001 {
            return String::new();
        }
        format!(
            ". This takes long, so a contact that is shorter than {} mm of movement can be there unseen. A shorter way, or \
             `against` with the part that matters, is looked at more closely",
            brief(self.passed)
        )
    }
}

/// How far the faces of two parts that touch can sink into each other between two looks, in mm. It is half of what counts as
/// an overlap
const GRAZE: f64 = 0.005;

/// How much less than the smallest gap of a line two parts may keep, in mm. It is only for rounding
pub(super) const SHORT: f64 = 1e-6;

/// What has to be proven about two parts for a smallest gap
#[derive(Clone, Copy)]
pub(super) struct Room {
    /// How far apart two triangles have to be, however they lie
    ///
    /// It is always more than 0. Two boxes of one height that go through each other have only triangles that touch along
    /// their borders
    pub gap: f64,
    /// Parts without a smallest gap may touch, but only where the outer sides of their faces meet
    may_touch: bool,
}

impl Room {
    pub(super) fn of(least: f64) -> Self {
        Self {
            gap: if least > SHORT { least - SHORT } else { SHORT },
            may_touch: least <= 0.0,
        }
    }
}

/// How far two triangles that touch may sink into each other before somebody has to look. Smaller ones show earlier that one
/// goes through the other, but no earlier than rounding would
fn sinks(a: &Triangle, b: &Triangle) -> f64 {
    GRAZE.min(a.height().min(b.height()) / 4.0).max(DEEP)
}

/// The largest turn between two looks, in radians, which keeps the bound on a curved way simple
pub(super) const MOST_TURN: f64 = 0.2;

/// How a body moves at one moment, for a share of the way that grows by 1
#[derive(Clone, Copy)]
pub(super) struct Flow {
    slide: Point,
    pub spin: Point,
    at: Point,
}

impl Flow {
    pub(super) const STILL: Self = Self {
        slide: Point::ORIGIN,
        spin: Point::ORIGIN,
        at: Point::ORIGIN,
    };

    pub(super) fn of(v: &Travel, share: f64) -> Self {
        Self {
            slide: v.slide,
            spin: v.axis * (v.degrees * PI / 180.0),
            at: v.at.along(v.slide, share),
        }
    }

    fn seen(&self, back: &Place) -> Self {
        Self {
            slide: back.way(self.slide),
            spin: back.way(self.spin),
            at: back.point(self.at),
        }
    }

    /// How far a place is from the axis of a turn, times the square of its speed
    fn pull(&self, p: Point, round: f64) -> f64 {
        self.spin.len() * (self.spin.cross(p - self.at).len() + self.spin.len() * round)
    }
}

/// How one body moves as seen from another one, which stands still. The speed at a place is `slide` and the cross product
/// of `spin` with the place
#[derive(Clone, Copy)]
pub(super) struct Drift {
    slide: Point,
    spin: Point,
    /// These two tell how much the way of a place bends
    own: Flow,
    other: Flow,
}

/// When a gap is used up that opens at a speed, which may fall by `bend`
fn used_up(gap: f64, speed: f64, bend: f64) -> f64 {
    if gap < 0.0 {
        return 0.0;
    }
    if bend <= 1e-12 {
        return if speed >= 0.0 {
            f64::INFINITY
        } else {
            -gap / speed
        };
    }
    let root = (speed * speed + 2.0 * bend * gap).sqrt();
    if speed >= 0.0 {
        (speed + root) / bend
    } else {
        2.0 * gap / (root - speed)
    }
}

/// The time in which something moves by `way` that may become faster by `bend`
fn time_of(way: f64, speed: f64, bend: f64) -> f64 {
    let least = speed + (speed * speed + 2.0 * bend * way).sqrt();
    if least > 0.0 {
        2.0 * way / least
    } else {
        f64::INFINITY
    }
}

/// What a box does: its middle, half of its size, the speed of its middle, and the bend
#[derive(Clone, Copy)]
struct Swept {
    middle: Point,
    half: Point,
    way: Point,
    bend: f64,
}

/// How long two triangles stay clear for sure. When that is shorter than was asked, `speed` is how fast they move against
/// each other where they are close, and `bend` how much that changes
#[derive(Clone, Copy)]
struct Kept {
    sure: f64,
    speed: f64,
    bend: f64,
}

/// A face that moves, with its normal and the speed of its corners
struct Runner {
    face: Triangle,
    /// Nothing for a face without area
    normal: Option<Point>,
    ways: [Point; 3],
    swept: Swept,
}

impl Runner {
    /// The time in which it stays beyond a plane with this normal, which `level` is the place of
    fn beyond(&self, n: Point, level: f64) -> f64 {
        (0..3)
            .map(|k| {
                used_up(
                    n.dot(self.face.at[k]) - level,
                    n.dot(self.ways[k]),
                    self.swept.bend,
                )
            })
            .fold(f64::INFINITY, f64::min)
    }
}

impl Triangle {
    /// How far it reaches along a direction
    fn top(&self, n: Point) -> f64 {
        n.dot(self.at[0])
            .max(n.dot(self.at[1]))
            .max(n.dot(self.at[2]))
    }
}

impl Drift {
    /// `back` leads from the world to where the other body stands still
    pub(super) fn new(a: Flow, b: Flow, back: &Place) -> Self {
        let (p, q) = (a.seen(back), b.seen(back));
        Self {
            slide: p.slide - q.slide - p.spin.cross(p.at) + q.spin.cross(q.at),
            spin: p.spin - q.spin,
            own: p,
            other: q,
        }
    }

    fn at(&self, p: Point) -> Point {
        self.slide + self.spin.cross(p)
    }

    /// The most that the speed changes in the ball around a place, for a share that grows by 1. `fast` is the speed there.
    /// It holds as long as no body turns by more than `MOST_TURN`
    fn bend(&self, p: Point, round: f64, fast: f64) -> f64 {
        let turning = self.other.spin.len();
        // seen from a body that turns, a straight way bends too
        (self.own.pull(p, round) + 2.0 * turning * fast + self.other.pull(p, round))
            / (1.0 - 2.0 * MOST_TURN)
    }

    fn sweep(&self, b: Bounds) -> Swept {
        let (middle, half) = ((b.low + b.high) * 0.5, (b.high - b.low) * 0.5);
        let way = self.at(middle);
        let round = half.len();
        Swept {
            middle,
            half,
            way,
            bend: self.bend(middle, round, way.len() + self.spin.len() * round),
        }
    }

    /// The time in which a box stays `gap` away from another one along one of the axes
    fn clear_of(&self, s: &Swept, b: Bounds, gap: f64) -> f64 {
        let mut most: f64 = 0.0;
        for k in 0..3 {
            let (at, half, way) = (s.middle.part(k), s.half.part(k), s.way.part(k));
            let (l, m) = ((k + 1) % 3, (k + 2) % 3);
            // other places of the box are slower or faster by this
            let more =
                self.spin.part(l).abs() * s.half.part(m) + self.spin.part(m).abs() * s.half.part(l);
            let (below, above) = (
                b.low.part(k) - at - half - gap,
                at - half - b.high.part(k) - gap,
            );
            if below >= 0.0 {
                most = most.max(used_up(below, -way - more, s.bend));
            }
            if above >= 0.0 {
                most = most.max(used_up(above, way - more, s.bend));
            }
        }
        most
    }

    fn runner(&self, t: Triangle) -> Runner {
        Runner {
            face: t,
            normal: t.unit_normal(),
            ways: t.at.map(|p| self.at(p)),
            swept: self.sweep(t.bounds),
        }
    }

    /// How long two triangles of parts that touch lie at most a tiny way in each other
    ///
    /// One of them has to stay on the outer side of the other, as both have their material behind them. The side on which it
    /// lies now would not do: a face that has gone through another one lies clear of it on the inner side
    fn touches(r: &Runner, b: &Triangle) -> f64 {
        let deep = sinks(&r.face, b);
        [b.unit_normal(), r.normal.map(|n| -n)]
            .into_iter()
            .flatten()
            .map(|out| r.beyond(out, b.top(out) - deep))
            .fold(0.0, f64::max)
    }

    /// How long a triangle keeps the room to `b`. Looks no further than `until`, and for the speed no further than
    /// `stride` around the place where both can meet
    fn keeps(&self, r: &Runner, b: &Triangle, room: Room, stride: f64, until: f64) -> Kept {
        let (a, gap) = (&r.face, room.gap);
        let enough = |sure: f64| Kept {
            sure,
            speed: 0.0,
            bend: 0.0,
        };
        let mut best = self.clear_of(&r.swept, b.bounds, gap);
        if best >= until {
            return enough(best);
        }
        for n in [b.unit_normal(), r.normal].into_iter().flatten() {
            // the side on which it lies
            let m = if n.dot(a.at[0]) > n.dot(b.at[0]) {
                n
            } else {
                -n
            };
            best = best.max(r.beyond(m, b.top(m) + gap));
            if best >= until {
                return enough(best);
            }
        }
        if let Some(c) = a.closest(b, f64::INFINITY).filter(|c| c.far > 1e-9) {
            let m = (c.own - c.other) * (1.0 / c.far);
            best = best.max(r.beyond(m, b.top(m) + gap));
        }
        if room.may_touch && best < until {
            best = best.max(Self::touches(r, b));
        }
        if best >= until {
            return enough(best);
        }
        // the speed where both can meet, which for a large face may be far less than at its ends. That is on the one that
        // stands still
        let wide = a.bounds.grown(stride + gap);
        let both = Bounds {
            low: wide.low.highest(b.bounds.low),
            high: wide.high.lowest(b.bounds.high),
        };
        let is_empty = (0..3).any(|k| both.low.part(k) > both.high.part(k));
        let near = self.sweep(if is_empty { a.bounds } else { both });
        Kept {
            sure: best,
            speed: near.way.len() + self.spin.len() * near.half.len(),
            bend: near.bend,
        }
    }
}

/// How long something stays clear
#[derive(Clone, Copy)]
pub(super) struct Steady {
    pub time: f64,
    /// A look has to follow when this is more than 0. The parts are then so close that nothing proves the time, and it is
    /// how far they move against each other in it
    pub passed: f64,
}

/// How closely [`Moved::steady`] looks, and until when
#[derive(Clone, Copy)]
pub(super) struct Reach {
    /// The gap to keep
    pub least: f64,
    pub stride: f64,
    pub until: f64,
}

impl Moved<'_> {
    /// Whether the planes of all faces in a last cell alone keep a box away for this time
    fn stays(&mut self, i: usize, b: Bounds, d: &Drift, gap: f64, time: f64) -> bool {
        let (middle, half) = ((b.low + b.high) * 0.5, (b.high - b.low) * 0.5);
        self.leaf(i).iter().all(|&k| {
            let r = d.runner(self.triangle(k as usize));
            let Some(n) = r.normal else { return false };
            let n = if n.dot(middle - r.face.at[0]) > 0.0 {
                -n
            } else {
                n
            };
            let level =
                n.dot(middle) + n.x.abs() * half.x + n.y.abs() * half.y + n.z.abs() * half.z + gap;
            // nothing is sure when a time is no number
            r.beyond(n, level) >= time
        })
    }

    /// How long everything stays `least` away from `b`, in shares of the way. Where the two are as close as that already, it
    /// is the time in which they move by `stride` there
    pub(super) fn steady(
        &mut self,
        b: &Tree,
        rings: Option<&(Rings, Rings)>,
        d: &Drift,
        reach: Reach,
    ) -> Steady {
        self.prepare();
        let Reach {
            least,
            stride,
            until,
        } = reach;
        let room = Room::of(least);
        let gap = room.gap;
        // what is sure for all faces, and the most that any of those that are close moves
        let (mut best, mut sure, mut fast, mut bend) = (until, until, 0.0_f64, 0.0_f64);
        let mut stack = vec![(d.clear_of(&d.sweep(self.bounds(0)), b.bounds(), gap), 0, 0)];
        while let Some((t, i, j)) = stack.pop() {
            if t >= best || rings.is_some_and(|(o, p)| o.cells[i].apart(&p.cells[j]) >= gap) {
                continue;
            }
            let (own, other) = (self.bounds(i), b.cells[j].bounds);
            let (p, q) = match (self.tree.inside(i), b.inside(j)) {
                (Inside::Leaf, Inside::Leaf) => {
                    for &k in self.leaf(i) {
                        let s = d.runner(self.triangle(k as usize));
                        if d.clear_of(&s.swept, other, gap) >= best {
                            continue;
                        }
                        for &l in &b.order[b.cells[j].range()] {
                            let is_apart = |(o, p): &(Rings, Rings)| {
                                o.triangles[k as usize].apart(&p.triangles[l as usize]) >= gap
                            };
                            if rings.is_some_and(is_apart) {
                                continue;
                            }
                            self.work += 1;
                            let next = d.keeps(&s, &b.triangles[l as usize], room, stride, best);
                            if next.sure >= best {
                                continue;
                            }
                            best = best.min(next.sure.max(time_of(stride, next.speed, next.bend)));
                            sure = sure.min(next.sure);
                            fast = fast.max(next.speed);
                            bend = bend.max(next.bend);
                        }
                    }
                    continue;
                }
                (Inside::Leaf, Inside::Halves(l, r)) => {
                    // a box around a turned face is much larger than the face
                    if self.stays(i, other, d, gap, best) {
                        continue;
                    }
                    ((i, l), (i, r))
                }
                (Inside::Halves(_, _), Inside::Halves(l, r)) if own.spread() < other.spread() => {
                    ((i, l), (i, r))
                }
                (Inside::Halves(l, r), _) => ((l, j), (r, j)),
            };
            let time = |s: &mut Self, (i, j): (usize, usize)| {
                (
                    d.clear_of(&d.sweep(s.bounds(i)), b.cells[j].bounds, gap),
                    i,
                    j,
                )
            };
            let (p, q) = (time(self, p), time(self, q));
            // the sooner one comes from the stack first
            stack.extend(if p.0 < q.0 { [q, p] } else { [p, q] });
        }
        let passed = if sure < best {
            stride.min(fast * best + bend * best * best / 2.0)
        } else {
            0.0
        };
        Steady { time: best, passed }
    }
}

/// How far from an axis something lies, and where along it
#[derive(Clone, Copy)]
struct Ringed {
    near: f64,
    far: f64,
    from: f64,
    to: f64,
}

impl Ringed {
    const NOTHING: Self = Self {
        near: f64::INFINITY,
        far: 0.0,
        from: f64::INFINITY,
        to: f64::NEG_INFINITY,
    };

    fn with(self, b: &Self) -> Self {
        Self {
            near: self.near.min(b.near),
            far: self.far.max(b.far),
            from: self.from.min(b.from),
            to: self.to.max(b.to),
        }
    }

    /// How far two of them are apart however one of them turns around the axis. Less than 0 is how far they reach into each
    /// other
    fn apart(&self, b: &Self) -> f64 {
        let r = (self.near - b.far).max(b.near - self.far);
        let z = (self.from - b.to).max(b.from - self.to);
        if r > 0.0 && z > 0.0 {
            (r * r + z * z).sqrt()
        } else {
            r.max(z)
        }
    }

    /// `corners` are places beside the axis and along it
    fn of(corners: [Point; 3]) -> Self {
        let mut out = Self::NOTHING;
        // the axis goes through it, or an edge is closest to the axis
        let (mut is_left, mut is_right) = (false, false);
        for (k, a) in corners.iter().enumerate() {
            out.far = out.far.max((a.x * a.x + a.y * a.y).sqrt());
            out.from = out.from.min(a.z);
            out.to = out.to.max(a.z);
            let b = corners[(k + 1) % 3];
            let (x, y) = (b.x - a.x, b.y - a.y);
            let part = (-(a.x * x + a.y * y) / (x * x + y * y).max(1e-300)).clamp(0.0, 1.0);
            let (p, q) = (a.x + x * part, a.y + y * part);
            out.near = out.near.min((p * p + q * q).sqrt());
            let turn = a.x * b.y - a.y * b.x;
            is_left |= turn >= 0.0;
            is_right |= turn <= 0.0;
        }
        if !(is_left && is_right) {
            out.near = 0.0;
        }
        out
    }
}

/// The rings of all cells and triangles of a body, for a turn of it or of another one. Both keep them on the whole way
pub(super) struct Rings {
    cells: Vec<Ringed>,
    triangles: Vec<Ringed>,
}

impl Rings {
    /// `place` is where the body is, and `v` the turn
    pub(super) fn of(t: &Tree, place: &Place, v: &Travel) -> Self {
        let (u, w) = (v.axis.across(), v.axis.cross(v.axis.across()));
        let beside = |p: Point| {
            let q = place.point(p) - v.at;
            Point::new(q.dot(u), q.dot(w), q.dot(v.axis))
        };
        let triangles: Vec<Ringed> = t
            .triangles
            .iter()
            .map(|f| Ringed::of(f.at.map(beside)))
            .collect();
        let mut cells = vec![Ringed::NOTHING; t.cells.len()];
        // both halves of a cell come after it
        for i in (0..cells.len()).rev() {
            cells[i] = match t.inside(i) {
                Inside::Halves(l, r) => cells[l].with(&cells[r]),
                Inside::Leaf => t.order[t.cells[i].range()]
                    .iter()
                    .fold(Ringed::NOTHING, |all, &k| all.with(&triangles[k as usize])),
            };
        }
        Self { cells, triangles }
    }

    /// Whether anything of two bodies can come closer than `gap`, however far one of them turns
    pub(super) fn may_meet(&self, a: &Tree, other: &Self, b: &Tree, gap: f64) -> bool {
        let mut stack = vec![(0, 0)];
        while let Some((i, j)) = stack.pop() {
            if self.cells[i].apart(&other.cells[j]) >= gap {
                continue;
            }
            match (a.inside(i), b.inside(j)) {
                (Inside::Leaf, Inside::Leaf) => {
                    let theirs = &b.order[b.cells[j].range()];
                    let is_near = |k: u32, l: u32| {
                        self.triangles[k as usize].apart(&other.triangles[l as usize]) < gap
                    };
                    if a.order[a.cells[i].range()]
                        .iter()
                        .any(|&k| theirs.iter().any(|&l| is_near(k, l)))
                    {
                        return true;
                    }
                }
                (Inside::Halves(l, r), Inside::Leaf) => stack.extend([(r, j), (l, j)]),
                (Inside::Halves(l, r), _) if a.cells[i].count() >= b.cells[j].count() => {
                    stack.extend([(r, j), (l, j)]);
                }
                (_, Inside::Halves(l, r)) => stack.extend([(i, r), (i, l)]),
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_takes_too_long_looks_at_fewer_places_and_says_so() {
        let mut pace = Pace::START;
        pace.passed = STRIDE;
        pace.add(MOST_WORK);
        assert_eq!((pace.stride, pace.note()), (STRIDE, String::new()));
        pace.add(1);
        pace.passed = 0.17;
        assert_eq!(pace.stride, 2.0 * STRIDE);
        assert!(
            pace.note()
                .contains("a contact that is shorter than 0.17 mm of movement can be there unseen")
        );
    }
}
