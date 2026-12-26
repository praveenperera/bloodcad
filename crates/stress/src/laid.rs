//! Families of parts that are laid on the bed in every way, judged from their triangles alone

use feruscad_kernel::trig::{asin, atan2, sin_cos_degrees};
use feruscad_kernel::{
    Affine, BetterDirection, BoxPosition, Direction, DirectionGain, DirectionRules, InspectError,
    PrintDirection, PrintDirections, PrintRoom, RoundOptions, ShapeError, Solid, Tolerance, V2, V3,
    block, cylinder, v2, v3,
};

use crate::dice::Dice;

/// Lines along each side of a part, on which the room below overhangs is measured
const LINES: i32 = 250;
/// The same for a second look, as few lines can miss much of a narrow overhang
const MORE_LINES: i32 = 2000;

/// How far numbers may be apart that both sides compute exactly, in mm or mm²
const CLOSE: f64 = 1e-6;

/// Corners up to this height lie on the bed, in mm
const ON_BED: f64 = 1e-4;

/// A family of parts to lay down
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaidPart {
    /// Blocks on a coarse grid, where many ways are as good as others
    Grid,
    /// Blocks and pins at any angle, some of them cut out
    Loose,
    /// A top on feet of any size, which often prints better the other way up
    Feet,
}

/// What a look at one part found
#[derive(Clone, Debug, Default)]
pub struct LaidVerdict {
    /// What is wrong
    pub faults: Vec<String>,
    /// The ways that were measured
    pub ways: usize,
    /// The part was not made
    pub is_refused: bool,
    /// The first reason to turn it
    pub gain: Option<DirectionGain>,
}

impl LaidPart {
    /// All families
    pub const ALL: [Self; 3] = [Self::Grid, Self::Loose, Self::Feet];

    /// The name on the command line
    pub fn name(self) -> &'static str {
        match self {
            Self::Grid => "grid",
            Self::Loose => "loose",
            Self::Feet => "feet",
        }
    }

    /// The part of a seed, lying in any way
    pub fn part(self, seed: u64) -> Result<Solid, ShapeError> {
        let d = &mut Dice::new(seed);
        match self {
            Self::Grid => grid(d),
            Self::Loose => loose(d),
            Self::Feet => feet(d),
        }
    }

    /// What the choice for a seed goes by. Some printers are too small for the part
    pub fn rules(self, seed: u64) -> Result<DirectionRules, InspectError> {
        self.rules_and_room(seed).map(|(rules, _)| rules)
    }

    /// The rules of a seed, with the width, depth and height that they leave for the part
    fn rules_and_room(self, seed: u64) -> Result<(DirectionRules, [f64; 3]), InspectError> {
        let d = &mut Dice::new(seed ^ 0x5eed);
        let mut size = || d.between(25.0, 90.0);
        let [width, depth, height] = [size(), size(), size()];
        let margin = d.between(0.0, 3.0);
        let mut loads = Vec::new();
        for _ in 0..d.pick(3) {
            loads.push(Direction::new(d.shift(1.0) + v3(0.0, 0.0, 1.5))?);
        }
        let rules = DirectionRules {
            room: PrintRoom::new(width, depth, height)?,
            margin,
            least_contact: d.between(0.0, 60.0),
            loads,
            ..DirectionRules::default()
        };
        let around = 2.0 * margin;
        Ok((rules, [width - around, depth - around, height]))
    }
}

fn grid(d: &mut Dice) -> Result<Solid, ShapeError> {
    let mut s = block(v3(16.0, 16.0, 8.0), BoxPosition::Corner(v3(0.0, 0.0, 0.0)))?;
    for _ in 0..2 + d.pick(4) {
        let mut one = |n: u64| 4.0 * (1 + d.pick(n)) as f64;
        let size = v3(one(5), one(5), one(5));
        // it always reaches into the first block
        let at = v3(one(3) - 4.0, one(3) - 4.0, one(1) - 4.0);
        s = s.union(&block(size, BoxPosition::Corner(at))?)?;
    }
    let quarters = 90.0 * d.pick(4) as f64;
    let turn = if d.one_in(2) {
        Affine::turn_x(quarters)
    } else {
        Affine::turn_y(quarters)
    };
    s.moved(turn)
}

fn pin(radius: f64, long: f64) -> Result<Solid, ShapeError> {
    let options = RoundOptions {
        centered: true,
        tolerance: Tolerance::new(0.1, 20.0)?,
        ..RoundOptions::default()
    };
    cylinder(radius, long, options)
}

