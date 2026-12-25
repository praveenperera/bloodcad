use crate::*;

const ROUND: CornerJoin = CornerJoin::Round;

fn area(d: &Drawing, by: f64, join: CornerJoin) -> f64 {
    d.offset(by, join).unwrap().area()
}

#[test]
fn offsets_have_the_areas_of_steiners_formula() {
    let d = plate(10.0, 6.0);
    assert_near(area(&d, 1.0, ROUND), 60.0 + 32.0 + PI, 1e-9);
    assert_near(area(&d, 1.0, CornerJoin::Miter), 96.0, 1e-9);
    assert_near(area(&d, 1.0, CornerJoin::Bevel), 60.0 + 32.0 + 2.0, 1e-9);
    assert_near(area(&d, -1.0, ROUND), 32.0, 1e-9);
    // corners as round as the offset come out sharp, and rounder ones stay round
    let soft = d.cut_corners(CornerCut::Round(2.0), |_| true).unwrap();
    assert_near(area(&soft, -2.0, ROUND), 12.0, 1e-9);
    assert_near(area(&soft, -2.5, ROUND), 5.0, 1e-9);
    let wanted = 10.8 * 6.8 - (4.0 - PI) * 2.4 * 2.4;
    assert_near(area(&soft, 0.4, ROUND), wanted, 1e-9);
    // holes move the other way
    let ring = d.cut(&disc(1.0, 0.0, 0.0)).unwrap();
    assert_near(area(&ring, -0.5, ROUND), 45.0 - 2.25 * PI, 1e-9);
    assert_near(area(&ring, 1.5, CornerJoin::Miter), 13.0 * 9.0, 1e-9);
    assert_refused(d.offset(-3.0, ROUND), ShapeErrorKind::Nothing);
    assert_refused(d.offset(-1e-5, ROUND), ShapeErrorKind::BadSize);
    assert_refused(d.offset(f64::NAN, ROUND), ShapeErrorKind::OutOfReach);
    // an ellipse grows by perimeter * r + pi r²
    let e = Loop::ellipse(5.0, 3.0).unwrap();
    let wanted = e.area() + e.length() + PI;
    assert_near(area(&drawn(e), 1.0, ROUND), wanted, 0.004);
}

#[test]
fn a_dumbbell_parts_at_its_bridge_and_grows_together_again() {
    let ends = [
        plate(4.0, 4.0),
        plate_at(5.0, 0.0, 10.0, 1.0),
        plate_at(10.0, 0.0, 4.0, 4.0),
    ];
    let bones = Drawing::join_all(&ends.each_ref()).unwrap();
    let two = bones.offset(-0.6, ROUND).unwrap();
    // material reaches into the mouth of the bridge, between arcs around its two corners
    let under = (0.5 * 0.11_f64.sqrt() + 0.36 * trig::asin(0.5 / 0.6)) / 2.0;
    assert_eq!(two.profiles().len(), 2);
    assert_near(two.area(), 2.0 * (2.8 * 2.8 + 2.0 * (0.3 - under)), 1e-9);
    assert_eq!(two.offset(4.0, ROUND).unwrap().profiles().len(), 1);
}

#[test]
fn a_large_drawing_of_arcs_says_when_it_has_too_many() {
    let places: Vec<Affine2> = (0..52 * 52)
        .map(|k| (f64::from(k / 52), f64::from(k % 52)))
        .map(|(i, j)| Affine2::shift(1.9 * (i - 25.5), 1.9 * (j - 25.5)))
        .collect();
    let holes = plate(1.5, 1.5).copies(&places).unwrap();
    let grid = plate(100.0, 100.0).cut(&holes).unwrap();
    let count = 4 * 52 * 52 + 4;
    let arcs = grid.as_arcs(0.001, 1_000_000).unwrap();
    assert_eq!(arcs.loops().count(), 52 * 52 + 1);
    assert_refused(
        grid.as_arcs(0.001, 10_000),
        ShapeErrorKind::TooManyPoints(feruscad_kernel::Excess {
            count,
            most: 10_000,
        }),
    );
}

/// The farthest that points of the first drawing lie from the edges of the second
fn farthest(a: &Drawing, b: &Drawing) -> f64 {
    let points = a.loops().flat_map(Loop::curves);
    let points = points.flat_map(|c| (0..=40).map(|i| c.at(f64::from(i) / 40.0)));
    let gap = |p: V2| {
        let gaps = b.loops().map(|l| l.nearest(p).distance);
        gaps.fold(f64::INFINITY, f64::min)
    };
    points.map(gap).fold(0.0, f64::max)
}

#[test]
fn a_nearly_straight_side_stays_within_the_fit() {
    let side = |rise: f64| {
        let mut p = Path::start(v2(0.0, 0.0)).unwrap();
        p.line_to(v2(200.0, 0.0)).unwrap();
        p.cubic_to(v2(260.0, 0.0), v2(330.0, rise / 2.0), v2(400.0, rise))
            .unwrap();
        p.line_to(v2(400.0, 10.0)).unwrap();
        p.line_to(v2(0.0, 10.0)).unwrap();
        Drawing::filled(&[p.close().unwrap()]).unwrap()
    };
    // the radii go from 2e5 to 1e10 mm
    for rise in [0.1, 0.02, 5e-3, 1e-3, 1e-4, 1e-6] {
        let d = side(rise);
        for fit in [1e-4, 1e-3, 0.1] {
            let arcs = d.as_arcs(fit, 10_000).unwrap();
            assert!(
                arcs.loops()
                    .flat_map(Loop::curves)
                    .all(|c| !matches!(c, feruscad_kernel::Curve::Bezier { .. }))
            );
            let off = farthest(&arcs, &d).max(farthest(&d, &arcs));
            assert!(off <= fit, "{off} with a rise of {rise} and a fit of {fit}");
            // the arcs can be taken again
            for l in arcs.loops() {
                Loop::from_curves(l.curves()).unwrap();
            }
        }
        assert_eq!(d.thin_parts(0.5).unwrap().len(), 0);
        let grown = d.offset(1.0, ROUND).unwrap().area();
        assert_near(grown, d.area() + d.edge_length() + PI, 0.05);
    }
}

