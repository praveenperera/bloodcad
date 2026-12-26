//! Many parts whose stress a formula gives, asked at loads around their limit
//!
//! `cargo test --release -p feruscad-strength --test sweep -- --ignored --nocapture` prints how
//! often each answer comes, for `CASES` parts of each kind from `SEED` on, and fails on a part that
//! holds more than its formula allows, or that fails while its formula is below what the bars took on
//! average. The formulas leave out what a corner adds, so the true stress is never below them, and they
//! are what the balance of forces proves

mod common;

use std::sync::Arc;

use common::{around, boxed, face, full, plastic};
use feruscad_kernel::{Affine, Direction, RoundOptions, Solid, V3, cylinder, v3};
use feruscad_strength::{
    Ask, Lasts, Load, Place, Print, Question, Safety, Service, Stacked, Supports, Temperature,
    Verdict,
};
use feruscad_units::{Force, Length, Positive};

/// The careful end of both limits, in MPa
const LIMIT: f64 = 30.0;

/// One part with the load at which the formula reaches the limit
struct Case {
    name: String,
    part: Solid,
    held: Vec<Place>,
    against: Vec<Place>,
    on: Place,
    toward: V3,
    /// In newtons, for an even limit
    most: f64,
    /// How much of the stress of the formula pulls layers apart that lie flat
    flat: f64,
    print: Print,
}

/// What all kinds share: the stress of the formula pulls along x
fn case(name: String, part: Solid, held: Vec<Place>, on: Place, toward: V3, most: f64) -> Case {
    Case {
        name,
        part,
        held,
        against: Vec::new(),
        on,
        toward,
        most,
        flat: 0.0,
        print: full(),
    }
}

/// Numbers that look random and are the same each time
struct Dice(u64);

impl Dice {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * ((self.0 >> 33) as f64 / f64::from(1u32 << 31))
    }
}

/// An arm along x, held at x = 0 and pulled up or down at its end, with a groove from above
fn groove(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(18.0, 40.0),
        d.between(4.0, 12.0),
        d.between(2.5, 5.0),
    );
    let deep = t * d.between(0.2, 0.65);
    let gap = feruscad_trig::pow(10f64, d.between(-1.7, 0.4));
    let at = long * d.between(0.15, 0.6);
    let left = (t - deep).max(0.85);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let slot = boxed(v3(at, -1.0, left), v3(at + gap, wide + 1.0, t + 1.0));
    let of = |arm: f64, t: f64| LIMIT * wide * t * t / (6.0 * arm);
    let up = if d.between(0.0, 1.0) > 0.5 { 1.0 } else { -1.0 };
    case(
        format!("groove {gap:.2} wide, {left:.2} of {t:.2} left at {at:.1} of {long:.1}"),
        part.cut(&slot).unwrap(),
        vec![face(0.0, wide / 2.0, t / 4.0)],
        face(long, wide / 2.0, t / 4.0),
        v3(0.0, 0.0, up),
        of(long, t).min(of(long - at, left)),
    )
}

/// How a groove ends
#[derive(Clone, Copy)]
enum Bottom {
    Round,
    Sharp,
}

