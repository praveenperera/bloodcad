use std::f64::consts::TAU;

use feruscad_kernel::trig::{cos, sin};
use feruscad_kernel::{
    Affine, Axis, Direction, EdgeFinder, EdgeKind, FaceFinder, FaceSpot, Finder, FinderOrder, Loop,
    ORIGIN, RingOptions, RoundOptions, Surface, Tolerance, cylinder, torus, v2, v3,
};

use super::files::{stored, written};
use crate::support::{
    around, assert_at, assert_near, kinds, raised, rod, rounded_bar, shifted, stood,
};

fn faces() -> FaceFinder {
    Finder::new()
}

fn edges() -> EdgeFinder {
    Finder::new()
}

#[test]
fn a_hole_from_a_file_is_a_hollow_cylinder_with_two_closed_rims() {
    let hole = rod(3.0, 10.0, v3(4.0, 1.0, 0.0), Direction::Z);
    let read = stored(&around(30.0, 20.0, 5.0, ORIGIN).cut(&hole).unwrap());
    let t = read.topology().unwrap();
    assert_eq!(kinds(&t), [6, 1, 0, 0, 0]);
    assert_eq!((t.edges().len(), t.vertices().len()), (14, 8));
    let wall = t.find_face(&faces().cylinder().with_radius(3.0)).unwrap();
    let Surface::Cylinder {
        axis,
        radius,
        hollow,
    } = wall.surface()
    else {
        panic!("{:?}", wall.surface());
    };
    // the triangles show it, and nobody recorded it
    assert!(hollow && !wall.is_exact());
    assert_near(radius, 3.0, 1e-5);
    assert_near(axis.direction.vector().z.abs(), 1.0, 1e-9);
    assert_at(
        v3(axis.through.x, axis.through.y, 0.0),
        v3(4.0, 1.0, 0.0),
        1e-5,
    );
    let rims = t.edges_of(wall).unwrap().all().unwrap();
    assert_eq!(rims.len(), 2);
    for rim in rims {
        let EdgeKind::Round {
            center,
            axis,
            radius,
            whole,
        } = rim.kind()
        else {
            panic!("{:?}", rim.kind());
        };
        assert!(whole && rim.is_closed());
        assert_near(radius, 3.0, 1e-5);
        assert_near(axis.vector().z.abs(), 1.0, 1e-9);
        assert_at(center, v3(4.0, 1.0, center.z), 1e-5);
        assert_near(rim.angle(), 90.0, 1e-3);
    }
    let top = t.find_face(&faces().facing(Direction::Z, 0.01)).unwrap();
    let spot = |p| t.spot_on(top, p, 1e-6).unwrap();
    assert_eq!(spot(v3(4.0, 1.0, 2.5)), FaceSpot::Off);
    assert_eq!(spot(v3(-8.0, 0.0, 2.5)), FaceSpot::Inside);
    let toward = t.outward_at(wall, v3(4.5, 1.0, 0.0)).unwrap();
    assert!(toward.vector().x < -0.99);
    let upper = FinderOrder::Farthest(Direction::Z);
    let rim = t.first_edge(&edges().closed(), upper).unwrap();
    assert!(rim.center().z > 2.4);
}

#[test]
fn round_corners_from_a_file_stay_apart_from_the_flat_faces_they_run_into() {
    let slanted = Axis {
        direction: Direction::new(v3(1.0, 2.0, 3.0)).unwrap(),
        ..Axis::default()
    };
    for (sag, degrees) in [(0.01, 5.0), (0.002, 3.0), (0.1, 15.0)] {
        let tolerance = Tolerance::new(sag, degrees).unwrap();
        for scale in [1.0, 40.0] {
            let bar = rounded_bar(5.0 * scale, 3.0 * scale, scale, 4.0, tolerance);
            let read = stored(&bar.moved(Affine::turn(33.0, slanted)).unwrap());
            let t = read.topology().unwrap();
            assert_eq!(kinds(&t), [6, 4, 0, 0, 0], "{sag} {scale}");
            assert_eq!(t.edges().len(), 24);
            for f in t.find_faces(&faces().cylinder()).unwrap().all().unwrap() {
                let Surface::Cylinder { radius, .. } = f.surface() else {
                    panic!("{:?}", f.surface());
                };
                assert_near(radius, scale, 1e-3 * scale);
            }
        }
    }
}

#[test]
fn a_ring_from_a_file_has_the_sizes_it_was_made_with() {
    let ring = torus(10.0, 2.0, RingOptions::default()).unwrap();
    let read = stored(&ring);
    let t = read.topology().unwrap();
    assert_eq!(t.faces().len(), 1);
    let face = t.find_face(&faces().torus()).unwrap();
    assert!(!face.is_exact());
    let Surface::Torus {
        ring_radius,
        tube_radius,
        hollow,
        ..
    } = face.surface()
    else {
        panic!("{:?}", face.surface());
    };
    assert_eq!((ring_radius, tube_radius, hollow), (10.0, 2.0, false));
}

