//! Solids cut into pieces, doubts about a Boolean and new sizes

use bloodcad_kernel::{
    BooleanDoubt, BoxPosition, Direction, ORIGIN, Plane, PlaneName, Resize, RoundOptions,
    ShapeErrorKind, Solid, block, cylinder, v3,
};

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

fn level(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// A block with a hole from top to bottom
fn drilled() -> Solid {
    let hole = RoundOptions {
        at: v3(0.0, 0.0, -10.0),
        ..RoundOptions::default()
    };
    let pin = cylinder(2.0, 20.0, hole).unwrap();
    centered(10.0, 8.0, 6.0).cut(&pin).unwrap()
}

#[test]
fn a_plane_halves_a_solid() {
    let block = drilled();
    let halves = block.halved(level(1.0)).unwrap();
    let (front, back) = (halves.front.unwrap(), halves.back.unwrap());
    assert_near(front.volume(), block.volume() / 3.0, 1e-9);
    assert_near(back.volume(), block.volume() * 2.0 / 3.0, 1e-9);
    assert_eq!((front.bounds().low.z, back.bounds().high.z), (1.0, 1.0));
    let past = block.halved(level(9.0)).unwrap();
    assert!(past.front.is_none());
    assert_near(past.back.unwrap().volume(), block.volume(), 1e-9);
}

#[test]
fn a_slanted_plane_halves_a_solid_too() {
    let slanted = Plane::facing(ORIGIN, Direction::new(v3(0.0, 1.0, 1.0)).unwrap()).unwrap();
    let halves = centered(10.0, 8.0, 6.0).halved(slanted).unwrap();
    assert_near(halves.front.unwrap().volume(), 240.0, 1e-9);
    assert_near(halves.back.unwrap().volume(), 240.0, 1e-9);
}

#[test]
fn tools_split_a_solid_into_all_of_its_pieces() {
    let bar = centered(12.0, 2.0, 2.0);
    let parts = bar
        .split_by(&[&centered(4.0, 3.0, 3.0), &cube(1.0, 0.0, 0.0, 0.0)])
        .unwrap();
    assert_eq!(parts.len(), 4);
    assert_near(parts.iter().map(Solid::volume).sum(), 48.0, 1e-9);
    let whole = bar.split_by(&[]).unwrap();
    assert!(whole.len() == 1 && whole[0].is_same_as(&bar));
}

#[test]
fn doubts_about_a_boolean_are_named() {
    let a = cube(4.0, 0.0, 0.0, 0.0);
    let small = cube(1.0, 0.0, 0.0, 0.0);
    let doubt = |p: &Solid, q: &Solid| p.boolean_doubt(q).unwrap();
    assert_eq!(doubt(&a, &cube(4.0, 1.0, 1.0, 1.0)), None);
    assert_eq!(
        doubt(&a, &cube(4.0, 9.0, 0.0, 0.0)),
        Some(BooleanDoubt::Apart)
    );
    assert_eq!(doubt(&a, &small), Some(BooleanDoubt::SecondInsideFirst));
    assert_eq!(doubt(&small, &a), Some(BooleanDoubt::FirstInsideSecond));
    assert_eq!(doubt(&a, &a), Some(BooleanDoubt::Same));
}

#[test]
fn a_solid_gets_a_new_size() {
    let b = block(v3(10.0, 8.0, 6.0), BoxPosition::Corner(ORIGIN)).unwrap();
    let size = |to: Resize| b.resized(to).unwrap().bounds().size();
    assert_eq!(size(Resize::x(20.0).and_z(3.0)), v3(20.0, 8.0, 3.0));
    assert_eq!(size(Resize::y(16.0).in_proportion()), v3(20.0, 16.0, 12.0));
    // the others follow the one that was named first
    let two = Resize::z(12.0).and_x(5.0).in_proportion();
    assert_eq!(size(two), v3(5.0, 16.0, 12.0));
    for bad in [0.0, -1.0, 1e-9, 1e9, f64::NAN] {
        let refused = b.resized(Resize::x(bad)).unwrap_err();
        assert_eq!(refused.kind, ShapeErrorKind::BadSize, "{bad}");
    }
}

#[test]
fn a_tool_that_touches_the_outside_with_its_tips_splits_nothing_else() {
    let tips = [
        v3(5.0, 0.0, 0.0),
        v3(-5.0, 0.0, 0.0),
        v3(0.0, 5.0, 0.0),
        v3(0.0, -5.0, 0.0),
        v3(0.0, 0.0, 5.0),
        v3(0.0, 0.0, -5.0),
    ];
    let gem = Solid::hull_of_points(&tips).unwrap();
    let parts = centered(10.0, 10.0, 10.0).split_by(&[&gem]).unwrap();
    assert_eq!(parts.len(), 2);
    assert_near(parts.iter().map(Solid::volume).sum(), 1000.0, 1e-9);
}
