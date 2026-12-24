//! Many parts whose stress a formula gives, asked at loads around their limit
//!
//! `cargo test --release -p bloodcad-strength --test sweep -- --ignored --nocapture` prints how
//! often each answer comes, and fails on a part that holds more than its formula allows. The
//! formulas leave out what a corner adds, so the true stress is never below them

mod common;

use std::fmt::Write;

use bloodcad_kernel::{Direction, RoundOptions, Solid, V3, cylinder, v3};
use bloodcad_strength::{Place, Verdict};
use common::{around, boxed, face, loaded, plastic};

/// The careful end of both limits, in MPa
const LIMIT: f64 = 30.0;

/// One part with the load at which the formula reaches the limit
struct Case {
    name: String,
    part: Solid,
    held: Vec<Place>,
    on: Place,
    toward: V3,
    most: f64,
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
    let gap = 10f64.powf(d.between(-1.7, 0.4));
    let at = long * d.between(0.15, 0.6);
    let left = (t - deep).max(0.85);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let slot = boxed(v3(at, -1.0, left), v3(at + gap, wide + 1.0, t + 1.0));
    let of = |arm: f64, t: f64| LIMIT * wide * t * t / (6.0 * arm);
    let up = if d.between(0.0, 1.0) > 0.5 { 1.0 } else { -1.0 };
    Case {
        name: format!("groove {gap:.2} wide, {left:.2} of {t:.2} left at {at:.1} of {long:.1}"),
        part: part.cut(&slot).unwrap(),
        held: vec![face(0.0, wide / 2.0, t / 4.0)],
        on: face(long, wide / 2.0, t / 4.0),
        toward: v3(0.0, 0.0, up),
        most: of(long, t).min(of(long - at, left)),
    }
}

/// Two arms with a narrow gap between them, which are pulled apart at their ends
fn hairpin(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(12.0, 30.0),
        d.between(4.0, 10.0),
        d.between(1.2, 3.0),
    );
    let gap = 10f64.powf(d.between(-1.5, 0.5));
    let high = 2.0 * t + gap;
    let root = d.between(1.2, 3.0) * t;
    let part = boxed(v3(0.0, 0.0, 0.0), v3(root + long, wide, high));
    let slot = boxed(
        v3(root, -1.0, t),
        v3(root + long + 1.0, wide + 1.0, t + gap),
    );
    Case {
        name: format!("hairpin with {gap:.2} between arms of {t:.2}, {long:.1} long"),
        part: part.cut(&slot).unwrap(),
        held: vec![face(root + long / 2.0, wide / 2.0, 0.0)],
        on: face(root + long, wide / 2.0, high - t / 2.0),
        toward: v3(0.0, 0.0, 1.0),
        most: LIMIT * wide * t * t / (6.0 * long),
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
    let own = |w: f64, h: f64, z: f64| w * h * h * h / 12.0 + w * h * (z - middle).powi(2);
    let second = own(wide, t, t / 2.0) + own(thick, high, -high / 2.0);
    let far = (middle + high).max(t - middle);
    Case {
        name: format!("rib {thick:.2} by {high:.2} below {wide:.1} by {t:.2}, {long:.1} long"),
        part: plate.union(&rib).unwrap(),
        held: vec![face(0.0, y, t / 2.0)],
        on: face(long, y, t / 2.0),
        toward: v3(0.0, 0.0, 1.0),
        most: LIMIT * second / (far * long),
    }
}

/// A strip between two held sides with an even load, which takes F l / (2 w t^2) beside them
fn strip(d: &mut Dice) -> Case {
    let (long, wide, t) = (
        d.between(20.0, 45.0),
        d.between(5.0, 25.0),
        d.between(1.5, 4.0),
    );
    Case {
        name: format!("strip {long:.1} by {wide:.1} by {t:.2} between two walls"),
        part: boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t)),
        held: vec![
            face(0.0, wide / 2.0, t / 2.0),
            face(long, wide / 2.0, t / 2.0),
        ],
        on: face(long / 2.0, wide / 2.0, t),
        toward: v3(0.0, 0.0, -1.0),
        most: LIMIT * 2.0 * wide * t * t / long,
    }
}

