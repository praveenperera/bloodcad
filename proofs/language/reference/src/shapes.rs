//! The few shapes whose size and volume have a formula
//!
//! Everything else about geometry stays closed: a call gives something unknown, and the run says that it guessed

use std::f64::consts::PI;
use std::rc::Rc;

use crate::answer::Part;
use crate::value::Value;

/// A shape, a part or a design
#[derive(Clone, Debug)]
pub enum Thing {
    /// A flat outline with material inside
    Flat(Extent<2>),
    /// A solid
    Solid(Extent<3>),
    /// A printed or reference solid with a name
    Part {
        /// The part's name
        name: String,
        /// Its bounds and volume
        size: Extent<3>,
        /// Whether it belongs to the assembly without being printed
        is_reference: bool,
    },
    /// A gap or a touch between two parts, which a design has to hold too
    Fit(Ask),
    /// Something that a design has to hold: the start of its name in a report, and the values of the call
    Asked(String, Vec<Value>, Ask),
    /// A design
    Design(Whole),
    /// One of the directions along an axis
    Way([f64; 3]),
}

/// What a design has to hold
#[derive(Clone, Debug)]
pub struct Ask {
    /// The parts that it is about
    pub parts: Vec<Rc<Thing>>,
    /// The call that made it
    pub call: String,
    /// All that it asks for: the call and its values
    pub what: String,
}

impl Ask {
    /// Whether the same call made both, for parts of the same names
    pub fn is_same_sort(&self, other: &Self) -> bool {
        let names = |own: &Self| {
            let names = own.parts.iter().filter_map(|part| match &**part {
                Thing::Part { name, .. } => Some(name.clone()),
                _ => None,
            });
            let mut names: Vec<String> = names.collect();
            // resting and motion give the two parts different roles
            if !matches!(
                own.call.as_str(),
                "rests_on" | "slide_clearance" | "turn_clearance"
            ) {
                names.sort();
            }
            names
        };
        self.call == other.call && names(self) == names(other)
    }
}

impl PartialEq for Ask {
    fn eq(&self, other: &Self) -> bool {
        self.what == other.what
    }
}

/// A design with its parts and what it has to hold
#[derive(Clone, Debug)]
pub struct Whole {
    /// What a report says about each part
    pub parts: Vec<Part>,
    /// The start of the name of each answer
    pub asked: Vec<(String, Verdict)>,
    /// The parts themselves
    pub things: Vec<Rc<Thing>>,
    /// The fits and requirements that it got. Nothing if one of them is unknown
    pub asks: Option<Vec<Ask>>,
}

/// What an answer in the report has to be
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It holds
    Holds,
    /// It does not
    Fails,
    /// The formula is not close enough to tell
    Open,
}

/// The size of a shape
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent<const N: usize> {
    /// Its low corner
    pub low: [f64; N],
    /// Its high corner
    pub high: [f64; N],
    /// Whether the corners are right, and not only around the shape
    pub sure: bool,
    /// Between these two lies its area or volume
    pub amount: (f64, f64),
    /// Whether it fills the box between its corners
    pub is_box: bool,
    /// How far the corners may lie inside of what the formula says, as round shapes are made of flat facets
    pub room: f64,
}

/// How a call of the product ends
pub enum Made {
    /// With a value
    Value(Value),
    /// With this value, unless the product refuses it for a reason that nobody can tell from outside
    Hoped(Value),
    /// With a fault of this case
    Fault(&'static str),
    /// Nobody can tell from outside
    Unknown,
}

/// Round shapes are built from flat facets, so they hold a little less than the formula says
const FACETS: f64 = 0.93;

/// The highest point of a circle may lie in the middle of a facet. So much of the radius is missing there, for 45 facets or more
const FLAT: f64 = 2.5e-3;

/// No size and no place may be larger than this, in mm
const REACH: f64 = 1e6;

/// Where a comparison of sizes is too close to call
const CLOSE: f64 = 1e-6;

impl<const N: usize> Extent<N> {
    fn around(middle: [f64; N], sizes: [f64; N], amount: (f64, f64), is_box: bool) -> Self {
        let mut own = Self {
            low: middle,
            high: middle,
            sure: true,
            amount,
            is_box,
            room: 0.0,
        };
        for at in 0..N {
            own.low[at] -= sizes[at] / 2.0;
            own.high[at] += sizes[at] / 2.0;
        }
        own
    }

