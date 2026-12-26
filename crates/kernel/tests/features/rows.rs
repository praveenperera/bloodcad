use feruscad_kernel::{
    Affine, Direction, FeatureKind, InspectErrorKind, ORIGIN, RoundOptions, RowEnd, Solid, cone, v3,
};

use super::super::support::{around, assert_at, assert_near, shifted, stood};
use super::parts::{
    LEVEL, SLOPED, UNEVEN, UP, any, cube, drilled, funnel, joined, only, pin, rod, row_of, turned,
    without,
};

/// The front of a motor: a shaft of 5 mm with a flat, and a ring of 22 mm at its foot
fn motor_front() -> Solid {
    let shaft = pin(2.5, 20.0, v3(0.0, 0.0, 22.0))
        .cut(&cube([10.0, 10.0, 15.0], [2.0, -5.0, 30.0]))
        .unwrap();
    joined(&[
        cube([42.0, 42.0, 20.0], [-21.0, -21.0, 0.0]),
        pin(11.0, 2.0, v3(0.0, 0.0, 20.0)),
        shaft,
    ])
}

#[test]
fn each_width_of_a_shaft_is_a_boss_that_knows_the_whole_shaft_and_its_flat() {
    let s = motor_front();
    let t = s.topology().unwrap();
    let all = t.features();
    let pin = all.one(&any().bosses().with_radius(2.5)).unwrap();
    let ring = all.one(&any().bosses().with_radius(11.0)).unwrap();
    let FeatureKind::Boss { radius, height } = pin.kind() else {
        panic!("{pin}")
    };
    assert_near(radius, 2.5, 1e-9);
    assert_near(height, 20.0, 1e-9);
    for f in [pin, ring] {
        let r = f.row().unwrap();
        // from the free end down
        assert_at(r.at, v3(0.0, 0.0, 42.0), 1e-9);
        assert_at(r.axis.vector(), v3(0.0, 0.0, -1.0), 1e-9);
        assert!(!r.hollow);
        assert_eq!(r.features, [pin.number(), ring.number()]);
        assert_eq!(r.steps.len(), 2);
        assert_near(r.steps[0].from, 2.5, 1e-9);
        assert_near(r.steps[0].length, 20.0, 1e-9);
        assert_near(r.steps[1].to, 11.0, 1e-9);
        assert_near(r.length(), 22.0, 1e-9);
        assert_near(r.radius_at(19.0), 2.5, 1e-9);
        assert_near(r.radius_at(21.0), 11.0, 1e-9);
        assert_at(r.clone().turned().at, v3(0.0, 0.0, 20.0), 1e-9);
        let flats = t.flats_on(f).unwrap();
        let [flat] = flats[..] else {
            panic!("{flats:?}")
        };
        assert!(flat.whole);
        assert_near(flat.off, 2.0, 1e-9);
        assert_near(flat.from, 0.0, 1e-9);
        assert_near(flat.to, 12.0, 1e-9);
        assert_at(flat.toward.vector(), v3(1.0, 0.0, 0.0), 1e-9);
    }
    let other = stood(1.0, 1.0, 1.0);
    let foreign = other.topology().unwrap().flats_on(pin).unwrap_err();
    assert_eq!(foreign.kind, InspectErrorKind::Foreign);
}

#[test]
fn a_hole_knows_how_it_ends_and_a_cone_in_it() {
    // out of the slanted roof of a wedge, and across a pin
    let roof = around(60.0, 60.0, 30.0, v3(15.0, 15.0, 35.0));
    let block = stood(30.0, 30.0, 30.0)
        .cut(&roof.moved(Affine::turn_y(20.0)).unwrap())
        .unwrap();
    let slanted = row_of(
        &drilled(&block, v3(15.0, 15.0, 40.0), 3.0, None),
        any().holes(),
    );
    let [one, two] = slanted.ends;
    assert!(one != two && (one == RowEnd::Sloped || two == RowEnd::Sloped));
    let across = rod(3.0, 40.0, v3(-20.0, 0.0, 20.0), Direction::X);
    let s = pin(10.0, 40.0, ORIGIN).cut(&across).unwrap();
    let through_pin = row_of(&s, any().holes());
    assert_eq!(through_pin.ends, UNEVEN);
    assert_near(through_pin.length(), 20.0, 0.02);
    // one tool, so that the cone and the bore below it share their facets
    let tool = turned(&[
        [0.0, -1.0],
        [1.6, -1.0],
        [1.6, 6.4],
        [3.2, 8.0],
        [3.2, 9.0],
        [0.0, 9.0],
    ]);
    let tool = shifted(&tool, 10.0, 10.0, 0.0);
    let plate = stood(20.0, 20.0, 8.0).cut(&tool).unwrap();
    let r = row_of(&plate, any().holes());
    assert!(r.hollow && r.open.is_none() && r.core.is_none());
    assert_near(r.around, 360.0, 1e-6);
    assert_eq!(r.ends, LEVEL);
    assert_at(r.at, v3(10.0, 10.0, 8.0), 1e-6);
    assert_eq!(r.steps.len(), 2);
    assert_near(r.steps[0].from, 3.2, 1e-6);
    assert_near(r.steps[0].to, 1.6, 1e-6);
    assert_near(r.steps[0].length, 1.6, 1e-6);
    assert_near(r.steps[1].length, 6.4, 1e-6);
}

