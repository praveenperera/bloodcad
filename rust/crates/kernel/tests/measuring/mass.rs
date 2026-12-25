use std::f64::consts::PI;

use feruscad_kernel::{
    Affine, Axis, BoxPosition, Direction, FaceFinder, InspectErrorKind, MaterialDensity, ORIGIN,
    RingOptions, RoundOptions, Tolerance, V3, VolumeProps, block, cone, sphere,
    trig::sin_cos_degrees, v3,
};

use crate::support::{around, assert_at, assert_near, shifted, stood};

fn finely(chord: f64, degrees: f64) -> RoundOptions {
    RoundOptions {
        tolerance: Tolerance::new(chord, degrees).unwrap(),
        ..RoundOptions::default()
    }
}

#[test]
fn inertia_center_and_weight_match_the_formulas() {
    for at in [ORIGIN, v3(300.0, -200.0, 100.0)] {
        let p = around(2.0, 3.0, 4.0, at).volume_props();
        assert_near(p.volume, 24.0, 1e-9);
        assert_at(p.center, at, 1e-10);
        let i = p.inertia;
        for (found, wanted) in [
            (i.xx, 50.0),
            (i.yy, 40.0),
            (i.zz, 26.0),
            (i.xy, 0.0),
            (i.xz, 0.0),
            (i.yz, 0.0),
        ] {
            assert_near(found, wanted, 1e-8);
        }
        // moving the axis by 5 adds the volume times 25
        let beside = Axis {
            through: at + v3(3.0, 4.0, 9.0),
            direction: Direction::Z,
        };
        assert_near(p.inertia_around(beside), 26.0 + 24.0 * 25.0, 1e-7);
    }
    let turned = stood(2.0, 3.0, 4.0).moved(Affine::turn_z(30.0)).unwrap();
    let i = turned.volume_props().inertia;
    assert_near(i.zz, 26.0, 1e-9);
    assert_near(i.xy.abs(), 10.0 * sin_cos_degrees(60.0).0 / 2.0, 1e-9);
    let fine = RingOptions {
        tolerance: Tolerance::new(0.001, 2.0).unwrap(),
        ..RingOptions::default()
    };
    let ball = sphere(10.0, fine).unwrap().volume_props();
    let exact = 4.0 / 3.0 * PI * 1000.0;
    assert_near(ball.volume / exact, 1.0, 1e-3);
    assert_near(ball.inertia.xx / (exact * 40.0), 1.0, 2e-3);
    let cube = stood(10.0, 10.0, 10.0).volume_props();
    assert_near(cube.grams(MaterialDensity::new(1.24).unwrap()), 1.24, 1e-12);
    for bad in [0.0, -1.0, f64::NAN, 100.1] {
        let kind = MaterialDensity::new(bad).unwrap_err().kind;
        assert_eq!(kind, InspectErrorKind::BadNumber, "{bad}");
    }
}

#[test]
fn several_parts_weigh_as_one_body() {
    let whole = stood(6.0, 3.0, 4.0).volume_props();
    let halves = [
        stood(2.0, 3.0, 4.0),
        shifted(&stood(4.0, 3.0, 4.0), 2.0, 0.0, 0.0),
    ];
    let both = VolumeProps::together(&halves.map(|s| s.volume_props())).unwrap();
    assert_near(both.volume, whole.volume, 1e-9);
    assert_at(both.center, whole.center, 1e-12);
    assert_near(both.inertia.xx, whole.inertia.xx, 1e-9);
    assert_near(both.inertia.zz, whole.inertia.zz, 1e-9);
    let nothing = VolumeProps::together(&[]).unwrap_err();
    assert_eq!(nothing.kind, InspectErrorKind::Empty);
}

#[test]
fn surface_and_edges_of_a_box_and_a_cone_balance() {
    let s = stood(2.0, 3.0, 4.0);
    let skin = s.surface_props();
    assert_near(skin.area, 52.0, 1e-12);
    assert_at(skin.center, v3(1.0, 1.5, 2.0), 1e-12);
    let wires = s.topology().unwrap().linear_props().unwrap();
    assert_near(wires.length, 36.0, 1e-12);
    assert_at(wires.center, v3(1.0, 1.5, 2.0), 1e-12);
    // the balance point of an open cone skin lies a third up, and the base pulls it down
    let c = cone(3.0, 0.0, 4.0, finely(0.0001, 1.0)).unwrap();
    let up = 15.0 / 24.0 * 4.0 / 3.0;
    assert_near(c.surface_props().center.z, up, 1e-3);
    let t = c.topology().unwrap();
    let side = t.find_face(&FaceFinder::new().cone()).unwrap();
    assert_near(side.area(), 15.0 * PI, 0.01);
    assert_near(side.center().z, 4.0 / 3.0, 1e-3);
    let ball = sphere(2.0, RingOptions::default()).unwrap();
    let nothing = ball.topology().unwrap().linear_props().unwrap_err();
    assert_eq!(nothing.kind, InspectErrorKind::NotFound);
}

#[test]
fn the_main_box_finds_a_part_that_lies_at_an_angle() {
    let axis = Axis {
        through: v3(5.0, 1.0, 2.0),
        direction: Direction::new(v3(1.0, 2.0, -1.0)).unwrap(),
    };
    let turn = Affine::turn(37.0, axis);
    for size in [[400.0, 30.0, 0.4], [3.0, 2.0, 1.0]] {
        let [x, y, z] = size;
        let s = block(v3(x, y, z), BoxPosition::Corner(ORIGIN)).unwrap();
        let s = s.moved(turn).unwrap();
        let b = s.main_box();
        for (found, wanted) in b.size.into_iter().zip(size) {
            assert_near(found, wanted, 1e-6);
        }
        assert_at(b.center, s.volume_props().center, 1e-6);
        let [first, second, third] = b.axes.map(Direction::vector);
        let long: V3 = turn.vector(v3(1.0, 0.0, 0.0));
        assert_near(first.dot(long).abs(), 1.0, 1e-9);
        assert_at(first.cross(second), third, 1e-9);
    }
}
