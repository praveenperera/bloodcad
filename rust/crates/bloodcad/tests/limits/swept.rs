//! The limits that refusals of sweeps, lofts, springs and rounds name

use bloodcad::{
    CompressionSpring, Drawing, DrawingAt, FaultCode, LoftCourse, LoftOptions, Loop, Plane, Point3,
    Solid, SpringEnds, SpringRise, SpringWire, SweepChange, SweepOptions, Wire, edges, mm,
};
use bloodcad_trig::{cos, sin};

use crate::{Dice, at, read_after, refused, required};

fn circle(radius: f64) -> Drawing {
    Loop::circle(mm(radius)).unwrap().drawing()
}

fn rectangle(width: f64, height: f64) -> Drawing {
    let made = Loop::rectangle(mm(width), mm(height)).unwrap();
    made.drawing()
}

/// A way of straight pieces that never comes back, and turns by a new angle at each corner
struct Zigzag {
    legs: Vec<f64>,
    ways: Vec<[f64; 2]>,
}

impl Zigzag {
    fn new(dice: &mut Dice, legs: impl Fn(&mut Dice) -> f64) -> Self {
        let mut side = 1.0;
        let ways = (0..5).map(|_| {
            side = -side;
            let lean = dice.between(0.4, 1.3);
            [side * sin(lean), cos(lean)]
        });
        let ways = ways.collect();
        let legs = (0..5).map(|_| legs(dice)).collect();
        Self { legs, ways }
    }

    fn points(&self) -> Vec<Point3> {
        let mut now = [0.0; 2];
        let mut out = vec![at(0.0, 0.0, 0.0)];
        for (long, way) in self.legs.iter().zip(&self.ways) {
            now = [now[0] + long * way[0], now[1] + long * way[1]];
            out.push(at(now[0], 0.0, now[1]));
        }
        out
    }

    /// The same with no piece shorter than this
    fn at_least(&self, least: f64) -> Self {
        Self {
            legs: self.legs.iter().map(|l| l.max(least)).collect(),
            ways: self.ways.clone(),
        }
    }
}

#[test]
fn pieces_as_long_as_the_refusal_says_have_room_for_all_rounds() {
    let mut dice = Dice(21);
    let mut seen = 0;
    for i in 0..200 {
        let way = Zigzag::new(&mut dice, |dice| dice.between(5.0, 30.0));
        let radius = mm(dice.between(5.0, 25.0));
        let made = Wire::bent(&way.points(), radius);
        let Some(fault) = refused(made, FaultCode::ShortPiece) else {
            continue;
        };
        let least = required(&fault);
        assert_eq!(read_after(&fault.reason, "and needs "), least, "{fault}");
        let made = Wire::bent(&way.at_least(least).points(), radius);
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        seen += 1;
    }
    assert!(seen > 100, "{seen}");
}

#[test]
fn a_path_with_the_radius_of_the_refusal_has_room_in_all_bends() {
    let mut dice = Dice(22);
    let mut seen = 0;
    for i in 0..40 {
        let way = Zigzag::new(&mut dice, |dice| dice.between(80.0, 120.0));
        let bar = rectangle(dice.between(4.0, 24.0), dice.between(4.0, 24.0));
        let swept = |radius: f64| {
            let path = Wire::bent(&way.points(), mm(radius)).unwrap();
            bar.sweep(&path, &SweepOptions::default())
        };
        let made = swept(dice.between(1.0, 12.0));
        let Some(fault) = refused(made, FaultCode::BendTooTight) else {
            continue;
        };
        let least = required(&fault);
        assert_eq!(
            read_after(&fault.reason, "the outline needs at least "),
            least
        );
        let made = swept(least);
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        seen += 1;
    }
    assert!(seen > 20, "{seen}");
}

#[test]
fn pieces_as_long_as_the_refusal_says_have_room_for_all_miters() {
    let mut dice = Dice(23);
    let mut seen = 0;
    for i in 0..100 {
        let way = Zigzag::new(&mut dice, |dice| dice.between(4.0, 40.0));
        let bar = rectangle(dice.between(4.0, 24.0), dice.between(4.0, 24.0));
        let swept = |way: Zigzag| {
            let path = Wire::lines(&way.points()).unwrap();
            bar.sweep(&path, &SweepOptions::default())
        };
        let longer = |least| way.at_least(least);
        let Some(fault) = refused(swept(longer(0.0)), FaultCode::ShortPiece) else {
            continue;
        };
        let made = swept(longer(required(&fault)));
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        seen += 1;
    }
    assert!(seen > 20, "{seen}");
}

