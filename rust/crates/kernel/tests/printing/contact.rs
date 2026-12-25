//! What rests on the bed, how large sections are, and whether a part fits

use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, BedFit, HeldPoint, LayerHeight, Mesh, OverhangAngle, PrintRoom, RingOptions,
    RoundOptions, ShapeErrorKind, Solid, Tolerance, V3, cylinder, extrude, sphere, v2, v3,
};

use super::super::*;

fn kind_of<T>(made: Result<T, feruscad_kernel::ShapeError>) -> Option<ShapeErrorKind> {
    made.err().map(|e| e.kind)
}

#[test]
fn bed_contact_and_overhang_of_a_table_and_a_wedge() {
    // a slab on one leg: only the leg touches the bed, the rest of the slab hangs
    let slab = shifted(&centered(10.0, 10.0, 2.0), 0.0, 0.0, 6.0);
    let table = union(&slab, &shifted(&centered(4.0, 4.0, 5.0), 0.0, 0.0, 2.5));
    assert_near(table.bed_contact(), 16.0, 1e-9);
    assert_near(table.overhang(angle(45.0)), 84.0, 1e-9);
    // a face 60 degrees from level holds itself, and counts only for a stricter limit
    let side = polygon(&[
        v2(0.0, 0.0),
        v2(3.0, 0.0),
        v2(3.0 + 3.0_f64.sqrt(), 3.0),
        v2(0.0, 3.0),
    ]);
    let wedge = moved(
        &extrude(&side, 2.0, Tolerance::STANDARD).unwrap(),
        Affine::turn_x(90.0),
    );
    assert_near(wedge.bed_contact(), 6.0, 1e-9);
    assert_eq!(wedge.overhang(angle(45.0)), 0.0);
    assert_near(wedge.overhang(angle(70.0)), 2.0 * 12.0_f64.sqrt(), 1e-9);
}

#[test]
fn angles_and_layers_without_sense_are_refused() {
    for bad in [-1.0, 90.1, 91.0, 400.0, f64::NAN] {
        assert_eq!(
            kind_of(OverhangAngle::new(bad)),
            Some(ShapeErrorKind::BadAngle)
        );
    }
    for bad in [0.0, -1.0, 10.1, 11.0, f64::NAN] {
        assert_eq!(
            kind_of(LayerHeight::new(bad)),
            Some(ShapeErrorKind::BadSize)
        );
    }
    assert_eq!((angle(90.0).degrees(), angle(0.0).degrees()), (90.0, 0.0));
    assert_eq!(layer(10.0).mm(), 10.0);
}

#[test]
fn a_part_fits_on_the_bed_with_and_without_a_turn() {
    let room = PrintRoom::new(100.0, 80.0, 50.0).unwrap();
    let fit = |s: &Solid, margin| s.bed_fit(room, margin).unwrap();
    assert_eq!(fit(&boxed(100.0, 80.0, 50.0), 0.0), BedFit::Fits);
    assert_eq!(fit(&boxed(98.0, 80.0, 50.0), 2.0), BedFit::TooWide);
    assert_eq!(
        fit(&boxed(70.0, 95.0, 5.0), 0.0),
        BedFit::FitsTurned { degrees: 90.0 }
    );
    // a stick of 120 mm only fits across the bed, and the turned part really does
    let stick = boxed(120.0, 2.0, 1.0);
    let BedFit::FitsTurned { degrees } = fit(&stick, 0.0) else {
        panic!("it fits across the bed");
    };
    let size = moved(&stick, Affine::turn_z(degrees)).bounds().size();
    assert!(size.x <= 100.0 + 1e-6 && size.y <= 80.0 + 1e-6 && degrees > 0.0);
    assert_eq!(fit(&boxed(130.0, 2.0, 1.0), 0.0), BedFit::TooWide);
    let BedFit::TooTall { by } = fit(&boxed(10.0, 10.0, 60.0), 0.0) else {
        panic!("it is too tall");
    };
    assert_near(by, 10.0, 1e-9);
    for bad in [0.0, -5.0, f64::NAN] {
        let made = PrintRoom::new(bad, 80.0, 50.0);
        assert_eq!(kind_of(made), Some(ShapeErrorKind::BadSize));
    }
    let made = stick.bed_fit(room, -1.0);
    assert_eq!(kind_of(made), Some(ShapeErrorKind::BadSize));
}

