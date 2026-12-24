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
    let bones = Drawing::join_all(&ends).unwrap();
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
        ShapeErrorKind::TooManyPoints(bloodcad_kernel::Excess {
            count,
            most: 10_000,
        }),
    );
}