#[test]
fn a_cone_with_a_groove_all_around_it_is_two_and_the_row_knows_how_thin_it_is_there() {
    let at = v3(0.0, 0.0, 6.0);
    let groove = pin(8.0, 3.0, at).cut(&pin(1.5, 3.0, at)).unwrap();
    let s = funnel(5.0, 2.0, 15.0, ORIGIN).cut(&groove).unwrap();
    let t = s.topology().unwrap();
    let cones: Vec<_> = t
        .features()
        .iter()
        .filter_map(|f| match f.kind() {
            FeatureKind::Cone {
                from, to, height, ..
            } => Some([from, to, height]),
            _ => None,
        })
        .collect();
    assert_eq!(cones.len(), 2);
    let is_lower = |c: &[f64; 3]| {
        let off = [c[0] - 5.0, c[1] - 3.8, c[2] - 6.0];
        off.iter().all(|x| x.abs() < 1e-6)
    };
    assert!(cones.iter().any(is_lower), "{cones:?}");
    let r = row_of(&s, any().bosses().with_radius(1.5));
    assert_eq!(r.steps.len(), 3);
    assert_near(r.length(), 15.0, 1e-6);
    assert_near(r.radius_at(7.5), 1.5, 1e-6);
    // a slit along the side leaves it one
    let slit = funnel(5.0, 2.0, 15.0, ORIGIN)
        .cut(&cube([10.0, 1.0, 30.0], [-1.0, -0.5, -5.0]))
        .unwrap();
    let t = slit.topology().unwrap();
    let is_cone = |f: &&feruscad_kernel::Feature| matches!(f.kind(), FeatureKind::Cone { .. });
    assert_eq!(t.features().iter().filter(is_cone).count(), 1);
}

#[test]
fn a_whole_cone_is_found_at_its_wide_end() {
    let s = funnel(5.0, 2.0, 15.0, ORIGIN);
    let found = only(&s, any().at(ORIGIN));
    assert!(matches!(found.kind(), FeatureKind::Cone { .. }));
    assert_near(found.row().unwrap().length(), 15.0, 1e-6);
    let t = s.topology().unwrap();
    assert!(t.features().one(&any().bosses()).is_err());
}

#[test]
fn half_of_a_pointed_hole_is_open_to_its_side() {
    for (at, way) in [
        (v3(10.0, 0.0, 4.0), v3(0.0, -1.0, 0.0)),
        (v3(0.0, 10.0, 4.0), v3(-1.0, 0.0, 0.0)),
        (v3(20.0, 10.0, 4.0), v3(1.0, 0.0, 0.0)),
    ] {
        let s = stood(20.0, 20.0, 10.0)
            .cut(&funnel(0.0, 4.0, 6.0, at))
            .unwrap();
        let t = s.topology().unwrap();
        let all = t.features();
        let rows: Vec<_> = all.iter().filter_map(|f| f.row()).collect();
        assert_eq!(rows.len(), 1);
        assert_at(rows[0].open.unwrap().vector(), way, 0.02);
    }
}

#[test]
fn a_core_reaches_from_one_end_of_its_hole_to_the_other() {
    let floor = v3(0.0, 0.0, 2.0);
    let wheel = pin(15.0, 12.0, ORIGIN)
        .cut(&pin(10.0, 10.0, floor))
        .unwrap();
    for (high, core) in [(10.0, Some(4.0)), (9.2, None)] {
        let s = wheel.union(&pin(4.0, high, floor)).unwrap();
        assert_eq!(row_of(&s, any().holes().with_radius(10.0)).core, core);
    }
}

