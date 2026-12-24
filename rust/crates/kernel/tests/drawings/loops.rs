use bloodcad_kernel::Excess;

use crate::*;

fn sorted(loops: &[Loop]) -> Made {
    Drawing::from_loops(loops, FillRule::EvenOdd)
}

#[test]
fn loose_loops_find_their_holes() {
    let d = sorted(&[2.0, 8.0, 4.0, 6.0].map(circle)).unwrap();
    assert_eq!(d.profiles().len(), 2);
    assert_near(d.area(), (64.0 - 36.0 + 16.0 - 4.0) * PI, 1e-9);
    assert_eq!(d.side_of(v2(7.0, 0.0)), PointSide::Inside);
    assert_eq!(d.side_of(v2(5.0, 0.0)), PointSide::Outside);
    assert_eq!(d.side_of(v2(0.0, 6.0)), PointSide::OnEdge);
    assert_eq!(d.side_of(v2(0.0, 0.0)), PointSide::Outside);
    assert_near(d.bounds().high().x - d.bounds().low().x, 16.0, 1e-12);
    assert_refused(sorted(&[]), ShapeErrorKind::Nothing);
    let crossed = [
        circle(2.0),
        circle(2.0).moved(Affine2::shift(1.0, 0.0)).unwrap(),
    ];
    assert_refused(sorted(&crossed), ShapeErrorKind::Touching);
    // the same loops as a font means them
    assert_near(
        Drawing::filled(&crossed).unwrap().area(),
        8.0 * PI - lens(2.0, 2.0, 1.0),
        1e-9,
    );
}

#[test]
fn a_star_that_crosses_itself_is_filled_in_the_middle() {
    let tips: Vec<V2> = (0..5)
        .map(|i| toward(90.0 + 144.0 * f64::from(i)) * 5.0)
        .collect();
    let five = Drawing::filled(&[Loop::polygon(&tips).unwrap()]).unwrap();
    let rad = PI / 180.0;
    let inner = 5.0 * trig::cos(72.0 * rad) / trig::cos(36.0 * rad);
    assert_near(five.area(), 25.0 * inner * trig::sin(36.0 * rad), 1e-9);
}

#[test]
fn a_letter_in_a_letter_changes_nothing_under_the_rule_of_fonts() {
    let ring = [circle(8.0), circle(5.0)];
    // the smaller loop runs the same way as the larger one, so it has material on both sides
    let same = Drawing::from_loops(&ring, FillRule::NonZero).unwrap();
    assert_eq!(same.loops().count(), 1);
    assert_near(same.area(), 64.0 * PI, 1e-9);
    let other = sorted(&ring).unwrap();
    assert_near(other.area(), 39.0 * PI, 1e-9);
}

#[test]
fn drawings_know_their_distance() {
    let small = plate(2.0, 2.0);
    assert_near(small.distance(&disc(1.0, 5.0, 0.0)).unwrap(), 3.0, 1e-9);
    assert_eq!(small.distance(&disc(1.0, 1.0, 0.0)).unwrap(), 0.0);
    // a disc inside the plate counts wherever it comes in the list
    let apart = disc(1.0, 20.0, 0.0).join(&disc(1.0, 0.0, 0.0)).unwrap();
    let around = plate(6.0, 6.0);
    assert_eq!(apart.distance(&around).unwrap(), 0.0);
    assert_eq!(around.distance(&apart).unwrap(), 0.0);
    // a disc in the window of a frame lies apart from it
    let frame = around.cut(&plate(5.0, 5.0)).unwrap();
    assert_near(frame.distance(&disc(1.0, 0.0, 0.0)).unwrap(), 1.5, 1e-9);
}

