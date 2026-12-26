//! Two bodies: whether they are sound, what they hold, their sizes, and how far their surfaces are apart

use feruscad_check::{Bounds, Mesh, Point, Report, Verdict};
use feruscad_trig::hypot;
use serde::{Deserialize, Serialize};

use crate::asked::{Asked, Limit, Sameness};
use crate::finding::{Apart, Finding, Held, Unit, Value, What};

/// What the judge finds about one body
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measured {
    /// Whether it can be made
    pub state: State,
    /// How many triangles it has
    pub triangles: u64,
    /// The box around it, in mm
    pub bounds: Bounds,
    /// Its area in mm2
    pub area: f64,
    /// What is inside of it. Nothing for an open surface, which has no inside
    pub inside: Option<Inside>,
}

/// Whether a body can be made
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Nothing is wrong with its surface
    Sound,
    /// This is wrong with it
    Faulty(String),
    /// Nothing was found, but this was not looked at
    NotChecked(String),
}

/// What a closed surface goes around
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inside {
    /// Separate solids
    pub solids: u64,
    /// Sealed hollows
    pub hollows: u64,
    /// Holes that go through
    pub tunnels: i64,
    /// Its volume in mm3
    pub volume: f64,
    /// The middle of its volume, in mm. Everything that moves inside of the part moves it a little
    pub center: Point,
}

impl Measured {
    /// Asks the judge about a body
    pub fn of(mesh: &Mesh) -> Self {
        let r = mesh.report();
        let tunnels = mesh.tunnels().filter(|_| r.edges.has_passed());
        Self {
            state: State::of(&r),
            triangles: r.triangles as u64,
            bounds: r.bounds,
            area: mesh.area(),
            inside: tunnels.map(|tunnels| Inside {
                solids: r.pieces as u64,
                hollows: r.hollows as u64,
                tunnels,
                volume: r.sum,
                center: center(mesh, r.sum),
            }),
        }
    }
}

/// The middle of a closed surface, or that of its box when it goes around nothing
fn center(mesh: &Mesh, volume: f64) -> Point {
    let b = mesh.bounds();
    let from = (b.low + b.high) * 0.5;
    if volume == 0.0 {
        return from;
    }
    // each triangle and the middle of the box make a pyramid, whose own middle is a quarter of the way up
    let sum = mesh.faces().fold(Point::ORIGIN, |sum, t| {
        let [a, b, c] = t.map(|p| p - from);
        let six = a.x * (b.y * c.z - b.z * c.y)
            + a.y * (b.z * c.x - b.x * c.z)
            + a.z * (b.x * c.y - b.y * c.x);
        sum + (a + b + c) * six
    });
    from + sum * (1.0 / (24.0 * volume))
}

impl State {
    fn of(r: &Report) -> Self {
        match r.verdict() {
            Verdict::Clean(_) => Self::Sound,
            Verdict::Faulty(all) => {
                let all: Vec<String> = all.iter().map(ToString::to_string).collect();
                Self::Faulty(all.join(", "))
            }
            Verdict::NotChecked(why) => Self::NotChecked(why.to_string()),
        }
    }

    fn told(&self) -> Value {
        Value::Text(match self {
            Self::Sound => "sound".to_owned(),
            Self::Faulty(why) => why.clone(),
            Self::NotChecked(why) => format!("not checked, as {why}"),
        })
    }
}

/// What the judge says about a body that only the second side has. A part that cannot be made is wrong whoever is right
pub(crate) fn only_second(b: &Measured) -> Vec<Finding> {
    let is_sound = b.state == State::Sound;
    let told = |what, value| Finding::told(what, Value::Missing, value);
    let mut out = vec![
        Finding::settled(What::Sound, Value::Missing, b.state.told(), is_sound),
        told(What::Bounds, Value::Box([b.bounds.low, b.bounds.high])),
        told(What::Area, Value::Number(b.area)),
    ];
    if let Some(i) = b.inside {
        out.push(told(What::Volume, Value::Number(i.volume)));
    }
    out
}

/// The same triangles in the same order
pub(crate) fn is_same(first: &Mesh, second: &Mesh) -> bool {
    first.count() == second.count() && first.faces().eq(second.faces())
}

/// Compares two bodies in all that can be asked about them
pub(crate) fn compare(first: &Mesh, second: &Mesh, asked: &Asked) -> Vec<Finding> {
    let is_same = is_same(first, second);
    let (a, b) = if is_same {
        let all = Measured::of(first);
        (all.clone(), all)
    } else {
        rayon::join(|| Measured::of(first), || Measured::of(second))
    };
    let mut out = measured(&a, &b, Point::ORIGIN, asked);
    out.extend(surfaces(first, second, is_same, asked));
    out
}