#[test]
fn sections_and_the_first_layer_have_their_area() {
    let options = RingOptions {
        at: v3(0.0, 0.0, 10.0),
        tolerance: Tolerance::new(0.001, 2.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(10.0, options).unwrap();
    assert_eq!(ball.bed_contact(), 0.0);
    // a circle of radius sqrt(2 r h - h2)
    assert_near(ball.first_layer_area(layer(0.2)), PI * (2.0 - 0.01), 0.05);
    assert_near(ball.section_area(10.0).unwrap(), PI * 100.0, 0.3);
    assert_eq!(ball.section_area(20.5).unwrap(), 0.0);
    let pipe = cut(
        &cylinder(5.0, 8.0, RoundOptions::default()).unwrap(),
        &centered(4.0, 4.0, 20.0),
    );
    assert_near(pipe.section_area(4.0).unwrap(), pipe.bed_contact(), 1e-9);
    let far = stood(3.0, 4.0, 5.0, v3(900.0, -900.0, 0.0));
    assert_near(far.first_layer_area(layer(0.2)), 12.0, 1e-9);
    assert_near(far.section_area(0.0).unwrap(), 12.0, 1e-9);
    for bad in [f64::NAN, 2e6, f64::INFINITY] {
        assert_eq!(
            kind_of(far.section_area(bad)),
            Some(ShapeErrorKind::OutOfReach)
        );
    }
}

#[test]
fn bodies_come_apart_with_their_cavities() {
    let cube = |size: f64, x: f64| shifted(&centered(size, size, size), x, 0.0, 0.0);
    let hollow = cut(&cube(6.0, 0.0), &cube(4.0, 0.0));
    let nested = union(&union(&hollow, &cube(2.0, 0.0)), &cube(1.0, 9.0));
    let bodies = nested.bodies().unwrap();
    let mut volumes: Vec<f64> = bodies.iter().map(Solid::volume).collect();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes.len(), 3);
    for (found, wanted) in volumes.into_iter().zip([1.0, 8.0, 152.0]) {
        assert_near(found, wanted, 1e-9);
    }
    assert!(bodies.iter().all(|b| b.self_crossing().unwrap().is_none()));
    assert_eq!(cube(1.0, 0.0).bodies().unwrap().len(), 1);
}

fn as_single(p: V3) -> V3 {
    let single = |x: f64| f64::from(x as f32);
    v3(single(p.x), single(p.y), single(p.z))
}

#[test]
fn a_turned_or_rounded_part_lies_as_it_did() {
    let part = union(
        &centered(20.0, 10.0, 4.0),
        &cone_at(5.0, 0.0, 5.0, v3(0.0, 0.0, 1.0)),
    );
    let there = Affine::turn_x(33.0)
        .then(Affine::turn_z(21.0))
        .then(Affine::shift(v3(150.0, 90.0, 40.0)));
    let back = Affine::shift(v3(-150.0, -90.0, -40.0))
        .then(Affine::turn_z(-21.0))
        .then(Affine::turn_x(-33.0))
        .then(Affine::shift(v3(0.0, 0.0, 2.0)));
    let places: Vec<[V3; 3]> = moved(&part, there)
        .places()
        .map(|t| t.map(as_single))
        .collect();
    let again = moved(
        &Mesh::from_places(&places).unwrap().to_solid().unwrap(),
        back,
    );
    assert_near(again.bed_contact(), 200.0, 1e-3);
    assert_eq!(again.overhang(angle(45.0)), 0.0);
    // upside down the cone of 45 degrees holds itself, and the plate around it does not
    let over = moved(
        &again,
        Affine::turn_x(180.0).then(Affine::shift(v3(0.0, 0.0, 6.0))),
    );
    // the plate less a circle of 4 mm
    assert_near(over.overhang(angle(45.0)), 200.0 - 16.0 * PI, 0.5);
}

fn plank(x: [f64; 2], z: [f64; 2]) -> Solid {
    slab(x, [0.0, 20.0], z)
}

#[test]
fn supports_from_the_bed_hold_an_overhang_only_where_the_part_is_not_below_it() {
    // a foot from -10 to 20, a post, and a top from -40 to 20, so the top is over the bed from
    // -40 to -10
    let foot = union(
        &plank([-10.0, 20.0], [0.0, 5.0]),
        &plank([0.0, 10.0], [4.0, 31.0]),
    );
    let table = union(&foot, &plank([-40.0, 20.0], [30.0, 35.0]));
    let held = table.held_from_bed(angle(STANDARD));
    assert!(!held.is_empty());
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for HeldPoint { triangle, at } in held {
        assert!(table.triangles().any(|t| t == triangle));
        assert_near(at.z, 30.0, 1e-9);
        (low, high) = (low.min(at.x), high.max(at.x));
    }
    // a piece is 0.375 mm long at most, and its middle decides
    assert_eq!(low, -40.0);
    assert_near(high, -10.0, 0.375);
    // the rest of it hangs above the foot, and the two parts make up all that hangs
    let itself = table.overhang_above_itself(angle(STANDARD));
    assert_near(table.overhang(angle(STANDARD)), 1000.0, 1e-9);
    assert_near(itself, 400.0, 10.0);
    // nothing hangs over the bed on the other side, and a speck gets no support
    let post = plank([0.0, 10.0], [0.0, 10.0]);
    assert!(post.held_from_bed(angle(STANDARD)).is_empty());
    let speck = union(&post, &plank([0.0, 10.04], [5.0, 10.0]));
    assert!(speck.held_from_bed(angle(STANDARD)).is_empty());
}
