use bloodcad_kernel::{
    BoxPosition,
    DetailErrorKind::{self, BadDepth, OffFace, ThroughWall, TooSteep},
    END_FACE, Loop, MOST_STRETCH, Plane, PlaneName, Profile, Solid, Surface, Tolerance, V3, block,
    v3,
};

use super::made::{assert_sound, ball, bar, bar_at, disk, drill, pointed};
use crate::support::{assert_near, shifted, stood};

const PLAIN: Tolerance = Tolerance::STANDARD;

fn above(z: f64) -> Plane {
    Plane::named(PlaneName::Xy, z).unwrap()
}

/// The area inside of a circle as it becomes facets
fn faceted(radius: f64) -> f64 {
    let points = Loop::circle(radius).unwrap().points(PLAIN).unwrap();
    let ends = points.iter().zip(points.iter().cycle().skip(1));
    ends.map(|(p, q)| p.cross(*q) / 2.0).sum()
}

#[test]
fn a_drawing_on_a_ball_moves_the_surface_along_one_direction_by_an_exact_volume() {
    let part = ball(12.0, PLAIN);
    let hole = Loop::circle(2.0).unwrap();
    let ring = [Profile::with_holes(Loop::circle(4.0).unwrap(), vec![hole]).unwrap()];
    let up = part
        .raised_along(&ring, above(20.0), 0.8, MOST_STRETCH, PLAIN)
        .unwrap();
    let down = part
        .engraved_along(&ring, above(20.0), 0.8, None, MOST_STRETCH, PLAIN)
        .unwrap();
    // the facets of a circle of 4 mm cut off up to 0.01 mm of it, and the floor is the surface
    // itself
    let area = faceted(4.0) - faceted(2.0);
    assert_near(area, ring[0].area(), 0.3);
    assert_near(up.solid.volume() - part.volume(), area * 0.8, 1e-4);
    assert_near(part.volume() - down.solid.volume(), area * 0.8, 1e-4);
    // at 4 mm from the top of a ball of 12 the surface leans by asin(4 / 12). Its facets span 8
    // degrees at most
    let cosine = (1.0_f64 - 1.0 / 9.0).sqrt();
    let top = |s: &Solid| s.bounds().high.z;
    assert_near(top(&up.solid), 0.8 + 140.0_f64.sqrt(), 0.02);
    assert_near(top(&down.solid), 12.0, 1e-9);
    for p in [up, down] {
        assert!(p.longest_stretch > 1.0);
        assert_near(p.longest_stretch, 1.0 / cosine, 0.05);
        assert_near(p.least_depth * p.longest_stretch, 0.8, 1e-12);
        assert_sound(&p.solid);
        assert_eq!(p.solid.shell_count(), 1);
    }
}

/// How a drawing falls onto a part from 30 mm
#[derive(Clone, Copy)]
struct Fall {
    depth: f64,
    raises: bool,
    wall: Option<f64>,
    most: f64,
}

const RAISED: Fall = Fall {
    depth: 0.5,
    raises: true,
    wall: None,
    most: MOST_STRETCH,
};

const ENGRAVED: Fall = Fall {
    raises: false,
    ..RAISED
};

/// The reason for a refusal, or nothing when it works
fn fault(s: &Solid, area: Profile, fall: Fall) -> Option<DetailErrorKind> {
    let Fall {
        depth,
        raises,
        wall,
        most,
    } = fall;
    let plane = above(30.0);
    let made = if raises {
        s.raised_along(&[area], plane, depth, most, PLAIN)
    } else {
        s.engraved_along(&[area], plane, depth, wall, most, PLAIN)
    };
    match made {
        Ok(p) => {
            assert_eq!(p.solid.volume() > s.volume(), raises);
            None
        }
        Err(e) => Some(e.kind),
    }
}

#[test]
fn a_projection_that_stretches_too_much_or_misses_the_part_is_refused() {
    let part = ball(12.0, PLAIN);
    assert_eq!(fault(&part, bar(8.0, 4.0), RAISED), None);
    // the corners lie 9.2 from the middle, where the surface leans by 50 degrees
    assert_eq!(fault(&part, bar(16.0, 9.0), RAISED), Some(TooSteep));
    let more = Fall {
        most: 2.0,
        ..RAISED
    };
    assert_eq!(fault(&part, bar(16.0, 9.0), more), None);
    for way in [RAISED, ENGRAVED] {
        let any = Fall { most: 100.0, ..way };
        assert_eq!(fault(&part, bar(30.0, 4.0), any), Some(OffFace));
        let beside = bar_at(2.0, 4.0, (20.0, 0.0));
        assert_eq!(fault(&part, beside, way), Some(OffFace));
        let bad = Fall {
            depth: f64::NAN,
            ..way
        };
        assert_eq!(fault(&part, bar(2.0, 4.0), bad), Some(BadDepth));
    }
    // a step of 1 mm below the drawing, and a wall of 2 mm
    let step = stood(20.0, 20.0, 5.0)
        .union(&stood(10.0, 20.0, 6.0))
        .unwrap();
    let area = || bar_at(4.0, 4.0, (10.0, 10.0));
    assert_eq!(fault(&step, area(), RAISED), Some(OffFace));
    let plate = stood(20.0, 20.0, 2.0);
    for (depth, wall, wanted) in [
        (2.0, Some(2.0), Some(ThroughWall)),
        (2.5, None, Some(OffFace)),
        (1.5, Some(2.0), None),
    ] {
        let fall = Fall {
            depth,
            wall,
            ..ENGRAVED
        };
        assert_eq!(fault(&plate, area(), fall), wanted);
    }
}