/// An arm like that of [`groove`], with a groove that is as wide as its bottom is round, and the same
/// with a sharp one
fn rounded(d: &mut Dice, bottom: Bottom) -> Case {
    let (long, wide, t) = (
        d.between(18.0, 40.0),
        d.between(4.0, 12.0),
        d.between(2.5, 6.0),
    );
    let left = t * d.between(0.35, 0.75);
    let left = left.max(0.85);
    let r = feruscad_trig::pow(10f64, d.between(-0.6, 0.6)).min(t - left);
    let at = long * d.between(0.25, 0.6);
    let above = |low: f64| boxed(v3(at - r, -1.0, low), v3(at + r, wide + 1.0, t + 1.0));
    let tool = match bottom {
        Bottom::Sharp => above(left),
        Bottom::Round => {
            let lie = Affine::turn_x(90.0).then(Affine::shift(v3(at, 0.0, left + r)));
            let long = cylinder(r, 2.0 * wide + 4.0, RoundOptions::default()).unwrap();
            let middle = long.bounds().high.z / 2.0 + long.bounds().low.z / 2.0;
            let long = long.moved(Affine::shift(v3(0.0, 0.0, -middle))).unwrap();
            above(left + r).union(&long.moved(lie).unwrap()).unwrap()
        }
    };
    let of = |arm: f64, t: f64| LIMIT * wide * t * t / (6.0 * arm);
    let up = if d.between(0.0, 1.0) > 0.3 { 1.0 } else { -1.0 };
    // toward the hold the arm of the force is longer, and a round bottom rises
    let toward = |share: f64| {
        let rise = match bottom {
            Bottom::Round => r * (1.0 - (1.0 - share * share).sqrt()),
            Bottom::Sharp => 0.0,
        };
        of(long - at + share * r, left + rise)
    };
    let least = (0..=100).map(|n| toward(f64::from(n) / 100.0));
    let least = least.fold(f64::INFINITY, f64::min);
    let how = match bottom {
        Bottom::Round => "round",
        Bottom::Sharp => "sharp",
    };
    case(
        format!(
            "groove with a {how} bottom of {r:.2}, {left:.2} of {t:.2} left at {at:.1} of {long:.1}"
        ),
        boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t))
            .cut(&tool)
            .unwrap(),
        vec![face(0.0, wide / 2.0, t / 4.0)],
        face(long, wide / 2.0, t / 4.0),
        v3(0.0, 0.0, up),
        of(long, t).min(least),
    )
}

/// An arm with a slit that is thinner than any cell, and so little left below it that the end of the
/// slit decides
fn slit(d: &mut Dice) -> Case {
    let (long, wide) = (d.between(12.0, 30.0), d.between(3.0, 10.0));
    let gap = feruscad_trig::pow(10f64, d.between(-2.3, -0.7));
    let left = d.between(0.85, 2.5);
    let t = left + d.between(0.6, 2.0);
    let at = long * d.between(0.15, 0.5);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let slot = boxed(v3(at, -1.0, left), v3(at + gap, wide + 1.0, t + 1.0));
    let of = |arm: f64, t: f64| LIMIT * wide * t * t / (6.0 * arm);
    let up = if d.between(0.0, 1.0) > 0.2 { 1.0 } else { -1.0 };
    case(
        format!(
            "slit {gap:.3} wide, {left:.2} of {t:.2} left at {at:.1} of {long:.1} by {wide:.1}"
        ),
        part.cut(&slot).unwrap(),
        vec![face(0.0, wide / 2.0, left / 2.0)],
        face(long, wide / 2.0, left / 2.0),
        v3(0.0, 0.0, up),
        of(long, t).min(of(long - at, left)),
    )
}

/// Two arms with a narrow gap between them, which are pulled apart at their ends
fn hairpin(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(12.0, 30.0),
        d.between(4.0, 10.0),
        d.between(1.2, 3.0),
    );
    let gap = feruscad_trig::pow(10f64, d.between(-1.5, 0.5));
    let high = 2.0 * t + gap;
    let root = d.between(1.2, 3.0) * t;
    let part = boxed(v3(0.0, 0.0, 0.0), v3(root + long, wide, high));
    let slot = boxed(
        v3(root, -1.0, t),
        v3(root + long + 1.0, wide + 1.0, t + gap),
    );
    // the root pulls and bends its layers apart
    let layers = 6.0 * (long + root / 2.0) / (wide * root * root) + 1.0 / (wide * root);
    Case {
        flat: layers * wide * t * t / (6.0 * long),
        ..case(
            format!("hairpin with {gap:.2} between arms of {t:.2}, {long:.1} long"),
            part.cut(&slot).unwrap(),
            vec![face(root + long / 2.0, wide / 2.0, 0.0)],
            face(root + long, wide / 2.0, high - t / 2.0),
            v3(0.0, 0.0, 1.0),
            LIMIT * wide * t * t / (6.0 * long),
        )
    }
}

