//! Reads lines of facts. Whatever comes out is complete, so that nothing has to be checked again while it is measured

use std::f64::consts::PI;
use std::fmt;

use rustc_hash::FxHashSet;

use super::asked::{
    Asked, Axis, Bore, Cut, EdgeShape, Frame, GAP_WITHIN, LENGTH_WITHIN, Line, Measure, Move,
    Movement, Outline, Pair, PartFact, Question, Range, Screw, Subject, TURN_WITHIN, Teeth, Travel,
};
use super::clauses::{
    AS_WRITTEN, Ends, MOST_REPEATS, Margin, Middle, Rough, flags, mirrored, signs, three_of,
};
use super::kinds::{Between, KINDS, Kind, One, What};
use super::shape::SPECK;
use super::words::{BadFact, Parsed, Words};
use crate::point::{Bounds, Point};
use crate::text::brief;
use crate::trig::sin_cos;

/// All places, lines and ways of all lines together
const MOST_SPOTS: usize = 3_000_000;

/// How far one line may turn a part, in degrees. All of the way is looked at, so its length costs time
const MOST_DEGREES: f64 = 360_000.0;

/// All bad lines at once, so that they can be put right in one go
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadFacts {
    first: BadFact,
    more: Vec<BadFact>,
}

impl BadFacts {
    /// Every line that cannot be understood, in their order
    pub fn all(&self) -> impl Iterator<Item = &BadFact> {
        std::iter::once(&self.first).chain(&self.more)
    }

    fn of(all: Vec<BadFact>) -> Option<Self> {
        let mut all = all.into_iter();
        Some(Self {
            first: all.next()?,
            more: all.collect(),
        })
    }
}

impl fmt::Display for BadFacts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.first)?;
        self.more.iter().try_for_each(|b| write!(f, "\n\n{b}"))
    }
}

impl std::error::Error for BadFacts {}

/// The numbers that `d 4.4 to 6` and the other outlines give
struct Shape {
    outline: Outline,
    /// The width at the other end of a round one that widens
    end: Option<f64>,
}

