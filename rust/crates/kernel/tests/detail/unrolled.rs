use std::f64::consts::{PI, TAU};

use feruscad_kernel::{
    Affine, Affine2, BoxPosition, CornerJoin, Direction, Drawing, END_FACE, FillRule, Loop,
    Profile, START_FACE, Surface, Tolerance, V2, V3, block, closest_on_triangle,
    trig::{atan2, cos, hypot, sin},
    v2, v3,
};

use super::made::{
    area_of, arrow, assert_one_body, assert_sound, bar, bar_at, corners, engrave_fault, fine,
    pointed, post, radius_of, raise_fault, standing, upright,
};
use crate::support::{around, assert_near, shifted, stood};

const PLAIN: Tolerance = Tolerance::STANDARD;

#[test]
fn a_block_on_a_cylinder_has_its_exact_volume_depth_and_length() {
    let part = post(15.0, 30.0, 0.0, fine());
    let on = standing(&part, v3(0.0, -15.0, 15.0));
    assert_near(on.turn_length().unwrap(), TAU * 15.0, 1e-9);
    let blocks = [bar(20.0, 6.0)];
    let up = part.raised(&blocks, &on, 0.8, fine()).unwrap();
    let down = part.engraved(&blocks, &on, 0.8, fine()).unwrap();
    // a shell of 0.8 mm over an area of 120 mm², wider on the outside and narrower on the inside.
    // facets of both surfaces may be off by 0.001 mm
    let shell = |bend: f64| 120.0 * 0.8 * (1.0 + bend * 0.4 / 15.0);
    assert_near(up.volume() - part.volume(), shell(1.0), 120.0 * 0.0011);
    assert_near(part.volume() - down.volume(), shell(-1.0), 120.0 * 0.0011);
    for (s, f, radius) in [(&up, END_FACE, 15.8), (&down, START_FACE, 14.2)] {
        let face = f.behind(&part);
        let mut low = v2(0.0, 30.0);
        let mut high = v2(0.0, 0.0);
        for p in corners(s, face) {
            assert_near(radius_of(p), radius, 1e-9);
            let turn = atan2(p.x, -p.y) * 15.0;
            low = v2(low.x.min(turn), low.y.min(p.z));
            high = v2(high.x.max(turn), high.y.max(p.z));
        }
        // lengths along the surface are those of the drawing
        assert_near(low.x, -10.0, 1e-9);
        assert_near(high.x, 10.0, 1e-9);
        assert_near(low.y, 12.0, 1e-9);
        assert_near(high.y, 18.0, 1e-9);
        let Some(Surface::Cylinder {
            radius: r, hollow, ..
        }) = s.surface(face)
        else {
            panic!("the face lost its cylinder");
        };
        assert_near(r, radius, 1e-12);
        assert!(!hollow);
        assert_one_body(s, &part);
    }
}

#[test]
fn drawings_in_a_hole_stand_out_towards_its_axis() {
    let bore = post(15.0, 24.0, -2.0, fine());
    let tube = post(20.0, 20.0, 0.0, fine()).cut(&bore).unwrap();
    let on = standing(&tube, v3(15.0, 0.0, 10.0));
    let blocks = [bar(12.0, 5.0)];
    let up = tube.raised(&blocks, &on, 1.0, fine()).unwrap();
    let down = tube.engraved(&blocks, &on, 1.0, fine()).unwrap();
    let slack = 60.0 * 0.0022;
    let added = up.volume() - tube.volume();
    assert_near(added, 60.0 * (1.0 - 0.5 / 15.0), slack);
    let taken = tube.volume() - down.volume();
    assert_near(taken, 60.0 * (1.0 + 0.5 / 15.0), slack);
    for p in corners(&up, END_FACE.behind(&tube)) {
        assert_near(radius_of(p), 14.0, 1e-9);
    }
    for p in corners(&down, START_FACE.behind(&tube)) {
        assert_near(radius_of(p), 16.0, 1e-9);
    }
    assert_sound(&up);
    assert_sound(&down);
    // seen from the axis, x of the drawing runs to the right: at (15, 0) with z up that is towards
    // -y
    let s = tube.raised(&[arrow()], &on, 1.0, PLAIN).unwrap();
    let tip = corners(&s, END_FACE.behind(&tube))
        .iter()
        .fold(0.0_f64, |least, p| least.min(p.y));
    assert_near(tip, -14.0 * sin(5.0 / 15.0), 1e-9);
}

