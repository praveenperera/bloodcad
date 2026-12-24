use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Affine2, Loop, Profile, Section, ShapeErrorKind, Solid, Tolerance, V2, V3, extrude,
    loft, revolve, trig::cos, v2, v3,
};

use crate::support::{
    aside, assert_near, assert_refused, assert_sound, circle, polygon, profile, rectangle,
    tolerance,
};

const FINE: Tolerance = Tolerance::STANDARD;

fn at_height(p: &Profile, z: f64) -> Section {
    Section::at_height(p.clone(), z)
}

#[test]
fn a_partial_revolution_has_flat_ends_and_the_right_share_of_the_volume() {
    let ring = profile(aside(&rectangle(2.0, 4.0), 6.0, 0.0));
    let turned = |degrees: f64| revolve(&ring, degrees, tolerance(0.0005, 1.0)).unwrap();
    let (whole, part) = (turned(360.0), turned(90.0));
    assert_near(whole.volume(), 2.0 * PI * 6.0 * 8.0, 0.1);
    assert_near(part.volume(), whole.volume() / 4.0, 1e-9);
    assert_eq!((part.euler(), whole.euler()), (2, 0));
    assert_near(part.bounds().low.x, 0.0, 1e-12);
    assert_near(part.bounds().low.y, 0.0, 1e-12);
}

#[test]
fn an_extrusion_keeps_holes_open() {
    let holes = vec![
        aside(&rectangle(4.0, 4.0), -5.0, 0.0),
        aside(&rectangle(2.0, 6.0), 5.0, 1.0),
    ];
    let plate = Profile::with_holes(rectangle(20.0, 10.0), holes).unwrap();
    let s = extrude(&plate, 3.0, FINE).unwrap();
    assert_near(s.volume(), 3.0 * (200.0 - 16.0 - 12.0), 1e-9);
    assert_eq!((s.euler(), s.shell_count()), (-2, 1));
    assert_sound(&s);
    let down = extrude(&plate, -3.0, FINE).unwrap();
    assert_near(down.volume(), s.volume(), 1e-9);
    assert_eq!(down.bounds().low.z, -3.0);
}

#[test]
fn corners_of_holes_on_one_line_do_not_see_through_each_other() {
    // the right tip of the lens, the notch of the arrow and its far corner lie on y = 0
    let holes = vec![
        polygon(&[v2(2.0, 0.0), v2(-4.0, 5.0), v2(6.0, 0.0), v2(-4.0, -5.0)]),
        polygon(&[v2(-1.0, 0.0), v2(-3.0, 1.0), v2(-3.0, -1.0)]),
    ];
    let plate = Profile::with_holes(rectangle(20.0, 20.0), holes).unwrap();
    let s = extrude(&plate, 1.0, FINE).unwrap();
    assert_near(s.volume(), 400.0 - 20.0 - 2.0, 1e-9);
    assert_eq!(s.euler(), -2);
    assert_sound(&s);
}

#[test]
fn a_loft_between_rectangles_is_a_frustum() {
    let square = |side: f64| profile(rectangle(side, side));
    let s = loft(
        &[at_height(&square(6.0), 0.0), at_height(&square(2.0), 9.0)],
        FINE,
    )
    .unwrap();
    assert_near(s.volume(), 9.0 / 3.0 * (36.0 + 4.0 + 12.0), 1e-9);
}

#[test]
fn impossible_sweeps_are_refused() {
    let square = profile(rectangle(2.0, 2.0));
    let disc = profile(aside(&circle(1.0), 3.0, 0.0));
    let nan = f64::NAN;
    assert_refused(revolve(&square, 360.0, FINE), ShapeErrorKind::CrossesAxis);
    for degrees in [0.0, 400.0] {
        assert_refused(revolve(&disc, degrees, FINE), ShapeErrorKind::BadAngle);
    }
    assert_refused(extrude(&square, 0.0, FINE), ShapeErrorKind::Folded);
    assert_refused(extrude(&square, nan, FINE), ShapeErrorKind::OutOfReach);
    // sections out of order, then with different edges
    let stack = [0.0, 2.0, 1.0].map(|z| at_height(&square, z));
    assert_refused(loft(&stack, FINE), ShapeErrorKind::Folded);
    let triangle = profile(polygon(&[v2(0.0, 0.0), v2(1.0, 0.0), v2(0.0, 1.0)]));
    let odd = [at_height(&square, 0.0), at_height(&triangle, 1.0)];
    assert_refused(loft(&odd, FINE), ShapeErrorKind::Mismatch);
}