/// Words that name parts or say how an outline looks
impl Words<'_> {
    /// `d 4.4` or `r 2.2`, as a radius
    fn radius(&mut self) -> Parsed<f64> {
        if self.skip("d") {
            return Ok(self.above_zero("the diameter")? / 2.0);
        }
        if self.skip("r") {
            return self.above_zero("the radius");
        }
        Err(self.bad(format!(
            "here comes `d` with a diameter or `r` with a radius, but {}",
            self.here()
        )))
    }

    /// The outline of a hole or a post
    fn outline(&mut self) -> Parsed<Shape> {
        let alone = |outline| Ok(Shape { outline, end: None });
        if self.skip("rect") {
            let (wide, high) = (
                self.above_zero("the first side")?,
                self.above_zero("the second side")?,
            );
            let at = self.place();
            let corner = if self.skip("corner") {
                self.above_zero("the radius of the corners")?
            } else {
                0.0
            };
            if corner > wide.min(high) / 2.0 + 1e-9 {
                return Err(self.bad_at(
                    at,
                    "a corner cannot have more than half of the shorter side",
                ));
            }
            return alone(Outline::Rectangle { wide, high, corner });
        }
        if self.skip("slot") {
            let (wide, high) = (
                self.above_zero("the first width")?,
                self.above_zero("the second width")?,
            );
            return alone(Outline::Rectangle {
                wide,
                high,
                corner: wide.min(high) / 2.0,
            });
        }
        if self.skip("hex") {
            return alone(Outline::Hexagon {
                across: self.above_zero("the width between flat sides")?,
            });
        }
        if self.skip("ellipse") {
            let (wide, high) = (
                self.above_zero("the first width")?,
                self.above_zero("the second width")?,
            );
            return alone(Outline::Ellipse {
                wide,
                high,
                grown: 0.0,
            });
        }
        let is_by_radius = match self.peek() {
            "d" => false,
            "r" => true,
            _ => {
                return Err(self.bad(format!(
                    "here comes the outline: `d` with a diameter, `r` with a radius, `rect`, `slot`, `hex` or \
                     `ellipse`, but {}",
                    self.here()
                )));
            }
        };
        let across = 2.0 * self.radius()?;
        let end = if self.skip("to") {
            let end = self.above_zero("the width at the other end")?;
            Some(if is_by_radius { 2.0 * end } else { end })
        } else {
            None
        };
        Ok(Shape {
            outline: Outline::Circle { across },
            end,
        })
    }

    /// The names of parts, joined with `+`
    fn subject(&mut self, known: &[String]) -> Parsed<Subject> {
        let is_known = |name: &str| known.iter().any(|k| k == name);
        let mut names: Vec<String> = Vec::new();
        loop {
            let at = self.place();
            let word = self.take("the name of a part")?;
            // a name that has a plus itself is that name
            let one = is_known(word);
            let own: Vec<&str> = if one {
                vec![word]
            } else {
                word.split('+').collect()
            };
            for name in own.into_iter().filter(|name| !name.is_empty()) {
                if !is_known(name) {
                    return Err(self.bad_at(
                        at,
                        format!("there is no part `{name}`. There is {}", known.join(", ")),
                    ));
                }
                if names.iter().any(|n| n == name) {
                    return Err(self.bad_at(at, format!("`{name}` stands here twice")));
                }
                names.push(name.to_owned());
            }
            if names.is_empty() {
                return Err(self.bad_at(at, "here comes the name of a part"));
            }
            if word.ends_with('+') && !one {
                continue;
            }
            if self.peek().starts_with('+') && self.peek() != "+-" {
                self.skip("+");
                continue;
            }
            return Ok(Subject { names });
        }
    }

    /// How one part turns and then goes straight, for every mix of signs
    fn travels(&mut self) -> Parsed<Vec<Travel>> {
        let still = Travel {
            at: Point::ORIGIN,
            axis: Axis::Z.way(),
            degrees: 0.0,
            slide: Point::ORIGIN,
        };
        let mut all = vec![still];
        let (mut turned, mut slid) = (false, false);
        loop {
            if !turned && self.skip("turn") {
                turned = true;
                let at = self.place();
                let by = self.number("the angle in degrees")?;
                if by.value.abs() > MOST_DEGREES {
                    return Err(self.bad_at(
                        at,
                        "a part turns at most 360000 degrees, which is 1000 times around",
                    ));
                }
                self.need("around")?;
                let at = self.place();
                let Middle::Beside(axis, u, v) = self.middle()? else {
                    let why = "a part turns around `x`, `y` or `z` through two numbers, as in `around z 5 10`";
                    return Err(self.bad_at(at, why));
                };
                let axis = axis.unwrap_or(Axis::Z);
                let sides: &[f64] = if by.both { &[1.0, -1.0] } else { &[1.0] };
                let turn = |t: Travel, s: f64| Travel {
                    at: axis.beside(u, v),
                    axis: axis.way(),
                    degrees: by.value * s,
                    slide: t.slide,
                };
                all = all
                    .iter()
                    .flat_map(|&t| sides.iter().map(move |&s| turn(t, s)))
                    .collect();
            } else if !slid && self.skip("slide") {
                slid = true;
                let by = self.placed("x of the way")?.three(self, "a way")?;
                let slides: Vec<Point> = signs(flags(&by))
                    .into_iter()
                    .map(|s| mirrored(&by, s))
                    .collect();
                all = all
                    .iter()
                    .flat_map(|&t| slides.iter().map(move |&slide| Travel { slide, ..t }))
                    .collect();
            } else {
                break;
            }
        }
        if !turned && !slid {
            return Err(self.bad(format!(
                "here comes `turn` with degrees or `slide` with x y z, but {}",
                self.here()
            )));
        }
        if all.iter().any(|t| t.degrees == 0.0 && t.slide.len() == 0.0) {
            return Err(self.bad("this moves nothing"));
        }
        Ok(all)
    }

    /// The movements of some parts at once, for every mix of signs
    fn ways(&mut self, known: &[String]) -> Parsed<Vec<Vec<Move>>> {
        let mut all: Vec<Vec<Move>> = vec![Vec::new()];
        let mut moved = FxHashSet::default();
        loop {
            let at = self.place();
            let part = self.subject(known)?;
            for n in &part.names {
                if !moved.insert(n.clone()) {
                    let why = format!(
                        "`{n}` moves twice here. One part has one `turn` and one `slide`, without a comma between \
                         them: `{n} turn 360 around z 0 0 slide 0 0 5`"
                    );
                    return Err(self.bad_at(at, why));
                }
            }
            let travels = self.travels()?;
            if all.len() * travels.len() > MOST_REPEATS {
                return Err(self.bad_at(0, "these are more than 10000 ways to move"));
            }
            let with = |before: &Vec<Move>, travel| {
                let own = Move {
                    part: part.clone(),
                    travel,
                };
                before.iter().cloned().chain([own]).collect::<Vec<Move>>()
            };
            all = all
                .iter()
                .flat_map(|before| travels.iter().map(|&t| with(before, t)).collect::<Vec<_>>())
                .collect();
            if !self.skip(",") {
                return Ok(all);
            }
        }
    }

    fn tail(&mut self, kind: &Kind, known: &[String]) -> Parsed<Tail> {
        let mut t = Tail::default();
        let mut takes = kind.takes();
        takes.retain(|&k| k != "turn" && k != "slide");
        let mut seen = FxHashSet::default();
        while !self.is_at_end() {
            let (at, word) = (self.place(), self.peek());
            if !takes.contains(&word) {
                let rest = takes.join(", ");
                let why = format!(
                    "`{}` does not take `{word}` here. After it may come: {rest}",
                    kind.name
                );
                return Err(self.bad(why));
            }
            if !seen.insert(word) {
                return Err(self.bad(format!("`{word}` stands here twice")));
            }
            self.pass();
            match word {
                "min" => {
                    t.least = self.plain("the distance to keep")?;
                    if t.least < 0.0 {
                        return Err(self.bad_at(at, "the distance to keep cannot be below 0"));
                    }
                }
                "within" => t.within = Some(self.margin()?),
                "after" => t.after = Some(self.rough("how far it gets")?),
                "against" => loop {
                    t.against.extend(self.subject(known)?.names);
                    if !self.skip(",") {
                        break;
                    }
                },
                _ => {
                    let mut ways = self.ways(known)?;
                    t.when = match (ways.pop(), ways.is_empty()) {
                        (Some(way), true) => way,
                        _ => {
                            return Err(
                                self.bad_at(at, "`when` puts each part at one place, without `+-`")
                            );
                        }
                    };
                }
            }
        }
        Ok(t)
    }
}