/// The space that a height over a cone takes up more than over a flat face, by small squares
fn bent_space() -> f64 {
    let mut bent = 0.0;
    for i in 0..140 {
        for j in 0..80 {
            let (x, y) = (-6.95 + 0.1 * f64::from(i), 35.05 + 0.1 * f64::from(j));
            bent += 0.01 * 12.0 / 5.0 / hypot(x, y);
        }
    }
    bent
}

#[test]
fn a_drawing_on_a_cone_keeps_its_lengths_and_its_depth() {
    // 10 mm wide at the top, 20 at the base, 24 high, so the side is 26 long and leans by 22.6
    // degrees
    let body = pointed(20.0, 10.0, 24.0, fine());
    let around = upright(30.0, 24.0).cut(&body).unwrap();
    let blocks = [bar(14.0, 8.0)];
    for (part, hollow) in [(&body, false), (&around, true)] {
        let on = standing(part, v3(0.0, 15.0, 12.0));
        for raised in [true, false] {
            let s = if raised {
                part.raised(&blocks, &on, 0.6, fine())
            } else {
                part.engraved(&blocks, &on, 0.6, fine())
            }
            .unwrap();
            let out = if raised == hollow { -0.6 } else { 0.6 };
            let face = if raised { END_FACE } else { START_FACE }.behind(part);
            // the tip lies 48 above the base, and the place 39 from it along the side
            let mut spots: Vec<V2> = Vec::new();
            for p in corners(&s, face) {
                let (across, down) = (radius_of(p), 48.0 - p.z);
                assert_near(across * 12.0 / 13.0 - down * 5.0 / 13.0, out, 0.001);
                // back on the surface, then unrolled
                let along = across * 5.0 / 13.0 + down * 12.0 / 13.0;
                let turn = atan2(-p.x, p.y) * 5.0 / 13.0;
                spots.push(v2(along * sin(turn), along * cos(turn) - 39.0));
            }
            for corner in [v2(-7.0, -4.0), v2(7.0, -4.0), v2(7.0, 4.0), v2(-7.0, 4.0)] {
                assert!(spots.iter().any(|&q| (q - corner).len() < 0.001));
            }
            // a shell of a curved surface: the bend is 12/13 over the distance from the axis
            let wanted = 112.0 * 0.6 + 0.18 * bent_space() * out.signum();
            let changed = (s.volume() - part.volume()).abs();
            assert_near(changed, wanted, 112.0 * 0.0022);
            let Some(Surface::Cone {
                axis,
                degrees,
                hollow: inside,
            }) = s.surface(face)
            else {
                panic!("the face lost its cone");
            };
            assert_eq!(inside, hollow);
            assert_near(degrees, atan2(5.0, 12.0) * 180.0 / PI, 1e-9);
            assert_near(axis.through.z, 48.0 + out * 13.0 / 5.0, 1e-9);
            assert_sound(&s);
        }
    }
}

#[test]
fn a_narrow_round_end_takes_a_drawing_wherever_its_facets_lie() {
    // the corners of these ends lie between the points of the round tool
    for (radius, width) in [(100.0, 3.0), (300.0, 4.0), (1000.0, 8.0)] {
        for turned in [0.0, 0.4, 0.8] {
            let tool = post(radius, 20.0, -5.0, PLAIN)
                .moved(Affine::turn_z(turned))
                .unwrap();
            let corner = v3(radius - 15.0, -width / 2.0, 0.0);
            let bar_end = block(v3(20.0, width, 10.0), BoxPosition::Corner(corner)).unwrap();
            let part = bar_end.intersect(&tool).unwrap();
            let on = standing(&part, v3(radius, 0.0, 5.0));
            let area = [bar(0.6 * width, 4.0)];
            let size = 2.4 * width;
            let up = part.raised(&area, &on, 0.5, PLAIN).unwrap();
            let down = part.engraved(&area, &on, 0.5, PLAIN).unwrap();
            assert_near(up.volume() - part.volume(), 0.5 * size, 0.012 * size);
            assert_near(part.volume() - down.volume(), 0.5 * size, 0.012 * size);
        }
    }
}

