//! Supports, clips, hollow prints, a plate with a rib, and what the model does not cover

mod common;

use std::sync::Arc;

use bloodcad_kernel::{Affine, Direction, RoundOptions, Solid, cylinder, v3};
use bloodcad_strength::{
    Answer, Ask, Assumption, Beyond, Gap, Known, Lasts, LineWay, Load, Place, Print, Profile,
    Property, Pulled, Question, Safety, Service, Stacked, Supports, Temperature, Values, Verdict,
    Weakness,
};
use bloodcad_units::{Force, Length, Positive, Pressure};
use common::{STIFF, around, boxed, face, full, loaded, measured, plastic, stiff_plastic, told};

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
/// with a strip of plate as wide as 10 mm, taken as a beam between two walls, takes 113 N. The whole
/// plate as such a beam takes up to 270 N. A rib on a plate is no bar, so only what the balance of forces
/// proves makes it fail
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
    let more = of(130.0);
    assert_eq!(more.verdict(), Verdict::NotClear, "{}", told(&more));
    // from 600 N on the rib may jump aside, which the model does not cover
    let much = of(550.0);
    assert_eq!(much.verdict(), Verdict::Fails, "{}", told(&much));
    // the edge of the rib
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

/// With a filling of 15%, an arm holds what its walls and lids do as a box, and no more. The balance of
/// forces does not tell how much the filling takes, so it does not prove that this breaks the arm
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
    let more = of(1.25 * most, 0.15);
    assert_eq!(more.verdict(), Verdict::NotClear, "{}", told(&more));
    let stress = more.weakest().unwrap().stress;
    assert!(stress.high() > 1.25 * LIMIT && stress.low() < 1.25 * LIMIT);
    let full = of(0.4 * most, 1.0);
    assert_eq!(full.verdict(), Verdict::Holds, "{}", told(&full));
    let [hollow, full] = [&little, &full].map(|a| a.takes().unwrap().in_newtons());
    assert!(hollow < 0.9 * full, "{hollow} {full}");
}

/// A pull across the layers counts with the limit of layers, and so does one that pulls the lines of
/// a wall apart at the end of a part. Nobody measured how lines hold on to each other, so weak layers
/// tell that such a part may break and not that it does
#[test]
fn the_way_that_a_part_prints_counts() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(6.0, 6.0, 30.0));
    let of = |along: Direction, layers: f64| {
        let print = Print {
            stacked: Stacked::Along(along),
            ..full()
        };
        let ask = pulled(15.0 * 36.0, UP, face(3.0, 3.0, 30.0));
        let hold = held(face(3.0, 3.0, 0.0));
        asked(&part, ask, hold, print, &plastic(LIMIT, layers))
    };
    for (along, what, is) in [
        (Direction::X, Weakness::Walls, Verdict::NotClear),
        (Direction::Z, Weakness::Layers, Verdict::Fails),
    ] {
        let weak = of(along, 8.0);
        assert_eq!(weak.verdict(), is, "{}", told(&weak));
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

fn standing() -> Print {
    Print {
        stacked: Stacked::Along(Direction::X),
        ..full()
    }
}

/// Peaks beside a held face once put the low end above what the forces ask, so that parts failed below
/// what their bars took on average
#[test]
fn a_part_fails_only_by_what_the_forces_prove() {
    let arm = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 10.0, 4.0));
    let bar = boxed(v3(0.0, 0.0, 0.0), v3(60.0, 10.0, 8.0));
    // 6 F l / (w t^2) is 1.125 MPa for each newton, and F / (w t) is 1/80
    for (part, ends, toward, each) in [
        (&arm, (0.0, 30.0, 2.0), UP, 1.125),
        (&bar, (0.0, 60.0, 4.0), Direction::X, 1.0 / 80.0),
    ] {
        let of = |mpa: f64| {
            let (from, to, z) = ends;
            let ask = pulled(mpa / each, toward, face(to, 5.0, z));
            let p = plastic(10.0, 10.0);
            asked(part, ask, held(face(from, 5.0, z)), standing(), &p)
        };
        // the bars took 15 on average
        for mpa in [9.0, 14.0] {
            let below = of(mpa);
            assert_ne!(below.verdict(), Verdict::Fails, "{}", told(&below));
            let low = below.weakest().unwrap().stress.low();
            assert!(low <= mpa && low > 0.9 * mpa, "{}", told(&below));
        }
        let above = of(16.5);
        assert_eq!(above.verdict(), Verdict::Fails, "{}", told(&above));
    }
}