/// What may follow the movements of `free` and `stopped`, and the limit of `gap`
#[derive(Default)]
struct Tail {
    against: Vec<String>,
    when: Vec<Move>,
    after: Option<Rough>,
    least: f64,
    within: Option<Margin>,
}

impl Tail {
    fn length(&self, w: &Words, usual: f64) -> Parsed<f64> {
        Margin::length(
            self.within,
            usual,
            w,
            "this tolerance is in mm or degrees, not in %",
        )
    }
}

/// The last `part` line, and whether a fact followed it. A heading that nothing followed is a mistake
struct Heading {
    bad: BadFact,
    is_used: bool,
}

/// How the lines below a heading are read
struct Reader {
    names: Vec<String>,
    /// The parts and the bodies that lines name, which are what moves and what `gap all` compares
    apart: usize,
    heading: Option<Heading>,
    about: Vec<Subject>,
    length: f64,
    facts: Vec<Asked>,
    spots: usize,
}

/// Reads all lines. `parts` are the parts that there are, and `bodies` the names of bodies in them
pub(super) fn read_facts(
    text: &str,
    parts: &[String],
    bodies: &[String],
) -> Result<Vec<Asked>, BadFacts> {
    let mut r = Reader {
        names: parts.iter().chain(bodies).cloned().collect(),
        apart: parts.len(),
        heading: None,
        about: if parts.len() == 1 {
            vec![Subject {
                names: parts.to_vec(),
            }]
        } else {
            Vec::new()
        },
        length: LENGTH_WITHIN,
        facts: Vec::new(),
        spots: 0,
    };
    let mut bad = Vec::new();
    for (t, line) in text.split('\n').zip(1..) {
        bad.extend(r.line(t, line).err());
    }
    bad.extend(r.close().err());
    if bad.is_empty() && r.facts.is_empty() {
        let why = "there are no facts here".to_owned();
        bad.push(BadFact {
            line: 1,
            text: String::new(),
            at: 0,
            why,
            example: "bodies 1".to_owned(),
        });
    }
    BadFacts::of(bad).map_or(Ok(r.facts), Err)
}

