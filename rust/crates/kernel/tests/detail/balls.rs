use bloodcad_kernel::{
    DetailErrorKind::{OffFace, TooDeep, TooSteep},
    Direction, END_FACE, FaceNumber, START_FACE, Surface, Tolerance,
    trig::{hypot, sin, sin_cos},
    v2, v3,
};

use super::made::{
    arrow, assert_one_body, assert_sound, ball, ball_fine, bar, corners, cube, drill,
    engrave_fault, raise_fault, standing,
};
use crate::support::{assert_at, assert_near};

const PLAIN: Tolerance = Tolerance::STANDARD;

/// The solid angle of a rectangle of a drawing on a ball, by small squares
fn solid_angle(x: f64, y: f64, radius: f64) -> f64 {
    let (dx, dy) = (x / 200.0, y / 200.0);
    let mut sum = 0.0;
    for i in 0..200 {
        for j in 0..200 {
            let across = (f64::from(i) + 0.5) * dx - x / 2.0;
            let along = (f64::from(j) + 0.5) * dy - y / 2.0;
            let turn = hypot(across, along) / radius;
            sum += dx * dy * sin(turn) / turn;
        }
    }
    sum / (radius * radius)
}

/// The space between two balls over a solid angle
fn shell(angle: f64, low: f64, high: f64) -> f64 {
    angle * (cube(high) - cube(low)) / 3.0
}

#[test]
fn a_block_on_a_ball_has_its_exact_volume_and_an_even_depth() {
    let part = ball(12.0, ball_fine());
    let on = standing(&part, v3(6.0, -12.0 * 0.75_f64.sqrt(), 0.0));
    let angle = solid_angle(10.0, 6.0, 12.0);
    let area = [bar(10.0, 6.0)];
    let up = part.raised(&area, &on, 0.8, ball_fine()).unwrap();
    let down = part.engraved(&area, &on, 0.8, None, ball_fine()).unwrap();
    // facets of both surfaces may be off by 0.004 mm
    let slack = 60.0 * 0.0088;
    assert_near(up.volume() - part.volume(), shell(angle, 12.0, 12.8), slack);
    assert_near(
        part.volume() - down.volume(),
        shell(angle, 11.2, 12.0),
        slack,
    );
    for (s, f, radius) in [(&up, END_FACE, 12.8), (&down, START_FACE, 11.2)] {
        let face = f.behind(&part);
        for p in corners(s, face) {
            assert!(p.len() < radius + 1e-9 && p.len() > radius - 0.0041);
        }
        let Some(Surface::Sphere {
            center,
            radius: r,
            hollow,
        }) = s.surface(face)
        else {
            panic!("the face lost its ball");
        };
        assert_near(r, radius, 1e-9);
        assert!(!hollow && center.len() < 1e-9);
        assert_one_body(s, &part);
        // two faces and four walls, which are square to the ball
        assert_eq!(s.face_count(), part.face_count() + 6);
        for wall in 0..4 {
            let number = FaceNumber::wall(wall).behind(&part);
            for t in s.triangles().filter(|&t| s.face_numbers()[t] == number) {
                let lean = s.normal(t).unit().dot(s.triangle(t)[0].unit());
                assert_near(lean, 0.0, 1e-4);
            }
        }
    }
}

#[test]
fn a_drawing_in_a_hollow_ball_stands_out_towards_its_center() {
    let hollow = ball(16.0, PLAIN).cut(&ball(12.0, ball_fine())).unwrap();
    let on = standing(&hollow, v3(12.0, 0.0, 0.0));
    let angle = solid_angle(8.0, 8.0, 12.0);
    let area = [bar(8.0, 8.0)];
    let up = hollow.raised(&area, &on, 1.0, ball_fine()).unwrap();
    let down = hollow
        .engraved(&area, &on, 1.0, Some(4.0), ball_fine())
        .unwrap();
    let slack = 64.0 * 0.0088;
    let (added, taken) = (
        up.volume() - hollow.volume(),
        hollow.volume() - down.volume(),
    );
    assert_near(added, shell(angle, 11.0, 12.0), slack);
    assert_near(taken, shell(angle, 12.0, 13.0), slack);
    assert_sound(&up);
    assert_sound(&down);
    // seen from the center, x of the drawing runs to the right: at (12, 0) with z up that is
    // towards -y
    let s = hollow.raised(&[arrow()], &on, 1.0, PLAIN).unwrap();
    let tip = corners(&s, END_FACE.behind(&hollow))
        .iter()
        .fold(0.0_f64, |least, p| least.min(p.y));
    assert_near(tip, -11.0 * sin(5.0 / 12.0), 0.01);
}

#[test]
fn a_point_on_a_ball_keeps_its_distance_and_its_direction_from_the_place() {
    let on = standing(&ball(10.0, PLAIN), v3(0.0, -10.0, 0.0));
    assert_eq!(on.turn_length(), None);
    assert_eq!(on.bend(), None);
    // a quarter of a radian to the right, up and at an angle
    let (s, c) = sin_cos(0.25);
    for (p, wanted) in [
        (v2(0.0, 0.0), v3(0.0, -10.0, 0.0)),
        (v2(2.5, 0.0), v3(10.0 * s, -10.0 * c, 0.0)),
        (v2(0.0, 2.5), v3(0.0, -10.0 * c, 10.0 * s)),
        (v2(-1.5, 2.0), v3(-6.0 * s, -10.0 * c, 8.0 * s)),
    ] {
        assert_at(on.place(p, 0.0), wanted, 1e-9);
        assert_at(on.place(p, 0.5), wanted * 1.05, 1e-9);
        assert!((on.point(wanted * 1.05) - p).len() < 1e-9);
    }
}

#[test]
fn a_drawing_that_goes_too_far_around_a_ball_or_to_its_center_is_refused() {
    let part = ball(10.0, PLAIN);
    let on = standing(&part, v3(0.0, -10.0, 0.0));
    // lines are 1.25 times shorter at 11.31 mm from the place
    let wide = part.raised(&[bar(22.0, 2.0)], &on, 0.5, PLAIN).unwrap();
    assert!(wide.volume() > part.volume() + 15.0);
    assert_eq!(raise_fault(&part, bar(23.0, 2.0), &on, 0.5).0, TooSteep);
    assert_eq!(engrave_fault(&part, bar(4.0, 2.0), &on, 10.0).0, TooDeep);
    let (kind, place) = raise_fault(&part, bar(24.0, 0.2), &on, 0.5);
    let place = place.unwrap();
    assert_eq!(kind, TooSteep);
    assert_near(place.len(), 10.0, 1e-9);
    assert_near(place.x.abs(), 10.0 * sin(1.131), 1e-3);
    // a hole beside the place
    let bore = drill(1.0, v3(3.0, 0.0, 0.0), Direction::Y.reversed());
    let drilled = part.cut(&bore).unwrap();
    let (kind, hole) = raise_fault(&drilled, bar(8.0, 4.0), &on, 0.5);
    let hole = hole.unwrap();
    assert_eq!(kind, OffFace);
    assert!(hypot(hole.x - 3.0, hole.z) < 1.0);
    assert_near(hole.len(), 10.0, 0.5);
}