/// An arm with a rib below it. The end of the rib is farthest from the middle of the section
fn rib(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(20.0, 40.0),
        d.between(8.0, 20.0),
        d.between(1.6, 3.0),
    );
    let (thick, high) = (d.between(1.2, 3.0), d.between(2.0, 7.0));
    let plate = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let y = wide / 2.0;
    let rib = boxed(
        v3(0.0, y - thick / 2.0, -high),
        v3(long, y + thick / 2.0, 0.1),
    );
    let (a, b) = (wide * t, thick * high);
    let middle = (a * t / 2.0 - b * high / 2.0) / (a + b);
    let own =
        |w: f64, h: f64, z: f64| w * h * h * h / 12.0 + w * h * feruscad_trig::pow(z - middle, 2.0);
    let second = own(wide, t, t / 2.0) + own(thick, high, -high / 2.0);
    let far = (middle + high).max(t - middle);
    case(
        format!("rib {thick:.2} by {high:.2} below {wide:.1} by {t:.2}, {long:.1} long"),
        plate.union(&rib).unwrap(),
        vec![face(0.0, y, t / 2.0)],
        face(long, y, t / 2.0),
        v3(0.0, 0.0, 1.0),
        LIMIT * second / (far * long),
    )
}

/// A strip between two held sides with an even load, which takes F l / (2 w t^2) beside them
fn strip(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(20.0, 45.0),
        d.between(5.0, 25.0),
        d.between(1.5, 4.0),
    );
    case(
        format!("strip {long:.1} by {wide:.1} by {t:.2} between two walls"),
        boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t)),
        vec![
            face(0.0, wide / 2.0, t / 2.0),
            face(long, wide / 2.0, t / 2.0),
        ],
        face(long / 2.0, wide / 2.0, t),
        v3(0.0, 0.0, -1.0),
        LIMIT * 2.0 * wide * t * t / long,
    )
}

/// A plate between two held sides far apart, loaded on a spot. Beside the walls it takes at least
/// what a spread load of the same size makes there (Timoshenko)
fn plate(d: &mut Dice) -> Case {
    let (a, t) = (d.between(20.0, 40.0), d.between(1.6, 3.5));
    let wide = 2.2 * a;
    let spot = d.between(0.12, 0.25) * a;
    case(
        format!("plate {a:.1} by {wide:.1} by {t:.2} with a load on {spot:.1}"),
        boxed(v3(0.0, 0.0, 0.0), v3(a, wide, t)),
        vec![face(0.0, wide / 2.0, t / 2.0), face(a, wide / 2.0, t / 2.0)],
        around(a / 2.0, wide / 2.0, t, spot),
        v3(0.0, 0.0, -1.0),
        LIMIT * t * t / (6.0 * 0.155),
    )
}

/// A strip with a hole that is pulled along its length. What is left beside the hole takes it
fn hole(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(20.0, 40.0),
        d.between(6.0, 16.0),
        d.between(1.5, 4.0),
    );
    let r = wide * d.between(0.1, 0.35);
    let options = RoundOptions {
        at: v3(long / 2.0, wide / 2.0, -1.0),
        ..RoundOptions::default()
    };
    let pin = cylinder(r, t + 2.0, options).unwrap();
    case(
        format!("hole of {r:.2} in {wide:.1} by {t:.2}"),
        boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t))
            .cut(&pin)
            .unwrap(),
        vec![face(0.0, wide / 2.0, t / 2.0)],
        face(long, wide / 2.0, t / 2.0),
        v3(1.0, 0.0, 0.0),
        LIMIT * (wide - 2.0 * r) * t,
    )
}

/// An arm with a sharp notch from above
fn notch(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(18.0, 40.0),
        d.between(4.0, 12.0),
        d.between(2.5, 5.0),
    );
    let left = (t * d.between(0.35, 0.8)).max(0.85);
    let at = long * d.between(0.2, 0.6);
    let turn = Affine::turn_y(45.0).then(Affine::shift(v3(at, 0.0, left)));
    let wedge = boxed(v3(-t, -1.0, 0.0), v3(0.0, wide + 1.0, t));
    let wedge = wedge.moved(turn).unwrap();
    let of = |arm: f64, t: f64| LIMIT * wide * t * t / (6.0 * arm);
    let up = if d.between(0.0, 1.0) > 0.5 { 1.0 } else { -1.0 };
    case(
        format!("notch, {left:.2} of {t:.2} left at {at:.1} of {long:.1}"),
        boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t))
            .cut(&wedge)
            .unwrap(),
        vec![face(0.0, wide / 2.0, t / 4.0)],
        face(long, wide / 2.0, t / 4.0),
        v3(0.0, 0.0, up),
        of(long, t).min(of(long - at, left)),
    )
}