impl Reader {
    fn close(&mut self) -> Parsed<()> {
        match self.heading.take() {
            Some(h) if !h.is_used => Err(h.bad),
            _ => Ok(()),
        }
    }

    fn line(&mut self, text: &str, line: u64) -> Parsed<()> {
        let mut w = Words::new(text, line)?;
        if w.is_at_end() {
            return Ok(());
        }
        let name = w.take("the kind of a fact")?;
        let Some(kind) = Kind::named(name) else {
            w.rewind();
            return Err(w.bad(format!(
                "there is no fact `{name}`. There is {}. crates/check/FACTS.md says what to do about a fact that none of them \
                 can say",
                KINDS.map(|k| k.name).join(", ")
            )));
        };
        w.example = kind.example;
        match kind.what {
            What::Part => {
                self.close()?;
                let mut about = Vec::new();
                loop {
                    about.push(w.subject(&self.names)?);
                    if !w.skip(",") {
                        break;
                    }
                }
                w.done()?;
                self.about = about;
                let why = "no fact follows this heading".to_owned();
                let bad = BadFact {
                    line,
                    text: text.to_owned(),
                    at: 0,
                    why,
                    example: String::new(),
                };
                self.heading = Some(Heading {
                    bad,
                    is_used: false,
                });
                Ok(())
            }
            What::Within => {
                self.length = w.above_zero("the tolerance in mm")?;
                w.done()
            }
            What::Body => self.body(&mut w),
            What::Between(what) => {
                let measure = self.between(&mut w, kind, what)?;
                self.push(&w, Question::Measure(measure))
            }
            What::One(what) => {
                let fact = w.single(kind, what, self.length)?;
                self.has_heading(&w)?;
                if fact.is_of_one_part()
                    && let Some(s) = self.about.iter().find(|s| s.names.len() > 1)
                {
                    let why = format!(
                        "this is asked of one part at a time, and the heading joins {}",
                        s.name()
                    );
                    return Err(w.bad_at(0, why));
                }
                self.use_heading();
                for about in self.about.clone() {
                    self.push(
                        &w,
                        Question::Measure(Measure::Part {
                            about,
                            fact: fact.clone(),
                        }),
                    )?;
                }
                Ok(())
            }
        }
    }

    fn body(&mut self, w: &mut Words) -> Parsed<()> {
        let at = w.place();
        let own = w.take("a name for the body")?;
        if self.names.iter().any(|n| n == own) {
            return Err(w.bad_at(at, format!("there is a part `{own}` already")));
        }
        if Axis::named(own).is_some() || own.contains('+') || own == "all" {
            return Err(w.bad_at(at, format!("a body cannot have the name `{own}`")));
        }
        w.need("at")?;
        let place = w.point("a place inside of the body")?;
        w.done()?;
        self.has_heading(w)?;
        let [part] = self.about.as_slice() else {
            return Err(w.bad_at(
                0,
                "a body is named in one part, and the heading has several",
            ));
        };
        let question = Question::Body {
            part: part.clone(),
            name: own.to_owned(),
            at: place,
        };
        self.use_heading();
        self.push(w, question)?;
        self.names.push(own.to_owned());
        self.apart += 1;
        Ok(())
    }

    fn has_heading(&self, w: &Words) -> Parsed<()> {
        if !self.about.is_empty() {
            return Ok(());
        }
        let why = format!(
            "which part is this about? There is {}. A line with `part` and the name comes before it",
            self.names.join(", ")
        );
        let example = self
            .names
            .first()
            .map_or_else(String::new, |n| format!("part {n}"));
        Err(BadFact {
            line: w.line,
            text: w.text.to_owned(),
            at: 0,
            why,
            example,
        })
    }

    fn use_heading(&mut self) {
        if let Some(h) = &mut self.heading {
            h.is_used = true;
        }
    }

    fn push(&mut self, w: &Words, question: Question) -> Parsed<()> {
        let asked = Asked {
            line: w.line,
            text: w.text.trim().to_owned(),
            question,
        };
        self.spots += asked.spots();
        if self.spots > MOST_SPOTS {
            return Err(w.bad_at(
                0,
                format!("up to here, the lines have more than {MOST_SPOTS} places"),
            ));
        }
        self.facts.push(asked);
        Ok(())
    }