#[test]
fn discs_that_hardly_overlap_have_no_distance() {
    let cases = [
        (1.0, 1.5e-5),
        (50.0, 5e-6),
        (500.0, 1.5e-5),
        (500.0, 3e-5),
        (2000.0, 3e-5),
        (500.0, 0.0),
        (50.0, 0.01),
    ];
    for (r, deep) in cases {
        let a = disc(r, 0.0, 0.0).moved(Affine2::turn(20.0)).unwrap();
        let beside = |x: f64| {
            let m = Affine2::turn(31.0).then(Affine2::shift(x, 0.0));
            disc(r, 0.0, 0.0).moved(m).unwrap()
        };
        assert_eq!(a.distance(&beside(2.0 * r - deep)).unwrap(), 0.0);
        // what is left between them counts from where a solid could show it
        let left = a.distance(&beside(2.0 * r + 0.001)).unwrap();
        assert_near(left, 0.001, 1e-7 * r.max(1.0));
    }
}

#[test]
fn loose_loops_may_lie_closer_than_the_chord() {
    let inner = circle(4.997).moved(Affine2::turn(3.0)).unwrap();
    let ring = sorted(&[circle(5.0), inner]).unwrap();
    assert_eq!(ring.profiles().len(), 1);
    assert_near(ring.area(), PI * (25.0 - 4.997 * 4.997), 1e-9);
    assert_near(ring.as_arcs(0.001, 1000).unwrap().area(), ring.area(), 1e-9);
    // loops that really cross or touch are still found, with their place
    let hole = circle(1.0).moved(Affine2::turn(2.0)).unwrap();
    for (x, off) in [(49.0001, 0.02), (49.0, 0.01)] {
        let out = hole.moved(Affine2::shift(x, 0.0)).unwrap();
        let at = refused_at(sorted(&[circle(50.0), out]), ShapeErrorKind::Touching);
        assert!((at - v2(50.0, 0.0)).len() < off, "{at:?}");
    }
    // also halfway between two corners of the facets, where those stay apart
    for (far, is_apart) in [(9.999, false), (10.0, false), (10.0001, true)] {
        let way = toward(3.0) * far;
        let beside = circle(5.0).moved(Affine2::shift(way.x, way.y)).unwrap();
        let made = sorted(&[circle(5.0), beside]);
        if is_apart {
            assert_eq!(made.unwrap().profiles().len(), 2);
        } else {
            assert_refused(made, ShapeErrorKind::Touching);
        }
    }
}

#[test]
fn a_loop_between_an_arc_and_its_facet_lies_inside() {
    for k in 0..157 {
        let at = toward(360.0 / 157.0 * (f64::from(k) + 0.5));
        for (far, profiles, more) in [(49.995, 1, -4e-6), (50.005, 2, 4e-6)] {
            let place = Affine2::shift(at.x * far, at.y * far);
            let dot = circle(0.002).moved(place).unwrap();
            let d = sorted(&[dot, circle(50.0)]).unwrap();
            assert_eq!((d.profiles().len(), d.loops().count()), (profiles, 2));
            assert_near(d.area(), PI * (2500.0 + more), 1e-9);
        }
    }
}

#[test]
fn many_rings_around_each_other_become_a_target() {
    let rings: Vec<Loop> = (0..200).map(|i| circle(5.0 + 0.5 * f64::from(i))).collect();
    let target = sorted(&rings).unwrap();
    assert_eq!(target.profiles().len(), 100);
    // each ring from r - 0.5 to r has an area of pi (r - 0.25)
    let sum: f64 = (0..100).map(|i| PI * (5.25 + f64::from(i))).sum();
    assert_near(target.area(), sum, 1e-6);
}

/// A square plate with `count` by `count` holes that are 3 mm wide and 4 mm apart
fn sieve(count: u32) -> Vec<Loop> {
    let wide = 4.0 * f64::from(count);
    let mut loops = vec![Loop::rectangle(wide, wide, RectanglePosition::default()).unwrap()];
    let at = |i: u32| 4.0 * f64::from(i) - wide / 2.0 + 2.0;
    for i in 0..count {
        for j in 0..count {
            let hole = circle(1.5).moved(Affine2::shift(at(i), at(j)));
            loops.push(hole.unwrap());
        }
    }
    loops
}

