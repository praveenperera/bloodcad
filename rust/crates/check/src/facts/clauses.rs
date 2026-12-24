//! What follows the name of a fact, and the places and lines that it makes

use rustc_hash::FxHashSet;

use super::asked::{Axis, Frame, Heights, Limit, Line, Range, SHARE_WITHIN, Target};
use super::kinds::Kind;
use super::words::{Num, Parsed, Words};
use crate::point::{Point, axis};

/// A line cannot repeat at more places, and no movements can have more mixes of signs
pub(super) const MOST_REPEATS: usize = 10_000;

/// All places and lines of one line together
const MOST_SPOTS: usize = 1_000_000;

/// How far a tolerance goes, in mm or as a share
#[derive(Clone, Copy)]
pub(super) enum Margin {
    Length(f64),
    Share(f64),
}

/// Numbers with the place in the line where they start
pub(super) struct Placed {
    pub numbers: Vec<Num>,
    pub place: usize,
}

pub(super) struct Ends {
    pub from: Vec<Num>,
    pub to: Vec<Num>,
    pub place: usize,
}

/// The middle of a turn: two numbers beside an axis, or a place
#[derive(Clone, Copy)]
pub(super) enum Middle {
    Beside(Option<Axis>, f64, f64),
    At(Point),
}

pub(super) enum Repeat {
    Row {
        count: u32,
        step: Vec<f64>,
        place: usize,
    },
    Ring {
        count: u32,
        middle: Middle,
        degrees: f64,
        place: usize,
    },
}

/// An axis by its name, or a direction
pub(super) enum Along {
    Axis(Axis),
    Way(Placed),
}

/// What follows the name of a kind, before it is put together
#[derive(Default)]
pub(super) struct Clauses {
    pub at: Vec<Placed>,
    pub ranges: Vec<Ends>,
    pub along: Option<Along>,
    pub repeats: Vec<Repeat>,
    pub within: Option<Margin>,
    pub is_flat: bool,
    pub is_through: bool,
    pub is_ring: bool,
    pub is_left: bool,
    pub outlines: Option<u32>,
    pub holes: Option<u32>,
    pub starts: Option<u32>,
    pub grown: Option<f64>,
    pub turned: Option<f64>,
    pub lean: Option<f64>,
    pub arc: Option<f64>,
    pub rise: Option<f64>,
    pub turns: Option<f64>,
    pub angle: Option<f64>,
    pub wide: Option<Placed>,
    pub facing: Option<Placed>,
    pub area: Option<Rough>,
}

/// A limit whose tolerance may still follow
#[derive(Clone, Copy)]
pub(super) enum Rough {
    About(f64),
    Between(f64, f64),
    Least(f64),
    Most(f64),
}

impl Rough {
    pub(super) fn limit(self, within: f64) -> Limit {
        match self {
            Self::About(value) => Limit::Near { value, within },
            Self::Between(low, high) => Limit::Between { low, high },
            Self::Least(x) => Limit::Least(x),
            Self::Most(x) => Limit::Most(x),
        }
    }

    /// The same where the tolerance is a share of the number
    pub(super) fn limit_share(self, margin: Option<Margin>) -> Limit {
        let within = match (self, margin) {
            (_, Some(Margin::Length(x))) => x,
            (Self::About(value), Some(Margin::Share(s))) => value.abs() * s,
            (Self::About(value), None) => value.abs() * SHARE_WITHIN,
            _ => 0.0,
        };
        self.limit(within)
    }
}

impl Margin {
    /// The tolerance in mm of a line that may have none
    pub(super) fn length(own: Option<Self>, usual: f64, w: &Words, why: &str) -> Parsed<f64> {
        match own {
            Some(Self::Length(x)) => Ok(x),
            None => Ok(usual),
            Some(Self::Share(_)) => Err(w.bad_at(0, why)),
        }
    }
}

