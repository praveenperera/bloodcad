//! Walls inside and around a part, with open faces and without

use std::f64::consts::PI;

use bloodcad_kernel::trig::{asin, cos, hypot, sin};
use bloodcad_kernel::{
    OffsetError, Path, Plane, PlaneName, Profile, RingOptions, ShapeErrorKind, Solid, V2, V3,
    revolve, sphere, v2, v3,
};

use super::support::{
    STANDARD, UP, assert_near, centered, cornered, faces_at, fine, raised, refused, rod, shaped,
    sides_facing, sound, step, stood,
};
use bloodcad_kernel::ORIGIN;

#[test]
fn a_box_is_hollowed_out() {
    let b = stood(20.0, 10.0, 8.0);
    let top = sides_facing(&b, UP);
    let cup = shaped(b.shell(&top, 1.0, STANDARD), 1, 2);
    assert_near(cup.volume(), 1600.0 - 18.0 * 8.0 * 7.0, 1e-6);
    let closed = shaped(b.hollow(1.0, STANDARD), 2, 4);
    assert_near(closed.volume(), 1600.0 - 18.0 * 8.0 * 6.0, 1e-6);
    let tin = sound(b.shell_around(&top, 1.0, fine()));
    // plates on the sides and bottom, quarter rods on 4 upright and 4 lower edges, and 4 pieces of
    // a ball
    let want = 2.0 * 160.0 + 2.0 * 80.0 + 200.0 + PI / 4.0 * (32.0 + 60.0) + 4.0 * PI / 6.0;
    assert_near(tin.volume(), want, 0.05);
    assert_eq!(tin.bounds().high.z.to_bits(), 8.0_f64.to_bits());
}

#[test]
fn walls_without_room_or_size_are_refused() {
    let b = stood(20.0, 10.0, 8.0);
    let top = sides_facing(&b, UP);
    assert_eq!(refused(b.shell(&top, 5.0, STANDARD)), OffsetError::TooLarge);
    assert_eq!(refused(b.shell(&top, 0.0, STANDARD)), OffsetError::BadSize);
    // the faces belong to another solid
    let other = stood(3.0, 3.0, 3.0).shell(&top, 1.0, STANDARD);
    let is_foreign =
        matches!(refused(other), OffsetError::Shape(e) if e.kind == ShapeErrorKind::WrongSolid);
    assert!(is_foreign);
}

#[test]
fn round_walls_keep_their_thickness() {
    let post = rod(10.0, 20.0, ORIGIN, fine());
    let mug = sound(post.shell(&sides_facing(&post, UP), 2.0, fine()));
    assert_near(mug.volume(), PI * (100.0 * 20.0 - 64.0 * 18.0), 0.5);
}

#[test]
fn a_hollow_ball_keeps_a_thin_wall() {
    let options = RingOptions {
        tolerance: fine(),
        ..RingOptions::default()
    };
    let made = sound(sphere(10.0, options).unwrap().hollow(0.4, fine()));
    assert_near(
        made.volume(),
        4.0 / 3.0 * PI * (1000.0 - 9.6 * 9.6 * 9.6),
        0.5,
    );
}

#[test]
fn an_inner_edge_gets_a_round_inside_the_wall() {
    let part = step();
    let front = sides_facing(&part, v3(0.0, -1.0, 0.0));
    let bath = sound(part.shell(&front, 1.0, fine()));
    let room = (18.0 * 4.0 + 6.0 * 8.0 + (1.0 - PI / 4.0)) * 9.0;
    assert_near(part.volume() - bath.volume(), room, 0.02);
}

/// The parts of a section across a solid: how many separate areas, how many outlines, and the area
fn section_at(s: &Solid, z: f64) -> (usize, usize, f64) {
    let cut = s.section(Plane::named(PlaneName::Xy, z).unwrap()).unwrap();
    let drawing = cut.unwrap().drawing().clone();
    (
        drawing.profiles().len(),
        drawing.loops().count(),
        drawing.area(),
    )
}

#[test]
fn walls_thicker_than_a_round_still_come_out_right() {
    let b = centered(20.0, 16.0, 12.0);
    let t = b.topology().unwrap();
    let places: Vec<V3> = t
        .edges()
        .iter()
        .map(|e| (e.points()[0] + e.points()[1]) * 0.5)
        .collect();
    let soft = b
        .fillet(&b.edges_at(&places).unwrap(), 1.0, STANDARD)
        .unwrap();
    let cup = shaped(soft.shell(&sides_facing(&soft, UP), 2.0, STANDARD), 1, 2);
    // halfway up the wall is 2 mm wide everywhere, and the floor is as thick
    let low = cup.bounds().low.z;
    let (areas, _, wall) = section_at(&cup, low + 6.0);
    assert_eq!(areas, 1);
    assert_near(section_at(&soft, low + 6.0).2 - wall, 16.0 * 12.0, 1e-3);
    assert_eq!(section_at(&cup, low + 1.99).1, 1);
    assert_eq!(section_at(&cup, low + 2.01).1, 2);
}

#[test]
fn walls_hold_on_parts_of_all_sizes() {
    for size in [2.0, 40.0, 400.0] {
        let b = stood(size, size * 0.5, size);
        let cup = sound(b.shell(&sides_facing(&b, UP), 0.4, STANDARD));
        let room = (size - 0.8) * (size * 0.5 - 0.8) * (size - 0.4);
        assert_near(cup.volume(), b.volume() - room, 1e-5 * b.volume());
    }
}