#[test]
fn a_drawing_may_end_exactly_at_the_edge_of_its_face() {
    let flat = stood(20.0, 20.0, 6.0);
    let top = flat.skin_at(v3(10.0, 10.0, 6.0), Direction::Y).unwrap();
    let across = [bar(20.0, 4.0)];
    let up = flat.raised(&across, &top, 0.5, PLAIN).unwrap();
    let down = flat.engraved(&across, &top, 0.5, PLAIN).unwrap();
    assert_near(up.volume() - flat.volume(), 40.0, 1e-9);
    assert_near(flat.volume() - down.volume(), 40.0, 1e-9);
    let part = upright(10.0, 20.0);
    let side = standing(&part, v3(10.0, 0.0, 10.0));
    let along = [bar(4.0, 20.0)];
    for s in [
        part.raised(&along, &side, 0.5, PLAIN).unwrap(),
        part.engraved(&along, &side, 0.5, PLAIN).unwrap(),
    ] {
        assert_one_body(&s, &part);
    }
}

#[test]
fn a_coarse_part_takes_a_fine_drawing() {
    let rod = post(15.0, 24.0, -2.0, Tolerance::new(0.2, 90.0).unwrap());
    let hole = upright(20.0, 20.0).cut(&rod).unwrap();
    for part in [hole, rod] {
        // the facets lie more than 0.1 mm off the true surface
        let sag = part
            .triangles()
            .map(|t| part.triangle(t))
            .filter(|t| t.iter().all(|&p| (radius_of(p) - 15.0).abs() < 1e-9))
            .map(|[a, b, _]| 15.0 - radius_of((a + b) * 0.5))
            .fold(0.0, f64::max);
        assert!(sag > 0.1, "{sag}");
        let on = standing(&part, v3(15.0, 0.0, 10.0));
        let area = [bar(4.0, 4.0)];
        let down = part.engraved(&area, &on, 0.5, PLAIN).unwrap();
        assert_one_body(&down, &part);
        // the depth counts from the true surface
        let taken = part.volume() - down.volume();
        assert!(taken > 16.0 * 0.3 && taken < 16.0 * 0.72, "{taken}");
        assert_sound(&part.raised(&area, &on, 0.5, PLAIN).unwrap());
    }
}

#[test]
fn a_drawing_turns_with_its_upright_direction_and_works_on_flat_faces() {
    let part = post(10.0, 40.0, 0.0, fine());
    // along the part: x of the drawing runs up when its y points to the left
    let left = Direction::X.reversed();
    let on = part.skin_at(v3(0.0, -10.0, 20.0), left).unwrap();
    let s = part.raised(&[bar(20.0, 4.0)], &on, 0.5, PLAIN).unwrap();
    let heights: Vec<f64> = corners(&s, END_FACE.behind(&part))
        .iter()
        .map(|p| p.z)
        .collect();
    assert_near(heights.iter().copied().fold(40.0, f64::min), 10.0, 1e-9);
    assert_near(heights.iter().copied().fold(0.0, f64::max), 30.0, 1e-9);
    let top = part.skin_at(v3(2.0, 0.0, 40.0), Direction::Y).unwrap();
    assert_eq!(top.turn_length(), None);
    let area = [bar(4.0, 2.0)];
    let up = part.raised(&area, &top, 0.5, PLAIN).unwrap();
    assert_near(up.volume() - part.volume(), 4.0, 1e-9);
    assert_near(up.bounds().high.z, 40.5, 1e-12);
    let down = part.engraved(&area, &top, 0.5, PLAIN).unwrap();
    assert_near(part.volume() - down.volume(), 4.0, 1e-9);
}