/// Clauses that only read words
impl Words<'_> {
    pub(super) fn rough(&mut self, what: &str) -> Parsed<Rough> {
        if self.skip("min") {
            return Ok(Rough::Least(self.plain(what)?));
        }
        if self.skip("max") {
            return Ok(Rough::Most(self.plain(what)?));
        }
        let at = self.place();
        let low = self.plain(what)?;
        if !self.skip("to") {
            return Ok(Rough::About(low));
        }
        let high = self.plain(what)?;
        if high < low {
            Err(self.bad_at(at, "the smaller number comes first"))
        } else {
            Ok(Rough::Between(low, high))
        }
    }

    pub(super) fn margin(&mut self) -> Parsed<Margin> {
        let word = self.peek();
        let Some(share) = word.strip_suffix('%') else {
            return Ok(Margin::Length(self.above_zero("the tolerance")?));
        };
        let Ok(x) = share.parse::<f64>() else {
            return Err(self.bad(format!("`{word}` is no share, such as 0.5%")));
        };
        if !(x > 0.0 && x < 100.0) {
            return Err(self.bad("a tolerance lies above 0% and below 100%"));
        }
        self.pass();
        Ok(Margin::Share(x / 100.0))
    }

    /// The end of a range: numbers, or `out` for outside of the part
    pub(super) fn end(&mut self, what: &str, outside: f64) -> Parsed<Vec<Num>> {
        if self.skip("out") {
            Ok(vec![Num {
                value: outside,
                both: false,
            }])
        } else {
            self.numbers(what)
        }
    }

    pub(super) fn placed(&mut self, what: &str) -> Parsed<Placed> {
        let place = self.place();
        Ok(Placed {
            numbers: self.numbers(what)?,
            place,
        })
    }

    /// Numbers that each stand for one side only
    pub(super) fn one_sided(&mut self, what: &str, why: &str) -> Parsed<Vec<f64>> {
        let at = self.place();
        let all = self.numbers(what)?;
        if all.iter().any(|n| n.both) {
            return Err(self.bad_at(at, why));
        }
        Ok(all.iter().map(|n| n.value).collect())
    }

    pub(super) fn middle(&mut self) -> Parsed<Middle> {
        let axis = Axis::named(self.peek());
        if axis.is_some() {
            self.pass();
        }
        let at = self.place();
        let all = self.one_sided(
            "the middle of the turn",
            "the middle of a turn is one place, without `+-`",
        )?;
        match (all.as_slice(), axis) {
            (&[u, v], _) => Ok(Middle::Beside(axis, u, v)),
            (&[x, y, z], None) => Ok(Middle::At(Point::new(x, y, z))),
            (&[_, _, _], Some(_)) => Err(self.bad_at(
                at,
                "a turn around an axis has two numbers for its middle: y and z for `x`, x and z for `y`, x and y for `z`",
            )),
            _ => Err(self.bad_at(at, "the middle of a turn has two numbers, square to the axis")),
        }
    }

    pub(super) fn repeat(&mut self, at: usize) -> Parsed<Repeat> {
        let count = self.count("how many times")?;
        if count == 0 || count as usize > MOST_REPEATS {
            return Err(self.bad_at(at, "a line repeats from 1 to 10000 times"));
        }
        if self.skip("step") {
            let place = self.place();
            let why = "a step goes one way, without `+-`. Write a second line for the other way";
            return Ok(Repeat::Row {
                count,
                step: self.one_sided("the step", why)?,
                place,
            });
        }
        let place = self.place();
        if !self.skip("around") {
            return Err(self.bad(format!(
                "after `times {count}` comes `step` with a distance or `around` with a middle, but {}",
                self.here()
            )));
        }
        let middle = self.middle()?;
        let degrees = if self.skip("step") {
            self.plain("the angle from one to the next")?
        } else {
            360.0 / f64::from(count)
        };
        Ok(Repeat::Ring {
            count,
            middle,
            degrees,
            place,
        })
    }

    /// Reads all that follows the name of a kind. Only words that the kind takes may come, each of them once
    pub(super) fn clauses(&mut self, kind: &Kind) -> Parsed<Clauses> {
        let mut c = Clauses::default();
        let takes = kind.takes();
        let mut seen = FxHashSet::default();
        while !self.is_at_end() {
            let (at, word) = (self.place(), self.peek());
            if !takes.contains(&word) {
                let rest = if takes.is_empty() {
                    "nothing more".to_owned()
                } else {
                    takes.join(", ")
                };
                return Err(self.bad(format!(
                    "`{}` does not take `{word}` here. After it may come: {rest}",
                    kind.name
                )));
            }
            if word != "times" && !seen.insert(word) {
                return Err(self.bad(format!("`{word}` stands here twice")));
            }
            self.pass();
            match word {
                "at" => loop {
                    c.at.push(self.placed("a place")?);
                    if !self.skip(",") {
                        break;
                    }
                },
                "from" => loop {
                    let place = self.place();
                    let from = self.end("the start", f64::NEG_INFINITY)?;
                    self.need("to")?;
                    c.ranges.push(Ends {
                        from,
                        to: self.end("the end", f64::INFINITY)?,
                        place,
                    });
                    if !self.skip(",") {
                        break;
                    }
                },
                "along" => {
                    c.along = Some(match Axis::named(self.peek()) {
                        Some(a) => {
                            self.pass();
                            Along::Axis(a)
                        }
                        None => Along::Way(self.placed("an axis, or the x of a direction")?),
                    });
                }
                "facing" | "up" => {
                    let name = self.peek();
                    let (letter, size) = name
                        .strip_prefix('-')
                        .map_or((name, 1.0), |letter| (letter, -1.0));
                    c.facing = Some(match Axis::named(letter) {
                        Some(a) => {
                            let place = self.place();
                            self.pass();
                            let way = a.way();
                            let numbers = [way.x, way.y, way.z].map(|x| Num {
                                value: x * size,
                                both: false,
                            });
                            Placed {
                                numbers: numbers.to_vec(),
                                place,
                            }
                        }
                        None => self.placed("an axis, or the x of a direction")?,
                    });
                }
                "wide" => c.wide = Some(self.placed("the width")?),
                "times" => c.repeats.push(self.repeat(at)?),
                "within" => c.within = Some(self.margin()?),
                "area" => c.area = Some(self.rough("the area")?),
                "flat" => c.is_flat = true,
                "through" => c.is_through = true,
                "ring" => c.is_ring = true,
                "left" => c.is_left = true,
                "outlines" => c.outlines = Some(self.count("the number of outlines")?),
                "holes" => c.holes = Some(self.count("the number of holes")?),
                "starts" => c.starts = Some(self.count("the number of starts")?),
                "grown" => c.grown = Some(self.plain("the number after `grown`")?),
                "turned" => c.turned = Some(self.plain("the number after `turned`")?),
                "lean" => c.lean = Some(self.plain("the number after `lean`")?),
                "arc" => c.arc = Some(self.above_zero("the number after `arc`")?),
                "rise" => c.rise = Some(self.above_zero("the number after `rise`")?),
                "turns" => c.turns = Some(self.above_zero("the number after `turns`")?),
                "angle" => c.angle = Some(self.above_zero("the number after `angle`")?),
                other => return Err(self.bad_at(at, format!("`{other}` has no meaning here"))),
            }
        }
        Ok(c)
    }

    /// `within` beside a number that is a limit already would do nothing
    pub(super) fn limits_only(&self, r: Rough, within: Option<Margin>) -> Parsed<()> {
        if matches!(r, Rough::About(_)) || within.is_none() {
            return Ok(());
        }
        Err(self.bad_at(
            0,
            "`min`, `max` and `A to B` are limits already, so `within` cannot follow",
        ))
    }

    /// A range from a place to the same place would hold wherever the surface is
    pub(super) fn with_length(&self, r: Range, place: usize) -> Parsed<Range> {
        if (r.to - r.from).abs() < 1e-6 {
            return Err(self.bad_at(place, "the start and the end are the same height"));
        }
        Ok(r)
    }

    /// Keeps a line from asking for more places than memory holds
    pub(super) fn has_room(&self, so_far: usize) -> Parsed<()> {
        if so_far <= MOST_SPOTS {
            Ok(())
        } else {
            Err(self.bad_at(0, format!("these are more than {MOST_SPOTS} places")))
        }
    }
}