#[test]
fn a_distance_of_zero_changes_nothing() {
    let oval = drawn(Loop::ellipse(4.0, 2.0).unwrap());
    let oval = oval.moved(Affine2::shift(5.0, 0.0)).unwrap();
    let d = plate(10.0, 6.0).join(&oval).unwrap();
    // what is left of 0.3 - 3 * 0.1 is no size either
    for zero in [0.0, -0.0, 0.3 - 3.0 * 0.1] {
        for join in [ROUND, CornerJoin::Miter, CornerJoin::Bevel] {
            assert_eq!(d.offset(zero, join).unwrap(), d);
        }
        for cut in [
            CornerCut::Round(zero),
            CornerCut::Bevel(zero),
            CornerCut::Dogbone(zero),
        ] {
            assert_eq!(d.cut_corners(cut, |_| true).unwrap(), d);
        }
    }
    assert_refused(d.offset(1e-6, ROUND), ShapeErrorKind::BadSize);
}

#[test]
fn the_offset_of_a_spline_keeps_its_distance() {
    let mut p = Path::start(v2(0.0, 0.0)).unwrap();
    p.line_to(v2(4.0, 0.0)).unwrap();
    p.tangent_arc_to(v2(4.0, 2.0)).unwrap();
    p.cubic_to(v2(3.0, 3.0), v2(1.0, 3.0), v2(0.0, 0.0))
        .unwrap();
    let l = p.close().unwrap();
    let grown = drawn(l.clone()).offset(0.5, ROUND).unwrap();
    for c in grown.loops().flat_map(Loop::curves) {
        for t in [0.0, 0.4, 0.5, 1.0] {
            assert_near(l.nearest(c.at(t)).distance, 0.5, 1e-4);
        }
    }
}

/// More curves than any of these drawings needs
const MOST: usize = 10_000;

fn oval(rx: f64, ry: f64) -> Drawing {
    drawn(Loop::ellipse(rx, ry).unwrap())
}

fn curve_count(d: &Drawing) -> usize {
    d.loops().map(|l| l.curves().len()).sum()
}

#[test]
fn a_drawing_can_do_with_lines_and_arcs() {
    let e = oval(5.0, 3.0).cut(&oval(2.0, 1.0)).unwrap();
    for fit in [0.1, 0.001] {
        let arcs = e.as_arcs(fit, MOST).unwrap();
        assert!(farthest(&arcs, &e) <= fit);
        for l in arcs.loops() {
            let curves = l.curves();
            for (i, c) in curves.iter().enumerate() {
                assert_eq!(c.kind(), feruscad_kernel::CurveKind::Circle);
                // no corner between two arcs
                let next = curves[(i + 1) % curves.len()];
                assert!((c.heading(1.0) - next.heading(0.0)).len() < 1e-6);
            }
        }
        assert_near(arcs.area(), e.area(), fit * e.edge_length());
    }
    let first = |fit| {
        let arcs = e.as_arcs(fit, MOST).unwrap();
        arcs.loops().next().unwrap().curves().len()
    };
    assert!(first(0.1) < first(0.001));
    let count = curve_count(&e.as_arcs(0.001, MOST).unwrap());
    assert_eq!(e.as_arcs(0.001, count).unwrap().loops().count(), 2);
    let most = count - 1;
    assert_refused(
        e.as_arcs(0.001, most),
        ShapeErrorKind::TooManyPoints(feruscad_kernel::Excess { count, most }),
    );
    assert_refused(e.as_arcs(0.0, MOST), ShapeErrorKind::BadSize);
}

#[test]
fn a_thin_wall_stays_one_out_of_arcs_or_is_refused() {
    // both edges of a thin wall move alike
    let thin = oval(5.0, 3.0).cut(&oval(4.99, 2.99)).unwrap();
    let wall = thin.as_arcs(0.3, MOST).unwrap();
    let [outer, inner] = wall.loops().collect::<Vec<_>>()[..] else {
        panic!("a wall has two edges");
    };
    assert_near(wall.area(), thin.area(), 1e-3);
    assert_sound(&raised(&wall, 1.0));
    let full = drawn(outer.clone());
    for c in inner.curves() {
        for k in 0..20 {
            assert_eq!(full.side_of(c.at(f64::from(k) / 20.0)), PointSide::Inside);
        }
    }
    // corners 0.0001 mm inside of the ellipse stay, and coarse arcs run past them on the wrong side
    let corners: Vec<V2> = (0..18)
        .map(|i| toward(20.0 * f64::from(i)))
        .map(|way| v2(4.9999 * way.x, 2.99994 * way.y))
        .collect();
    let hole = drawn(Loop::polygon(&corners).unwrap());
    let tight = oval(5.0, 3.0).cut(&hole).unwrap();
    assert_refused(tight.as_arcs(0.3, MOST), ShapeErrorKind::Touching);
    assert_near(
        tight.as_arcs(0.00002, MOST).unwrap().area(),
        tight.area(),
        0.001,
    );
}