fn loose(d: &mut Dice) -> Result<Solid, ShapeError> {
    let size = v3(
        d.between(10.0, 30.0),
        d.between(10.0, 30.0),
        d.between(5.0, 30.0),
    );
    let mut s = block(size, BoxPosition::Center(v3(0.0, 0.0, 0.0)))?;
    for _ in 0..2 + d.pick(2) {
        let tool = if d.one_in(2) {
            pin(d.between(2.0, 6.0), 30.0)?
        } else {
            let size = v3(d.between(3.0, 9.0), 7.0, 25.0);
            block(size, BoxPosition::Center(v3(0.0, 0.0, 0.0)))?
        };
        let tool = tool.moved(d.place(9.0))?;
        s = if d.one_in(3) {
            s.cut(&tool)?
        } else {
            s.union(&tool)?
        };
    }
    s.moved(d.turn())
}

fn feet(d: &mut Dice) -> Result<Solid, ShapeError> {
    let (wide, deep) = (d.between(20.0, 50.0), d.between(20.0, 40.0));
    let high = d.between(5.0, 30.0);
    let top = v3(wide, deep, d.between(2.0, 6.0));
    let mut s = block(top, BoxPosition::Corner(v3(0.0, 0.0, high)))?;
    for _ in 0..1 + d.pick(4) {
        let radius = d.between(1.0, 5.0);
        let at = v3(
            d.between(radius, wide - radius),
            d.between(radius, deep - radius),
            (high + 1.0) / 2.0,
        );
        let foot = pin(radius, high + 1.0)?;
        s = s.union(&foot.moved(Affine::shift(at))?)?;
    }
    if d.one_in(3) {
        s.moved(d.turn())
    } else {
        Ok(s)
    }
}

/// A part as one way lays it down, from its triangles alone
struct Lying {
    faces: Vec<[V3; 3]>,
    low: V3,
    high: V3,
}

/// Twice the area of a triangle along its normal
fn turn_of([a, b, c]: [V3; 3]) -> V3 {
    (b - a).cross(c - a)
}

fn flat(p: V3) -> V2 {
    v2(p.x, p.y)
}

/// The sine from level of the faces that the rules count as hanging, which are 45 degrees and the
/// room that the kernel leaves for rounding
fn hanging_sine() -> f64 {
    sin_cos_degrees(45.0 - 0.008).1
}

impl Lying {
    fn new(s: &Solid, lay: Affine) -> Self {
        let faces: Vec<[V3; 3]> = s
            .triangles()
            .map(|t| s.triangle(t).map(|p| lay.point(p)))
            .collect();
        let far = |pick: fn(f64, f64) -> f64, start: f64| {
            let all = faces.iter().flatten();
            all.fold(v3(start, start, start), |m, p| {
                v3(pick(m.x, p.x), pick(m.y, p.y), pick(m.z, p.z))
            })
        };
        let low = far(f64::min, f64::INFINITY);
        let high = far(f64::max, f64::NEG_INFINITY);
        Self { faces, low, high }
    }

    fn rests(face: &[V3; 3]) -> bool {
        face.iter().all(|p| p.z.abs() <= ON_BED)
    }

    fn hangs(face: &[V3; 3]) -> bool {
        let turn = turn_of(*face);
        !Self::rests(face) && turn.z < -hanging_sine() * turn.len()
    }

    fn area(&self, of: fn(&[V3; 3]) -> bool) -> f64 {
        let all = self.faces.iter().filter(|face| of(face));
        all.map(|&face| turn_of(face).len() / 2.0).sum()
    }

    /// The room below overhangs, from single upright lines through all triangles
    fn support(&self, lines: i32) -> f64 {
        let size = self.high - self.low;
        let faces: Vec<([V3; 3], bool)> = self.faces.iter().map(|f| (*f, Self::hangs(f))).collect();
        let share = |i: i32, off: f64| (f64::from(i) + off) / f64::from(lines);
        let mut sum = 0.0;
        for i in 0..lines {
            let x = self.low.x + size.x * share(i, 0.4142);
            let near: Vec<([V3; 3], bool)> = faces
                .iter()
                .filter(|(f, _)| f.iter().any(|p| p.x <= x) && f.iter().any(|p| p.x >= x))
                .copied()
                .collect();
            for k in 0..lines {
                let at = v2(x, self.low.y + size.y * share(k, 0.5757));
                let mut hits: Vec<(f64, bool)> = Vec::new();
                for &([p, q, r], hangs) in &near {
                    let (pq, pr, there) = (flat(q) - flat(p), flat(r) - flat(p), at - flat(p));
                    let whole = pq.cross(pr);
                    if whole.abs() < 1e-12 {
                        continue;
                    }
                    let (b, c) = (there.cross(pr) / whole, pq.cross(there) / whole);
                    if b >= 0.0 && c >= 0.0 && b + c <= 1.0 {
                        hits.push((p.z + b * (q.z - p.z) + c * (r.z - p.z), hangs));
                    }
                }
                hits.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut below = 0.0;
                for (z, hangs) in hits {
                    if hangs {
                        sum += z - below;
                    }
                    below = z;
                }
            }
        }
        sum * size.x * size.y / f64::from(lines * lines)
    }

