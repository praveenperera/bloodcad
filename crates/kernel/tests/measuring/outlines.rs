use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine, Direction, Drawing, FaceOutline, Loop, ORIGIN, Profile, RectanglePosition, RingOptions,
    RoundOptions, SkinErrorKind, Solid, Tolerance, V2, V3, cone, cylinder, extrude, revolve,
    sphere,
    trig::{asin, sin_cos_degrees},
    v2, v3,
};

use crate::files::stored;
use crate::support::{around, assert_near, raised, rod, rounded_bar, shifted, stood};

fn upright(radius: f64, height: f64) -> Solid {
    cylinder(radius, height, RoundOptions::default()).unwrap()
}

/// The outline of a face, once every point of it lies on the surface of the part
#[track_caller]
fn outline(s: &Solid, at: V3, up: Direction) -> FaceOutline {
    let o = s.face_outline_at(at, up).unwrap();
    assert!((o.skin().place(v2(0.0, 0.0), 0.0) - at).len() < 1e-9);
    for c in o.outline().curves() {
        let p = c.from_point();
        let place = o.skin().place(p, 0.0);
        // cuts leave corners on the facets, a little under the round surface
        assert!(s.distance_to(place) < 0.011, "{p:?} is off at {place:?}");
    }
    o
}

struct Ring {
    area: f64,
    corners: usize,
    low: V2,
    high: V2,
}

#[track_caller]
fn ring(s: &Solid, at: V3, up: Direction) -> Ring {
    let o = outline(s, at, up);
    let b = o.outline().bounds();
    Ring {
        area: o.outline().area(),
        corners: o.outline().curves().len(),
        low: b.low(),
        high: b.high(),
    }
}

/// A cylinder of 10 mm that ends at 20 mm in the middle, in a plane that leans
fn slanted(degrees: f64) -> Solid {
    let turned = Affine::turn_x(degrees).then(Affine::shift(v3(0.0, 0.0, 20.0)));
    let over = around(60.0, 60.0, 40.0, v3(0.0, 0.0, 20.0));
    upright(10.0, 40.0)
        .cut(&over.moved(turned).unwrap())
        .unwrap()
}

#[test]
fn the_outline_of_a_flat_face_lies_on_the_face() {
    // an L with its length along y
    let ell = [
        v2(0.0, 0.0),
        v2(30.0, 0.0),
        v2(30.0, 5.0),
        v2(5.0, 5.0),
        v2(5.0, 20.0),
        v2(0.0, 20.0),
    ];
    let part = raised(Loop::polygon(&ell).unwrap(), 12.0, Tolerance::default());
    let part = shifted(&part, 3.0, -4.0, 7.0);
    // the end face has the outline of the L, and the other end looks the other way
    for (z, over) in [(19.0, 20.0), (7.0, 6.0)] {
        let o = outline(&part, v3(5.0, 0.0, z), Direction::Y);
        assert_near(o.outline().area(), 30.0 * 5.0 + 5.0 * 15.0, 1e-9);
        assert_eq!(o.outline().curves().len(), 6);
        assert_near(o.skin().place(v2(1.0, 2.0), 1.0).z, over, 1e-9);
        assert_eq!(o.skin().turn_length(), None);
    }
    // a hole in the upper face of the base is left out
    let bore = rod(2.0, 20.0, v3(20.0, 0.0, 13.0), Direction::Y);
    let holed = part.cut(&bore).unwrap();
    let base = ring(&holed, v3(25.0, 1.0, 9.0), Direction::Z);
    assert_near(base.area, 25.0 * 12.0, 1e-9);
    assert_eq!(base.corners, 4);

    // a tilted cylinder: its end is a circle of facets, within the tolerance of 0.01
    let place = Affine::turn_x(40.0).then(Affine::shift(v3(1.0, 2.0, 3.0)));
    let tilted = upright(4.0, 10.0).moved(place).unwrap();
    let end = ring(&tilted, place.point(v3(1.0, 1.0, 10.0)), Direction::Y).area;
    let full = 16.0 * PI;
    assert!(end < full && end > full - 8.0 * PI * 0.01, "{end}");

    // two blocks side by side have one face on top, also where they meet
    let beside = shifted(&stood(3.0, 5.0, 6.0), 4.0, 0.0, 0.0);
    let pair = stood(4.0, 5.0, 6.0).union(&beside).unwrap();
    for x in [1.0, 4.0] {
        let top = ring(&pair, v3(x, 2.0, 6.0), Direction::Y);
        assert_near(top.area, 35.0, 1e-9);
    }
}

