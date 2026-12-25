//! Outlines of whole parts as seen from far away

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, BoxPosition, CornerJoin, Direction, Drawing, Loop, ORIGIN, Plane, PlaneName,
    RectanglePosition, RingOptions, RoundOptions, ShapeErrorKind, Solid, Tolerance, V3, block,
    cylinder, sphere, v2, v3,
};

use crate::assert_near;

fn cube(size: V3, middle: V3) -> Solid {
    block(size, BoxPosition::Center(middle)).unwrap()
}

fn seen_along(s: &Solid, way: V3) -> Drawing {
    let plane = Plane::facing(s.bounds().center(), Direction::new(way).unwrap()).unwrap();
    s.shadow(plane).unwrap().drawing().clone()
}

fn joined(parts: &[Solid]) -> Solid {
    let (first, rest) = parts.split_first().unwrap();
    rest.iter()
        .fold(first.clone(), |all, s| all.union(s).unwrap())
}

const DOWN: V3 = V3 {
    x: 0.0,
    y: 0.0,
    z: 1.0,
};

#[test]
fn a_shadow_takes_in_undercuts_and_leaves_out_what_can_be_seen_through() {
    // a cap of 10 x 8 mm on a stem, with a hole through both and a blind one beside it
    let cap = cube(v3(10.0, 8.0, 2.0), v3(1.0, 0.5, 7.0));
    let stem = cube(v3(4.0, 4.0, 7.0), v3(0.0, 0.0, 3.5));
    let part = cap.union(&stem).unwrap();
    let part = part.cut(&cube(v3(1.0, 2.0, 20.0), ORIGIN)).unwrap();
    let blind = cube(v3(1.5, 1.5, 2.0), v3(4.0, 2.0, 8.0));
    let part = part.cut(&blind).unwrap();
    for z in [-5.0, 3.0, 100.0] {
        // the height of the plane makes no difference
        let top = part
            .shadow(Plane::named(PlaneName::Xy, z).unwrap())
            .unwrap();
        let d = top.drawing();
        assert_near(d.area(), 78.0, 1e-9);
        assert_eq!((d.profiles().len(), d.loops().count()), (1, 2));
        assert_near(d.bounds().low().x, -4.0, 1e-9);
        assert_near(d.bounds().high().y, 4.5, 1e-9);
        assert_near(top.plane().origin().z, z, 0.0);
    }
    // the T from the front: the cap is 2 mm high and 10 wide, the stem 6 and 4
    let front = part.shadow(Plane::named(PlaneName::Xz, 0.0).unwrap());
    let front = front.unwrap().drawing().clone();
    assert_near(front.area(), 20.0 + 24.0, 1e-9);
    let sides: Vec<usize> = front.loops().map(|l| l.curves().len()).collect();
    assert_eq!(sides, [8]);
    // from below it is the mirror image
    let below = Plane::new(ORIGIN, Direction::X, Direction::Z.reversed()).unwrap();
    let below = part.shadow(below).unwrap().drawing().clone();
    assert_near(below.area(), 78.0, 1e-9);
    assert_near(below.bounds().low().y, -4.5, 1e-9);
}

#[test]
fn shadows_of_separate_and_overlapping_bodies() {
    // two blocks beside each other, one above the gap, and one apart from them
    let blocks = [
        (0.0, 0.0, 4.0),
        (6.0, 0.0, 4.0),
        (3.0, 9.0, 5.0),
        (20.0, 4.0, 2.0),
    ]
    .map(|(x, z, wide)| cube(v3(wide, 4.0, 1.0), v3(x, 0.0, z)));
    let all = seen_along(&joined(&blocks), DOWN);
    assert_eq!(all.profiles().len(), 2);
    assert_near(all.area(), 4.0 * 10.0 + 8.0, 1e-9);
    // a hollow ball shows no hole, and a ring does
    let ball = |radius| sphere(radius, RingOptions::default()).unwrap();
    let hollow = ball(5.0).cut(&ball(4.0)).unwrap();
    let disc = seen_along(&hollow, v3(0.2, -0.5, 0.7));
    assert_eq!(disc.loops().count(), 1);
    assert!(disc.area() < 25.0 * PI && disc.area() > 25.0 * PI - 0.3);
    let round = |radius, height| cylinder(radius, height, RoundOptions::default()).unwrap();
    let ring = round(5.0, 3.0).cut(&round(2.0, 9.0)).unwrap();
    let down = seen_along(&ring, DOWN);
    assert_eq!(down.loops().count(), 2);
    assert_near(down.area(), 21.0 * PI, 0.3);
    // the side of an upright cylinder is a rectangle
    let side = seen_along(&ring, v3(1.0, 0.0, 0.0));
    assert_eq!(side.loops().count(), 1);
    assert_near(side.area(), 30.0, 0.05);
}

#[test]
fn a_cube_on_its_corner_has_a_regular_hexagon_as_its_shadow() {
    let d = seen_along(&cube(v3(2.0, 2.0, 2.0), ORIGIN), v3(1.0, 1.0, 1.0));
    assert_near(d.area(), 4.0 * 3f64.sqrt(), 1e-9);
    let loops: Vec<&Loop> = d.loops().collect();
    assert_eq!((loops.len(), loops[0].curves().len()), (1, 6));
    for c in loops[0].curves() {
        assert_near(c.length(), 2.0 * (2f64 / 3.0).sqrt(), 1e-9);
    }
}

