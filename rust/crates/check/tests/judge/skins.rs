//! Walls without thickness

use std::f64::consts::PI;

use feruscad_check::Report;

use crate::shapes::{P, Shape, all, block, cavity, mesh, moved};

fn report(shape: &[[P; 3]]) -> Report {
    mesh(shape).report()
}

fn skins(r: &Report) -> u64 {
    r.skins.found().map_or(0, |p| p.count)
}

fn cube() -> Shape {
    block([10.0; 3], [0.0; 3])
}

#[test]
fn a_cavity_that_reaches_the_outer_face_leaves_a_wall_without_thickness() {
    // the second surface in a cube of 10 mm, and how high the wall is
    let cases = [
        (cavity([6.0, 6.0, 8.0], [2.0, 2.0, 2.0]), Some(10.0)),
        (cavity([6.0, 6.0, 7.99999], [2.0, 2.0, 2.0]), Some(10.0)),
        (cavity([6.0, 6.0, 7.99], [2.0, 2.0, 2.0]), None),
        (cavity([6.0, 6.0, 6.0], [2.0, 2.0, 2.0]), None),
        // a body that stands on the cube, under it, and half beside the middle of its top
        (block([6.0, 6.0, 8.0], [2.0, 2.0, 10.0]), None),
        (block([6.0, 6.0, 8.0], [2.0, 2.0, -8.0]), None),
        (block([6.0, 6.0, 8.0], [7.0, 2.0, 10.0]), None),
    ];
    for (second, wall) in cases {
        let r = report(&all(&[cube(), second]));
        assert!(
            r.crossing.has_passed()
                && r.folded.has_passed()
                && r.edges.has_passed()
                && r.parts == 2
        );
        assert_eq!(
            (r.is_clean(), r.faults().is_empty()),
            (wall.is_none(), wall.is_none())
        );
        assert_eq!(r.skins.found().is_some(), wall.is_some());
        if let (Some(z), Some(found)) = (wall, r.skins.found()) {
            let p = found.at;
            assert!(
                (p.z - z).abs() < 0.001 && p.x > 2.0 && p.x < 8.0 && p.y > 2.0 && p.y < 8.0,
                "{p:?}"
            );
        }
    }
}

#[test]
fn bodies_on_a_wall_without_thickness_do_not_hide_the_rest_of_it() {
    let mut shape = all(&[cube(), cavity([6.0, 6.0, 8.0], [2.0, 2.0, 2.0])]);
    assert_eq!(skins(&report(&shape)), 2);
    // each covers the middle of a triangle of the ceiling
    for (x, y) in [(5.5, 3.5), (3.5, 5.5)] {
        shape.extend(block([1.0; 3], [x, y, 10.0]));
    }
    let r = report(&shape);
    assert_eq!((skins(&r), r.parts), (2, 4));
    assert!(r.crossing.has_passed() && r.folded.has_passed());
}

/// Whether a lid of 34 x 34 squares with a window has one there
fn lid_covers(window: i32, i: i32, j: i32) -> bool {
    let is_open = (21..21 + window).contains(&i) && (21..21 + window).contains(&j);
    (0..34).contains(&i) && (0..34).contains(&j) && !is_open
}

#[test]
fn a_body_of_many_small_triangles_with_a_window_shows_the_wall_in_the_window() {
    let base = all(&[cube(), cavity([8.0; 3], [1.0, 1.0, 2.0])]);
    // a lid of 0.25 mm squares, whose corners are none of the cavity, with a window of 1 x 1 mm or none
    for window in [4, 0] {
        let mut covered = base.clone();
        for (i, j) in (0..34)
            .flat_map(|i| (0..34).map(move |j| (i, j)))
            .filter(|&(i, j)| lid_covers(window, i, j))
        {
            let (x, y) = (0.625 + 0.25 * f64::from(i), 0.625 + 0.25 * f64::from(j));
            covered.extend(
                block([0.25, 0.25, 2.0], [x, y, 10.0])
                    .into_iter()
                    .filter(|t| {
                        // the sides between two squares are left out
                        let is_across = |k: usize| t[0][k] == t[1][k] && t[0][k] == t[2][k];
                        let on_x = is_across(0)
                            && lid_covers(window, if t[0][0] > x { i + 1 } else { i - 1 }, j);
                        let on_y = is_across(1)
                            && lid_covers(window, i, if t[0][1] > y { j + 1 } else { j - 1 });
                        !on_x && !on_y
                    }),
            );
        }
        let r = report(&covered);
        assert!(
            r.edges.has_passed()
                && r.crossing.has_passed()
                && r.folded.has_passed()
                && r.parts == 3
        );
        assert_eq!(r.is_clean(), window == 0);
        if let Some(found) = r.skins.found() {
            let p = found.at;
            assert!(
                p.x > 5.875 && p.x < 6.875 && p.y > 5.875 && p.y < 6.875 && p.z == 10.0,
                "{p:?}"
            );
        }
    }
}

#[test]
fn round_bodies_whose_triangles_all_meet_in_the_middle_are_compared_quickly() {
    // two cylinders on one axis that touch. With every pair at the middle cut into pieces, this took minutes
    let sides = 256u32;
    let rim = |i: f64, z: f64| {
        let turn = 2.0 * PI * i / f64::from(sides);
        [30.0 * turn.cos(), 30.0 * turn.sin(), z]
    };
    let mut shape = Shape::new();
    // the second one is turned by half a side, so that the two share no edge
    for (low, high, turn) in [(0.0, 10.0, 0.0), (10.0, 20.0, 0.5)] {
        for i in 0..sides {
            let (from, to) = (f64::from(i) + turn, f64::from((i + 1) % sides) + turn);
            let (a, b, c, d) = (rim(from, low), rim(to, low), rim(to, high), rim(from, high));
            shape.extend([
                [[0.0, 0.0, low], b, a],
                [[0.0, 0.0, high], d, c],
                [a, b, c],
                [a, c, d],
            ]);
        }
    }
    let r = report(&shape);
    assert_eq!((r.triangles, skins(&r)), (8 * sides as usize, 0));
    assert!(r.crossing.has_passed() && r.folded.has_passed());
}