#[test]
fn a_whole_cylinder_unrolls_to_a_rectangle_around_the_place() {
    let part = upright(10.0, 20.0);
    for (at, up) in [
        (v3(0.0, -10.0, 5.0), Direction::Z),
        (v3(10.0, 0.0, 15.0), Direction::Z.reversed()),
    ] {
        let r = ring(&part, at, up);
        assert_eq!(r.corners, 4);
        assert_near(r.area, TAU * 200.0, 1e-9);
        assert_near(r.low.x, -PI * 10.0, 1e-9);
        assert_near(r.high.x, PI * 10.0, 1e-9);
        assert_near(r.low.y, -5.0, 1e-9);
        assert_near(r.high.y, 15.0, 1e-9);
        let skin = part.skin_at(at, up).unwrap();
        assert_near(skin.turn_length().unwrap(), TAU * 10.0, 1e-9);
        // a point goes onto the part and back
        let p = skin.place(v2(7.0, 3.0), 0.5);
        assert_near(v2(p.x, p.y).len(), 10.5, 1e-9);
        assert_near((skin.point(p) - v2(7.0, 3.0)).len(), 0.0, 1e-9);
    }
    // the inner side of a tube
    let tube = upright(12.0, 20.0).cut(&rod(10.0, 30.0, v3(0.0, 0.0, 10.0), Direction::Z));
    let inner = ring(&tube.unwrap(), v3(10.0, 0.0, 10.0), Direction::Z);
    assert_near(inner.area, TAU * 200.0, 1e-6);
    // the outline leaves out a hole through the wall
    let bore = rod(3.0, 60.0, v3(0.0, 0.0, 10.0), Direction::X);
    let drilled = part.cut(&bore).unwrap();
    for at in [v3(0.0, -10.0, 10.0), v3(-10.0, 0.0, 18.0)] {
        let r = ring(&drilled, at, Direction::Z);
        assert_near(r.area, TAU * 200.0, 1e-6);
    }
}

#[test]
fn part_of_a_round_face_unrolls_with_its_true_lengths() {
    // a third of a turn of a cylinder, and its flat side
    let bar = Loop::rectangle(4.0, 6.0, RectanglePosition::Center(v2(8.0, 3.0))).unwrap();
    let wedge = revolve(&Profile::new(bar).unwrap(), 120.0, Tolerance::default()).unwrap();
    let (sin, cos) = sin_cos_degrees(60.0);
    let r = ring(&wedge, v3(10.0 * cos, 10.0 * sin, 2.0), Direction::Z);
    assert_eq!(r.corners, 4);
    assert_near(r.high.x - r.low.x, 10.0 * TAU / 3.0, 1e-9);
    assert_near(r.high.y - r.low.y, 6.0, 1e-9);
    assert_near(r.low.x + r.high.x, 0.0, 1e-9);
    assert_near(r.low.y, -2.0, 1e-9);
    let flat = ring(&wedge, v3(8.0, 0.0, 3.0), Direction::Z);
    assert_eq!(flat.corners, 4);
    assert_near(flat.area, 24.0, 1e-9);
}

#[test]
fn a_cylinder_with_a_slanted_end_unrolls_to_a_wave() {
    // the end leans by 45 degrees, from 10 to 30 mm high
    let part = slanted(45.0);
    for at in [v3(0.0, -10.0, 4.0), v3(10.0, 0.0, 4.0), v3(0.0, 10.0, 4.0)] {
        let r = ring(&part, at, Direction::Z);
        assert_near(r.area, TAU * 10.0 * 20.0, 0.5);
        assert_near(r.high.y - r.low.y, 30.0, 0.01);
        assert_near(r.high.x, PI * 10.0, 1e-9);
    }
}

#[test]
fn a_cone_unrolls_to_a_slice_of_a_disk() {
    // the side of a cone 15 wide and 20 high is 25 long, and so is the disk
    let whole = cone(15.0, 0.0, 20.0, RoundOptions::default()).unwrap();
    let r = ring(&whole, v3(7.5, 0.0, 10.0), Direction::Z);
    assert_near(r.area, PI * 15.0 * 25.0, 1.5);
    assert_near(r.low.y, -12.5, 1e-9);
    let part = cone(15.0, 6.0, 12.0, RoundOptions::default()).unwrap();
    let bent = ring(&part, v3(0.0, -10.5, 6.0), Direction::Z);
    assert_near(bent.area, PI * 21.0 * 15.0, 1.5);
}