/// Every mix of signs for the numbers that have a mirror image
pub(super) fn signs(both: [bool; 3]) -> Vec<[f64; 3]> {
    let mut out = Vec::new();
    for x in [1.0, -1.0] {
        for y in [1.0, -1.0] {
            for z in [1.0, -1.0] {
                let s = [x, y, z];
                if (0..3).all(|k| s[k] > 0.0 || both[k]) {
                    out.push(s);
                }
            }
        }
    }
    out
}

impl Placed {
    pub(super) fn three(&self, w: &Words, what: &str) -> Parsed<[Num; 3]> {
        self.numbers.as_slice().try_into().map_err(|_| {
            w.bad_at(
                self.place,
                format!(
                    "{what} has three numbers, x y z, and here are {}",
                    self.numbers.len()
                ),
            )
        })
    }
}

pub(super) fn flags(n: &[Num; 3]) -> [bool; 3] {
    n.map(|n| n.both)
}

fn either(a: [bool; 3], b: [bool; 3]) -> [bool; 3] {
    [a[0] || b[0], a[1] || b[1], a[2] || b[2]]
}

pub(super) fn mirrored(n: &[Num; 3], s: [f64; 3]) -> Point {
    Point::new(
        n[0].with_sign(s[0]),
        n[1].with_sign(s[1]),
        n[2].with_sign(s[2]),
    )
}

