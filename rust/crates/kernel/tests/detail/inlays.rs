use std::f64::consts::PI;

use bloodcad_kernel::trig::{hypot, sin_cos_degrees};
use bloodcad_kernel::{
    BoxPosition, CornerJoin, Direction, Drawing, Inlay, InlayLip, Loop, MOST_STRETCH, Meeting,
    Path, Plane, PlaneName, Profile, RectanglePosition, Section, ShapeErrorKind, Solid, Tolerance,
    V3, block, closest_on_triangle, extrude, loft, revolve, v2, v3,
};

use super::made::{assert_sound, bar, disk, standing, upright};
use crate::support::assert_near;
use bloodcad_kernel::{Affine2, DetailError, DetailErrorKind as Kind};

const PLAIN: Tolerance = Tolerance::STANDARD;

fn ring(outer: f64, inner: f64) -> Drawing {
    let holes = vec![Loop::circle(inner).unwrap()];
    Profile::with_holes(Loop::circle(outer).unwrap(), holes)
        .unwrap()
        .into()
}

fn lip(width: f64, below: f64) -> Option<InlayLip> {
    Some(InlayLip { width, below })
}

/// A plate with a corner at the origin
fn plate(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(v3(0.0, 0.0, 0.0))).unwrap()
}

fn along(s: &Solid, d: &Drawing, from: Plane, depth: f64, lip: Option<InlayLip>) -> Inlay {
    s.inlaid_along(d, from, depth, lip, MOST_STRETCH, PLAIN)
        .unwrap()
}

/// Asserts that both pieces are sound, fill the part together and share no volume
#[track_caller]
fn assert_fits(part: &Solid, i: &Inlay) {
    assert_sound(&i.body);
    assert_sound(&i.inlay);
    let shared = match i.body.meeting(&i.inlay).unwrap() {
        Meeting::Unclear => 0.0,
        Meeting::Overlaps { volume } => volume,
        Meeting::Apart { gap } => panic!("{gap} mm apart"),
    };
    assert!(shared < 1e-6, "{shared} mm3 shared");
    assert_near(i.body.volume() + i.inlay.volume(), part.volume(), 1e-4);
    assert!((i.body.bounds().high - part.bounds().high).len() < 1e-9);
}

/// The least and the greatest distance of the floor from the old surface, over the corners and
/// middles of the triangles of the inlay that look down. Walls stand square to the surface
fn depths(part: &Solid, inlay: &Solid, down: V3) -> (f64, f64) {
    let gap = |p: V3| {
        part.places()
            .map(|t| closest_on_triangle(p, t).distance_to(p))
            .fold(f64::INFINITY, f64::min)
    };
    let mut found = (f64::INFINITY, 0.0_f64);
    for t in inlay.triangles() {
        let normal = inlay.normal(t);
        let [a, b, c] = inlay.triangle(t);
        let longest = (b - a).len().max((c - b).len()).max((a - c).len());
        if normal.len() / longest < 1e-3 || normal.unit().dot(down) < 0.7 {
            continue;
        }
        for p in [a, (a + b + c) * (1.0 / 3.0)] {
            let gap = gap(p);
            found = (found.0.min(gap), found.1.max(gap));
        }
    }
    found
}

#[test]
fn an_inlay_in_a_plate_has_the_volume_of_the_drawing_and_of_its_lip() {
    let part = plate(40.0, 30.0, 5.0);
    let drawing: Drawing = bar(10.0, 6.0).into();
    let there = drawing.moved(Affine2::shift(20.0, 15.0)).unwrap();
    let on = part.skin_at(v3(20.0, 15.0, 5.0), Direction::Y).unwrap();
    let plane = Plane::named(PlaneName::Xy, 9.0).unwrap();
    let foot = lip(1.0, 0.75);
    let wide = drawing.offset(1.0, CornerJoin::Round).unwrap();
    let wide = wide.loops().next().unwrap().points(PLAIN).unwrap();
    let ends = wide.iter().cycle().skip(1);
    let wide = wide
        .iter()
        .zip(ends)
        .fold(0.0, |s, (&a, &b)| s + a.cross(b))
        / 2.0;
    assert_near(wide, 12.0 * 8.0 - 4.0 + PI, 0.02);
    for i in [
        part.inlaid(&drawing, &on, 2.0, None, PLAIN).unwrap(),
        along(&part, &there, plane, 2.0, None),
    ] {
        assert_fits(&part, &i);
        assert_near(i.inlay.volume(), 120.0, 1e-6);
    }
    for i in [
        part.inlaid(&drawing, &on, 2.0, foot, PLAIN).unwrap(),
        along(&part, &there, plane, 2.0, foot),
    ] {
        assert_fits(&part, &i);
        assert_near(i.inlay.volume(), 60.0 * 0.75 + wide * 1.25, 1e-6);
        assert_near(i.inlay.bounds().low.z, 3.0, 1e-9);
        assert_near(i.inlay.bounds().high.z, 5.0, 1e-9);
    }
}