#[test]
fn a_rounded_cup_with_a_hole_in_its_floor_gets_a_wall_as_thin_as_one_line() {
    let post = rod(15.0, 30.0, ORIGIN, STANDARD);
    let foot = post.edges_at(&[v3(15.0, 0.0, 0.0)]).unwrap();
    let soft = post.fillet(&foot, 5.0, STANDARD).unwrap();
    let holed = soft
        .cut(&rod(3.0, 40.0, v3(0.0, 0.0, -20.0), STANDARD))
        .unwrap();
    let vase = sound(holed.shell(&sides_facing(&holed, UP), 0.4, STANDARD));
    // the open top is the only face without a wall
    assert!(vase.volume() < 0.4 * holed.area());
    assert!(vase.volume() > 0.4 * (holed.area() - 700.0) * 0.95);
}

/// Points along an arc from one height to another, to the right of its center or to the left
fn arc_between(center: V2, radius: f64, side: f64, [low, high]: [f64; 2]) -> Vec<V2> {
    let [from, to] = [low, high].map(|y| asin((y - center.y) / radius));
    (0..=60)
        .map(|i| {
            let angle = from + (to - from) * f64::from(i) / 60.0;
            v2(
                center.x + side * radius * cos(angle),
                center.y + radius * sin(angle),
            )
        })
        .collect()
}

#[test]
fn a_vase_keeps_its_wall_up_to_a_rim_that_leans_out() {
    // a belly around one center and a neck around another, which leans out by 30 degrees at the
    // top
    let (belly, neck) = (v2(-50.0, 35.0), v2(48.0, 84.96));
    let joint = belly.y + 80.0 / 110.0 * (neck.y - belly.y);
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    for p in arc_between(belly, 80.0, 1.0, [0.0, joint]) {
        side.line_to(p).unwrap();
    }
    for p in arc_between(neck, 30.0, -1.0, [joint, 100.0]) {
        if p.y > joint + 1e-6 {
            side.line_to(p).unwrap();
        }
    }
    side.line_to(v2(0.0, 100.0)).unwrap();
    let outline = Profile::new(side.close().unwrap()).unwrap();
    let vase = revolve(&outline, 360.0, STANDARD).unwrap();
    let made = shaped(vase.shell(&sides_facing(&vase, UP), 3.0, STANDARD), 1, 2);
    let (mut beside, mut high) = (0, 0);
    for &p in made.points().iter() {
        let at = v2(hypot(p.x, p.y), p.z);
        let [to_belly, to_neck] = [belly, neck].map(|c| (at - c).len());
        let is_outside = (to_belly - 80.0).abs() < 0.02 || (to_neck - 30.0).abs() < 0.02;
        if is_outside || p.z < 1e-6 || (p.z - 3.0).abs() < 1e-6 {
            continue;
        }
        assert!(
            (to_belly - 77.0).abs() < 0.02 || (to_neck - 33.0).abs() < 0.02,
            "{p:?}"
        );
        beside += 1;
        high += u32::from(p.z > 97.0);
    }
    assert!(beside > 1000 && high > 100, "{beside} points, {high} high");
}

/// A block whose upper part leans out over a step by `lean` over a height of 20 mm
fn stepped(lean: f64) -> Solid {
    let corners = [
        v2(0.0, 0.0),
        v2(40.0, 0.0),
        v2(40.0, 15.0),
        v2(20.0, 15.0),
        v2(20.0 + lean, 35.0),
        v2(0.0, 35.0),
    ];
    raised(&corners, 30.0)
}

#[test]
fn a_wall_over_an_open_step_keeps_its_foot_where_it_leans_out() {
    for lean in [-10.0, 0.0, 5.0, 10.0, 19.0] {
        let part = stepped(lean);
        let open = faces_at(&part, &[v3(30.0, 15.0, 15.0)]);
        let made = sound(part.shell(&open, 3.0, STANDARD));
        let is_in = |x, y| made.contains(v3(x, y, 15.0));
        // the wall is 3 mm thick square to the leaning face, right down to the step
        let wide = 3.0 * hypot(lean, 20.0) / 20.0;
        for i in 0..10 {
            let behind = 0.3 + 0.24 * f64::from(i);
            assert!(is_in(20.0 - behind * wide / 3.0, 15.1), "{lean} {behind}");
        }
        assert!(!is_in(19.0 - wide, 15.1), "{lean}");
        // the hollow under the open step starts 3 mm from the end and the sides
        assert!(!is_in(30.0, 14.0) && is_in(38.0, 14.0), "{lean}");
    }
}

#[test]
fn a_wall_under_an_open_notch_ends_at_its_sides() {
    // no wall goes under the open floor of the notch, and one stays beside it
    let part = centered(20.0, 20.0, 10.0)
        .cut(&cornered(6.0, 6.0, 4.0, v3(-3.0, -3.0, 3.0)))
        .unwrap();
    let floor = faces_at(&part, &[v3(0.0, 0.0, 3.0)]);
    let made = shaped(part.shell(&floor, 1.0, STANDARD), 1, 2);
    let is_in = |x, z| made.contains(v3(x, 0.0, z));
    assert!(is_in(3.5, 3.5) && !is_in(0.0, 2.5) && !is_in(4.5, 0.0));
}
