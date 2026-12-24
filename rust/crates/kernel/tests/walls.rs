//! The thinnest walls and the narrowest gaps, against arithmetic

use bloodcad_kernel::{
    Affine, Axis, BoxPosition, Direction, Loop, ORIGIN, Profile, RoundOptions, ShapeErrorKind,
    Solid, Span, Taper, Tolerance, V3, block, cylinder, extrude, trig::sin_cos_degrees, v2, v3,
};

fn cornered(size: V3, at: V3) -> Solid {
    block(size, BoxPosition::Corner(at)).unwrap()
}

fn centered(size: V3, at: V3) -> Solid {
    block(size, BoxPosition::Center(at)).unwrap()
}

fn prism(corners: &[(f64, f64)], height: f64) -> Solid {
    let corners: Vec<_> = corners.iter().map(|&(x, y)| v2(x, y)).collect();
    let profile = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    extrude(&profile, height, Tolerance::STANDARD).unwrap()
}

fn wall(s: &Solid) -> Option<f64> {
    s.thinnest_wall(Taper::STANDARD).unwrap().map(|s| s.size)
}

fn gap(s: &Solid) -> Option<f64> {
    s.narrowest_gap(Taper::STANDARD).unwrap().map(|s| s.size)
}

#[track_caller]
fn assert_near(found: Option<f64>, wanted: f64, off: f64) {
    let near = found.is_some_and(|x| (x - wanted).abs() <= off);
    assert!(near, "{found:?} instead of {wanted}");
}

#[test]
fn open_boxes_have_the_walls_and_gaps_that_they_were_made_with() {
    // turned so that no face lies along an axis
    let turn = Affine::turn(
        28.0,
        Axis {
            through: ORIGIN,
            direction: Direction::new(v3(3.0, 1.0, 2.0)).unwrap(),
        },
    );
    for t in [0.4, 1.0, 7.0] {
        let room = cornered(v3(60.0 - 2.0 * t, 40.0 - 3.0 * t, 20.0), v3(t, t, 2.0 * t));
        let tray = cornered(v3(60.0, 40.0, 20.0), ORIGIN).cut(&room).unwrap();
        for s in [tray.moved(turn).unwrap(), tray] {
            assert_near(wall(&s), t, 1e-6);
            assert_near(gap(&s), 40.0 - 3.0 * t, 1e-6);
        }
    }
    let slab = cornered(v3(400.0, 300.0, 0.4), ORIGIN);
    let Some(Span { size, from, to }) = slab.thinnest_wall(Taper::STANDARD).unwrap() else {
        panic!("a slab has a thickness");
    };
    assert_near(Some(size), 0.4, 1e-12);
    assert_near(Some((from - to).len()), 0.4, 1e-12);
    assert_eq!(slab.narrowest_gap(Taper::STANDARD), Ok(None));
}

#[test]
fn pins_holes_and_tapers_have_a_thickness_too() {
    let round = |radius, height, at| {
        let options = RoundOptions {
            at,
            centered: at != ORIGIN,
            ..RoundOptions::default()
        };
        cylinder(radius, height, options).unwrap()
    };
    let plate = centered(v3(30.0, 30.0, 4.0), ORIGIN)
        .union(&round(1.0, 12.0, ORIGIN))
        .unwrap();
    let drilled = plate.cut(&round(1.5, 20.0, v3(9.0, 0.0, 0.0))).unwrap();
    // facets lie inside the circle, so a pin measures a little less and a hole does as well
    let pin = wall(&drilled).unwrap();
    assert!(pin <= 2.0 && pin > 1.98, "{pin}");
    let hole = gap(&drilled).unwrap();
    assert!(hole <= 3.0 && hole > 2.98, "{hole}");
    let plain = plate.thinnest(Taper::STANDARD).unwrap();
    assert_eq!(plain.edge, None);
    assert_near(plain.wall.map(|s| s.size), pin, 1e-9);
}

#[test]
fn a_wedge_runs_out_to_nothing_until_it_counts_as_an_edge() {
    for (angle, wanted) in [(20.0, 0.0), (40.0, 5.0)] {
        let (s, c) = sin_cos_degrees(angle);
        let wedge = prism(&[(0.0, 0.0), (10.0, 0.0), (10.0 * c, 10.0 * s)], 5.0);
        assert_near(wall(&wedge), wanted, 1e-9);
    }
    // the bottom of the blade and of its back are flush, so the blade is no wall anywhere, and the
    // back is 4 mm thick
    let blade = prism(&[(0.0, 0.0), (30.0, 0.0), (30.0, 4.0)], 12.0)
        .union(&cornered(v3(8.0, 4.0, 12.0), v3(30.0, 0.0, 0.0)))
        .unwrap();
    let found = blade.thinnest(Taper::STANDARD).unwrap();
    let tip = found.edge.unwrap();
    assert_near(Some(tip.size), 0.0, 1e-6);
    assert_near(Some(tip.from.x), 0.0, 1e-3);
    assert_near(found.wall.map(|s| s.size), 4.0, 1e-9);
}

#[test]
fn a_gap_lies_between_two_bodies_as_well() {
    let cube = |at| centered(v3(4.0, 4.0, 4.0), at);
    let pair = cube(ORIGIN).union(&cube(v3(4.5, 1.0, 0.0))).unwrap();
    assert_near(gap(&pair), 0.5, 1e-9);
    assert_near(wall(&pair), 4.0, 1e-9);
}

#[test]
fn a_taper_is_from_0_to_80_degrees() {
    for bad in [-1.0, 80.1, 90.0, f64::NAN] {
        let refused = Taper::new(bad).map_err(|e| e.kind);
        assert_eq!(refused, Err(ShapeErrorKind::BadAngle), "{bad}");
    }
    let exact = Taper::new(0.0).unwrap();
    let slab = cornered(v3(5.0, 4.0, 3.0), ORIGIN);
    assert_near(
        slab.thinnest_wall(exact).unwrap().map(|s| s.size),
        3.0,
        1e-9,
    );
}

#[test]
fn a_span_ends_where_the_material_or_the_air_does() {
    // straight up from the first bar the way leads out through its slanted end and into the second
    // bar, whose top lies 2.2 mm above the start
    let first = prism(&[(0.0, 0.0), (20.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 12.0);
    let corners = [(28.3, -7.8), (50.0, -7.8), (50.0, 2.2), (18.3, 2.2)];
    let second = prism(&corners, 12.0);
    let both = first.union(&second).unwrap();
    assert_eq!(both.bodies().unwrap().len(), 2);
    for s in [&first, &second, &both] {
        assert_near(wall(s), 10.0, 1e-9);
    }
    // the same shape as two slots with a slanted web between them
    let mold = centered(v3(80.0, 60.0, 8.0), v3(25.0, 0.0, 6.0))
        .cut(&both)
        .unwrap();
    assert_near(gap(&mold), 10.0, 1e-9);
}