    fn moved(mut self, by: &[f64]) -> Self {
        for at in 0..N {
            self.low[at] += by[at];
            self.high[at] += by[at];
        }
        self
    }

    fn is_apart(&self, other: &Self) -> bool {
        (0..N).any(|at| {
            self.high[at] + CLOSE < other.low[at] || other.high[at] + CLOSE < self.low[at]
        })
    }

    fn is_close(&self, other: &Self) -> bool {
        (0..N).any(|at| {
            let ends = [self.low[at], self.high[at]];
            ends.iter().any(|own| {
                (own - other.low[at]).abs() < CLOSE || (own - other.high[at]).abs() < CLOSE
            })
        })
    }

    fn holds(&self, other: &Self) -> bool {
        self.is_box
            && (0..N).all(|at| {
                self.low[at] <= other.low[at] + CLOSE && other.high[at] <= self.high[at] + CLOSE
            })
    }

    fn join(&self, other: &Self) -> Made {
        let mut own = *self;
        for at in 0..N {
            own.low[at] = self.low[at].min(other.low[at]);
            own.high[at] = self.high[at].max(other.high[at]);
        }
        own.sure = self.sure && other.sure;
        own.room = self.room.max(other.room);
        own.is_box = false;
        let sum = (
            self.amount.0 + other.amount.0,
            self.amount.1 + other.amount.1,
        );
        if self.is_apart(other) {
            own.amount = sum;
        } else if self.holds(other) {
            own = *self;
        } else if other.holds(self) {
            own = *other;
        } else {
            own.amount = (self.amount.0.max(other.amount.0), sum.1);
        }
        self.told(own, other)
    }

    fn cut(&self, other: &Self) -> Made {
        if other.holds(self) {
            return Made::Fault("NothingLeft");
        }
        let mut own = *self;
        if !self.is_apart(other) {
            let most = self.amount.1.min(other.amount.1);
            own.amount.0 = (self.amount.0 - most).max(0.0);
            if self.holds(other) {
                own.amount.1 -= other.amount.0;
            }
            own.is_box = false;
            // a tool that reaches a corner of the shape could take that end away
            own.sure &= (0..N).all(|at| {
                self.low[at] + CLOSE < other.low[at] && other.high[at] + CLOSE < self.high[at]
            }) || (0..N)
                .filter(|at| {
                    self.low[*at] + CLOSE < other.low[*at]
                        && other.high[*at] + CLOSE < self.high[*at]
                })
                .count()
                + 1
                >= N
                && self.is_box;
        }
        self.told(own, other)
    }

    fn common(&self, other: &Self) -> Made {
        if self.is_apart(other) {
            return Made::Fault("NothingLeft");
        }
        let mut own = *self;
        for at in 0..N {
            own.low[at] = self.low[at].max(other.low[at]);
            own.high[at] = self.high[at].min(other.high[at]);
        }
        own.is_box = self.is_box && other.is_box;
        own.sure = own.is_box;
        let volume: f64 = (0..N).map(|at| own.high[at] - own.low[at]).product();
        own.amount = if own.is_box {
            (volume, volume)
        } else {
            (0.0, self.amount.1.min(other.amount.1))
        };
        self.told(own, other)
    }

    /// The product may refuse shapes that only touch, and what is left may be nothing
    fn told(&self, own: Self, other: &Self) -> Made {
        if (self.is_close(other) && !self.is_apart(other)) || own.amount.0 <= 0.0 {
            return Made::Unknown;
        }
        Made::Value(Value::Thing(Rc::new(own.thing())))
    }