    /// Facts between parts
    fn between(&self, w: &mut Words, kind: &Kind, what: Between) -> Parsed<Measure> {
        if let [only] = self.names.as_slice() {
            let why = format!(
                "`{}` needs two parts, and there is only {only}. Bodies that print in one piece get names with `body`",
                kind.name
            );
            return Err(w.bad_at(0, why));
        }
        if what == Between::Gap {
            return self.gap(w, kind);
        }
        let ways = w.ways(&self.names)?;
        let t = w.tail(kind, &self.names)?;
        let first = ways.first().map_or(&[][..], Vec::as_slice);
        if let Some(n) = first
            .iter()
            .flat_map(|m| &m.part.names)
            .find(|&n| t.against.contains(n))
        {
            return Err(w.bad_at(0, format!("`{n}` cannot move against itself")));
        }
        if what == Between::Free {
            return Ok(Measure::Free {
                least: t.least,
                movement: Movement {
                    ways,
                    against: t.against,
                    when: t.when,
                },
            });
        }
        match (t.after, t.within) {
            (Some(x), within) => w.limits_only(x, within)?,
            (None, Some(_)) => {
                return Err(w.bad_at(0, "`within` is the tolerance of `after`, which is not here"));
            }
            (None, None) => {}
        }
        let is_turn = first.first().is_some_and(|m| m.travel.degrees != 0.0);
        let usual = if is_turn { TURN_WITHIN } else { self.length };
        let after = t
            .after
            .map(|x| Ok(x.limit(t.length(w, usual)?)))
            .transpose()?;
        Ok(Measure::Stopped {
            movement: Movement {
                ways,
                against: t.against,
                when: t.when,
            },
            after,
        })
    }

    fn gap(&self, w: &mut Words, kind: &Kind) -> Parsed<Measure> {
        let at = w.place();
        let pair = if w.skip("all") {
            if self.apart < 2 {
                let why =
                    "`all` compares parts, and there is only one. Its bodies need their names here";
                return Err(w.bad_at(at, why));
            }
            Pair::All
        } else {
            let a = w.subject(&self.names)?;
            let b = w.subject(&self.names)?;
            if let Some(n) = b.names.iter().find(|&n| a.names.contains(n)) {
                return Err(w.bad_at(at, format!("`{n}` stands on both sides")));
            }
            Pair::Of(a, b)
        };
        let rough = w.rough("the distance in mm")?;
        let t = w.tail(kind, &self.names)?;
        w.limits_only(rough, t.within)?;
        Ok(Measure::Gap {
            pair,
            room: rough.limit(t.length(w, GAP_WITHIN)?),
            when: t.when,
        })
    }
}