#[test]
fn every_area_gets_faces_of_its_own() {
    let part = upright(15.0, 12.0);
    let on = standing(&part, v3(0.0, -15.0, 6.0));
    let ring = {
        let hole = Loop::circle(1.0).unwrap();
        Profile::with_holes(Loop::circle(2.0).unwrap(), vec![hole]).unwrap()
    };
    let areas = [bar(4.0, 6.0), ring.moved(Affine2::shift(6.0, 0.0)).unwrap()];
    let s = part.raised(&areas, &on, 0.8, PLAIN).unwrap();
    // each has a low face, a high face and one wall for each edge
    let mut first = part.face_count();
    for area in &areas {
        let face = END_FACE.behind(&part);
        let face = s
            .face_numbers()
            .iter()
            .copied()
            .find(|f| f.index() == first + face.index() - part.face_count())
            .unwrap();
        assert!(area_of(&s, face) > 0.9 * area.area());
        assert!(matches!(s.surface(face), Some(Surface::Cylinder { .. })));
        first += 2 + area.loops().iter().map(|l| l.curves().len()).sum::<usize>();
    }
    assert_eq!(first, s.face_count());
    assert_one_body(&s, &part);
}

#[test]
fn only_a_cone_bends_a_line_of_text() {
    let part = pointed(18.0, 12.0, 14.0, PLAIN);
    let at = v3(0.0, -15.0, 7.0);
    // the tip lies 42 above the base
    let level = -(35.0_f64 * 35.0 + 225.0).sqrt();
    assert_near(standing(&part, at).bend().unwrap(), level, 1e-9);
    let over = part.skin_at(at, Direction::Z.reversed()).unwrap();
    assert_near(over.bend().unwrap(), -level, 1e-9);
    let rod = upright(5.0, 5.0);
    assert_eq!(standing(&rod, v3(5.0, 0.0, 2.0)).bend(), None);
}

/// The place of the first area that has the given fault
#[track_caller]
fn place_of(found: (feruscad_kernel::DetailErrorKind, Option<V3>), kind: &str) -> V3 {
    assert_eq!(format!("{:?}", found.0), kind);
    found.1.expect("the fault has a place")
}

#[test]
fn an_error_names_the_place_on_the_part_that_does_not_fit() {
    let part = upright(10.0, 20.0);
    let on = standing(&part, v3(10.0, 0.0, 10.0));
    // over the upper end, and over a hole of 0.5 mm that is 3 mm above the place
    let over = bar_at(4.0, 2.0, (0.0, 10.0));
    let end = place_of(raise_fault(&part, over, &on, 0.5), "OffFace");
    assert!(end.z > 20.0 && end.z < 21.0 && end.y.abs() < 2.0);
    assert_near(radius_of(end), 10.0, 0.1);
    let bore = super::made::drill(0.5, v3(0.0, 0.0, 13.0), Direction::X);
    let drilled = part.cut(&bore).unwrap();
    let area = || bar_at(4.0, 2.0, (0.0, 3.0));
    for found in [
        raise_fault(&drilled, area(), &on, 0.5),
        engrave_fault(&drilled, area(), &on, 0.5),
    ] {
        let hole = place_of(found, "OffFace");
        assert!(hypot(hole.y, hole.z - 13.0) < 0.55, "{hole:?}");
        assert_near(hole.x, 10.0, 0.6);
    }
    // two areas that overlap by 1 mm, 2 to 3 mm to the right of the place, and one inside of the
    // other
    let meet = |areas: [Profile; 2]| {
        let e = part.raised(&areas, &on, 0.5, PLAIN).unwrap_err();
        place_of((e.kind, e.spot()), "AreasMeet")
    };
    let twins = meet([bar(4.0, 2.0), bar_at(4.0, 2.0, (3.0, 0.0))]);
    let turn = atan2(twins.y, twins.x) * 10.0;
    assert!(turn > 0.9 && turn < 2.1, "{turn}");
    assert_near(radius_of(twins), 10.2, 0.4);
    let nested = meet([bar(6.0, 6.0), bar_at(1.0, 1.0, (2.0, 2.0))]);
    assert_near(nested.z, 12.0, 0.6);
    // a collar over the upper edge of the drawing
    let collar = part.union(&post(12.0, 4.0, 10.8, PLAIN)).unwrap();
    let above = place_of(engrave_fault(&collar, bar(4.0, 2.0), &on, 0.5), "Blocked");
    assert!(above.z > 10.7 && above.z < 11.01 && above.x > 9.5);
}

