use bloodcad_kernel::CurveKind;

use crate::*;

#[test]
fn booleans_keep_exact_arcs() {
    let a = disc(5.0, 0.0, 0.0);
    let b = disc(3.0, 6.0, 1.0);
    let shared = lens(5.0, 3.0, 37.0_f64.sqrt());
    let both = a.join(&b).unwrap();
    assert_near(both.area(), 34.0 * PI - shared, 1e-9);
    assert_near(a.common(&b).unwrap().area(), shared, 1e-9);
    assert_near(a.cut(&b).unwrap().area(), 25.0 * PI - shared, 1e-9);
    let outline = &both.profiles()[0].loops()[0];
    assert!(outline.curves().len() >= 2);
    assert!(
        outline
            .curves()
            .iter()
            .all(|c| c.kind() == CurveKind::Circle)
    );

    // a tool inside makes a hole, one that crosses parts the plate
    let holed = plate(10.0, 4.0).cut(&disc(1.0, 2.0, 0.0)).unwrap();
    assert_eq!((holed.profiles().len(), holed.loops().count()), (1, 2));
    assert_near(holed.area(), 40.0 - PI, 1e-10);
    let parted = plate(10.0, 4.0).cut(&plate(1.0, 9.0)).unwrap();
    assert_eq!(parted.profiles().len(), 2);
    assert_near(parted.area(), 36.0, 1e-12);

    // nothing left, and nothing in common
    assert_refused(a.cut(&disc(6.0, 0.0, 0.0)), ShapeErrorKind::Nothing);
    assert_refused(a.common(&disc(1.0, 20.0, 0.0)), ShapeErrorKind::Nothing);
}

#[test]
fn a_frame_with_screw_holes_has_the_area_of_its_parts() {
    let plate = plate(60.0, 40.0)
        .cut_corners(CornerCut::Round(6.0), |_| true)
        .unwrap();
    let window = plate.offset(-5.0, CornerJoin::Round).unwrap();
    let ring = plate.cut(&window).unwrap();
    let places = [(27.5, 0.0), (-27.5, 0.0), (0.0, 17.5), (0.0, -17.5)];
    let holes = disc(1.6, 0.0, 0.0)
        .copies(&places.map(|(x, y)| Affine2::shift(x, y)))
        .unwrap();
    let made = ring.cut(&holes).unwrap();
    let wanted = 2400.0 - (4.0 - PI) * 36.0 - (1500.0 - (4.0 - PI)) - 4.0 * PI * 2.56;
    assert_near(made.area(), wanted, 1e-9);
    assert_eq!(made.loops().count(), 6);
    let s = raised(&made, 2.0);
    assert_near(s.volume(), 2.0 * wanted, 1.0);
    assert_sound(&s);
}

#[test]
fn edges_on_each_other_join_vanish_or_are_refused() {
    let a = plate(4.0, 2.0);
    let beside = plate_at(4.0, 0.0, 4.0, 2.0);
    let bar = a.join(&beside).unwrap();
    assert_near(bar.area(), 16.0, 1e-12);
    assert_eq!(bar.profiles()[0].loops()[0].curves().len(), 4);
    assert_near(a.join(&a).unwrap().area(), 8.0, 1e-12);
    assert_near(a.common(&a).unwrap().area(), 8.0, 1e-12);
    assert_refused(a.cut(&a), ShapeErrorKind::Nothing);
    assert_refused(a.common(&beside), ShapeErrorKind::Nothing);
    assert_near(a.cut(&beside).unwrap().area(), 8.0, 1e-12);

    let round = disc(3.0, 0.0, 0.0);
    let turned = round.moved(Affine2::turn(33.0)).unwrap();
    assert_near(round.join(&turned).unwrap().area(), 9.0 * PI, 1e-9);
    assert_refused(round.cut(&turned), ShapeErrorKind::Nothing);

    // corner on corner, and circles that touch
    let corner = refused_at(
        a.join(&plate_at(4.0, 2.0, 4.0, 2.0)),
        ShapeErrorKind::Touching,
    );
    assert!((corner - v2(2.0, 1.0)).len() <= 2e-5);
    assert_refused(round.join(&disc(2.0, 5.0, 0.0)), ShapeErrorKind::Touching);
    assert_refused(round.cut(&disc(1.0, 2.0, 0.0)), ShapeErrorKind::Touching);
}

#[test]
fn tiny_holes_and_slots_stay() {
    let plate = plate(10.0, 10.0);
    for r in [0.00004, 0.0001, 0.001] {
        let left = plate.cut(&disc(r, 0.0, 0.0)).unwrap();
        assert_eq!(left.loops().count(), 2);
        assert_near(left.area(), 100.0 - PI * r * r, 1e-12);
    }
    let slotted = plate.cut(&plate_at(0.0, 0.0, 5.0, 0.0001)).unwrap();
    let pierced = plate.cut(&disc(0.0001, 0.0, 0.0)).unwrap();
    for d in [&slotted, &pierced] {
        assert_eq!(d.loops().count(), 2);
        assert!(d.area() < 100.0);
        // a hole that both drawings have stays too
        for both in [d.join(d).unwrap(), d.common(d).unwrap()] {
            assert_eq!(both.loops().count(), 2);
            assert_near(both.area(), d.area(), 1e-12);
        }
    }
    // of two slots in one line, the join keeps what both have and the common part what either has
    let short = plate.cut(&plate_at(0.0, 0.0, 3.0, 0.0001)).unwrap();
    assert_near(slotted.join(&short).unwrap().area(), 100.0 - 0.0003, 1e-12);
    assert_near(
        slotted.common(&short).unwrap().area(),
        100.0 - 0.0005,
        1e-12,
    );
}