/// The numbers without their mirror images
pub(super) const AS_WRITTEN: [f64; 3] = [1.0; 3];

/// A repeat as moves: how far, and the turn around a line
#[derive(Clone, Copy)]
struct Again {
    shift: Point,
    at: Point,
    axis: Point,
    degrees: f64,
}

impl Again {
    pub(super) fn point(&self, p: Point) -> Point {
        p.turned(self.at, self.axis, self.degrees) + self.shift
    }

    pub(super) fn way(&self, p: Point) -> Point {
        p.turned(Point::ORIGIN, self.axis, self.degrees)
    }

    pub(super) fn frame(&self, f: Frame) -> Frame {
        Frame {
            at: self.point(f.at),
            way: self.way(f.way),
            u: self.way(f.u),
            v: self.way(f.v),
        }
    }
}

/// The way of a line: one of the axes, or slanted
#[derive(Clone, Copy)]
enum Way {
    Axis(Axis),
    Slanted(Point),
}

impl Clauses {
    pub(super) fn is_slanted(&self) -> bool {
        matches!(self.along, Some(Along::Way(_)))
    }

    /// The tolerance in mm
    pub(super) fn length(&self, w: &Words, usual: f64) -> Parsed<f64> {
        Margin::length(
            self.within,
            usual,
            w,
            "a length has its tolerance in mm, not in %",
        )
    }