#[test]
fn large_faces_stay_whole_through_the_rounding_of_a_file() {
    // at 400 mm a 32-bit number moves in steps of 0.00003 mm, which tilts the narrow triangles of a lid
    let around = Affine::turn_x(33.0)
        .then(Affine::turn_y(71.0))
        .then(Affine::turn_z(12.0));
    for height in [1.0, 40.0, 400.0] {
        let s = cylinder(144.0, height, RoundOptions::default()).unwrap();
        let read = stored(&shifted(&s.moved(around).unwrap(), 150.0, 170.0, 190.0));
        let t = read.topology().unwrap();
        assert_eq!((t.faces().len(), t.edges().len()), (3, 2));
        let side = t.find_face(&faces().cylinder()).unwrap();
        let count = read.triangle_count();
        assert_eq!(side.triangles().len(), count - 2 * (count / 4 - 1));
    }
}

#[test]
fn a_coarse_pin_from_a_file_is_flat_until_a_wider_angle_is_asked_for() {
    let rough = Tolerance::new(5.0, 45.0).unwrap();
    let pin = raised(Loop::circle(3.0).unwrap(), 10.0, rough);
    assert_eq!(kinds(&pin.topology().unwrap()), [2, 1, 0, 0, 0]);
    let read = stored(&pin);
    let sides = pin.triangle_count() / 4 + 1;
    assert_eq!(kinds(&read.topology().unwrap()), [sides + 2, 0, 0, 0, 0]);
    let wide = read.with_faces_by_angle(50.0).unwrap();
    let t = wide.topology().unwrap();
    assert_eq!(t.faces().len(), 3);
    let side = t.find_face(&faces().cylinder()).unwrap();
    assert!(!side.is_exact());
    let Surface::Cylinder { radius, .. } = side.surface() else {
        panic!("{:?}", side.surface());
    };
    assert_near(radius, 3.0, 1e-5);
}

#[test]
fn a_polygon_with_many_sides_is_round_only_where_nobody_knows_better() {
    let corner = |i: usize| {
        let turn = TAU * i as f64 / 40.0;
        v2(5.0 * cos(turn), 5.0 * sin(turn))
    };
    let outline = Loop::polygon(&(0..40).map(corner).collect::<Vec<_>>()).unwrap();
    let s = raised(outline, 3.0, Tolerance::default());
    assert_eq!(kinds(&s.topology().unwrap()), [42, 0, 0, 0, 0]);
    assert_eq!(kinds(&stored(&s).topology().unwrap()), [2, 1, 0, 0, 0]);
}

#[test]
fn a_file_and_a_built_part_keep_their_own_kind_of_faces_after_a_union() {
    let plate = around(40.0, 40.0, 4.0, v3(0.0, 0.0, 2.0));
    let post = stored(&cylinder(5.0, 20.0, RoundOptions::default()).unwrap());
    let hole = rod(2.0, 50.0, ORIGIN, Direction::Z);
    let s = plate.union(&post).unwrap().cut(&hole).unwrap();
    let t = s.topology().unwrap();
    assert_eq!(t.faces().len(), 9);
    let hole = t.find_face(&faces().with_radius(2.0)).unwrap();
    let side = t.find_face(&faces().with_radius(5.0)).unwrap();
    assert!(hole.is_exact() && !side.is_exact());
    let is_hollow = |s| matches!(s, Surface::Cylinder { hollow: true, .. });
    assert!(is_hollow(hole.surface()) && !is_hollow(side.surface()));
}

#[test]
fn a_part_from_a_file_knows_its_holes_wherever_it_is_moved() {
    let drilled = |radius| {
        let hole = rod(radius, 20.0, v3(10.0, 10.0, 0.0), Direction::Z);
        stood(20.0, 20.0, 5.0).cut(&hole).unwrap()
    };
    for (at, radius) in [(30.0, 2.1), (90.0, 0.9), (128.0, 4.0), (220.0, 2.1)] {
        let made = shifted(&drilled(radius), at, at + 0.123, 0.0);
        let back = shifted(&stored(&made), -at, -at - 0.123, 0.0);
        for to in [
            Affine::shift(ORIGIN),
            Affine::turn_x(30.0),
            Affine::scale(0.1, 0.1, 0.1, ORIGIN),
        ] {
            let s = back.moved(to).unwrap();
            assert_eq!(kinds(&s.topology().unwrap()), [6, 1, 0, 0, 0], "{at}");
        }
    }
    // three decimals do not lie on a grid any more once the part is turned
    let text = written(&drilled(4.0), 3).moved(Affine::turn_x(20.0));
    let text = text.unwrap();
    assert_eq!(kinds(&text.topology().unwrap()), [6, 1, 0, 0, 0]);
}

#[test]
fn an_edge_whose_ends_a_file_puts_into_one_place_has_its_center_there() {
    // three decimals shut parts of the step between two holes of nearly the same width
    let tool = |radius, degrees, turn, z| {
        let tolerance = Tolerance::new(0.5, degrees).unwrap();
        let s = raised(Loop::circle(radius).unwrap(), 10.0, tolerance);
        shifted(&s.moved(Affine::turn_z(turn)).unwrap(), 0.0, 0.0, z)
    };
    let plate = around(20.0, 20.0, 5.0, v3(0.0, 0.0, 2.5));
    let part = plate.cut(&tool(3.0, 7.0, 5.0, -1.0)).unwrap();
    let read = written(&part.cut(&tool(3.0008, 5.0, 0.0, 2.4)).unwrap(), 3);
    let t = read.topology().unwrap();
    let shut: Vec<_> = t.edges().iter().filter(|e| e.length() == 0.0).collect();
    assert_eq!(shut.len(), 1);
    let center = shut[0].center();
    assert_near(center.z, 5.0, 1e-12);
    assert_near(v2(center.x, center.y).len(), 3.0, 2e-3);
}
