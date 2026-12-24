//! Supports, clips, hollow prints, a plate with a rib, and what the model does not cover

mod common;

use std::sync::Arc;

use bloodcad_kernel::{Direction, Solid, v3};
use bloodcad_strength::{
    Answer, Ask, Beyond, Gap, Lasts, Load, Place, Print, Profile, Question, Safety, Service,
    Stacked, Supports, Temperature, Verdict, Weakness,
};
use bloodcad_units::{Force, Length, Positive};
use common::{STIFF, around, boxed, face, full, loaded, plastic, told};

const UP: Direction = Direction::Z;

/// The careful end of both limits, in MPa
const LIMIT: f64 = 30.0;

fn asked(part: &Solid, ask: Ask, supports: Supports, print: Print, p: &Arc<Profile>) -> Answer {
    let service = Service::new(Lasts::Moment, Temperature::ROOM);
    Question::new(&Arc::new(part.clone()), ask, supports, service, print, p)
        .unwrap()
        .with_safety(Safety::new(1.0).unwrap())
        .answer()
}

fn pulled(newtons: f64, toward: Direction, on: Place) -> Ask {
    Ask::Carries(vec![Load {
        force: Positive::new(Force::newtons(newtons)).unwrap(),
        toward,
        on: vec![on],
    }])
}

fn held(on: Place) -> Supports {
    Supports {
        held: vec![on],
        against: Vec::new(),
    }
}

fn beyond(a: &Answer) -> Vec<Beyond> {
    let gaps = a.gaps().iter();
    gaps.filter_map(|g| match g {
        Gap::Model(beyond) => Some(*beyond),
        Gap::Evidence { .. } => None,
    })
    .collect()
}

/// An earlier solver held these faces only on average and said that the plate takes 100 N. The rib
/// with a strip of plate as wide as 10 mm, taken as a beam between two walls, takes 113 N
#[test]
fn a_plate_with_a_rib_between_two_walls() {
    let of = |newtons| {
        let plate = boxed(v3(0.0, 0.0, 6.0), v3(50.0, 50.0, 8.0));
        let rib = boxed(v3(0.0, 24.0, 0.0), v3(50.0, 26.0, 6.5));
        let part = plate.union(&rib).unwrap();
        let held = vec![face(0.0, 25.0, 7.0), face(50.0, 25.0, 7.0)];
        let on = around(25.0, 25.0, 8.0, 10.0);
        let p = plastic(24.0, 24.0);
        loaded(part, held, on, UP.reversed(), newtons, &p).answer()
    };
    let little = of(40.0);
    assert_eq!(little.verdict(), Verdict::Holds, "{}", told(&little));
    let much = of(220.0);
    assert_eq!(much.verdict(), Verdict::Fails, "{}", told(&much));
    // the end of the rib at a wall
    assert!(much.weakest().unwrap().at.z < 1.0, "{}", told(&much));
}