#[test]
fn a_face_past_the_far_side_or_through_a_tip_keeps_its_shape() {
    // three quarters of a turn, seen from near its start
    let bar = Loop::rectangle(4.0, 6.0, RectanglePosition::Center(v2(8.0, 3.0))).unwrap();
    let part = revolve(&Profile::new(bar).unwrap(), 270.0, Tolerance::default()).unwrap();
    let (sin, cos) = sin_cos_degrees(10.0);
    let r = ring(&part, v3(10.0 * cos, 10.0 * sin, 3.0), Direction::Z);
    let degree = 10.0 * TAU / 360.0;
    assert_eq!(r.corners, 4);
    assert_near(r.low.x, -10.0 * degree, 1e-9);
    assert_near(r.high.x, 260.0 * degree, 1e-9);
    // slices of a cone, whose edges meet in the tip
    let side = Loop::polygon(&[v2(0.0, 0.0), v2(15.0, 0.0), v2(0.0, 20.0)]).unwrap();
    let side = Profile::new(side).unwrap();
    for angle in [120.0, 270.0] {
        let slice = revolve(&side, angle, Tolerance::default()).unwrap();
        for share in [0.1, 0.5, 0.9] {
            let (sin, cos) = sin_cos_degrees(angle * share + 0.3);
            let at = v3(7.5 * cos, 7.5 * sin, 10.0);
            let bent = ring(&slice, at, Direction::Z);
            assert_near(bent.area, PI * 15.0 * 25.0 * angle / 360.0, 1.5);
        }
    }
}

#[test]
fn a_step_on_the_far_side_is_cut_open_on_its_corner() {
    // half of the cylinder is 10 mm lower, and the steps lie in front and on the far side
    let half = around(40.0, 20.0, 20.0, v3(0.0, 10.0, 20.0));
    let low = upright(10.0, 20.0).cut(&half).unwrap();
    for (x, y) in [
        (10.0, 0.0),
        (-10.0, 0.0),
        (0.0, -10.0),
        (0.0, 10.0),
        (-6.0, 8.0),
        (-6.0, -8.0),
    ] {
        let r = ring(&low, v3(x, y, 5.0), Direction::Z);
        assert_near(r.area, PI * 10.0 * 30.0, 1e-3);
        assert_eq!(r.corners, if y == 0.0 { 6 } else { 8 }, "at ({x}, {y})");
    }
}

#[test]
fn an_edge_that_winds_across_the_far_side_is_refused() {
    // a slot from the top that turns back twice, so that its edge meets the line at x = 0 several
    // times
    let hook = [
        v2(-6.0, 21.0),
        v2(-6.0, 6.0),
        v2(5.0, 6.0),
        v2(5.0, 14.0),
        v2(-1.0, 14.0),
        v2(-1.0, 11.0),
        v2(2.0, 11.0),
        v2(2.0, 9.0),
        v2(-3.0, 9.0),
        v2(-3.0, 21.0),
    ];
    let hook = Profile::new(Loop::polygon(&hook).unwrap()).unwrap();
    // the slot is cut into the side at y = -10
    let slot = extrude(&hook, 20.0, Tolerance::default()).unwrap();
    let slot = slot.moved(Affine::turn_x(90.0)).unwrap();
    let part = upright(10.0, 20.0).cut(&slot).unwrap();
    let behind = v3(0.0, 10.0, 3.0);
    let refused = part.face_outline_at(behind, Direction::Z).unwrap_err();
    assert_eq!(refused.kind, SkinErrorKind::AcrossCut);
    // from the side, the line lies elsewhere, and the slot is a notch in the upper edge
    let r = ring(&part, v3(-10.0, 0.0, 3.0), Direction::Z);
    let arc: f64 = [
        (-6.0, -3.0, 14.0),
        (-3.0, 5.0, 3.0),
        (2.0, 5.0, 2.0),
        (-1.0, 5.0, 3.0),
    ]
    .into_iter()
    .map(|(from, to, tall): (f64, f64, f64)| 10.0 * (asin(to / 10.0) - asin(from / 10.0)) * tall)
    .sum();
    // the corners of the slot lie on facets, up to 0.01 mm below the round surface
    assert_near(r.area, TAU * 200.0 - arc, 0.3);
}

#[test]
fn a_drawing_is_stretched_over_the_box_of_a_face() {
    let part = stood(30.0, 20.0, 5.0);
    let o = outline(&part, v3(10.0, 5.0, 5.0), Direction::Y);
    let half = Loop::polygon(&[v2(0.0, 0.0), v2(1.0, 0.0), v2(1.0, 1.0)]).unwrap();
    let half = o.fitted(&Drawing::filled(&[half]).unwrap()).unwrap();
    assert_near(half.area(), 300.0, 1e-9);
    let b = half.bounds();
    assert_near((b.low() - v2(-10.0, -5.0)).len(), 0.0, 1e-12);
    assert_near((b.high() - v2(20.0, 15.0)).len(), 0.0, 1e-12);
}

