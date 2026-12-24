//! Edits of parts that were made as a half and mirrored, so one wall has two face numbers

use std::f64::consts::PI;

use bloodcad_kernel::{
    Direction, DrillHead, EditError, FaceReach, Feature, FeatureKind, ORIGIN, Plane, Solid,
    Surface, v3,
};

use super::parts::{
    any, assert_same_part, cube, drilled, nearest, pin, rod, rounded, with, without,
};
use crate::support::assert_near;

/// The half behind the plane y = 0 and its mirror image
fn doubled(half: &Solid) -> Solid {
    let plane = Plane::facing(ORIGIN, Direction::Y).unwrap();
    half.with_mirror(plane).unwrap()
}

/// The part with y above 0
fn half_of(s: &Solid) -> Solid {
    without(s, &cube([200.0, 100.0, 200.0], [-100.0, -100.0, -100.0]))
}

/// A mirrored plate of 40 x 40 x 10 mm with a round hole, or with a boss
fn plate(radius: f64, x: f64) -> Solid {
    let half = cube([40.0, 20.0, 10.0], [0.0; 3]);
    doubled(&without(&half, &pin(radius, 30.0, [x, 0.0, -10.0])))
}

fn bossed(radius: f64, x: f64) -> Solid {
    let half = cube([40.0, 20.0, 10.0], [0.0; 3]);
    doubled(&with(&half, &half_of(&pin(radius, 15.0, [x, 0.0, 0.0]))))
}

/// A bracket like a U with an axle hole through both walls
fn bracket(radii: [f64; 2]) -> Solid {
    let half = cube([40.0, 10.0, 20.0], [0.0; 3]);
    let half = without(&half, &cube([28.0, 10.0, 16.0], [6.0, 0.0, 4.0]));
    let [left, right] = radii;
    let holes = [(left, -10.0), (right, 20.0)];
    let half = if left == right {
        // one drill, so both holes have the same number
        without(&half, &rod(left, 60.0, [-10.0, 0.0, 12.0], Direction::X))
    } else {
        holes.into_iter().fold(half, |s, (r, x)| {
            without(&s, &rod(r, 30.0, [x, 0.0, 12.0], Direction::X))
        })
    };
    doubled(&half)
}

fn holes(s: &Solid) -> Vec<Feature> {
    let t = s.topology().unwrap();
    let all = t.features();
    let is_hole = |f: &&Feature| matches!(f.kind(), FeatureKind::Hole { .. });
    all.iter().filter(is_hole).cloned().collect()
}

/// Holds an edited part against the one built like that, and each corner against the surface that
/// its own face number claims
#[track_caller]
fn assert_true(name: &str, made: Result<Solid, EditError>, want: &Solid) -> Solid {
    let made = made.unwrap_or_else(|e| panic!("{name}: {e}"));
    for t in made.triangles() {
        let n = made.face_numbers()[t];
        if let Surface::Cylinder { axis, radius, .. } = made.surface(n).unwrap() {
            for p in made.triangle(t) {
                let way = axis.direction.vector();
                let away = (p - axis.through).cross(way).len();
                // a cut through a facet leaves corners a little under the surface
                let is_on = away < radius + 1e-6 && away > radius - 0.02;
                assert!(is_on, "{name}: {away} and {radius}");
            }
        }
    }
    assert_same_part(name, Ok::<_, EditError>(made.clone()), want);
    made
}

#[test]
fn a_mirrored_hole_or_boss_changes_as_a_whole() {
    let part = plate(3.0, 20.0);
    let [hole] = &holes(&part)[..] else {
        panic!("one hole");
    };
    let wide = part.resize_feature(hole, 8.0);
    let wide = assert_true("wider hole", wide, &plate(4.0, 20.0));
    // the edited part takes another edit
    let back = wide.resize_feature(&holes(&wide)[0], 6.0);
    assert_true("and back", back, &part);
    let moved = part.move_feature(hole, v3(8.0, 0.0, 0.0));
    assert_true("moved hole", moved, &plate(3.0, 28.0));

    let part = bossed(3.0, 20.0);
    let boss = nearest(&part, &any().bosses(), v3(20.0, 0.0, 15.0));
    let wide = part.resize_feature(&boss, 8.0);
    assert_true("wider boss", wide, &bossed(4.0, 20.0));
    let moved = part.move_feature(&boss, v3(5.0, 0.0, 0.0));
    assert_true("moved boss", moved, &bossed(3.0, 25.0));
}

#[test]
fn a_mirrored_hole_with_a_soft_mouth_gets_wider() {
    let soft = |radius: f64| {
        let part = plate(radius, 20.0);
        rounded(&part, &[v3(20.0 + radius, 0.0, 10.0)], 1.0)
    };
    let part = soft(3.0);
    let wide = part.resize_feature(&holes(&part)[0], 7.0);
    assert_true("soft", wide, &soft(3.5));
}

#[test]
fn one_of_two_mirrored_holes_of_one_drill_changes() {
    let part = bracket([2.0, 2.0]);
    for (x, radii) in [(0.0, [3.0, 2.0]), (40.0, [2.0, 3.0])] {
        let hole = nearest(&part, &any().holes(), v3(x, 0.0, 12.0));
        // two halves of a wall part from the other hole at once, so two numbers are new
        let made = part.resize_feature(&hole, 6.0);
        let made = assert_true("bracket", made, &bracket(radii));
        assert_eq!(made.face_count(), part.face_count() + 2);
    }
}

#[test]
fn a_pushed_wall_keeps_its_counterbore_or_fails() {
    let block = cube([60.0, 40.0, 20.0], [0.0; 3]);
    let head = DrillHead::Counterbore {
        radius: 4.0,
        depth: 2.0,
    };
    let part = drilled(&block, v3(30.0, 20.0, 20.0), 2.0, None, head);
    let wall = part.faces_at(&[v3(32.0, 20.0, 5.0)], FaceReach::Smooth);
    let wall = wall.unwrap();
    // the ring under the head is 0.1 mm wide, and with the last one 0.00001 mm
    let made = part.push_faces(&wall, -1.9).unwrap();
    let [hole] = &holes(&made)[..] else {
        panic!("one hole");
    };
    assert!(hole.to_string().contains("counterbore 8 mm"), "{hole}");
    for by in [-1.995, -1.99999, -2.0] {
        let fault = part.push_faces(&wall, by).unwrap_err();
        assert!(matches!(fault, EditError::TooLarge(_)), "{by}: {fault}");
    }
    let ring = PI * (3.9 * 3.9 - 2.0 * 2.0) * 18.0;
    assert_near(made.volume(), part.volume() - ring, 3.0);
}