#[test]
fn a_spring_winds_with_the_sizes_that_its_refusals_name() {
    let mut dice = Dice(24);
    let mut seen = 0;
    for i in 0..100 {
        let wire = dice.between(0.8, 12.0);
        let strip = SpringWire::Flat {
            width: mm(wire),
            height: mm(wire * dice.between(0.3, 1.2)),
        };
        let shape = [SpringWire::Round(mm(wire)), strip][i % 2];
        let spring = |coil: f64, pitch: f64| {
            let rise = SpringRise::Pitch(mm(pitch));
            let mut sizes = CompressionSpring::new(shape, mm(coil), 3.0, rise);
            sizes.ends = SpringEnds::Open;
            sizes.wind()
        };
        let coil = wire * dice.between(0.6, 6.0);
        let coil = match refused(spring(coil, 3.0 * wire), FaultCode::BendTooTight) {
            Some(fault) => {
                seen += 1;
                2.0 * required(&fault)
            }
            None => coil,
        };
        let fault = refused(spring(coil, 0.25 * wire), FaultCode::CoilsTouch).unwrap();
        let made = spring(coil, required(&fault)).and_then(|s| s.solid());
        assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
    }
    assert!(seen > 5, "{seen}");
}

#[test]
fn a_body_between_drawings_may_bulge_as_far_as_the_refusal_says() {
    let mut dice = Dice(25);
    for i in 0..10 {
        let wide = dice.between(8.0, 20.0);
        let sizes = [wide, wide, 0.5 * wide, 0.5 * wide];
        let first = dice.between(15.0, 25.0);
        let loft = |bulge: f64| {
            let level = |z: f64| Plane::ground().moved(at(0.0, 0.0, z)).unwrap();
            let heights = [0.0, first, 40.0, 55.0];
            let sections = sizes.map(circle).into_iter().zip(heights.map(level));
            let options = LoftOptions {
                course: LoftCourse::Smooth { bulge: mm(bulge) },
                ..LoftOptions::default()
            };
            Solid::loft(&sections.collect::<Vec<_>>(), &options)
        };
        let sweep = |bulge: f64| {
            let path = Wire::lines(&[at(0.0, 0.0, 0.0), at(0.0, 0.0, 60.0)]).unwrap();
            let stops: Vec<DrawingAt> = [0.0, first / 60.0, 0.7, 1.0]
                .into_iter()
                .zip(sizes)
                .map(|(part, radius)| DrawingAt {
                    part,
                    drawing: circle(radius),
                })
                .collect();
            let change = SweepChange::Smooth { bulge: mm(bulge) };
            Solid::sweep_between(&stops, &path, change, &SweepOptions::default())
        };
        for made in [&loft as &dyn Fn(f64) -> _, &sweep] {
            let fault = made(0.01).unwrap_err();
            assert_eq!(fault.code, FaultCode::Bulges, "{i}: {fault}");
            let made = made(read_after(&fault.reason, "the loft goes "));
            assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        }
    }
}

#[test]
fn edges_take_the_radius_and_the_chamfer_that_their_refusals_name() {
    let mut dice = Dice(26);
    for i in 0..20 {
        let size = [(); 3].map(|()| mm(dice.between(4.0, 20.0)));
        let block = Solid::block(size[0], size[1], size[2], Point3::ORIGIN).unwrap();
        let block = block.moved(dice.turn()).unwrap();
        let all = block.find_edges(&edges()).unwrap();
        let asked = mm(dice.between(10.5, 20.0));
        for made in [
            &(|size| block.fillet(&all, size)) as &dyn Fn(_) -> _,
            &|size| block.chamfer(&all, size),
        ] {
            let fault = refused(made(asked), FaultCode::NoEdgeRoom).unwrap();
            let made = made(mm(required(&fault)));
            assert!(made.is_ok(), "{i}: {fault}\n{}", made.unwrap_err());
        }
    }
}