/// An arm of 40 by 8 by 5 with a groove across it that leaves 2 mm. Its bottom is round with 1 mm, or
/// sharp
fn grooved(is_round: bool) -> Solid {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(40.0, 8.0, 5.0));
    let above = |low: f64| boxed(v3(17.0, -1.0, low), v3(19.0, 9.0, 6.0));
    if !is_round {
        return part.cut(&above(2.0)).unwrap();
    }
    let pin = cylinder(1.0, 10.0, RoundOptions::default()).unwrap();
    let middle = 0.5 * (pin.bounds().low.z + pin.bounds().high.z);
    let lie = Affine::shift(v3(0.0, 0.0, -middle))
        .then(Affine::turn_x(90.0))
        .then(Affine::shift(v3(18.0, 4.0, 3.0)));
    let tool = above(3.0).union(&pin.moved(lie).unwrap()).unwrap();
    part.cut(&tool).unwrap()
}

/// What is left under the groove takes 45.4 MPa by the formula, and the rounding makes 72.8 of it at its
/// surface. An earlier version gave 46.6 to 53.3 and a wrong `Holds`
#[test]
fn a_rounding_counts_with_its_surface() {
    let of = |is_round, print, mpa| {
        let ask = pulled(11.0, UP.reversed(), face(40.0, 4.0, 2.5));
        // stiff enough that the arm does not bend too far
        let p = stiff_plastic(mpa, mpa, 4.0 * STIFF);
        asked(
            &grooved(is_round),
            ask,
            held(face(0.0, 4.0, 2.5)),
            print,
            &p,
        )
    };
    let high = |a: &Answer| a.weakest().unwrap().stress.high();
    let round = of(true, standing(), 54.6);
    assert_eq!(round.verdict(), Verdict::NotClear);
    assert!(high(&round) >= 72.8, "{}", told(&round));
    // without the rounding it is never milder, and the answer names the edge and what helps
    let sharp = of(false, standing(), 54.6);
    assert_eq!(sharp.verdict(), Verdict::NotClear);
    assert!(high(&sharp) > high(&round));
    let is_told = |a: &Answer| {
        let edge =
            |a: &Assumption| matches!(a, Assumption::EdgeAcrossNotMeasured { at } if at.z > 1.9);
        a.assumptions().iter().any(edge)
    };
    assert!(is_told(&sharp) && !is_told(&round));
    let little = of(true, standing(), 130.0);
    assert_eq!(little.verdict(), Verdict::Holds, "{}", told(&little));
    // in the layers a rounding counts for no more than the sharp edge
    let [round, sharp] = [true, false].map(|is_round| of(is_round, full(), 54.6));
    assert!(high(&round) < 1.05 * high(&sharp), "{}", told(&round));
}

/// Bars with all lines along the pull say nothing about a part with crossed lines but what it takes at
/// most. Beside them, weak layers cap what the part is known to take. They never tell that it breaks
/// where nothing pulls the layers apart
#[test]
fn weak_layers_do_not_break_a_part_that_is_pulled_along_them() {
    let bars = |average: f64, weakest: f64| Values::Average {
        of: Positive::new(Pressure::mpa(average)).unwrap(),
        spread: Known::NotSaid,
        weakest: Known::Is(Positive::new(Pressure::mpa(weakest)).unwrap()),
    };
    let along = || Pulled::InLayers(Known::Is(LineWay::Along));
    let kind = plastic(1.0, 1.0).kind().clone();
    let all = vec![
        measured(Property::Strength(along(), bars(110.0, 100.0))),
        measured(Property::Strength(Pulled::AcrossLayers, bars(8.0, 6.0))),
        measured(Property::Stiffness(along(), bars(3000.0, 2900.0))),
        measured(Property::Stiffness(
            Pulled::InLayers(Known::Is(LineWay::Crossed)),
            bars(2800.0, 2700.0),
        )),
    ];
    let p = Arc::new(Profile::new("test", kind, all).unwrap());
    let (long, wide, t) = (60.0, 10.0, 4.0);
    let part = boxed(v3(0.0, 0.0, 0.0), v3(long, wide, t));
    let end = |x| face(x, wide / 2.0, t / 2.0);
    // safety 2 included, up to half of what the bars took with their lines along the pull
    for mpa in [4.0, 10.0, 20.0, 50.0] {
        let ask = pulled(mpa * wide * t, Direction::X, end(long));
        let answer = asked(&part, ask, held(end(0.0)), full(), &p);
        assert_eq!(answer.verdict(), Verdict::NotClear, "{}", told(&answer));
    }
}