#[test]
fn a_row_counts_its_features_in_the_order_of_its_steps_from_either_end() {
    let s = joined(&[
        pin(6.0, 3.0, ORIGIN),
        funnel(6.0, 2.0, 4.0, v3(0.0, 0.0, 3.0)),
        pin(2.0, 12.0, v3(0.0, 0.0, 7.0)),
    ]);
    let t = s.topology().unwrap();
    let all = t.features();
    let number = |radius| {
        let finder = any().bosses().with_radius(radius);
        all.one(&finder).unwrap().number()
    };
    let (small, large) = (number(2.0), number(6.0));
    let cone = 6 - small - large;
    let r = all.numbered(small).unwrap().row().unwrap();
    assert_eq!(r.features, [small, cone, large]);
    assert_eq!(r.clone().turned().features, [large, cone, small]);
}

#[test]
fn a_post_on_the_flange_of_a_shaft_is_no_flat_of_the_shaft() {
    let flats = |s: &Solid, radius: f64| {
        let t = s.topology().unwrap();
        let all = t.features();
        let boss = all.one(&any().bosses().with_radius(radius)).unwrap();
        t.flats_on(boss).unwrap()
    };
    let thin = joined(&[
        around(30.0, 30.0, 5.0, v3(0.0, 0.0, -2.5)),
        pin(10.0, 2.0, ORIGIN),
        pin(2.5, 20.0, v3(0.0, 0.0, 2.0)),
        cube([2.0, 2.0, 7.0], [5.0, -1.0, 2.0]),
    ]);
    assert_eq!(flats(&thin, 2.5), []);
    // a flat over both widths of a shaft is one
    let both = joined(&[pin(10.0, 2.0, ORIGIN), pin(9.0, 20.0, v3(0.0, 0.0, 2.0))])
        .cut(&cube([10.0, 40.0, 40.0], [-18.0, -20.0, 0.0]))
        .unwrap();
    let found = flats(&both, 9.0);
    assert_eq!(found.len(), 1);
    assert_near(found[0].off, 8.0, 1e-6);
    assert_near(found[0].to - found[0].from, 22.0, 1e-6);
}

#[test]
fn a_whole_hole_in_a_seat_that_is_open_to_one_side_is_still_a_hole() {
    let s = without(
        &stood(40.0, 40.0, 10.0),
        &[
            pin(11.0, 10.0, v3(20.0, 1.7, 5.0)),
            pin(1.5, 20.0, v3(20.0, 1.7, -5.0)),
        ],
    );
    let r = row_of(&s, any().holes());
    assert!(r.open.is_none());
    assert_eq!(r.steps.len(), 2);
}

#[test]
fn a_hole_through_a_thin_plate_that_leans_is_as_deep_as_the_plate_there() {
    let lean = 2.0f64.sqrt();
    let plate = around(30.0, 30.0, 0.1, ORIGIN)
        .moved(Affine::turn_y(45.0))
        .unwrap();
    let s = plate.cut(&pin(2.0, 40.0, v3(0.0, 0.0, -20.0))).unwrap();
    let hole = only(&s, any().holes());
    let FeatureKind::Hole { depth, .. } = hole.kind() else {
        panic!("{hole}")
    };
    // and not as its rim is high
    assert_near(depth, 0.1 * lean, 1e-6);
    let r = hole.row().unwrap();
    assert_near(r.length(), 0.1 * lean, 1e-6);
    assert_eq!(r.ends, SLOPED);
    assert_near(r.at.z.abs(), 0.05 * lean, 1e-6);
    assert!(hole.axis().unwrap().vector().dot(UP.vector()).abs() > 0.999);
}

#[test]
fn the_list_of_all_rows_has_each_once_with_its_flats() {
    let s = motor_front();
    let t = s.topology().unwrap();
    let all = t.features();
    let shaft = all.one(&any().bosses().with_radius(2.5)).unwrap();
    assert_eq!(all.rows(), [shaft.row().unwrap().clone()]);
    let flats = t.flats_along(&all.rows()[0]);
    assert_eq!(flats, t.flats_on(shaft).unwrap());
    assert_eq!(flats.len(), 1);

    let s = drilled(&stood(30.0, 30.0, 30.0), v3(15.0, 15.0, 30.0), 3.0, None);
    let t = s.topology().unwrap();
    let all = t.features();
    assert_eq!(all.rows().len(), 1);
    assert!(all.rows()[0].hollow && t.flats_along(&all.rows()[0]).is_empty());

    // a pin with a cone at its end is two features and one row
    let tip = cone(5.0, 4.0, 1.0, RoundOptions::default()).unwrap();
    let s = joined(&[pin(5.0, 19.0, ORIGIN), shifted(&tip, 0.0, 0.0, 19.0)]);
    let t = s.topology().unwrap();
    let all = t.features();
    assert_eq!(all.len(), 2);
    let [row] = all.rows() else {
        panic!("{:?}", all.rows())
    };
    assert_eq!(row.steps.len(), 2);
}