#[test]
fn an_inlay_in_a_round_face_has_a_round_floor() {
    let rod = upright(15.0, 30.0);
    let on = standing(&rod, v3(0.0, -15.0, 15.0));
    let made = rod
        .inlaid(&ring(6.0, 3.0), &on, 2.0, lip(1.0, 0.8), PLAIN)
        .unwrap();
    assert_fits(&rod, &made);
    // a band between two radii holds its unrolled area times the mean of both arcs, over the radius
    // of the surface
    let shown = PI * 27.0 * (225.0 - 14.2 * 14.2) / 30.0;
    let foot = PI * 45.0 * (14.2 * 14.2 - 169.0) / 30.0;
    assert_near(made.inlay.volume(), shown + foot, 0.005 * (shown + foot));
    let least = made.inlay.points().iter();
    let least = least.map(|p| hypot(p.x, p.y)).fold(f64::INFINITY, f64::min);
    assert_near(least, 13.0, 0.02);
}

/// Two slopes that meet over the middle of a bar of 40 mm, 30 mm along z
fn bent_bar(middle: f64, sides: f64) -> Solid {
    let corners = [
        v2(-20.0, 0.0),
        v2(20.0, 0.0),
        v2(20.0, sides),
        v2(0.0, middle),
        v2(-20.0, sides),
    ];
    let outline = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    extrude(&outline, 30.0, PLAIN).unwrap()
}

#[test]
fn the_floor_of_an_inlay_goes_on_to_a_sharp_corner_under_a_valley() {
    // two slopes of 30 degrees that meet at the bottom
    let (s, c) = sin_cos_degrees(30.0);
    let trough = bent_bar(20.0, 20.0 + 20.0 * s / c);
    let from = Plane::new(v3(0.0, 50.0, 15.0), Direction::X, Direction::Y).unwrap();
    let made = along(&trough, &bar(10.0, 8.0).into(), from, 2.0, None);
    let straight_down = 2.0 / c;
    assert_fits(&trough, &made);
    assert_near(made.inlay.volume(), 10.0 * 8.0 * straight_down, 1e-6);
    assert_near(made.inlay.bounds().low.y, 20.0 - straight_down, 1e-9);
}

#[test]
fn an_inlay_goes_over_an_edge_with_its_floor_at_the_same_depth_from_both_faces() {
    // two slopes of 20 degrees that meet over x = 0
    let (s, c) = sin_cos_degrees(20.0);
    let roof = bent_bar(20.0, 20.0 - 20.0 * s / c);
    let from = Plane::new(v3(0.0, 30.0, 15.0), Direction::X, Direction::Y).unwrap();
    let made = along(&roof, &bar(10.0, 8.0).into(), from, 2.0, None);
    assert_fits(&roof, &made);
    // the walls go straight down, and the floor lies 2 / cos(20) below both slopes from there
    assert_near(made.inlay.volume(), 10.0 * 8.0 * 2.0 / c, 1e-6);
    let (least, most) = depths(&roof, &made.inlay, v3(0.0, -1.0, 0.0));
    assert_near(least, 2.0, 1e-9);
    assert_near(most, 2.0, 1e-9);
}

/// A plate with a hole of 2 mm radius, whose upper edge is round by 0.5 mm
fn eased_plate() -> Solid {
    let at = BoxPosition::Corner(v3(-12.0, -12.0, 0.0));
    let turn = 0.5 * sin_cos_degrees(45.0).0;
    let mut tool = Path::start(v2(0.0, -1.0)).unwrap();
    tool.line_to(v2(2.0, -1.0))
        .unwrap()
        .line_to(v2(2.0, 4.5))
        .unwrap()
        .arc_through(v2(2.5 - turn, 4.5 + turn), v2(2.5, 5.0))
        .unwrap()
        .line_to(v2(2.5, 6.0))
        .unwrap()
        .line_to(v2(0.0, 6.0))
        .unwrap();
    let tool = Profile::new(tool.close().unwrap()).unwrap();
    block(v3(24.0, 24.0, 5.0), at)
        .unwrap()
        .cut(&revolve(&tool, 360.0, PLAIN).unwrap())
        .unwrap()
}