#[test]
fn a_projected_cut_does_not_go_through_a_cavity() {
    let cavity = shifted(&stood(10.0, 10.0, 2.0), 5.0, 5.0, 2.0);
    let part = stood(20.0, 20.0, 6.0).cut(&cavity).unwrap();
    for (depth, wanted) in [(3.0, Some(OffFace)), (5.0, Some(OffFace)), (1.5, None)] {
        let fall = Fall { depth, ..ENGRAVED };
        let area = bar_at(2.0, 2.0, (10.0, 10.0));
        assert_eq!(fault(&part, area, fall), wanted);
    }
    // the same small cavity in a block of 10 m
    let corner = v3(4995.0, 4995.0, 9997.0);
    let small = block(v3(10.0, 10.0, 1.0), BoxPosition::Corner(corner)).unwrap();
    let size = 10_000.0;
    let large = stood(size, size, size).cut(&small).unwrap();
    let there = [bar_at(2.0, 2.0, (5000.0, 5000.0))];
    let cut = |depth: f64| {
        large.engraved_along(&there, above(10_001.0), depth, None, MOST_STRETCH, PLAIN)
    };
    assert_eq!(cut(5.0).unwrap_err().kind, OffFace);
    assert_sound(&cut(1.5).unwrap().solid);
}

#[test]
fn a_projection_onto_a_thin_shell_leaves_the_inside_alone() {
    let shell = ball(12.0, PLAIN).cut(&ball(11.0, PLAIN)).unwrap();
    let area = [bar(8.0, 4.0)];
    let plane = Plane::named(PlaneName::Yz, 20.0).unwrap();
    let up = shell
        .raised_along(&area, plane, 1.5, MOST_STRETCH, PLAIN)
        .unwrap()
        .solid;
    let down = shell
        .engraved_along(&area, plane, 0.6, Some(1.0), MOST_STRETCH, PLAIN)
        .unwrap()
        .solid;
    assert_near(up.volume() - shell.volume(), 48.0, 1e-4);
    assert_near(shell.volume() - down.volume(), 19.2, 1e-4);
    // two surfaces: the outside and the cavity
    assert_eq!((up.shell_count(), down.shell_count()), (2, 2));
    let Some(Surface::Sphere {
        center,
        radius,
        hollow,
    }) = up.surface(END_FACE.behind(&shell))
    else {
        panic!("the face lost its ball");
    };
    assert!((center - plane.normal().vector() * 1.5).len() < 1e-9);
    assert_eq!((radius, hollow), (12.0, false));
}

#[test]
fn a_projection_onto_a_cone_and_a_flat_face_works_as_well() {
    let part = pointed(20.0, 5.0, 10.0, PLAIN);
    // on the slope, which leans by atan(10 / 15)
    let slope = [bar_at(3.0, 3.0, (12.0, 0.0))];
    let s = part
        .raised_along(&slope, above(30.0), 1.0, MOST_STRETCH, PLAIN)
        .unwrap();
    assert_near(s.solid.volume() - part.volume(), 9.0, 1e-5);
    assert_near(s.longest_stretch, (1.0_f64 + 4.0 / 9.0).sqrt(), 0.01);
    let flat = part
        .engraved_along(
            &[bar(3.0, 3.0)],
            above(30.0),
            1.0,
            None,
            MOST_STRETCH,
            PLAIN,
        )
        .unwrap();
    assert_near(part.volume() - flat.solid.volume(), 9.0, 1e-9);
    assert_near(flat.longest_stretch, 1.0, 1e-12);
    // an even disk on top comes out as an even disk
    let disk = part
        .raised_along(&[disk(2.0)], above(30.0), 1.0, MOST_STRETCH, PLAIN)
        .unwrap();
    assert_near(disk.solid.volume() - part.volume(), faceted(2.0), 1e-9);
}

#[track_caller]
fn missing(s: &Solid, area: Profile, wanted: DetailErrorKind) -> V3 {
    let e = s
        .raised_along(&[area], above(30.0), 0.5, MOST_STRETCH, PLAIN)
        .unwrap_err();
    assert_eq!(e.kind, wanted);
    e.spot().unwrap()
}

#[test]
fn a_projection_beside_the_part_or_over_a_hole_names_a_place_with_nothing_below_it() {
    let bore = drill(1.0, v3(10.0, 10.0, -1.0), bloodcad_kernel::Direction::Z);
    let plate = stood(20.0, 20.0, 2.0).cut(&bore).unwrap();
    // over the hole in the middle, and 2 mm over the right edge
    let hole = missing(&plate, bar_at(8.0, 6.0, (10.0, 10.0)), OffFace);
    assert_near(hole.z, 2.0, 1e-9);
    assert!(super::made::radius_of(hole - v3(10.0, 10.0, 0.0)) < 1.01);
    let edge = missing(&plate, bar_at(8.0, 6.0, (18.0, 10.0)), OffFace);
    assert_near(edge.z, 2.0, 1e-9);
    assert!(edge.x > 20.0 && edge.x <= 22.0);
    // the ball leans by 1.25 at 7.2 mm from its top
    let steep = missing(&ball(12.0, PLAIN), bar(20.0, 1.0), TooSteep);
    assert!(steep.x.abs() > 7.0 && steep.z > 0.0);
    assert_near(steep.len(), 12.0, 0.02);
}