/// An arm that lies on a support at its end takes F l / 8 at the wall and 9/16 of that in between
/// under an even load, and four times that without the support
#[test]
fn a_support_only_pushes() {
    let (long, wide, t) = (30.0, 8.0, 3.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let foot = boxed(v3(long - 2.0, 0.0, -1.0), v3(long, wide, 0.5));
    let part = part.union(&foot).unwrap();
    let most = LIMIT * wide * t * t / 6.0 * 8.0 / (long - 1.0);
    let of = |toward| {
        let supports = Supports {
            against: vec![face(long - 1.0, wide / 2.0, -1.0)],
            ..held(face(0.0, wide / 2.0, 1.0))
        };
        let ask = pulled(0.45 * most, toward, face(long / 2.0, wide / 2.0, t));
        asked(&part, ask, supports, full(), &plastic(LIMIT, LIMIT))
    };
    let onto = of(UP.reversed());
    assert_eq!(onto.verdict(), Verdict::Holds, "{}", told(&onto));
    // nothing keeps the foot down
    let off = of(UP);
    assert_ne!(off.verdict(), Verdict::Holds, "{}", told(&off));
    assert!(off.moves().unwrap()[0] > onto.moves().unwrap()[1]);
}

/// An arm that is bent by d takes 3 E d t / (2 l^2) at its start, for the stiffest that it may be
#[test]
fn a_clip_is_bent_by_a_way_and_not_by_a_force() {
    let (long, wide, t) = (25.0, 6.0, 2.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let most = LIMIT * 2.0 * long * long / (3.0 * 1.5 * STIFF * t);
    let of = |share: f64| {
        let ask = Ask::Opens {
            by: Positive::new(Length::mm(share * most)).unwrap(),
            toward: UP,
            at: face(long, wide / 2.0, 1.0),
            against: None,
        };
        let hold = held(face(0.0, wide / 2.0, 1.0));
        asked(&part, ask, hold, full(), &plastic(LIMIT, LIMIT))
    };
    let little = of(0.5);
    assert_eq!(little.verdict(), Verdict::Holds, "{}", told(&little));
    let [least, far] = little.moves().unwrap();
    assert!(least.in_mm() < 0.53 * most && far.in_mm() >= 0.5 * most);
    let much = of(1.2);
    assert_ne!(much.verdict(), Verdict::Holds, "{}", told(&much));
}

/// Two arms of a ring with a gap are pulled apart, and nothing holds it. Each bends by half the way
#[test]
fn a_ring_is_opened_with_nothing_to_hold_it() {
    let (long, wide) = (25.0, 6.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, 10.0));
    let gap = boxed(v3(3.0, -1.0, 2.0), v3(long + 1.0, wide + 1.0, 8.0));
    let ask = Ask::Opens {
        by: Positive::new(Length::mm(0.5)).unwrap(),
        toward: UP,
        at: face(long, wide / 2.0, 9.0),
        against: Some(face(long, wide / 2.0, 1.0)),
    };
    let part = part.cut(&gap).unwrap();
    let p = plastic(LIMIT, LIMIT);
    let a = asked(&part, ask, Supports::default(), full(), &p);
    assert_eq!(a.verdict(), Verdict::Holds, "{}", told(&a));
    // for arms that start at a stiff wall, which is more than there is here
    let formula = 3.0 * STIFF * 0.25 * 2.0 / (2.0 * 22.0 * 22.0);
    let stress = a.weakest().unwrap().stress;
    assert!(
        stress.low() < formula && stress.high() > formula,
        "{}",
        told(&a)
    );
}

/// With a filling of 15%, an arm takes what its walls and lids do as a box, and no more
#[test]
fn a_filling_carries_nothing() {
    let (long, wide, t) = (30.0, 10.0, 8.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let inner = (wide - 2.4) * bloodcad_trig::pow(t - 1.6_f64, 3.0);
    let second = (wide * bloodcad_trig::pow(t, 3.0) - inner) / 12.0;
    let most = LIMIT * second / (t / 2.0) / long;
    let of = |newtons, filled| {
        let hold = held(face(0.0, wide / 2.0, 1.0));
        let print = Print { filled, ..full() };
        let ask = pulled(newtons, UP, face(long, wide / 2.0, 2.0));
        asked(&part, ask, hold, print, &plastic(LIMIT, LIMIT))
    };
    let little = of(0.3 * most, 0.15);
    assert_eq!(little.verdict(), Verdict::Holds, "{}", told(&little));
    // a full one takes 1.6 times as much, so it does not break at this
    let much = of(1.25 * most, 0.15);
    assert_eq!(much.verdict(), Verdict::Fails, "{}", told(&much));
    let full = of(0.4 * most, 1.0);
    assert_eq!(full.verdict(), Verdict::Holds, "{}", told(&full));
    let [hollow, full] = [&little, &full].map(|a| a.takes().unwrap().in_newtons());
    assert!(hollow < 0.9 * full, "{hollow} {full}");
}

/// A pull across the layers counts with the limit of layers, and so does one that pulls the lines of
/// a wall apart at the end of a part
#[test]
fn the_way_that_a_part_prints_counts() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(6.0, 6.0, 30.0));
    let of = |along: Direction, layers: f64| {
        let print = Print {
            stacked: Stacked::Along(along),
            ..full()
        };
        let ask = pulled(12.0 * 36.0, UP, face(3.0, 3.0, 30.0));
        let hold = held(face(3.0, 3.0, 0.0));
        asked(&part, ask, hold, print, &plastic(LIMIT, layers))
    };
    for (along, what) in [
        (Direction::X, Weakness::Walls),
        (Direction::Z, Weakness::Layers),
    ] {
        let weak = of(along, 8.0);
        assert_eq!(weak.verdict(), Verdict::Fails, "{}", told(&weak));
        assert_eq!(weak.weakest().unwrap().what, what, "{}", told(&weak));
        let good = of(along, LIMIT);
        assert_eq!(good.verdict(), Verdict::Holds, "{}", told(&good));
    }
}