#[test]
fn parts_of_a_shadow_that_touch_in_a_point_hang_together() {
    let at = |x, y, z| block(v3(3.0, 3.0, 1.0), BoxPosition::Corner(v3(x, y, z))).unwrap();
    // two blocks that stand corner to corner at different heights
    let d = seen_along(&joined(&[at(0.0, 0.0, 0.0), at(3.0, 3.0, 5.0)]), DOWN);
    assert_eq!(d.profiles().len(), 1);
    assert_near(d.area(), 18.0, 1e-4);
    // four around a square leave it open
    let four = [
        at(3.0, 0.0, 0.0),
        at(0.0, 3.0, 2.0),
        at(6.0, 3.0, 4.0),
        at(3.0, 6.0, 6.0),
    ];
    let open = seen_along(&joined(&four), DOWN);
    assert_eq!((open.profiles().len(), open.loops().count()), (1, 2));
    assert_near(open.area(), 36.0, 1e-4);
    // copies closer together than a drawing can tell apart
    let lean = Affine::turn_x(31.0).then(Affine::turn_z(17.0));
    let turned = cube(v3(5.0, 4.0, 3.0), ORIGIN).moved(lean).unwrap();
    let alone = seen_along(&turned, DOWN).area();
    for by in [1e-7, 3e-6, 2e-5, 7e-5] {
        let off = Affine::turn_z(1e-6).then(Affine::shift(v3(by, 0.3 * by, 9.0)));
        let copy = turned.moved(off).unwrap();
        let both = seen_along(&joined(&[turned.clone(), copy]), DOWN);
        assert_near(both.area(), alone, 0.01);
        assert_eq!(both.loops().count(), 1, "{by}");
    }
}

#[test]
fn a_part_fits_straight_into_a_pocket_of_its_shadow() {
    // leaning, so that nothing of it is upright
    let round = cylinder(3.0, 8.0, RoundOptions::default()).unwrap();
    let part = cube(v3(12.0, 3.0, 3.0), ORIGIN).union(&round).unwrap();
    let lean = Affine::turn_x(50.0).then(Affine::turn_z(20.0));
    let part = part.moved(lean).unwrap();
    let low = part.bounds().low.z;
    let solid = cube(v3(30.0, 30.0, 30.0), v3(0.0, 0.0, low + 14.0));
    let floor = Plane::named(PlaneName::Xy, low).unwrap();
    let seen = part.shadow(floor).unwrap().drawing().clone();
    let pocket = |gap: f64| {
        let wider = seen.offset(gap, CornerJoin::default()).unwrap();
        let tool = wider.clone().on(floor).extrude(40.0, Tolerance::STANDARD);
        (solid.cut(&tool.unwrap()).unwrap(), wider.area())
    };
    let (tray, open) = pocket(0.2);
    assert_near(tray.volume(), 27000.0 - 29.0 * open, 0.3);
    // it goes in and has room on all sides at every height
    let lifted = |by: f64| part.moved(Affine::shift(v3(0.0, 0.0, by))).unwrap();
    for lift in [0.01, 5.0, 15.0] {
        let shared = tray.intersect(&lifted(lift)).unwrap_err();
        assert_eq!(shared.kind, ShapeErrorKind::Nothing);
    }
    // a hair less than its shadow does not take it
    let shared = pocket(-0.05).0.intersect(&lifted(0.01)).unwrap();
    assert!(shared.volume() > 0.0);
}

#[test]
fn parts_that_stand_above_each_other_a_little_apart_keep_their_whole_shadow() {
    // each block is 0.000019 mm farther than the one below it, which is closer than corners are told
    // apart
    let row = (0..80).map(f64::from).map(|i| {
        let corner = v3(0.000_019 * i, 0.0, 2.0 * i);
        block(v3(5.0, 4.0, 1.0), BoxPosition::Corner(corner)).unwrap()
    });
    let row = joined(&row.collect::<Vec<_>>());
    let d = seen_along(&row, DOWN);
    // on a plane that faces up x runs along the drawing or across it
    let long = d.bounds().width().max(d.bounds().height());
    assert_near(long, 5.001_501, 2e-4);
    assert_near(d.area(), 20.006_004, 1e-3);
    // a row that is this close in one drawing is refused and not pulled together
    let copies = (0..4).map(f64::from).map(|i| {
        let corner = RectanglePosition::Corner(v2(0.000_019 * i, 0.0));
        Loop::rectangle(5.0, 4.0, corner).unwrap()
    });
    let drifts = Drawing::filled(&copies.collect::<Vec<_>>());
    assert_eq!(drifts.unwrap_err().kind, ShapeErrorKind::Unclear);
}

#[test]
fn many_equal_parts_cast_one_shadow() {
    // the second pile is a little longer with each block
    for more in [0.0, 0.01] {
        let pile = (0..60).map(f64::from).map(|i| {
            let size = v3(5.0 + more * i, 4.0, 1.0);
            block(size, BoxPosition::Corner(v3(0.0, 0.0, 2.0 * i))).unwrap()
        });
        let d = seen_along(&joined(&pile.collect::<Vec<_>>()), DOWN);
        assert_near(d.area(), 4.0 * (5.0 + 59.0 * more), 1e-6);
        assert_eq!(d.loops().next().unwrap().curves().len(), 4);
    }
}