#[test]
fn the_outline_of_a_flat_face_rises_from_it() {
    let ell = [
        v2(0.0, 0.0),
        v2(30.0, 0.0),
        v2(30.0, 5.0),
        v2(5.0, 5.0),
        v2(5.0, 20.0),
        v2(0.0, 20.0),
    ];
    let part = crate::support::raised(Loop::polygon(&ell).unwrap(), 12.0, PLAIN);
    let part = shifted(&part, 3.0, -4.0, 7.0);
    // the end face has the outline of the L, and the other end looks the other way
    for (z, low, high) in [(19.0, 7.0, 20.0), (7.0, 6.0, 19.0)] {
        let face = part.face_outline_at(v3(5.0, 0.0, z), Direction::Y).unwrap();
        let area = Profile::new(face.outline().clone()).unwrap();
        let s = part.raised(&[area], face.skin(), 1.0, PLAIN).unwrap();
        assert_near(s.volume() - part.volume(), 225.0, 1e-6);
        assert_near(s.bounds().low.z, low, 1e-9);
        assert_near(s.bounds().high.z, high, 1e-9);
    }
}

#[test]
fn a_frame_that_follows_the_edge_of_a_round_face_goes_back_onto_it() {
    let part = upright(10.0, 20.0);
    // cut at an angle, so that the upper edge of the face is a wave
    let turned = Affine::turn_x(30.0).then(Affine::shift(v3(0.0, 0.0, 20.0)));
    let over = around(60.0, 60.0, 40.0, v3(0.0, 0.0, 20.0)).moved(turned);
    let slanted = upright(10.0, 40.0).cut(&over.unwrap()).unwrap();
    let whole = 3.0 * (TAU * 10.0 - 2.0 + 18.0 - 3.0);
    for (solid, area) in [(part, Some(whole)), (slanted, None)] {
        let side = solid
            .face_outline_at(v3(0.0, -10.0, 5.0), Direction::Z)
            .unwrap();
        let outline = Drawing::from_loops(&[side.outline().clone()], FillRule::EvenOdd);
        let border = outline.unwrap().offset(-1.0, CornerJoin::Round).unwrap();
        let inner = border.offset(-1.5, CornerJoin::Round).unwrap();
        let frame = border.cut(&inner).unwrap();
        if let Some(area) = area {
            assert_near(frame.area(), area, 1e-6);
        }
        let s = solid
            .raised(frame.profiles(), side.skin(), 0.8, PLAIN)
            .unwrap();
        // the frame is a little longer on its outside
        let wanted = frame.area() * 0.8 * (1.0 + 0.4 / 10.0);
        assert_near(s.volume() - solid.volume(), wanted, 0.012 * frame.area());
        assert_one_body(&s, &solid);
    }
}

#[test]
fn a_deep_slanted_side_in_a_round_wall_follows_the_way_down_from_the_drawing() {
    // two triangles from the surface to the floor would be 0.04 mm off
    let rod = upright(15.0, 40.0);
    let on = standing(&rod, v3(0.0, -15.0, 20.0));
    let corners = [v2(-5.0, -6.0), v2(-3.0, -6.0), v2(5.0, 6.0), v2(3.0, 6.0)];
    let slanted = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    let cut = rod.engraved(&[slanted], &on, 4.0, PLAIN).unwrap();
    let mut most = 0.0_f64;
    for i in 1..200 {
        for j in 1..20 {
            let share = f64::from(i) / 200.0;
            let drawn = v2(-3.0 + 8.0 * share, -6.0 + 12.0 * share);
            let there = on.place(drawn, -0.2 * f64::from(j));
            let near = cut
                .triangles()
                .map(|t| closest_on_triangle(there, cut.triangle(t)));
            most = near
                .map(|p| p.distance_to(there))
                .fold(f64::INFINITY, f64::min)
                .max(most);
        }
    }
    assert!(most < 0.015, "{most}");
}