    /// All moves of the repeats together, for a line that goes this way
    fn moves(&self, w: &Words, line: Way) -> Parsed<Vec<Vec<Again>>> {
        let mut all: Vec<Vec<Again>> = vec![Vec::new()];
        for r in &self.repeats {
            let steps: Vec<Again> = match r {
                Repeat::Row { count, step, place } => {
                    let by = match (step.as_slice(), line) {
                        (&[x, y, z], _) => Point::new(x, y, z),
                        (&[u, v], Way::Axis(axis)) => axis.beside(u, v),
                        _ => {
                            return Err(w.bad_at(*place, "a step has as many numbers as the place"));
                        }
                    };
                    let step = |k| Again {
                        shift: by * f64::from(k),
                        at: Point::ORIGIN,
                        axis: axis(2),
                        degrees: 0.0,
                    };
                    (0..*count).map(step).collect()
                }
                Repeat::Ring {
                    count,
                    middle,
                    degrees,
                    place,
                } => {
                    let (at, way) = match (*middle, line) {
                        (Middle::At(p), Way::Slanted(way)) => (p, way),
                        (Middle::At(_), Way::Axis(_)) => {
                            let why =
                                "the middle of a turn has two numbers here, square to the axis";
                            return Err(w.bad_at(*place, why));
                        }
                        (Middle::Beside(None, ..), Way::Slanted(_)) => {
                            let why = "around a slanted axis, the middle has three numbers. Or name an axis, as in \
                                       `around z 5 10`";
                            return Err(w.bad_at(*place, why));
                        }
                        (Middle::Beside(Some(a), u, v), _)
                        | (Middle::Beside(None, u, v), Way::Axis(a)) => (a.beside(u, v), a.way()),
                    };
                    let turn = |k| Again {
                        shift: Point::ORIGIN,
                        at,
                        axis: way,
                        degrees: degrees * f64::from(k),
                    };
                    (0..*count).map(turn).collect()
                }
            };
            if all.len() * steps.len() > MOST_REPEATS {
                return Err(w.bad_at(0, "these are more than 10000 places"));
            }
            let with = |before: &Vec<Again>, s: &Again| before.iter().chain([s]).copied().collect();
            all = all
                .iter()
                .flat_map(|before| steps.iter().map(move |s| with(before, s)))
                .collect();
        }
        Ok(all)
    }

    /// Places with three numbers, and the ways out that belong to them
    pub(super) fn spots(&self, w: &Words) -> Parsed<Vec<Target>> {
        if self.at.is_empty() {
            return Err(w.bad("here comes `at` with a place"));
        }
        let mut out = Vec::new();
        let moves = self.moves(w, Way::Axis(Axis::Z))?;
        for p in &self.at {
            let place = p.three(w, "a place")?;
            let facing = match &self.facing {
                Some(f) => {
                    let way = f.three(w, "a direction")?;
                    if way.iter().all(|n| n.value == 0.0) {
                        return Err(w.bad_at(f.place, "a direction cannot be 0 0 0"));
                    }
                    if let Some(k) = (0..3).find(|&k| way[k].both && !place[k].both) {
                        let axis = ["x", "y", "z"][k];
                        let why = format!(
                            "`+-` in a direction follows that of the place, and the place has none in {axis}"
                        );
                        return Err(w.bad_at(f.place, why));
                    }
                    Some(way)
                }
                None => None,
            };
            for s in signs(flags(&place)) {
                let at = mirrored(&place, s);
                let way = facing.map(|f| mirrored(&f, s).unit());
                w.has_room(out.len() + moves.len())?;
                out.extend(moves.iter().map(|m| Target {
                    at: m.iter().fold(at, |p, a| a.point(p)),
                    facing: way.map(|v| m.iter().fold(v, |v, a| a.way(v))),
                }));
            }
        }
        Ok(out)
    }

    pub(super) fn places(&self, w: &Words) -> Parsed<Vec<Point>> {
        Ok(self.spots(w)?.iter().map(|t| t.at).collect())
    }

    /// Lines through the places, along an axis or a direction
    pub(super) fn lines(&self, w: &Words) -> Parsed<Vec<(Frame, Heights)>> {
        if self.at.is_empty() {
            return Err(w.bad("here comes `at` with a place"));
        }
        if let Some(r) = self
            .ranges
            .iter()
            .find(|r| r.from.len() != 1 || r.to.len() != 1)
        {
            return Err(w.bad_at(
                r.place,
                "with `at`, the start and the end are one number each, along the line",
            ));
        }
        match &self.along {
            Some(Along::Way(way)) => self.slanted_lines(w, way),
            Some(Along::Axis(a)) => self.straight_lines(w, *a),
            None => self.straight_lines(w, Axis::Z),
        }
    }