/// The area that a solid has at a height where it has no corner
fn area_at(s: &Solid, z: f64) -> f64 {
    let mut twice = 0.0;
    for t in s.places() {
        // where the surface comes up through the plane and where it goes down again
        let (mut up, mut down): (Option<V2>, Option<V2>) = (None, None);
        for k in 0..3 {
            let (p, q): (V3, V3) = (t[k], t[(k + 1) % 3]);
            if (p.z > z) != (q.z > z) {
                let at = p + (q - p) * ((z - p.z) / (q.z - p.z));
                *(if q.z > z { &mut up } else { &mut down }) = Some(v2(at.x, at.y));
            }
        }
        if let (Some(up), Some(down)) = (up, down) {
            twice += down.cross(up);
        }
    }
    twice / 2.0
}

#[test]
fn a_blade_that_turns_from_section_to_section_keeps_its_thickness() {
    #[expect(clippy::approx_constant, reason = "a thickness in mm")]
    let thick = 3.14;
    let blade = profile(rectangle(26.0, thick));
    let sections: Vec<Section> = (0..8)
        .map(|i| Section {
            profile: blade.clone(),
            place: Affine::turn_z(2.5 * f64::from(i)).then(Affine::shift(v3(
                0.0,
                0.0,
                10.0 * f64::from(i),
            ))),
        })
        .collect();
    let s = loft(&sections, FINE).unwrap();
    // halfway between two sections, points on straight lines lie closer to the axis by the cosine
    // of half the turn
    let shrink = cos(1.25 * PI / 180.0);
    for i in 0..7 {
        // the tolerance along both long sides
        assert_near(
            area_at(&s, 10.0 * f64::from(i) + 5.0),
            26.0 * thick * shrink * shrink,
            0.01 * 2.0 * 29.2,
        );
    }
    let volume = 26.0 * thick * 70.0 * (1.0 + 2.0 * shrink * shrink) / 3.0;
    assert_near(s.volume(), volume, 0.01 * 58.4 * 70.0);
    assert_sound(&s);
}

/// The same circle with other places for its corners
fn turned_circle(radius: f64) -> Loop {
    circle(radius).moved(Affine2::turn(3.0)).unwrap()
}

#[test]
fn a_thin_strip_turns_around_the_axis() {
    // the strip needs more facets than the tolerance asks for, and every one of them has to get a
    // wall
    let hole = aside(&turned_circle(4.997), 20.0, 0.0);
    let strip = Profile::with_holes(aside(&circle(5.0), 20.0, 0.0), vec![hole]).unwrap();
    for degrees in [90.0, 360.0] {
        let part = revolve(&strip, degrees, FINE).unwrap();
        assert_sound(&part);
        let volume = strip.area() * 20.0 * degrees * PI / 180.0;
        assert_near(part.volume(), volume, 0.02 * part.volume());
    }
}

#[test]
fn lines_that_join_curves_of_a_thin_strip_get_the_same_facets() {
    let strip = Profile::with_holes(circle(5.0), vec![turned_circle(4.997)]).unwrap();
    let tip = polygon(&[v2(5.0, 0.0), v2(0.0, 5.0), v2(-5.0, 0.0), v2(0.0, -5.0)]);
    let frame = Profile::with_holes(tip, vec![turned_circle(1.0)]).unwrap();
    let part = loft(&[at_height(&strip, 0.0), at_height(&frame, 10.0)], FINE).unwrap();
    assert_sound(&part);
    assert_eq!(part.euler(), 0);
    // the area at height t of 1 is (1-t)^2 disc + t^2 square + 2t(1-t) mixed. The mixed area is
    // half of the integral of arc x line' along both, which is 200 / pi. Inside is a cone
    let outside = 10.0 / 3.0 * (PI * 25.0 + 50.0 + 200.0 / PI);
    let inside = 10.0 / 3.0 * PI * (4.997 * 4.997 + 4.997 + 1.0);
    assert_near(part.volume(), outside - inside, 0.3);
}

/// A square tower whose top is turned against its foot
fn twisted(degrees: f64) -> Result<Solid, bloodcad_kernel::ShapeError> {
    let square = profile(rectangle(4.0, 4.0));
    let top = Section {
        profile: square.clone(),
        place: Affine::turn_z(degrees).then(Affine::shift(v3(0.0, 0.0, 6.0))),
    };
    loft(&[Section::at_height(square, 0.0), top], FINE)
}

#[test]
fn a_loft_may_turn_until_its_walls_pull_through_each_other() {
    // straight lines from foot to top leave a waist, which shrinks to a point at half a turn
    for degrees in [30.0, 90.0, 170.0] {
        let s = twisted(degrees).unwrap();
        assert_eq!(s.euler(), 2);
        // the tolerance on all four walls
        let volume = 96.0 * (2.0 + cos(degrees * PI / 180.0)) / 3.0;
        assert_near(s.volume(), volume, 0.01 * 16.0 * 6.0);
    }
    assert_refused(twisted(180.0), ShapeErrorKind::Tangled);
}