    /// The angle that a body of one piece can lean by, from its center of gravity
    fn lean(&self, center: V3) -> Option<f64> {
        let on_bed: Vec<V2> = self
            .faces
            .iter()
            .flatten()
            .filter(|p| p.z.abs() <= ON_BED)
            .map(|&p| flat(p) - flat(center))
            .collect();
        // the distance to a convex outline is the least room left over all ways to look at it
        let room = |k: i32| {
            let (sin, cos) = sin_cos_degrees(f64::from(k) / 5.0);
            let far = on_bed.iter().map(|p| p.dot(v2(cos, sin)));
            far.fold(f64::NEG_INFINITY, f64::max)
        };
        let margin = (0..1800).map(room).fold(f64::INFINITY, f64::min);
        (!on_bed.is_empty()).then(|| atan2(margin, center.z).to_degrees())
    }
}

/// The least size along x and y over all turns on the bed that the kernel tries, for a room of so
/// many mm each way. Above zero nothing fits
fn too_wide(faces: &[[V3; 3]], width: f64, depth: f64) -> f64 {
    let points: Vec<V2> = faces.iter().flatten().map(|&p| flat(p)).collect();
    let over = |k: i32| {
        let (sin, cos) = sin_cos_degrees(f64::from(k) / 4.0);
        let size = |way: V2| {
            let along = || points.iter().map(|p| p.dot(way));
            along().fold(f64::NEG_INFINITY, f64::max) - along().fold(f64::INFINITY, f64::min)
        };
        (size(v2(cos, sin)) - width).max(size(v2(-sin, cos)) - depth)
    };
    (0..720).map(over).fold(f64::INFINITY, f64::min)
}

/// Whether two numbers are at most so far apart. One that is no number is never near
fn is_near(a: f64, b: f64, room: f64) -> bool {
    (a - b).abs() <= room
}

/// What a part and the choice for it have to hold
struct Look<'a> {
    s: &'a Solid,
    /// The center of gravity, for a part of one body
    center: Option<V3>,
    rules: &'a DirectionRules,
    room: [f64; 3],
}