#[test]
fn a_small_rounding_beside_an_inlay_does_not_get_in_its_way() {
    // it bends more tightly than the ring is deep
    let eased = eased_plate();
    let above = Plane::named(PlaneName::Xy, 9.0).unwrap();
    for r in [2.51, 2.8, 3.0, 4.6] {
        let made = along(&eased, &ring(7.0, r), above, 2.0, None);
        assert_fits(&eased, &made);
        assert_near(made.inlay.volume(), PI * (49.0 - r * r) * 2.0, 0.5);
        assert_near(made.inlay.bounds().low.z, 3.0, 1e-9);
    }
    // over the rounding itself no floor is deep enough
    let over = eased.inlaid_along(&ring(7.0, 2.3), above, 2.0, None, MOST_STRETCH, PLAIN);
    let e = over.unwrap_err();
    assert_eq!(e.kind, Kind::TooDeep);
    let at = e.spot().unwrap();
    assert!(hypot(at.x, at.y) < 2.6 && at.z > 3.0, "{at:?}");
}

/// A handle with elliptic cuts that is thicker in the middle
fn handle() -> Solid {
    let cuts: Vec<Section> = (0..=40)
        .map(|i| {
            let z = 2.0 * f64::from(i);
            let slim = (z - 40.0) * (z - 40.0) / 500.0;
            let outline = Loop::ellipse(17.0 - slim, 13.0 - slim).unwrap();
            Section::at_height(Profile::new(outline).unwrap(), z)
        })
        .collect();
    loft(&cuts, PLAIN).unwrap()
}

#[test]
fn an_inlay_in_a_free_shape_has_an_even_depth() {
    let handle = handle();
    let front = Plane::new(v3(0.0, -30.0, 40.0), Direction::X, Direction::Y.reversed()).unwrap();
    let pad = Loop::rounded_rectangle(14.0, 50.0, 4.0, RectanglePosition::default()).unwrap();
    let pad: Drawing = Profile::new(pad).unwrap().into();
    let made = along(&handle, &pad, front, 3.0, lip(1.0, 1.8));
    assert_fits(&handle, &made);
    // the top of the lip looks up, so only the floor counts
    let (least, most) = depths(&handle, &made.inlay, v3(0.0, 1.0, 0.0));
    assert!(least > 2.97 && most < 3.03, "{least} to {most}");
    // straight sides keep the outline of the drawing, and the lip goes 1 mm past it
    let held = made.inlay.bounds();
    let plain = along(&handle, &pad, front, 3.0, None).inlay.bounds();
    for (b, wide, slack) in [(held, 1.0, 0.01), (plain, 0.0, 1e-6)] {
        assert_near(b.high.x, 7.0 + wide, slack);
        assert_near(b.low.x, -7.0 - wide, slack);
        assert_near(b.low.z, 15.0 - wide, slack);
        assert_near(b.high.z, 65.0 + wide, slack);
    }
    // a projected cut gets shallower where the surface leans
    let cut = handle.engraved_along(pad.profiles(), front, 3.0, MOST_STRETCH, PLAIN);
    assert!(cut.unwrap().least_depth < 2.85);
}

/// The two ways to lay an inlay
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Square,
    Projected,
}

/// Why a drawing around (10, 10) on a plate of 4 mm is no inlay
fn refusal(s: &Solid, d: &Drawing, depth: f64, lip: Option<InlayLip>, way: Way) -> Option<Kind> {
    let made: Result<Inlay, DetailError> = match way {
        Way::Projected => {
            let above = Plane::named(PlaneName::Xy, 30.0).unwrap();
            let there = d.moved(Affine2::shift(10.0, 10.0)).unwrap();
            s.inlaid_along(&there, above, depth, lip, MOST_STRETCH, PLAIN)
        }
        Way::Square => {
            let on = s.skin_at(v3(10.0, 10.0, 4.0), Direction::Y).unwrap();
            s.inlaid(d, &on, depth, lip, PLAIN)
        }
    };
    made.err().map(|e| e.kind)
}