/// A plate between two held sides far apart, loaded on a spot. Beside the walls it takes at least
/// what a spread load of the same size makes there (Timoshenko)
fn plate(d: &mut Dice) -> Case {
    let (a, t) = (d.between(20.0, 40.0), d.between(1.6, 3.5));
    let wide = 2.2 * a;
    let spot = d.between(0.12, 0.25) * a;
    Case {
        name: format!("plate {a:.1} by {wide:.1} by {t:.2} with a load on {spot:.1}"),
        part: boxed(v3(0.0, 0.0, 0.0), v3(a, wide, t)),
        held: vec![face(0.0, wide / 2.0, t / 2.0), face(a, wide / 2.0, t / 2.0)],
        on: around(a / 2.0, wide / 2.0, t, spot),
        toward: v3(0.0, 0.0, -1.0),
        most: LIMIT * t * t / (6.0 * 0.155),
    }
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
    Case {
        name: format!("hole of {r:.2} in {wide:.1} by {t:.2}"),
        part: boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t))
            .cut(&pin)
            .unwrap(),
        held: vec![face(0.0, wide / 2.0, t / 2.0)],
        on: face(long, wide / 2.0, t / 2.0),
        toward: v3(1.0, 0.0, 0.0),
        most: LIMIT * (wide - 2.0 * r) * t,
    }
}

/// Another way for the whole part to lie, with everything that touches it
fn turned(c: Case, d: &mut Dice) -> Case {
    let (part, turn) = common::turned(&c.part, [0; 3].map(|_| d.between(-180.0, 180.0)));
    let place = |p: Place| match p {
        Place::Face { at } => Place::Face { at: turn(at) },
        Place::Around { at, wide } => Place::Around { at: turn(at), wide },
    };
    Case {
        name: format!("{}, turned", c.name),
        part,
        held: c.held.into_iter().map(place).collect(),
        on: place(c.on),
        toward: turn(c.toward) - turn(V3::default()),
        most: c.most,
    }
}

/// Asks many cases of one kind, and says how the answers fell
fn sweep(kind: &str, make: fn(&mut Dice) -> Case, seed: u64) {
    let count: u32 = std::env::var("CASES").map_or(8, |n| n.parse().unwrap());
    let mut d = Dice(seed);
    let (mut out, mut wrong) = (String::new(), 0);
    let mut tally = [[0; 4]; 3];
    for n in 0..count {
        let case = make(&mut d);
        let case = if n % 2 == 1 {
            turned(case, &mut d)
        } else {
            case
        };
        // well below the formula, below it, and above it
        let band = (n as usize / 2) % 3;
        let share = [
            d.between(0.25, 0.5),
            d.between(0.5, 0.95),
            d.between(1.02, 1.4),
        ][band];
        let toward = Direction::new(case.toward).unwrap();
        let force = share * case.most;
        let begun = std::time::Instant::now();
        let answer = loaded(
            case.part,
            case.held,
            case.on,
            toward,
            force,
            &plastic(LIMIT, LIMIT),
        )
        .answer();
        let verdict = answer.verdict();
        tally[band][verdict as usize] += 1;
        let is_wrong = verdict == Verdict::Holds && share > 1.0;
        wrong += usize::from(is_wrong);
        writeln!(
            out,
            "{}{share:.2} of {}, {:.1?}: {}",
            if is_wrong { "WRONG " } else { "" },
            case.name,
            begun.elapsed(),
            common::told(&answer)
        )
        .unwrap();
    }
    eprintln!("{out}{kind}: holds, fails, not clear, not supported");
    for (band, tally) in ["0.25 to 0.5", "0.5 to 0.95", "1.02 to 1.4"]
        .iter()
        .zip(tally)
    {
        eprintln!("{kind} at {band} of the formula: {tally:?}");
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