impl Look<'_> {
    /// Compares every number of a way with the part itself
    fn faults_of(&self, way: &PrintDirection) -> Vec<String> {
        let there = Lying::new(self.s, way.lay);
        let mut faults = Vec::new();
        let mut same = |what: &str, own: f64, direct: f64, room: f64| {
            if !is_near(own, direct, room) {
                faults.push(format!("{what} {own} and not {direct}"));
            }
        };
        let (low, high) = (there.low, there.high);
        let up = way.lay.vector(way.up.vector());
        same("up", up.z, 1.0, 1e-9);
        same("bed", low.z, 0.0, 1e-9);
        same(
            "middle",
            (low.x + high.x).abs().max((low.y + high.y).abs()),
            0.0,
            1e-9,
        );
        same("height", way.height, high.z, 1e-9);
        same("contact", way.contact, there.area(Lying::rests), CLOSE);
        same("overhang", way.overhang, there.area(Lying::hangs), CLOSE);
        let places: f64 = way.places.iter().map(|p| p.area).sum();
        same("places", places, way.overhang, CLOSE);
        let loads = self.rules.loads.iter();
        let angles = loads.map(|l| asin(l.vector().dot(way.up.vector()).abs().min(1.0)));
        let worst = angles.map(f64::to_degrees).reduce(f64::max);
        same(
            "load",
            way.load_angle.unwrap_or(-1.0),
            worst.unwrap_or(-1.0),
            1e-6,
        );
        if let Some(lean) = self.center.and_then(|c| there.lean(way.lay.point(c))) {
            // a few ways to look miss the tightest one by a little
            same("lean", way.lean, lean, 1.0);
        }
        let [width, depth, tall] = self.room;
        let over = (high.x - low.x - width)
            .max(high.y - low.y - depth)
            .max(high.z - tall);
        if way.fits() && over > 1.1 * ON_BED {
            faults.push(format!("it fits, and is {over} mm too large"));
        }
        let beyond = (high.z - tall).max(too_wide(&there.faces, width, depth));
        if !way.fits() && beyond < -1e-6 {
            faults.push(format!("it does not fit, with {} mm to spare", -beyond));
        }
        faults
    }

    fn passes(&self, way: &PrintDirection) -> bool {
        way.fits()
            && way.margin > 0.0
            && way.lean >= self.rules.least_lean
            && way.contact >= self.rules.least_contact
    }

    /// Whether the reason to turn the part, or the lack of one, is right
    fn faults_of_choice(&self, all: &PrintDirections) -> Vec<String> {
        let mut faults = Vec::new();
        let (best, now) = (all.best(), all.present());
        let gain = all.clear_gain();
        if gain.is_some() && !self.passes(best) {
            faults.push("the better way is not good".into());
        }
        let is_good = self.passes(now) && now.bed_turn().is_none();
        if gain.is_none() && !is_good && all.all().iter().any(|way| self.passes(way)) {
            faults.push("nothing better than a bad way".into());
        }
        if gain == Some(DirectionGain::LessSupport)
            && (!is_good || 2.0 * best.support > now.support)
        {
            faults.push("not much less support".into());
        }
        let least = all.all().iter().filter(|way| self.passes(way));
        let least = least.map(|way| way.support).fold(f64::INFINITY, f64::min);
        if self.passes(best) && best.support > least + 0.0101 * self.s.volume() {
            faults.push(format!("{} of support in place of {least}", best.support));
        }
        faults
    }

    /// The short way may only differ where a little more or less support decides
    fn faults_of_short(
        &self,
        all: &PrintDirections,
        short: Option<&BetterDirection>,
    ) -> Vec<String> {
        let gain = all.clear_gain();
        let (best, now) = (all.best(), all.present());
        let volume = self.s.volume();
        let room = 0.03 * now.support + 0.01 * volume;
        let is_close = |a: f64, b: f64| (a - b).abs() <= room;
        let is_open = is_close(2.0 * best.support, now.support)
            || is_close(now.support - best.support, 0.1 * volume);
        let is_same = short.map(|b| b.gain) == gain;
        if !is_same && !is_open {
            return vec![format!(
                "{:?} in short and not {gain:?}",
                short.map(|b| b.gain)
            )];
        }
        let mut faults = Vec::new();
        if let Some(short) = short.filter(|_| is_same) {
            if !self.passes(&short.best) {
                faults.push("the short way is not good".into());
            }
            if !is_close(short.best.support, best.support)
                || !is_close(short.present.support, now.support)
            {
                faults.push(format!("{} of support in short", short.best.support));
            }
        }
        faults
    }
}

/// Lays the part of a seed down in every way, and compares all that is said about it with its
/// triangles
pub fn laid_judge(family: LaidPart, seed: u64) -> LaidVerdict {
    let mut v = LaidVerdict::default();
    let Ok(s) = family.part(seed) else {
        v.is_refused = true;
        return v;
    };
    let (rules, room) = match family.rules_and_room(seed) {
        Ok(both) => both,
        Err(e) => {
            v.faults.push(format!("no rules: {e}"));
            return v;
        }
    };
    let short = s.better_print_direction(&rules, |_, area, _| Ok(Some(area)));
    let (all, short) = match (s.print_directions(&rules), short) {
        (Ok(all), Ok(short)) => (all, short),
        (Err(e), _) | (_, Err(e)) => {
            v.faults.push(format!("refused: {e}"));
            return v;
        }
    };
    let one = s.bodies().is_ok_and(|all| all.len() == 1);
    let look = Look {
        s: &s,
        center: one.then(|| s.volume_props().center),
        rules: &rules,
        room,
    };
    v.ways = all.all().len();
    v.gain = all.clear_gain();
    for way in all.all() {
        v.faults.extend(look.faults_of(way));
    }
    for way in [all.best(), all.present()] {
        let there = Lying::new(&s, way.lay);
        let is_right = |direct: f64| {
            let room = 0.03 * direct + 0.004 * s.volume();
            is_near(way.support, direct, room)
        };
        let mut direct = there.support(LINES);
        if !is_right(direct) {
            direct = there.support(MORE_LINES);
        }
        if !is_right(direct) {
            v.faults
                .push(format!("support {} and not {direct}", way.support));
        }
    }
    v.faults.extend(look.faults_of_choice(&all));
    v.faults.extend(look.faults_of_short(&all, short.as_ref()));
    v
}