    fn thing(self) -> Thing {
        let ends = |own: [f64; N]| {
            let mut all = [0.0; 3];
            all[..N].copy_from_slice(&own);
            all
        };
        let (low, high) = (ends(self.low), ends(self.high));
        let Self {
            sure,
            amount,
            is_box,
            room,
            ..
        } = self;
        if N == 2 {
            Thing::Flat(Extent {
                low: [low[0], low[1]],
                high: [high[0], high[1]],
                sure,
                amount,
                is_box,
                room,
            })
        } else {
            Thing::Solid(Extent {
                low,
                high,
                sure,
                amount,
                is_box,
                room,
            })
        }
    }

    fn made(self) -> Made {
        let amount = self.amount.1;
        if amount <= 0.0 || (0..N).any(|at| self.high[at] <= self.low[at]) {
            return Made::Fault("Degenerate");
        }
        let far = self
            .low
            .iter()
            .chain(&self.high)
            .any(|own| own.abs() > REACH / 2.0);
        let tiny = (0..N).any(|at| self.high[at] - self.low[at] < 1e-2);
        if far || tiny {
            return Made::Unknown;
        }
        Made::Value(Value::Thing(Rc::new(self.thing())))
    }
}

/// The value of a call, for shapes that a formula describes
pub fn call(name: &str, values: &[Value]) -> Made {
    let size = |at: usize| match values.get(at) {
        Some(Value::Size(own, _, _)) => Some(*own),
        _ => None,
    };
    let point = |at: usize, count: usize| match values.get(at) {
        Some(Value::Point(own, _)) => Some(own.to_vec()),
        Some(Value::Option(Some(own))) => match &**own {
            Value::Point(own, _) => Some(own.to_vec()),
            _ => None,
        },
        Some(Value::Option(None)) => Some(vec![0.0; count]),
        _ => None,
    };
    let thing = |at: usize| match values.get(at) {
        Some(Value::Thing(own)) => Some(&**own),
        _ => None,
    };
    let made = || -> Option<Made> {
        let three = |own: Vec<f64>| <[f64; 3]>::try_from(own).ok();
        let two = |own: Vec<f64>| <[f64; 2]>::try_from(own).ok();
        Some(match name {
            "box" => {
                let sizes = [size(0)?, size(1)?, size(2)?];
                if sizes.iter().any(|own| *own <= 0.0) {
                    return Some(Made::Fault("Degenerate"));
                }
                let volume = sizes[0] * sizes[1] * sizes[2];
                Extent::around(three(point(3, 3)?)?, sizes, (volume, volume), true).made()
            }
            "cylinder" | "cone" => {
                let is_cone = name == "cone";
                let (low, high) = (size(0)?, size(usize::from(is_cone))?);
                let height = size(1 + usize::from(is_cone))?;
                let foot = three(point(2 + usize::from(is_cone), 3)?)?;
                let wide = low.max(high);
                if height <= 0.0 || wide <= 0.0 || (!is_cone && low <= 0.0) {
                    return Some(Made::Fault("Degenerate"));
                }
                if low < 0.0 || high < 0.0 {
                    return None;
                }
                let volume = PI * height * (low * low + low * high + high * high) / 3.0;
                let middle = [foot[0], foot[1], foot[2] + height / 2.0];
                let sizes = [2.0 * wide, 2.0 * wide, height];
                let mut own =
                    Extent::around(middle, sizes, (volume * FACETS, volume * 1.0001), false);
                own.room = wide * FLAT;
                own.made()
            }
            "sphere" => {
                let radius = size(0)?;
                if radius <= 0.0 {
                    return Some(Made::Fault("Degenerate"));
                }
                let volume = 4.0 * PI * radius.powi(3) / 3.0;
                let amount = (volume * FACETS, volume * 1.0001);
                let mut own =
                    Extent::around(three(point(1, 3)?)?, [2.0 * radius; 3], amount, false);
                own.sure = false;
                own.made()
            }
            "rectangle" => {
                let sizes = [size(0)?, size(1)?];
                if sizes.iter().any(|own| *own <= 0.0) {
                    return Some(Made::Fault("Degenerate"));
                }
                let area = sizes[0] * sizes[1];
                Extent::around(two(point(2, 2)?)?, sizes, (area, area), true).made()
            }
            "circle" => {
                let radius = size(0)?;
                if radius <= 0.0 {
                    return Some(Made::Fault("Degenerate"));
                }
                let area = PI * radius * radius;
                let amount = (area * FACETS, area * 1.0001);
                let mut own = Extent::around(two(point(1, 2)?)?, [2.0 * radius; 2], amount, false);
                own.room = radius * FLAT;
                own.made()
            }
            "rounded_rectangle" => {
                let (sizes, radius) = ([size(0)?, size(1)?], size(2)?);
                if radius <= 0.0 || 2.0 * radius >= sizes[0].min(sizes[1]) {
                    return None;
                }
                let area = sizes[0] * sizes[1] - (4.0 - PI) * radius * radius;
                let amount = (area * FACETS, area * 1.0001);
                Extent::around(two(point(3, 2)?)?, sizes, amount, false).made()
            }
            "extrude" => {
                let (Thing::Flat(own), height, Value::Option(None)) =
                    (thing(0)?, size(1)?, values.get(2)?)
                else {
                    return None;
                };
                if height == 0.0 {
                    return Some(Made::Fault("Degenerate"));
                }
                let ends = [height.min(0.0), height.max(0.0)];
                Extent {
                    low: [own.low[0], own.low[1], ends[0]],
                    high: [own.high[0], own.high[1], ends[1]],
                    sure: own.sure,
                    amount: (own.amount.0 * height.abs(), own.amount.1 * height.abs()),
                    is_box: own.is_box,
                    room: own.room,
                }
                .made()
            }
            "moved" => match thing(0)? {
                Thing::Flat(own) => own.moved(&point(1, 2)?).made(),
                Thing::Solid(own) => own.moved(&point(1, 3)?).made(),
                _ => return None,
            },
            "join" | "cut" | "common" => match (thing(0)?, thing(1)?) {
                (Thing::Flat(own), Thing::Flat(other)) => both(name, own, other),
                (Thing::Solid(own), Thing::Solid(other)) => both(name, own, other),
                _ => return None,
            },
            "named" => Made::Value(values.first().filter(|_| thing(0).is_some())?.clone()),
            "part" | "reference" => {
                let is_reference = name == "reference";
                let (Value::Text(name, _), Thing::Solid(size)) = (values.first()?, thing(1)?)
                else {
                    return None;
                };
                let is_plain = name.starts_with(|own: char| own.is_ascii_lowercase())
                    && name.len() < 40
                    && name
                        .chars()
                        .all(|own| own.is_ascii_lowercase() || own.is_ascii_digit());
                if !is_plain {
                    return None;
                }
                Made::Value(Value::Thing(Rc::new(Thing::Part {
                    name: name.to_string(),
                    size: *size,
                    is_reference,
                })))
            }
            "clearance" | "fit_of" | "press" | "seats" | "rests_on" => {
                let ask = ask(name, values, 2)?;
                Made::Hoped(Value::Thing(Rc::new(Thing::Fit(ask))))
            }
            "slide_clearance" | "turn_clearance" => {
                let ask = ask(name, values, 2)?;
                Made::Hoped(Value::Thing(Rc::new(Thing::Asked(
                    "motion".into(),
                    Vec::new(),
                    ask,
                ))))
            }
            "volume_at_most" | "volume_at_least" | "mass_at_most" | "fits_in" => {
                let Thing::Part { name: part, .. } = thing(0)? else {
                    return None;
                };
                let what = match name {
                    "volume_at_most" => "volume-at-most",
                    "volume_at_least" => "volume-at-least",
                    "mass_at_most" => "mass-at-most",
                    _ => "size",
                };
                let id = format!("{what}:{part}");
                Made::Value(Value::Thing(Rc::new(Thing::Asked(
                    id,
                    values.to_vec(),
                    ask(name, values, 1)?,
                ))))
            }
            "design" => {
                let mut parts = Vec::new();
                let mut asked = Vec::new();
                let mut things = Vec::new();
                let mut reference_names = Vec::new();
                let mut asks = Some(Vec::new());
                if let Value::Option(Some(all)) = values.get(1)? {
                    let all = match &**all {
                        Value::List(all) => all.to_vec(),
                        _ => vec![Value::Unknown],
                    };
                    for own in all {
                        match &own {
                            Value::Thing(own) if matches!(&**own, Thing::Fit(_)) => {
                                if let (Thing::Fit(own), Some(asks)) = (&**own, &mut asks) {
                                    asks.push(own.clone());
                                }
                            }
                            _ => asks = None,
                        }
                    }
                }
                let Value::List(all) = values.first()? else {
                    return None;
                };
                for own in all.iter() {
                    let Value::Thing(own) = own else { return None };
                    things.push(Rc::clone(own));
                    let Thing::Part {
                        name,
                        size,
                        is_reference,
                    } = &**own
                    else {
                        return None;
                    };
                    if *is_reference {
                        reference_names.push(name.as_str());
                    }
                    let [a, b, c] = size.low;
                    let [d, e, f] = size.high;
                    let bounds = [a, b, c, d, e, f];
                    parts.push(Part {
                        name: name.clone(),
                        bounds: bounds.map(|at| if size.sure { at } else { f64::NAN }),
                        volume: size.amount,
                        room: size.room,
                    });
                }
                if reference_names.len() == parts.len() {
                    return Some(Made::Fault("BadCount"));
                }
                if let Value::Option(Some(all)) = values.get(2)?
                    && let Value::List(all) = &**all
                {
                    for own in all.iter() {
                        let Value::Thing(own) = own else { return None };
                        let Thing::Asked(id, asked_for, ask) = &**own else {
                            return None;
                        };
                        if let Some(asks) = &mut asks {
                            asks.push(ask.clone());
                        }
                        if id == "motion" {
                            let names: Vec<&str> = parts
                                .iter()
                                .map(|part| part.name.as_str())
                                .filter(|name| {
                                    ask.parts.iter().any(|part| {
                                        matches!(&**part, Thing::Part { name: own, .. } if own == *name)
                                    })
                                })
                                .collect();
                            let id = format!("motion:{}", names.join("+"));
                            // Multiple motions for the same parts share one report answer.
                            if !asked.iter().any(|(own, _)| *own == id) {
                                asked.push((id, Verdict::Open));
                            }
                            continue;
                        }
                        // the design looks the part up by its name, whatever shape the requirement was made for
                        let same = things
                            .iter()
                            .find_map(|part| match (&**part, &*ask.parts[0]) {
                                (
                                    Thing::Part { name, size, .. },
                                    Thing::Part { name: other, .. },
                                ) if name == other => Some(size),
                                _ => None,
                            });
                        let holds = same.and_then(|own| verdict(&ask.call, own, asked_for));
                        asked.push((id.clone(), holds.unwrap_or(Verdict::Open)));
                    }
                }
                let mut names: Vec<&str> = parts.iter().map(|own| own.name.as_str()).collect();
                names.sort_unstable();
                if names.windows(2).any(|own| own[0] == own[1]) {
                    return Some(Made::Fault("NameTaken"));
                }
                let is_there = |own: &Rc<Thing>| matches!(&**own, Thing::Part { name, .. } if names.contains(&name.as_str()));
                let mut uncertain_solid = false;
                for ask in asks.iter().flatten() {
                    if !matches!(ask.call.as_str(), "slide_clearance" | "turn_clearance") {
                        if !ask.parts.iter().all(is_there) {
                            return Some(Made::Fault("UnknownPart"));
                        }
                        continue;
                    }
                    if !ask.parts.iter().any(is_there) {
                        return Some(Made::Fault("UnknownPart"));
                    }
                    for moving in &ask.parts {
                        let Thing::Part { name, size, .. } = &**moving else {
                            return None;
                        };
                        for part in &things {
                            let Thing::Part {
                                name: other,
                                size: actual,
                                ..
                            } = &**part
                            else {
                                return None;
                            };
                            if name != other || Rc::ptr_eq(part, moving) {
                                continue;
                            }
                            // bounds can rule out identity, but equal bounds cannot establish it
                            if size.sure
                                && actual.sure
                                && size.room == 0.0
                                && actual.room == 0.0
                                && (size.low != actual.low || size.high != actual.high)
                            {
                                return Some(Made::Fault("WrongSolid"));
                            }
                            uncertain_solid = true;
                        }
                    }
                }
                let is_reference = |side: &Rc<Thing>| matches!(&**side, Thing::Part { name, .. } if reference_names.contains(&name.as_str()));
                // The call name identifies a seat, and the design supplies the roles by name.
                if asks
                    .iter()
                    .flatten()
                    .any(|ask| ask.call == "seats" && !ask.parts.iter().any(is_reference))
                {
                    return Some(Made::Fault("BadOptions"));
                }
                let mut ids: Vec<&str> = asked.iter().map(|(id, _)| id.as_str()).collect();
                ids.sort_unstable();
                if ids.windows(2).any(|own| own[0] == own[1]) {
                    return Some(Made::Fault("AskedTwice"));
                }
                let design = Value::Thing(Rc::new(Thing::Design(Whole {
                    parts,
                    asked,
                    things,
                    asks,
                })));
                if uncertain_solid {
                    Made::Hoped(design)
                } else {
                    Made::Value(design)
                }
            }
            _ => return None,
        })
    };
    made().unwrap_or(Made::Unknown)
}

/// Whether a part holds what a call asks of it
fn verdict(name: &str, own: &Extent<3>, values: &[Value]) -> Option<Verdict> {
    let size = |at: usize| match values.get(at)? {
        Value::Size(own, _, _) => Some(*own),
        _ => None,
    };
    let (low, high) = own.amount;
    let below = |low: f64, high: f64, limit: f64| {
        if high < limit * (1.0 - CLOSE) {
            Verdict::Holds
        } else if low > limit * (1.0 + CLOSE) {
            Verdict::Fails
        } else {
            Verdict::Open
        }
    };
    Some(match name {
        "volume_at_most" => below(low, high, size(1)?),
        "volume_at_least" => match below(low, high, size(1)?) {
            Verdict::Holds => Verdict::Fails,
            Verdict::Fails => Verdict::Holds,
            Verdict::Open => Verdict::Open,
        },
        "mass_at_most" => below(low * size(2)?, high * size(2)?, size(1)?),
        _ => {
            let Value::Point(most, _) = values.get(1)? else {
                return None;
            };
            let sizes = (0..3).map(|at| (own.high[at] - own.low[at], most[at]));
            let all: Vec<Verdict> = sizes.map(|(own, most)| below(own, own, most)).collect();
            if !own.sure
                || own.room > 0.0 && all.contains(&Verdict::Fails)
                || all.contains(&Verdict::Open)
            {
                Verdict::Open
            } else if all.contains(&Verdict::Fails) {
                Verdict::Fails
            } else {
                Verdict::Holds
            }
        }
    })
}

/// What a call asks of the parts that stand in front of its other values
fn ask(name: &str, values: &[Value], parts: usize) -> Option<Ask> {
    let own = values.get(..parts)?.iter().map(|own| match own {
        Value::Thing(own) if matches!(&**own, Thing::Part { .. }) => Some(Rc::clone(own)),
        _ => None,
    });
    let own: Vec<Rc<Thing>> = own.collect::<Option<_>>()?;
    // a design knows its parts by their names
    let named = own.iter().map(|own| match &**own {
        Thing::Part { name, .. } => name.as_str(),
        _ => "",
    });
    let named: Vec<&str> = named.collect();
    Some(Ask {
        call: name.to_string(),
        what: format!("{name} {named:?} {:?}", &values[parts..]),
        parts: own,
    })
}

fn both<const N: usize>(name: &str, own: &Extent<N>, other: &Extent<N>) -> Made {
    match name {
        "join" => own.join(other),
        "cut" => own.cut(other),
        _ => own.common(other),
    }
}