    pub(super) fn slanted_lines(&self, w: &Words, way: &Placed) -> Parsed<Vec<(Frame, Heights)>> {
        let way = way.three(w, "a direction")?;
        if let Some(r) = self.ranges.iter().find(|r| r.from[0].both || r.to[0].both) {
            let why = "along a direction, the start and the end count from the place, without `+-`";
            return Err(w.bad_at(r.place, why));
        }
        let moves = self.moves(w, Way::Slanted(mirrored(&way, AS_WRITTEN).unit()))?;
        let mut out = Vec::new();
        for p in &self.at {
            let place = p.three(w, "a place on a slanted line")?;
            for s in signs(either(flags(&place), flags(&way))) {
                let long = mirrored(&way, s);
                if long.len() == 0.0 {
                    return Err(w.bad_at(p.place, "a direction cannot be 0 0 0"));
                }
                let to = long.unit();
                // the widths of a hole lie along the first direction
                let side = match &self.wide {
                    Some(x) => {
                        let x = mirrored(&x.three(w, "the direction of the width")?, s);
                        let flat = x - to * x.dot(to);
                        if flat.len() <= 1e-6 {
                            return Err(
                                w.bad_at(p.place, "`wide` has to point to the side of the axis")
                            );
                        }
                        flat.unit()
                    }
                    None => to.across(),
                };
                let ranges = self
                    .ranges
                    .iter()
                    .map(|r| {
                        w.with_length(
                            Range {
                                from: r.from[0].value,
                                to: r.to[0].value,
                            },
                            r.place,
                        )
                    })
                    .collect::<Parsed<Vec<Range>>>()?;
                let heights = if ranges.is_empty() {
                    Heights::Here
                } else {
                    Heights::Ranges(ranges)
                };
                let frame = Frame {
                    at: mirrored(&place, s),
                    way: to,
                    u: side,
                    v: to.cross(side),
                };
                push_all(w, &mut out, &moves, frame, &heights)?;
            }
        }
        Ok(out)
    }

    pub(super) fn straight_lines(&self, w: &Words, axis: Axis) -> Parsed<Vec<(Frame, Heights)>> {
        let ((i, j), own) = (axis.others(), axis.number());
        let moves = self.moves(w, Way::Axis(axis))?;
        let mut out = Vec::new();
        for p in &self.at {
            let &[u, v] = p.numbers.as_slice() else {
                let why = format!(
                    "a place on a line along {} has two numbers, {}, and here are {}. The third one goes into `from` \
                     and `to`",
                    axis.name(),
                    ["y and z", "x and z", "x and y"][own],
                    p.numbers.len()
                );
                return Err(w.bad_at(p.place, why));
            };
            let mut both = [false; 3];
            (both[i], both[j]) = (u.both, v.both);
            both[own] = self.ranges.iter().any(|r| r.from[0].both || r.to[0].both);
            for s in signs(both) {
                let mut ranges = Vec::new();
                for r in &self.ranges {
                    let (a, b) = (r.from[0], r.to[0]);
                    // the outside is on the side that the number is on
                    let side = if a.both || b.both { s[own] } else { 1.0 };
                    ranges.push(w.with_length(
                        Range {
                            from: a.on_side(side),
                            to: b.on_side(side),
                        },
                        r.place,
                    )?);
                }
                let heights = if ranges.is_empty() {
                    Heights::Anywhere
                } else {
                    Heights::Ranges(ranges)
                };
                let at = axis.beside(u.with_sign(s[i]), v.with_sign(s[j]));
                push_all(w, &mut out, &moves, Frame { at, ..axis.frame() }, &heights)?;
            }
        }
        Ok(out)
    }