/// Compares what was measured of two bodies. The second one lies `shift` away from where it should be compared
pub(crate) fn measured(a: &Measured, b: &Measured, shift: Point, asked: &Asked) -> Vec<Finding> {
    let sound = Finding::same(What::Sound, a.state.told(), b.state.told(), Sameness::Same);
    let sound = match (&a.state, &b.state) {
        (State::Sound, State::Sound) => sound,
        // the same fault on both sides is the same text, and still no part that can be made
        _ => Finding {
            held: Held::Fails,
            ..sound
        },
    };
    let count = Value::Count;
    let mut out = vec![
        sound,
        Finding::told(What::Triangles, count(a.triangles), count(b.triangles)),
    ];
    let value = |of: Option<Inside>, get: &dyn Fn(Inside) -> Value| of.map_or(Value::Missing, get);
    let exact = Limit::Most(0.0);
    // numbers without a tolerance, as a part with one hole less is another part, whatever its volume is
    let counts: [(What, &dyn Fn(Inside) -> Value); 3] = [
        (What::Solids, &|i| count(i.solids)),
        (What::Hollows, &|i| count(i.hollows)),
        (What::Tunnels, &|i| match u64::try_from(i.tunnels) {
            Ok(n) => count(n),
            Err(_) => Value::Number(i.tunnels as f64),
        }),
    ];
    let why = open(a, b);
    for (what, get) in counts {
        let sides = [value(a.inside, get), value(b.inside, get)];
        out.push(match (&why, sides) {
            (Some(why), sides) => Finding::undecided(what, Some(sides), why.clone(), exact),
            (None, [one, two]) => Finding::same(what, one, two, Sameness::Same),
        });
    }
    let moved = Bounds {
        low: b.bounds.low - shift,
        high: b.bounds.high - shift,
    };
    out.push(bounds(What::Bounds, a.bounds, moved, asked.bounds));
    let spot = |p: Point| Value::Place(p);
    out.push(match (a.inside, b.inside) {
        (Some(a), Some(b)) => {
            let to = b.center - shift;
            let d = to - a.center;
            let by = hypot(hypot(d.x, d.y), d.z);
            let sides = Some([spot(a.center), spot(to)]);
            Finding::near(What::Center, sides, Apart::millimeters(by), asked.center)
        }
        _ => {
            let get = &|i: Inside| spot(i.center);
            let sides = Some([value(a.inside, get), value(b.inside, get)]);
            let why = why.clone().unwrap_or_default();
            Finding::undecided(What::Center, sides, why, asked.center)
        }
    });
    out.push(match (a.inside, b.inside) {
        (Some(a), Some(b)) => share(What::Volume, a.volume, b.volume, asked.volume),
        _ => {
            let get = &|i: Inside| Value::Number(i.volume);
            let sides = Some([value(a.inside, get), value(b.inside, get)]);
            Finding::undecided(What::Volume, sides, why.unwrap_or_default(), asked.volume)
        }
    });
    out.push(share(What::Area, a.area, b.area, asked.area));
    out
}

/// Why the volume and the number of solids say nothing
fn open(a: &Measured, b: &Measured) -> Option<String> {
    let why = match (a.inside, b.inside) {
        (Some(_), Some(_)) => return None,
        (None, Some(_)) => "the first surface is open",
        (Some(_), None) => "the second surface is open",
        (None, None) => "both surfaces are open",
    };
    Some(why.to_owned())
}

/// Two numbers whose difference counts as a share of the first one. When that is 0, only the numbers are told
pub(crate) fn share(what: What, first: f64, second: f64, limit: Limit) -> Finding {
    let by = if first == second {
        0.0
    } else {
        100.0 * ((second - first) / first).abs()
    };
    let apart = Apart {
        by,
        at_most: None,
        unit: Unit::Percent,
        at: None,
        places: None,
    };
    let sides = [Value::Number(first), Value::Number(second)];
    let out = Finding::near(what, Some(sides), apart, limit);
    Finding {
        // there is no share of nothing, and more than nothing is above every limit
        apart: out.apart.filter(|a| a.by.is_finite()),
        ..out
    }
}

/// Two boxes, and the largest move of one of their sides
pub(crate) fn bounds(what: What, first: Bounds, second: Bounds, limit: Limit) -> Finding {
    let (low, high) = (second.low - first.low, second.high - first.high);
    let by = [low.x, low.y, low.z, high.x, high.y, high.z]
        .iter()
        .fold(0.0_f64, |most, d| most.max(d.abs()));
    let of = |b: Bounds| Value::Box([b.low, b.high]);
    let sides = [of(first), of(second)];
    Finding::near(what, Some(sides), Apart::millimeters(by), limit)
}

/// The distance in both directions, as a hole that is missing shows in one of them only
pub(crate) fn surfaces(first: &Mesh, second: &Mesh, is_same: bool, asked: &Asked) -> [Finding; 2] {
    let finding = |what, of: &Mesh, to: &Mesh| {
        if is_same {
            let still = Finding::near(what, None, Apart::millimeters(0.0), asked.surface);
            return still.with_key("the same triangles");
        }
        // how far apart they are below the limit is not asked, so nothing is spent on it
        let enough = match asked.surface {
            Limit::Any => 0.0,
            Limit::Most(most) => most,
        };
        match of.farthest_from(to, enough, asked.precision.mm()) {
            Ok(far) => {
                let apart = Apart {
                    at_most: Some(far.at_most),
                    at: Some(far.at),
                    places: Some(far.places),
                    ..Apart::millimeters(far.at_least)
                };
                Finding::near(what, None, apart, asked.surface)
            }
            Err(why) => Finding::undecided(what, None, why.to_string(), asked.surface),
        }
    };
    [
        finding(What::SurfaceThere, first, second),
        finding(What::SurfaceBack, second, first),
    ]
}