#[test]
fn a_wall_without_thickness_counts_in_narrow_triangles_too() {
    // far from the origin, where files round to 0.004 mm, a ceiling in strips of 0.008 mm
    let (from, count) = (32768.0, 512u32);
    let mut shape = block([10.0; 3], [from, 0.0, 0.0]);
    for i in 0..count {
        let strip = cavity(
            [4.0 / f64::from(count), 2.0, 8.0],
            [from + 2.0 + 4.0 * f64::from(i) / f64::from(count), 7.0, 2.0],
        );
        // without the sides between the strips
        shape.extend(strip.into_iter().filter(|t| {
            let x = t[0][0];
            x != t[1][0] || x != t[2][0] || x == from + 2.0 || x == from + 6.0
        }));
    }
    let r = report(&shape);
    assert!(r.edges.has_passed() && r.crossing.has_passed() && r.folded.has_passed());
    assert_eq!((r.parts, skins(&r)), (2, 2 * u64::from(count)));
}

#[test]
fn far_from_the_origin_a_wall_without_thickness_is_judged_as_at_the_origin() {
    for x in [0.0, 32768.0] {
        // a body 0.01 mm above the ceiling is not on it
        let ceiling = cavity([6.0, 6.0, 8.0], [x + 2.0, 2.0, 2.0]);
        let covered = [
            block([10.0; 3], [x, 0.0, 0.0]),
            ceiling,
            block([8.0, 8.0, 0.99], [x + 1.0, 1.0, 10.01]),
        ];
        assert_eq!(skins(&report(&all(&covered))), 2);
        // and two sheets of 0.005 mm that touch are thick enough
        let sheets = [
            block([10.0, 10.0, 0.005], [x, 0.0, 9.995]),
            block([6.0, 6.0, 0.005], [x + 2.0, 2.0, 10.0]),
        ];
        assert!(report(&all(&sheets)).is_clean());
    }
}

#[test]
fn narrow_walls_without_thickness_count_together_only_where_they_meet() {
    // three strips of 0.008 mm in the ceiling of a cavity, one beside the other or 0.0005 mm apart
    for (gap, is_sound) in [(0.0, false), (0.0005, true), (1.0, true)] {
        let mut shape = all(&[cube(), cavity([8.0, 8.0, 4.0], [1.0; 3])]);
        for i in 0..3 {
            shape.extend(cavity(
                [0.008, 6.0, 3.0],
                [4.0 + f64::from(i) * (0.008 + gap), 2.0, 5.0],
            ));
        }
        assert_eq!(skins(&report(&shape)) == 0, is_sound, "a gap of {gap}");
    }
}

#[test]
fn a_thin_wall_that_no_axis_is_square_to_is_measured_straight_across() {
    // far out, where files round to 0.004 mm, a wall of 0, 0.0055 and 0.011 mm
    for (back, is_sound) in [(0.0, false), (1.0 / 256.0, true), (1.0 / 128.0, true)] {
        let lay = |shape: Shape, back: f64| {
            let far = 32768.0;
            moved(&shape, |[x, y, z]| {
                [
                    far + 0.8 * x + 0.6 * z - back,
                    far + y,
                    far - 0.6 * x + 0.8 * z - back,
                ]
            })
        };
        let r = report(&all(&[
            lay(cube(), 0.0),
            lay(cavity([5.0, 5.0, 7.5], [2.5; 3]), back),
        ]));
        assert!(r.edges.has_passed() && r.crossing.has_passed() && r.parts == 2);
        assert_eq!(skins(&r) == 0, is_sound, "{back} back");
    }
}

#[test]
fn the_first_faults_of_a_mesh_with_many_triangles_are_named_at_once() {
    let mut shape = all(&[cube(), cavity([6.0, 6.0, 8.0], [2.0; 3])]);
    // 3,000 sound blocks behind it
    for i in 0..3000 {
        shape.extend(block(
            [1.0; 3],
            [f64::from(i % 60) * 2.0, 20.0 + f64::from(i / 60) * 2.0, 0.0],
        ));
    }
    let text = mesh(&shape).explain(1);
    assert!(
        text.starts_with("a wall without thickness at") && text.contains("10.000000)"),
        "{text}"
    );
}

#[test]
fn a_wall_without_thickness_is_told_apart_from_contact_inside_of_a_cube() {
    // two cavities that meet in a part of a face, and a cavity with a body that touches its ceiling
    for (second, is_sound) in [
        (cavity([4.0, 6.0, 6.0], [5.0, 3.0, 3.0]), false),
        (block([1.0, 1.0, 6.0], [3.0, 3.0, 2.0]), true),
    ] {
        let r = report(&all(&[cube(), cavity([4.0, 6.0, 7.0], [1.0; 3]), second]));
        assert_eq!(
            (r.parts, r.is_clean(), skins(&r) == 0),
            (3, is_sound, is_sound)
        );
        if let Some(found) = r.skins.found() {
            let p = found.at;
            assert!(
                p.x == 5.0 && p.y > 3.0 && p.y < 7.0 && p.z > 3.0 && p.z < 8.0,
                "{p:?}"
            );
        }
    }
}