#[test]
fn a_sieve_with_a_thousand_holes_becomes_a_solid() {
    let d = sorted(&sieve(32)).unwrap();
    assert_eq!(d.profiles().len(), 1);
    assert_near(d.area(), 128.0 * 128.0 - 1024.0 * PI * 2.25, 1e-6);
    let ground = Plane::named(PlaneName::Xy, 0.0).unwrap();
    let coarse = Tolerance::new(0.1, 30.0).unwrap();
    let s = d.on(ground).extrude(2.0, coarse).unwrap();
    // twelve sides per hole, with their corners on the circle
    let hole = 12.0 * 2.25 * trig::sin(PI / 6.0) / 2.0;
    assert_near(s.volume(), 2.0 * (128.0 * 128.0 - 1024.0 * hole), 1e-6);
    assert_eq!(s.self_crossing().unwrap(), None);
    assert_eq!(s.euler(), 2 - 2 * 1024);
    // the walls have two triangles per side, and both ends together four per point and hole
    assert_eq!(s.triangle_count(), 4 * (1024 * 12 + 4) + 4 * 1024 - 4);
}

#[test]
fn a_drawing_with_too_many_points_says_how_many() {
    let loops = sieve(110);
    let hole = loops[1].points(Tolerance::STANDARD).unwrap().len();
    let count = 4 + 110 * 110 * hole;
    let most = 500_000;
    assert!(count > most);
    assert_refused(
        sorted(&loops),
        ShapeErrorKind::TooManyPoints(Excess { count, most }),
    );
}

#[test]
fn separate_parts_count_together_for_the_limit() {
    let far = |i: usize| 21_000.0 * i as f64;
    let discs: Vec<Loop> = (0..256)
        .map(|k| Affine2::shift(far(k / 16), far(k % 16)))
        .map(|m| circle(10_000.0).moved(m).unwrap())
        .collect();
    let count = 256 * discs[0].points(Tolerance::STANDARD).unwrap().len();
    let most = 500_000;
    assert!(count > most);
    assert_refused(
        sorted(&discs),
        ShapeErrorKind::TooManyPoints(Excess { count, most }),
    );
    // here a circle comes out of the Boolean in pieces, which need other numbers of facets
    let filled = Drawing::filled(&discs).map(|d| d.area());
    assert!(matches!(
        filled.map_err(|e| e.kind),
        Err(ShapeErrorKind::TooManyPoints(Excess { most: 500_000, .. }))
    ));
}

#[test]
fn a_strip_with_short_edges_that_lies_on_itself_is_refused() {
    // no edge of the long sides is over 0.005 mm
    let strip = |width: f64| {
        let there = (0..9).map(|i| (0.005 * f64::from(i), 0.0));
        let back = (0..9).map(|i| (0.005 * f64::from(8 - i), width));
        polygon(&there.chain(back).collect::<Vec<_>>())
    };
    let right = Affine2::shift(1.0, 0.0);
    let at = refused_at(strip(0.00001).moved(right), ShapeErrorKind::Unclear);
    assert_near(at.y, 0.0, 2e-5);
    assert!(at.x > 0.99 && at.x < 1.05);
    // edges as short along a strip that is wide enough are fine
    assert_near(strip(0.001).moved(right).unwrap().area(), 0.00004, 1e-9);
}

#[test]
fn points_along_a_loop_keep_to_its_curves() {
    let l = Loop::rounded_rectangle(10.0, 6.0, 1.0, RectanglePosition::default()).unwrap();
    let points = l.points(Tolerance::new(0.001, 5.0).unwrap()).unwrap();
    // eighteen steps of 5 degrees for each corner and one for each side
    assert_eq!(points.len(), 4 * 19);
    for &p in &points {
        assert!(l.nearest(p).distance < 1e-12);
    }
    assert_near(Loop::polygon(&points).unwrap().area(), l.area(), 0.01);
    let large = Loop::circle(1e5).unwrap();
    let refused = large.points(Tolerance::new(0.0001, 1.0).unwrap());
    assert_eq!(refused.unwrap_err().kind, ShapeErrorKind::TooFine);
}