#[test]
fn a_place_without_one_flat_or_rolled_face_is_refused_there() {
    let kind_at = |s: &Solid, at: V3, up: Direction| {
        let e = s.skin_at(at, up).unwrap_err();
        assert_eq!(e.place, at);
        e.kind
    };
    let part = stood(10.0, 10.0, 10.0);
    // 0.1 mm beside the face is near enough, and more is not
    part.skin_at(v3(5.0, 5.0, 10.09), Direction::Y).unwrap();
    let off = kind_at(&part, v3(5.0, 5.0, 10.11), Direction::Y);
    assert_eq!(off, SkinErrorKind::OffSurface);
    let rim = kind_at(&part, v3(5.0, 0.0, 10.0), Direction::X);
    assert_eq!(rim, SkinErrorKind::OnEdge);
    let out = kind_at(&part, v3(5.0, 5.0, 10.0), Direction::Z);
    assert_eq!(out, SkinErrorKind::NoDirection);
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    let bulge = ball.face_outline_at(v3(5.0, 0.0, 0.0), Direction::Z);
    assert_eq!(bulge.unwrap_err().kind, SkinErrorKind::CannotUnroll);
    let tip = cone(5.0, 0.0, 8.0, RoundOptions::default()).unwrap();
    let tip = kind_at(&tip, v3(0.0, 0.0, 8.0), Direction::X);
    assert_eq!(tip, SkinErrorKind::NoDirection);
    // a file shows the surface of a round side, and none with a name for an oval one
    let coarse = Tolerance::new(5.0, 45.0).unwrap();
    let pin = raised(Loop::circle(3.0).unwrap(), 10.0, coarse);
    let file = pin.with_faces_by_angle(50.0).unwrap();
    let side = file.skin_at(v3(3.0, 0.0, 5.0), Direction::Z).unwrap();
    assert_near(side.turn_length().unwrap(), TAU * 3.0, 1e-9);
    let oval = raised(Loop::ellipse(6.0, 3.0).unwrap(), 10.0, Tolerance::default());
    let file = oval.with_faces_by_angle(50.0).unwrap();
    let unknown = kind_at(&file, v3(6.0, 0.0, 5.0), Direction::Z);
    assert_eq!(unknown, SkinErrorKind::Unrecorded);
    let nowhere = part.skin_at(v3(f64::NAN, 0.0, 0.0), Direction::Y);
    assert_eq!(nowhere.unwrap_err().kind, SkinErrorKind::OffSurface);
}

#[test]
fn a_file_gives_the_wall_of_a_hole_and_a_rod_the_skin_that_they_were_built_with() {
    let hole = rod(10.0, 40.0, ORIGIN, Direction::Z);
    let tube = around(30.0, 30.0, 20.0, ORIGIN).cut(&hole).unwrap();
    let pin = rod(8.0, 20.0, ORIGIN, Direction::Z);
    for (part, radius) in [(tube, 10.0), (pin, 8.0)] {
        let at = v3(radius, 0.0, 3.0);
        let built = part.skin_at(at, Direction::Z).unwrap();
        let shown = stored(&part).skin_at(at, Direction::Z).unwrap();
        assert_near(shown.turn_length().unwrap(), TAU * radius, 1e-9);
        for p in [v2(0.0, 0.0), v2(2.0, 1.0), v2(-3.0, 2.0)] {
            for height in [0.0, 0.5] {
                let off = shown.place(p, height) - built.place(p, height);
                assert_near(off.len(), 0.0, 1e-9);
            }
        }
    }
}

#[test]
fn a_file_gives_a_round_corner_the_outline_of_its_own_and_not_of_the_walls_beside_it() {
    // by its angles alone, all of the side is one smooth face
    let bar = rounded_bar(10.0, 6.0, 2.0, 5.0, Tolerance::default());
    let at = v3(8.0 + 2f64.sqrt(), 4.0 + 2f64.sqrt(), 2.0);
    let read = stored(&bar);
    let built = bar.face_outline_at(at, Direction::Z).unwrap();
    let shown = read.face_outline_at(at, Direction::Z).unwrap();
    for o in [built, shown] {
        let b = o.outline().bounds();
        assert_near(b.width(), TAU * 2.0 / 4.0, 1e-5);
        assert_near(b.height(), 5.0, 1e-9);
    }
}

#[test]
fn a_ball_from_a_file_takes_a_skin_from_pole_to_pole() {
    let ball = sphere(10.0, RingOptions::default()).unwrap();
    let at = v3(10.0, 0.0, 0.0);
    let built = ball.whole_skin_at(at, Direction::Z).unwrap();
    let shown = stored(&ball).whole_skin_at(at, Direction::Z).unwrap();
    assert_near(shown.length, built.length, 1e-6);
    assert_near(built.length, TAU * 5.0, 0.1);
    for p in [v2(0.0, 0.0), v2(2.0, 1.0), v2(-3.0, 8.0)] {
        let off = shown.skin.place(p, 0.5) - built.skin.place(p, 0.5);
        assert_near(off.len(), 0.0, 1e-6);
    }
}