/// Facts of one part, each with the tolerance in mm for a line without one
impl Words<'_> {
    fn single(&mut self, kind: &Kind, what: One, usual: f64) -> Parsed<PartFact> {
        Ok(match what {
            One::Bounds => {
                let low = self.point("the lowest corner")?;
                self.need("to")?;
                let at = self.place();
                let high = self.point("the highest corner")?;
                if !(low.x < high.x && low.y < high.y && low.z < high.z) {
                    let why =
                        "the lowest corner comes first, and every number here has to be larger";
                    return Err(self.bad_at(at, why));
                }
                PartFact::Bounds {
                    low,
                    high,
                    within: self.clauses(kind)?.length(self, usual)?,
                }
            }
            One::Size => {
                let size = self.point("the size")?;
                PartFact::Size {
                    size,
                    within: self.clauses(kind)?.length(self, usual)?,
                }
            }
            One::Volume => {
                let v = self.rough("the volume in mm3")?;
                let within = self.clauses(kind)?.within;
                self.limits_only(v, within)?;
                PartFact::Volume(v.limit_share(within))
            }
            One::Bodies => {
                let n = self.count("the number of bodies")?;
                self.done()?;
                PartFact::Bodies(n)
            }
            One::Tunnels => {
                let n = self.count("the number of ways through")?;
                self.done()?;
                PartFact::Tunnels(n)
            }
            One::Solid => self.filled(kind, true, usual)?,
            One::Air => self.filled(kind, false, usual)?,
            One::Hole => self.bore(kind, true, usual)?,
            One::Post => self.bore(kind, false, usual)?,
            One::Wall => self.wall(kind, usual)?,
            One::Face => {
                let c = self.clauses(kind)?;
                PartFact::Face {
                    at: c.spots(self)?,
                    within: c.length(self, usual)?,
                }
            }
            One::Edge => self.edge(kind, usual)?,
            One::Cut => self.cut(kind, usual)?,
            One::Farthest => self.reach(kind, true, usual)?,
            One::Nearest => self.reach(kind, false, usual)?,
            One::Thread => self.thread(kind, usual)?,
            One::Teeth => self.teeth(kind, usual)?,
            One::Overhang => {
                self.need("max")?;
                let most = self.plain("the area in mm2")?;
                let c = self.clauses(kind)?;
                PartFact::Overhang {
                    most,
                    degrees: c.angle.unwrap_or(50.0),
                    up: c.up(self)?,
                }
            }
            One::Bed => {
                self.need("min")?;
                let least = self.above_zero("the area in mm2")?;
                PartFact::Bed {
                    least,
                    up: self.clauses(kind)?.up(self)?,
                }
            }
        })
    }

    /// `solid` and `air`
    fn filled(&mut self, kind: &Kind, is_solid: bool, usual: f64) -> Parsed<PartFact> {
        let c = self.clauses(kind)?;
        let within = c.length(self, usual)?;
        let Some(first) = c.at.first() else {
            if c.ranges.is_empty() {
                return Err(
                    self.bad("here comes `at` with a place, or `from` with the start of a line")
                );
            }
            return Ok(PartFact::Stretch {
                is_solid,
                lines: c.between(self)?,
                within,
            });
        };
        if c.ranges.is_empty() {
            if c.along.is_some() {
                return Err(
                    self.bad("on a line, here comes `from` with its start and `to` with its end")
                );
            }
            if c.within.is_some() {
                return Err(self.bad_at(0, "a single place has no tolerance"));
            }
            if first.numbers.len() == 2 {
                let why = "here comes `from` with the start and `to` with the end. Or the place has three numbers";
                return Err(self.bad(why));
            }
            return Ok(PartFact::Places {
                is_solid,
                at: c.places(self)?,
            });
        }
        let is_open = |r: &&Ends| !r.from[0].value.is_finite() || !r.to[0].value.is_finite();
        if is_solid && let Some(r) = c.ranges.iter().find(is_open) {
            return Err(self.bad_at(r.place, "material has two ends, so `out` is only for `air`"));
        }
        Ok(PartFact::Stretch {
            is_solid,
            lines: c.stretches(self)?,
            within,
        })
    }

    /// `hole` and `post`
    fn bore(&mut self, kind: &Kind, is_hole: bool, usual: f64) -> Parsed<PartFact> {
        let at = self.place();
        let Shape { outline, end } = self.outline()?;
        let c = self.clauses(kind)?;
        let mut lines = c.lines(self)?;
        let is_round = matches!(outline, Outline::Circle { .. });
        if is_round && c.turned.is_some() {
            return Err(self.bad_at(at, "a circle is the same when it is `turned`"));
        }
        let is_slanted = c.is_slanted();
        if c.wide.is_some() && !is_slanted {
            return Err(self.bad_at(at, "`wide` is for a slanted hole. Others have `turned`"));
        }
        if is_slanted && !is_round && c.wide.is_none() {
            let why = "along a slanted axis, `wide X Y Z` has to say where the width of this outline points";
            return Err(self.bad_at(at, why));
        }
        if (c.is_flat || end.is_some()) && c.ranges.is_empty() {
            return Err(self.bad_at(at, "this needs `from` and `to`"));
        }
        let (s, k) = sin_cos(c.turned.unwrap_or(0.0) * PI / 180.0);
        for (f, _) in &mut lines {
            *f = Frame {
                u: f.u * k + f.v * s,
                v: f.v * k - f.u * s,
                ..*f
            };
        }
        let by = c.grown.unwrap_or(0.0);
        let outline = outline.grown(by).map_err(|why| self.bad_at(at, why))?;
        let arc = c.arc.unwrap_or(360.0);
        if c.is_ring && c.is_through {
            return Err(self.bad_at(
                at,
                "a `ring` has something in its middle, so it is not `through`",
            ));
        }
        if arc > 360.0 {
            return Err(self.bad_at(at, "an arc has at most 360 degrees"));
        }
        let bore = Bore {
            is_hole,
            outline,
            end: end.map(|e| e + 2.0 * by),
            is_flat: c.is_flat,
            is_through: c.is_through,
            is_ring: c.is_ring,
            arc,
            within: c.length(self, usual)?,
        };
        Ok(PartFact::Bore { bore, lines })
    }

    fn wall(&mut self, kind: &Kind, usual: f64) -> Parsed<PartFact> {
        let at = self.place();
        let rough = self.rough("the thickness")?;
        let c = self.clauses(kind)?;
        self.limits_only(rough, c.within)?;
        let thick = rough.limit(c.length(self, usual)?);
        if !c.at.is_empty() {
            if !c.ranges.is_empty() {
                return Err(self.bad_at(at, "`wall` has `at` or `from`, not both"));
            }
            return Ok(PartFact::Wall {
                thick,
                at: c.places(self)?,
            });
        }
        let Rough::Least(least) = rough else {
            let why = "here comes `at` with a place in the wall. Only `wall min MM` can ask all of the part";
            return Err(self.bad(why));
        };
        if least <= 0.0 {
            return Err(self.bad_at(at, "the thickness has to be above 0"));
        }
        let within = match (c.ranges.as_slice(), c.repeats.is_empty()) {
            ([], true) => None,
            ([r], true) => {
                if r.from.iter().chain(&r.to).any(|n| n.both) {
                    return Err(self.bad_at(r.place, "the corners of a range have no `+-`"));
                }
                let a = three_of(self, &r.from, r.place, "the lowest corner")?;
                let b = three_of(self, &r.to, r.place, "the highest corner")?;
                Some(Bounds::around(&[
                    mirrored(&a, AS_WRITTEN),
                    mirrored(&b, AS_WRITTEN),
                ]))
            }
            _ => return Err(self.bad_at(at, "`wall min` takes one range")),
        };
        Ok(PartFact::Walls { least, within })
    }

    fn edge(&mut self, kind: &Kind, usual: f64) -> Parsed<PartFact> {
        let shape = if self.skip("round") {
            EdgeShape::Round(self.above_zero("the radius")?)
        } else if self.skip("bevel") {
            EdgeShape::Bevel(self.above_zero("the width of the bevel")?)
        } else if self.skip("sharp") {
            EdgeShape::Sharp
        } else {
            let here = self.here();
            let why = format!(
                "here comes `round` with a radius, `bevel` with a width, or `sharp`, but {here}"
            );
            return Err(self.bad(why));
        };
        let c = self.clauses(kind)?;
        let angle = c.angle.unwrap_or(90.0);
        if angle >= 180.0 {
            return Err(self.bad_at(0, "the angle between two faces is below 180 degrees"));
        }
        Ok(PartFact::Edge {
            shape,
            angle,
            at: c.places(self)?,
            within: c.length(self, usual)?,
        })
    }

    fn cut(&mut self, kind: &Kind, usual: f64) -> Parsed<PartFact> {
        let Some(axis) = Axis::named(self.peek()) else {
            let here = self.here();
            let why = format!(
                "here comes `x`, `y` or `z`, the axis that the cut is square to, but {here}"
            );
            return Err(self.bad(why));
        };
        self.pass();
        let at = self.plain("where the cut is")?;
        let c = self.clauses(kind)?;
        let reach = match c.ranges.as_slice() {
            [] => None,
            [r] => Some(self.corners(r)?),
            [_, second, ..] => {
                return Err(self.bad_at(second.place, "a cut reaches from one corner to one other"));
            }
        };
        if c.area.is_none() && c.outlines.is_none() && c.holes.is_none() && reach.is_none() {
            return Err(
                self.bad("here comes at least one of `area`, `outlines`, `holes` and `from`")
            );
        }
        // a share is for the area. mm are for how far the cut reaches, and mm2 for the area if there is no reach
        let (for_area, within) = match c.within {
            None => (None, usual),
            Some(Margin::Length(x)) if reach.is_some() => (None, x),
            Some(own) => (Some(own), usual),
        };
        if for_area.is_some() && !matches!(c.area, Some(Rough::About(_))) {
            let why = "`within` finds nothing here that it could be the tolerance of. It takes % for `area MM2`, and \
                       mm for `from`";
            return Err(self.bad_at(0, why));
        }
        let area = c.area.map(|r| r.limit_share(for_area));
        Ok(PartFact::Cut(Cut {
            axis,
            at,
            area,
            outlines: c.outlines,
            holes: c.holes,
            reach,
            within,
        }))
    }

    /// How far a cut reaches along its first and its second axis
    fn corners(&self, r: &Ends) -> Parsed<(Range, Range)> {
        let (&[a, b], &[c, d]) = (r.from.as_slice(), r.to.as_slice()) else {
            let why = "how far a cut reaches has two numbers for each corner, `from U V to U V`";
            return Err(self.bad_at(r.place, why));
        };
        if [a, b, c, d].iter().any(|n| n.both) {
            return Err(self.bad_at(r.place, "the corners of a range have no `+-`"));
        }
        if !(a.value + b.value + c.value + d.value).is_finite() {
            return Err(self.bad_at(r.place, "how far a cut reaches cannot be `out`"));
        }
        Ok((
            Range {
                from: a.value,
                to: c.value,
            },
            Range {
                from: b.value,
                to: d.value,
            },
        ))
    }

    /// `farthest` and `nearest`
    fn reach(&mut self, kind: &Kind, is_far: bool, usual: f64) -> Parsed<PartFact> {
        let radius = self.radius()?;
        let c = self.clauses(kind)?;
        Ok(PartFact::Reach {
            is_far,
            radius,
            lines: c.ranged(self)?,
            within: c.length(self, usual)?,
        })
    }

    fn thread(&mut self, kind: &Kind, usual: f64) -> Parsed<PartFact> {
        let radius = self.radius()?;
        let c = self.clauses(kind)?;
        let (Some(rise), Some(wide)) = (c.rise, c.width(self)?) else {
            let why = "a thread has `rise` with the mm for each turn and `wide` with the width of its ridge";
            return Err(self.bad(why));
        };
        let starts = c.starts.unwrap_or(1);
        if starts == 0 {
            return Err(self.bad_at(0, "a thread has at least one start"));
        }
        let lines = c.ranged(self)?;
        let within = c.length(self, usual)?;
        // a flat ring lies on the way of a ridge for as long as this
        let least = (rise / 4.0).max(4.0 * (within + SPECK));
        for r in lines.iter().flat_map(|l: &Line| &l.ranges) {
            let climb = c
                .turns
                .map_or(r.high() - r.low() - wide - rise / 3.0, |n| n * rise);
            if climb < least - 1e-6 {
                let why = if c.turns.is_some() {
                    let least = brief(least / rise);
                    format!(
                        "so few turns cannot be told from a flat ring. It takes at least {least}"
                    )
                } else {
                    let least = brief(least + wide + rise / 3.0);
                    format!(
                        "a ridge cannot be told from a flat ring on so short a way. From start to end it takes at \
                         least {least} mm"
                    )
                };
                return Err(self.bad_at(0, why));
            }
        }
        let screw = Screw {
            radius,
            rise,
            wide,
            turns: c.turns,
            is_left: c.is_left,
            starts,
            within,
        };
        Ok(PartFact::Thread { screw, lines })
    }

    fn teeth(&mut self, kind: &Kind, usual: f64) -> Parsed<PartFact> {
        let count = self.count("the number of teeth")?;
        if count < 2 {
            return Err(self.bad("there are at least two teeth"));
        }
        let radius = self.radius()?;
        let c = self.clauses(kind)?;
        let lean = c.lean.unwrap_or(0.0);
        if c.is_left && lean == 0.0 {
            return Err(self.bad_at(
                0,
                "only slanted teeth are left-handed, so `left` needs `lean`",
            ));
        }
        let wide = c.width(self)?;
        let lines = c.ranged(self)?;
        let lean = if c.is_left { -lean } else { lean };
        Ok(PartFact::Teeth {
            teeth: Teeth {
                count,
                radius,
                wide,
                lean,
                within: c.length(self, usual)?,
            },
            lines,
        })
    }
}