/// An arm that lies on a support near its end, with an even load. The support takes most when it
/// pushes at its near edge, and that leaves q a^2 / 8 - q c^2 / 4 at the wall
fn propped(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(20.0, 40.0),
        d.between(5.0, 12.0),
        d.between(1.5, 3.0),
    );
    let foot = d.between(1.5, 3.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let below = boxed(v3(long - foot, 0.0, -1.0), v3(long, wide, 0.5));
    let a = long - foot;
    // a short arm also gives way sideways, which the wall gets less of: 3 E I / (k G A a^2) with k = 5/6
    // and E / G = 2.7
    let sideways = 0.81 * (t / a) * (t / a);
    let share = (a * a / 8.0 - foot * foot / 4.0) / long * (1.0 - sideways);
    Case {
        against: vec![face(long - foot / 2.0, wide / 2.0, -1.0)],
        ..case(
            format!("arm {long:.1} by {wide:.1} by {t:.2} on a foot of {foot:.1}"),
            part.union(&below).unwrap(),
            vec![face(0.0, wide / 2.0, t / 2.0)],
            face(long / 2.0, wide / 2.0, t),
            v3(0.0, 0.0, -1.0),
            LIMIT * wide * t * t / 6.0 / share,
        )
    }
}

/// An arm that ends in an upright, with a sharp corner between them, pushed along at its top
fn ell(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(10.0, 25.0),
        d.between(5.0, 15.0),
        d.between(1.5, 4.0),
    );
    let high = t + d.between(8.0, 25.0);
    let lying = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let upright = boxed(v3(long - t, 0.0, 0.0), v3(long, wide, high));
    let arm = high - t / 2.0;
    Case {
        flat: 6.0 * (high - t) / t / (6.0 * arm / t + 1.0),
        ..case(
            format!("corner of {t:.2} by {wide:.1}, {long:.1} long and {high:.1} high"),
            lying.union(&upright).unwrap(),
            vec![face(0.0, wide / 2.0, t / 2.0)],
            face(long - t / 2.0, wide / 2.0, high),
            v3(1.0, 0.0, 0.0),
            LIMIT * wide * t / (6.0 * arm / t + 1.0),
        )
    }
}

/// A round tube that is held at one end and pulled to the side at the other
fn tube(d: &mut Dice) -> Case {
    let (long, r) = (d.between(20.0, 40.0), d.between(3.0, 6.0));
    let inner = r - d.between(0.9, 1.8);
    let round = |r: f64, from: f64, to: f64| {
        let part = cylinder(r, to - from, RoundOptions::default()).unwrap();
        let low = part.bounds().low.z;
        let lie = Affine::shift(v3(0.0, 0.0, from - low)).then(Affine::turn_y(90.0));
        part.moved(lie).unwrap()
    };
    let part = round(r, 0.0, long);
    let middle = (r + inner) / 2.0;
    let second =
        std::f64::consts::PI * (feruscad_trig::pow(r, 4.0) - feruscad_trig::pow(inner, 4.0)) / 4.0;
    case(
        format!("tube of {r:.2} around {inner:.2}, {long:.1} long"),
        part.cut(&round(inner, -1.0, long + 1.0)).unwrap(),
        vec![face(0.0, middle, 0.0)],
        face(long, middle, 0.0),
        v3(0.0, 0.0, 1.0),
        LIMIT * second / (r * long),
    )
}