    /// Lines between two places in space, from the first at 0 to the second
    pub(super) fn between(&self, w: &Words) -> Parsed<Vec<Line>> {
        if self.along.is_some() {
            let why = "a line from one place to another needs no `along`. With `along`, `at` says where it lies";
            return Err(w.bad_at(0, why));
        }
        let mut out = Vec::new();
        let moves = self.moves(w, Way::Axis(Axis::Z))?;
        for r in &self.ranges {
            let a = three_of(w, &r.from, r.place, "without `at`, the start")?;
            let b = three_of(w, &r.to, r.place, "without `at`, the end")?;
            for s in signs(either(flags(&a), flags(&b))) {
                let p = mirrored(&a, s);
                let way = mirrored(&b, s) - p;
                let long = way.len();
                if long <= 1e-6 || !long.is_finite() {
                    return Err(w.bad_at(r.place, "the start and the end are the same place"));
                }
                let u = way.unit().across();
                let frame = Frame {
                    at: p,
                    way: way.unit(),
                    u,
                    v: way.unit().cross(u),
                };
                w.has_room(out.len() + moves.len())?;
                out.extend(moves.iter().map(|m| Line {
                    frame: m.iter().fold(frame, |f, a| a.frame(f)),
                    ranges: vec![Range {
                        from: 0.0,
                        to: long,
                    }],
                }));
            }
        }
        Ok(out)
    }

    /// Lines that each need a start and an end
    pub(super) fn ranged(&self, w: &Words) -> Parsed<Vec<Line>> {
        if self.ranges.is_empty() {
            return Err(
                w.bad("here comes `from` with the start and `to` with the end along the axis")
            );
        }
        if let Some(r) = self
            .ranges
            .iter()
            .find(|r| !(r.from[0].value + r.to[0].value).is_finite())
        {
            return Err(w.bad_at(r.place, "`out` cannot stand here"));
        }
        self.stretches(w)
    }

    /// Lines that have ranges, as the caller has made sure
    pub(super) fn stretches(&self, w: &Words) -> Parsed<Vec<Line>> {
        let ranged = |(frame, heights)| match heights {
            Heights::Ranges(ranges) => Ok(Line { frame, ranges }),
            Heights::Here | Heights::Anywhere => {
                Err(w.bad("here comes `from` with the start and `to` with the end"))
            }
        };
        self.lines(w)?.into_iter().map(ranged).collect()
    }

    pub(super) fn up(&self, w: &Words) -> Parsed<Option<Point>> {
        let Some(p) = &self.facing else {
            return Ok(None);
        };
        let n = p.three(w, "a direction")?;
        let way = mirrored(&n, AS_WRITTEN);
        if n.iter().any(|n| n.both) || way.len() == 0.0 {
            return Err(w.bad_at(p.place, "up is one direction, as `z` or `-z`"));
        }
        Ok(Some(way.unit()))
    }

    pub(super) fn width(&self, w: &Words) -> Parsed<Option<f64>> {
        match &self.wide {
            None => Ok(None),
            Some(p) => match p.numbers.as_slice() {
                [n] if !n.both && n.value > 0.0 => Ok(Some(n.value)),
                _ => Err(w.bad_at(p.place, "the width is one number above 0")),
            },
        }
    }
}

pub(super) fn three_of(w: &Words, numbers: &[Num], place: usize, what: &str) -> Parsed<[Num; 3]> {
    Placed {
        numbers: numbers.to_vec(),
        place,
    }
    .three(w, what)
}

fn push_all(
    w: &Words,
    out: &mut Vec<(Frame, Heights)>,
    moves: &[Vec<Again>],
    frame: Frame,
    heights: &Heights,
) -> Parsed<()> {
    let each = if let Heights::Ranges(all) = heights {
        all.len()
    } else {
        1
    };
    w.has_room((out.len() + moves.len()) * each)?;
    out.extend(
        moves
            .iter()
            .map(|m| (m.iter().fold(frame, |f, a| a.frame(f)), heights.clone())),
    );
    Ok(())
}