#[test]
fn a_strip_that_closes_when_its_corners_are_joined_is_refused_with_its_place() {
    // a plate with a round corner stands a little over the side of another one, which is cut away
    let other = polygon(&[(1.5, 1.0), (4.5, 1.0), (4.5, 2.5), (1.5, 2.5)]);
    let mut refused = 0;
    for i in 0..24 {
        let top = 2.5 + 0.00002 + 0.000002 * f64::from(i);
        let mut plate = Path::start(v2(0.0, 0.0)).unwrap();
        let slant = 0.625 * std::f64::consts::FRAC_1_SQRT_2;
        plate.line_to(v2(3.0, 0.0)).unwrap();
        plate.line_to(v2(3.0, top - 0.625)).unwrap();
        let middle = v2(2.375 + slant, top - 0.625 + slant);
        plate.arc_through(middle, v2(2.375, top)).unwrap();
        plate.line_to(v2(0.0, top)).unwrap();
        match drawn(plate.close().unwrap()).cut(&other) {
            Ok(left) => {
                assert_near(raised(&left, 5.0).volume(), 5.0 * left.area(), 0.01);
            }
            made => {
                refused += 1;
                let at = refused_at(made, ShapeErrorKind::Unclear);
                assert_near(at.y, 2.5, 1e-4);
                assert!(at.x > 1.5 && at.x < 2.4);
            }
        }
    }
    assert!(refused > 0 && refused < 12, "{refused} of 24 were refused");
}

/// A small generator, so that every seed gives its own shapes
struct Rolls(u64);

impl Rolls {
    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 = (self.0 * 48271) % 2_147_483_647;
        low + (high - low) * self.0 as f64 / 2_147_483_647.0
    }

    /// A blob around the origin out of lines, arcs and Beziers
    fn blob(&mut self) -> Drawing {
        let corners: Vec<V2> = (0..7)
            .map(|i| toward(360.0 * f64::from(i) / 7.0) * self.between(3.0, 7.0))
            .collect();
        let mut p = Path::start(corners[0]).unwrap();
        for i in 1..=corners.len() {
            let to = corners[i % corners.len()];
            match i % 3 {
                0 => p.line_to(to).unwrap(),
                1 => p.bulge_arc_to(to, self.between(-0.2, 0.4)).unwrap(),
                _ => {
                    let start = p.place();
                    let way = to - start;
                    let out = v2(way.y, -way.x) * self.between(-0.1, 0.4);
                    let (a, b) = (start + way * 0.3 + out, start + way * 0.7 + out * 0.5);
                    p.cubic_to(a, b, to).unwrap()
                }
            };
        }
        drawn(p.close().unwrap())
    }
}

fn holds(made: &Made, p: V2) -> bool {
    match made {
        Ok(d) => d.side_of(p) == PointSide::Inside,
        Err(e) => {
            assert_eq!(e.kind, ShapeErrorKind::Nothing);
            false
        }
    }
}

#[test]
fn random_points_agree_with_booleans_and_offsets() {
    for seed in 0..20 {
        let mut r = Rolls(seed * 7919 + 101);
        for _ in 0..6 {
            let a = r.blob();
            let b = r.blob();
            let turn = Affine2::turn(r.between(0.0, 360.0));
            let shift = Affine2::shift(r.between(-6.0, 6.0), r.between(-6.0, 6.0));
            let b = b.moved(turn.then(shift)).unwrap();
            let joined = Ok(a.join(&b).unwrap());
            let (less, shared) = (a.cut(&b), a.common(&b));
            let grown = Ok(a.offset(0.8, CornerJoin::Round).unwrap());
            let shrunk = a.offset(-0.8, CornerJoin::Round);
            for _ in 0..60 {
                let p = v2(r.between(-12.0, 12.0), r.between(-12.0, 12.0));
                let in_a = a.side_of(p) == PointSide::Inside;
                let in_b = b.side_of(p) == PointSide::Inside;
                assert_eq!(holds(&joined, p), in_a || in_b);
                assert_eq!(holds(&less, p), in_a && !in_b);
                assert_eq!(holds(&shared, p), in_a && in_b);
                let gap = a.profiles()[0].loops()[0].nearest(p).distance;
                if (gap - 0.8).abs() < 1e-3 {
                    continue;
                }
                assert_eq!(holds(&grown, p), in_a || gap < 0.8);
                assert_eq!(holds(&shrunk, p), in_a && gap > 0.8);
            }
        }
    }
}