#[test]
fn an_inlay_that_does_not_fit_is_refused() {
    let part = plate(20.0, 20.0, 4.0);
    let (ring, long): (Drawing, Drawing) = (ring(5.0, 1.5), bar(18.0, 6.0).into());
    let held = lip(1.0, 1.0);
    // a room inside of the plate, 1.2 mm under the surface and only below the lip
    let room = block(v3(1.0, 1.0, 1.0), BoxPosition::Corner(v3(15.2, 9.5, 1.8))).unwrap();
    let hollow = part.cut(&room).unwrap();
    for way in [Way::Square, Way::Projected] {
        let cases = [
            (&part, &ring, 2.0, held, None),
            // the lip closes the hole of 1.5 mm in the ring, so the middle hangs on nothing
            (&part, &ring, 2.0, lip(1.6, 1.0), Some(Kind::Loose)),
            // the bar fits, but its lip does not
            (&part, &long, 2.0, None, None),
            (&part, &long, 2.0, lip(1.5, 1.0), Some(Kind::OffFace)),
            (&part, &ring, 4.5, held, Some(Kind::OffFace)),
            (&part, &ring, 0.0, held, Some(Kind::BadDepth)),
            (&part, &ring, 1.0, held, Some(Kind::BadDepth)),
            (&part, &ring, 2.0, lip(1.0, 0.0), Some(Kind::BadDepth)),
            (
                &part,
                &ring,
                2.0,
                lip(-1.0, 1.0),
                Some(Kind::Shape(ShapeErrorKind::BadSize)),
            ),
            (&hollow, &ring, 2.5, held, Some(Kind::OffFace)),
            (&hollow, &ring, 2.5, None, None),
        ];
        for (s, d, depth, lip, wanted) in cases {
            let found = refusal(s, d, depth, lip, way);
            assert_eq!(found, wanted, "{way:?} to {depth} with {lip:?}");
        }
    }
}

#[test]
fn a_piece_that_a_lip_cuts_loose_is_named_by_its_place() {
    let part = plate(20.0, 20.0, 4.0);
    let on = part.skin_at(v3(10.0, 10.0, 4.0), Direction::Y).unwrap();
    let e = part
        .inlaid(&ring(5.0, 1.5), &on, 2.0, lip(1.6, 1.0), PLAIN)
        .unwrap_err();
    let at = e.spot().unwrap();
    assert!(
        hypot(at.x - 10.0, at.y - 10.0) < 1.5 + 1e-9 && at.z > 2.9,
        "{at:?}"
    );
}

#[test]
fn a_floor_deeper_than_a_free_face_bends_is_refused() {
    // the end of a rod with a radius of 3 mm along the drawing
    let outline = Loop::rounded_rectangle(6.0, 20.0, 2.9, RectanglePosition::default()).unwrap();
    let rod = extrude(&Profile::new(outline).unwrap(), 30.0, PLAIN).unwrap();
    let above = Plane::new(v3(0.0, 20.0, 15.0), Direction::X, Direction::Y).unwrap();
    assert_fits(&rod, &along(&rod, &bar(1.6, 10.0).into(), above, 2.0, None));
    // a floor 2 mm below a rod of 6 mm is 2 mm wide
    for (width, depth) in [(1.6, 3.5), (2.2, 2.0)] {
        let strip = bar(width, 10.0).into();
        let made = rod.inlaid_along(&strip, above, depth, None, MOST_STRETCH, PLAIN);
        let e = made.unwrap_err();
        assert_eq!(e.kind, Kind::TooDeep, "{width} wide, {depth} deep");
        assert!(e.spot().unwrap().y > 6.0);
    }
}

#[test]
fn the_faces_of_a_part_keep_their_numbers_in_both_pieces() {
    let part = plate(20.0, 20.0, 4.0);
    let on = part.skin_at(v3(10.0, 10.0, 4.0), Direction::Y).unwrap();
    let made = part
        .inlaid(&disk(3.0).into(), &on, 1.0, None, PLAIN)
        .unwrap();
    // the top of the inlay is a piece of the top of the part
    let top = |s: &Solid| {
        let found = s
            .triangles()
            .find(|&t| s.triangle(t).iter().all(|p| (p.z - 4.0).abs() < 1e-9));
        s.face_numbers()[found.unwrap()]
    };
    assert_eq!(top(&made.inlay), top(&part));
    assert_eq!(top(&made.body), top(&part));
    assert!(top(&part).index() < part.face_count());
}