/// An arm with a filling. At most, the filling is as stiff as its share of the plastic
fn hollow(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(25.0, 45.0),
        d.between(6.0, 14.0),
        d.between(4.0, 9.0),
    );
    let print = Print {
        filled: d.between(0.05, 0.5),
        walls: d.between(2.0, 5.0) as u32,
        lids: Positive::new(Length::mm(d.between(0.6, 1.4))).unwrap(),
        ..full()
    };
    let (wall, lid) = (0.4 * f64::from(print.walls), print.lids.get().in_mm());
    let of = |wide: f64, t: f64| wide.max(0.0) * feruscad_trig::pow(t.max(0.0), 3.0) / 12.0;
    let core = of(wide - 2.0 * wall, t - 2.0 * lid);
    let second = of(wide, t) - (1.0 - print.filled) * core;
    Case {
        print,
        ..case(
            format!(
                "arm {long:.1} by {wide:.1} by {t:.2}, {:.0}% full in {wall:.1} and {lid:.2}",
                100.0 * print.filled
            ),
            boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t)),
            vec![face(0.0, wide / 2.0, t / 2.0)],
            face(long, wide / 2.0, t / 2.0),
            v3(0.0, 0.0, -1.0),
            LIMIT * second / (t / 2.0) / long,
        )
    }
}

/// Another way for the whole part to lie, with everything that touches it
fn turned(c: Case, d: &mut Dice) -> Case {
    let (part, turn) = common::turned(&c.part, [0; 3].map(|_| d.between(-180.0, 180.0)));
    let place = |p: Place| match p {
        Place::Face { at } => Place::Face { at: turn(at) },
        Place::Around { at, wide } => Place::Around { at: turn(at), wide },
    };
    let way = |v: V3| turn(v) - turn(V3::default());
    let stacked = match c.print.stacked {
        Stacked::Along(up) => Stacked::Along(Direction::new(way(up.vector())).unwrap()),
        Stacked::Unknown => Stacked::Unknown,
    };
    Case {
        name: format!("{}, turned", c.name),
        part,
        held: c.held.into_iter().map(place).collect(),
        against: c.against.into_iter().map(place).collect(),
        on: place(c.on),
        toward: way(c.toward),
        most: c.most,
        flat: c.flat,
        print: Print { stacked, ..c.print },
    }
}

/// Layers that take less than the lines in them, and how the part lies in the printer. Gives the limit
/// of the layers, and how many times more they use of it than the formula uses of that of the lines
fn layered(c: &mut Case, d: &mut Dice) -> (f64, f64) {
    let layers = LIMIT * d.between(0.3, 0.8);
    let how = d.between(0.0, 4.0) as u32;
    if c.print.filled < 1.0 || how == 0 {
        return (LIMIT, 1.0);
    }
    if how == 1 {
        c.name += &format!(", layers with {layers:.0} MPa");
        return (layers, f64::max(1.0, c.flat * LIMIT / layers));
    }
    // the stress of the formula pulls the layers apart
    c.most *= layers / LIMIT;
    if how == 2 {
        c.print.stacked = Stacked::Along(Direction::X);
        c.name += &format!(", standing layers with {layers:.0} MPa");
    } else {
        c.print.stacked = Stacked::Unknown;
        c.name += &format!(", layers with {layers:.0} MPa in no known way");
    }
    (layers, 1.0)
}

/// Shares of the load at which the formula reaches the careful end: well below it, below it, above it,
/// and just below and above the average of the bars, which is at 1.5
const BANDS: [(f64, f64); 5] = [
    (0.25, 0.5),
    (0.5, 0.95),
    (1.02, 1.4),
    (1.42, 1.49),
    (1.51, 1.65),
];