#[test]
fn what_the_model_does_not_cover_is_refused() {
    let p = plastic(LIMIT, LIMIT);
    let arm = |t: f64, newtons: f64| {
        let part = boxed(v3(0.0, 0.0, 0.0), v3(40.0, 6.0, t));
        let hold = vec![face(0.0, 3.0, t / 2.0)];
        loaded(part, hold, face(40.0, 3.0, t / 2.0), UP, newtons, &p).answer()
    };
    let thin = arm(0.7, 0.01);
    assert_eq!(thin.verdict(), Verdict::NotSupported);
    assert!(matches!(beyond(&thin)[..], [Beyond::ThinWall { .. }]));
    let bent = arm(1.0, 3.0);
    assert_eq!(bent.verdict(), Verdict::NotSupported);
    assert!(
        beyond(&bent)
            .iter()
            .any(|b| matches!(b, Beyond::LargeBend { .. }))
    );

    // a rod jumps aside at pi^2 E I / (4 l^2), which is 10.3 N for the least stiffness
    let part = boxed(v3(0.0, 0.0, 0.0), v3(80.0, 3.0, 3.0));
    let hold = vec![face(0.0, 1.5, 1.5)];
    let on = face(80.0, 1.5, 1.5);
    let push = |newtons| {
        let way = Direction::X.reversed();
        loaded(part.clone(), hold.clone(), on, way, newtons, &p).answer()
    };
    assert_eq!(push(1.0).verdict(), Verdict::Holds);
    let pushed = push(5.0);
    assert_eq!(pushed.verdict(), Verdict::NotSupported);
    let found = beyond(&pushed);
    let [Beyond::Buckling { times }] = found[..] else {
        panic!("{found:?}");
    };
    let second = bloodcad_trig::pow(3.0_f64, 4.0) / 12.0;
    let formula = bloodcad_trig::pow(std::f64::consts::PI, 2.0) * STIFF / 1.5 * second
        / (4.0 * 80.0 * 80.0)
        / 5.0;
    assert!((times / formula - 1.0).abs() < 0.02, "{times} {formula}");

    // two parts that do not touch
    let apart = boxed(v3(0.0, 0.0, 5.0), v3(40.0, 6.0, 8.0));
    let both = boxed(v3(0.0, 0.0, 0.0), v3(40.0, 6.0, 3.0));
    let both = both.union(&apart).unwrap();
    let hold = vec![face(0.0, 3.0, 1.0)];
    let loose = loaded(both, hold, face(40.0, 3.0, 6.0), UP, 1.0, &p).answer();
    assert_eq!(loose.verdict(), Verdict::NotSupported);
    assert_eq!(beyond(&loose), [Beyond::Loose]);
}

/// Two bars that cross in their middles, one on the other, each held at both ends. A load on the
/// crossing splits between them by their stiffness. As beams that bend and shear along all of their
/// length they move the most, and with a crossing that stays flat the least
#[test]
fn two_crossed_bars_share_a_load() {
    let (long, wide, t) = (40.0, 8.0, 2.0);
    let low = boxed(
        v3(-long / 2.0, -wide / 2.0, 0.0),
        v3(long / 2.0, wide / 2.0, t),
    );
    let high = boxed(
        v3(-wide / 2.0, -long / 2.0, t),
        v3(wide / 2.0, long / 2.0, 2.0 * t),
    );
    let part = low.union(&high).unwrap();
    let half = long / 2.0;
    let held = vec![
        face(-half, 0.0, t / 2.0),
        face(half, 0.0, t / 2.0),
        face(0.0, -half, 1.5 * t),
        face(0.0, half, 1.5 * t),
    ];
    let on = around(0.0, 0.0, 2.0 * t, 5.0);
    let newtons = 20.0;
    let answer = loaded(
        part,
        held,
        on,
        UP.reversed(),
        newtons,
        &plastic(LIMIT, LIMIT),
    )
    .answer();
    let of = |long: f64, shears: f64| {
        let second = wide * t * t * t / 12.0;
        let share = newtons / 2.0;
        share * bloodcad_trig::pow(long, 3.0) / (192.0 * STIFF * second)
            + shears * share * long / (4.0 * STIFF / 2.7 * wide * t / 1.2)
    };
    let (least, most) = (of(long - wide, 0.0), of(long, 1.0));
    // the stiffness lies between the average divided by 1.5 and times 1.5
    let [low, high] = answer.moves().unwrap().map(|m| m.in_mm());
    let (low, high) = (1.5 * low, high / 1.5);
    assert!(
        low <= most && least <= high,
        "{low} to {high}, {least} to {most}"
    );
    assert!(
        high - low < 0.25 * low,
        "{low} to {high}, {least} to {most}"
    );
    assert!(
        least < low && high < 1.05 * most,
        "{low} to {high}, {least} to {most}"
    );
}