/// Asks many cases of one kind, and says how the answers fell
fn sweep(kind: &str, make: fn(&mut Dice) -> Case, seed: u64) {
    let read = |name: &str, plain: u32| {
        std::env::var(name).map_or(plain, |n| n.parse().expect("a whole number"))
    };
    let count = read("CASES", 6);
    // one case alone, to look at it
    let only = std::env::var("ONLY").map(|n| n.parse::<u32>().expect("a whole number"));
    let mut d = Dice(seed + 100 * u64::from(read("SEED", 0)));
    let mut wrong = 0;
    let mut tally = [[0; 4]; BANDS.len()];
    let mut least = f64::INFINITY;
    let mut most: f64 = 0.0;
    // some more around the average of the bars, where a part may fail
    for n in 0..count + count.div_ceil(3) {
        let mut case = make(&mut d);
        let (layers, times) = layered(&mut case, &mut d);
        if n % 2 == 1 {
            case = turned(case, &mut d);
        }
        let band = if n < count {
            (n as usize / 2) % 3
        } else {
            3 + (n as usize / 2) % 2
        };
        let share = BANDS[band];
        let share = d.between(share.0, share.1);
        if only.as_ref().is_ok_and(|&only| only != n) {
            continue;
        }
        let load = Load {
            force: Positive::new(Force::newtons(share * case.most)).unwrap(),
            toward: Direction::new(case.toward).unwrap(),
            on: vec![case.on],
        };
        let supports = Supports {
            held: case.held,
            against: case.against,
        };
        let service = Service::new(Lasts::Moment, Temperature::ROOM);
        let begun = std::time::Instant::now();
        // a part that is asked too much would bend too far to be judged, which hides a wrong answer
        let plastic = if share > 1.0 {
            common::stiff_plastic(LIMIT, layers, 1e6)
        } else {
            plastic(LIMIT, layers)
        };
        let answer = Question::new(
            &Arc::new(case.part),
            Ask::Carries(vec![load]),
            supports,
            service,
            case.print,
            &plastic,
        )
        .unwrap()
        .with_safety(Safety::new(1.0).unwrap())
        .answer();
        let worst = share * times;
        let verdict = answer.verdict();
        tally[band][verdict as usize] += 1;
        // how much of the formula the high end of the range reaches
        let reaches = answer
            .weakest()
            .map_or(f64::INFINITY, |w| w.uses.high() / worst);
        least = least.min(reaches);
        let proves = answer.weakest().map_or(0.0, |w| w.uses.low() / worst);
        most = most.max(proves);
        let is_wrong =
            verdict == Verdict::Holds && worst > 1.0 || verdict == Verdict::Fails && worst < 1.5;
        wrong += usize::from(is_wrong);
        // at once, so that a sweep that is stopped still tells something
        eprintln!(
            "{}{n}: {share:.2} of {}, {:.1?}, ends {proves:.2} and {reaches:.2} of the formula: {}",
            if is_wrong { "WRONG " } else { "" },
            case.name,
            begun.elapsed(),
            common::told(&answer)
        );
    }
    eprintln!("{kind}: ends at most {most:.2} and at least {least:.2} of the formula");
    eprintln!("{kind}: holds, fails, not clear, not supported");
    for ((low, high), tally) in BANDS.iter().zip(tally) {
        eprintln!("{kind} at {low} to {high} of the formula: {tally:?}");
    }
    assert_eq!(wrong, 0);
}

#[test]
#[ignore = "takes minutes"]
fn grooves() {
    sweep("grooves", groove, 1);
}

#[test]
#[ignore = "takes minutes"]
fn roundings() {
    sweep("roundings", |d| rounded(d, Bottom::Round), 13);
}

/// The same parts and loads as in [`roundings`], with sharp grooves
#[test]
#[ignore = "takes minutes"]
fn sharp_twins() {
    sweep("sharp twins", |d| rounded(d, Bottom::Sharp), 13);
}

#[test]
#[ignore = "takes minutes"]
fn slits() {
    sweep("slits", slit, 12);
}

#[test]
#[ignore = "takes minutes"]
fn hairpins() {
    sweep("hairpins", hairpin, 2);
}

#[test]
#[ignore = "takes minutes"]
fn ribs() {
    sweep("ribs", rib, 3);
}

#[test]
#[ignore = "takes minutes"]
fn strips() {
    sweep("strips", strip, 4);
}

#[test]
#[ignore = "takes minutes"]
fn plates() {
    sweep("plates", plate, 5);
}

#[test]
#[ignore = "takes minutes"]
fn holes() {
    sweep("holes", hole, 6);
}

#[test]
#[ignore = "takes minutes"]
fn notches() {
    sweep("notches", notch, 7);
}

#[test]
#[ignore = "takes minutes"]
fn props() {
    sweep("props", propped, 8);
}

#[test]
#[ignore = "takes minutes"]
fn corners() {
    sweep("corners", ell, 9);
}

#[test]
#[ignore = "takes minutes"]
fn tubes() {
    sweep("tubes", tube, 10);
}

#[test]
#[ignore = "takes minutes"]
fn fillings() {
    sweep("fillings", hollow, 11);
}
