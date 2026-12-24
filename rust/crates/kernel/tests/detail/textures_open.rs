use std::f64::consts::{PI, TAU};

use bloodcad_kernel::{
    Affine, Affine2,
    DetailErrorKind::{OffFace, TooDeep},
    Direction, HeightMap, Loop, ORIGIN, Path, Profile, RingOptions, Section, Skin, Solid,
    TextureEnd::{Inside, Open},
    TextureOptions,
    TextureSpan::{Around, Width},
    Tolerance, V2, V3, loft, revolve, sphere,
    trig::{asin, hypot, sin_cos},
    v2, v3,
};

use super::made::{
    assert_one_body, assert_sound, ball, bar, drill, pointed, post, radius_of, standing, upright,
};
use super::textures::{PLAIN, Way, even, map};
use super::textures_around::bumps;
use super::turned::{barrel, turned};
use crate::support::{around, assert_near, rod, stood};

/// Dents between two heights of a map, 1 where the surface stays
fn dents(from: f64, to: f64) -> HeightMap {
    map(24, 100, |x, y| {
        let is_dent = 1.0 - y > from && 1.0 - y < to && x > 0.3 && x < 0.7;
        if is_dent { 0.0 } else { 1.0 }
    })
}

/// A texture that leaves the part at both ends
fn open(copies: usize, height: f64, relief: f64, cell: f64) -> TextureOptions {
    TextureOptions {
        relief,
        cell,
        low: Open,
        high: Open,
        ..TextureOptions::new(Around(copies), height)
    }
}

#[track_caller]
fn assert_off_face(part: &Solid, map: &HeightMap, on: &Skin, o: TextureOptions) {
    let found = Way::Engraved.refusal(part, map, on, o);
    assert_eq!(found, Some(OffFace), "{o:?}");
}

/// A side of straight lines, turned around the axis
fn lathed(points: &[V2]) -> Solid {
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    for &p in points {
        side.line_to(p).unwrap();
    }
    turned(side, PLAIN)
}

fn ball_at(radius: f64, at: V3) -> Solid {
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    sphere(radius, options).unwrap()
}

#[test]
fn an_open_texture_does_not_go_through_an_even_wall_that_bends() {
    let lamp = ball(15.0, PLAIN)
        .cut(&ball(13.5, PLAIN))
        .unwrap()
        .intersect(&around(40.0, 40.0, 22.0, ORIGIN))
        .unwrap();
    let on = lamp
        .whole_skin_at(v3(0.0, -15.0, 0.0), Direction::Z)
        .unwrap();
    let rough = Tolerance::new(0.03, 8.0).unwrap();
    for (from, to) in [(0.2, 0.35), (0.95, 1.1)] {
        let deep = open(4, on.length, 2.0, 1.5);
        let e = lamp
            .engraved_texture(&dents(from, to), &on.skin, deep, rough)
            .unwrap_err();
        assert_eq!(e.kind, OffFace);
        let less = open(4, on.length, 1.2, 1.5);
        let t = Way::Engraved.put_within(&lamp, &dents(from, to), &on.skin, less, rough);
        assert_sound(&t.solid);
        assert_eq!(t.solid.euler(), lamp.euler());
    }
}

#[test]
fn an_open_texture_does_not_go_through_a_wall_that_runs_out() {
    // a funnel leaves 0.4 mm of the wall at the rim, and another one nothing
    for top in [9.6, 10.0] {
        let mut side = vec![v2(10.0, 0.0), v2(10.0, 20.0)];
        if top < 10.0 {
            side.push(v2(top, 20.0));
        }
        side.extend([v2(5.0, 2.0), v2(0.0, 2.0)]);
        let cup = lathed(&side);
        let on = cup.whole_skin_at(v3(10.0, 0.0, 9.0), Direction::Z).unwrap();
        let o = open(6, on.length, 1.5, 0.8);
        assert_off_face(&cup, &even(0.0), &on.skin, o);
        assert_off_face(&cup, &dents(0.8, 0.95), &on.skin, o);
        // next to the floor the wall is thick enough. Without a rim, even the margin would lower
        // the cup
        let found = Way::Engraved.refusal(&cup, &dents(-0.1, 0.3), &on.skin, o);
        assert_eq!(found, if top < 10.0 { None } else { Some(OffFace) });
    }
}

#[test]
fn an_open_texture_does_not_lower_the_rim_of_a_funnel_with_flat_sides() {
    // the hollow leans by 46 degrees and leaves 0.2 mm of the rim
    let round = lathed(&[
        v2(20.0, 0.0),
        v2(20.0, 20.0),
        v2(19.8, 20.0),
        v2(1.0, 2.0),
        v2(0.0, 2.0),
    ]);
    let hollow = [
        Section::at_height(bar(2.0, 2.0), 2.0),
        Section::at_height(bar(27.8, 27.8), 20.0),
    ];
    let square = upright(20.0, 20.0)
        .cut(&loft(&hollow, PLAIN).unwrap())
        .unwrap();
    let o = open(1, 20.0, 1.5, 1.0);
    for cup in [round, square] {
        let on = standing(&cup, v3(14.142, 14.142, 10.0));
        assert_off_face(&cup, &even(0.0), &on, o);
        let patch = TextureOptions {
            span: Width(9.0),
            ..o
        };
        assert_off_face(&cup, &even(0.0), &on, patch);
    }
    // the end of a rod leans just as much, but nothing lies in front of it
    let slab = around(60.0, 60.0, 60.0, v3(0.0, 0.0, 30.0))
        .moved(Affine::turn_x(45.0))
        .unwrap();
    let rod = post(8.0, 60.0, -30.0, PLAIN).cut(&slab).unwrap();
    for y in [-8.0, 8.0] {
        let at = standing(&rod, v3(0.0, y, y - 6.0));
        let o = TextureOptions {
            cell: 0.5,
            high: Open,
            ..TextureOptions::new(Width(2.0), 12.0)
        };
        let t = Way::Engraved.put(&rod, &even(0.0), &at, o);
        assert_one_body(&t.solid, &rod);
    }
}

#[test]
fn a_texture_goes_over_the_ends_of_a_wide_drum() {
    let drum = upright(100.0, 10.0);
    let on = drum
        .whole_skin_at(v3(100.0, 0.0, 5.0), Direction::Z)
        .unwrap();
    let t = Way::Engraved.put(&drum, &even(0.0), &on.skin, open(1, 10.0, 0.2, 1.0));
    assert_sound(&t.solid);
    let wanted = 0.2 * 10.0 * TAU * 100.0;
    assert_near(drum.volume() - t.solid.volume(), wanted, 30.0);
}

#[test]
fn a_texture_covers_a_ball_whichever_way_its_facets_lie() {
    let part = ball(8.0, PLAIN);
    for up in [v3(1.0, 1.0, 1.0), v3(0.05, 0.0, 1.0)] {
        let up = Direction::new(up).unwrap();
        let z = up.vector();
        let y = v3(0.0, 1.0, 0.0);
        let level = Direction::new(y - z * y.dot(z)).unwrap();
        let on = part.whole_skin_at(level.vector() * 8.0, up).unwrap();
        assert_near(on.length, 8.0 * PI, 1e-6);
        let o = TextureOptions {
            relief: 1.0,
            cell: 1.5,
            ..TextureOptions::new(Around(1), on.length)
        };
        let t = Way::Raised.put(&part, &even(1.0), &on.skin, o);
        assert_sound(&t.solid);
        assert_eq!(t.solid.euler(), 2);
        assert!(t.margin < 0.06, "{}", t.margin);
        for pole in [z * 9.0, z * -9.0] {
            assert_near(t.solid.distance_to(pole), 0.0, 0.02);
        }
        // a length with three digits closes just as well
        let rounded = TextureOptions {
            height: 25.133,
            ..o
        };
        let t = Way::Raised.put(&part, &even(1.0), &on.skin, rounded);
        assert_eq!(t.solid.euler(), 2);
    }
}

#[test]
fn a_skin_ends_where_a_turned_face_was_cut() {
    let vase = barrel(-6.0, 26.0, [-60.0, 60.0]);
    let at = v3(20.0, 0.0, 0.0);
    let whole = vase.whole_skin_at(at, Direction::Z).unwrap();
    assert_near(whole.length, 26.0 * 120.0 * PI / 180.0, 1e-6);
    let part = vase
        .intersect(&around(60.0, 60.0, 30.0, v3(0.0, 0.0, -5.0)))
        .unwrap();
    let on = part.whole_skin_at(at, Direction::Z).unwrap();
    let (low, high) = (asin(20.0 / 26.0), asin(10.0 / 26.0));
    assert_near(on.length, 26.0 * (low + high), 0.01);
    let end = |y: f64| on.skin.place(v2(0.0, y), 0.0).z;
    assert_near(end(0.5 * on.length), 10.0, 0.01);
    assert_near(end(-0.5 * on.length), -20.0, 0.01);
    let t = Way::Engraved.put(&part, &bumps(1), &on.skin, open(8, on.length, 0.8, 0.8));
    assert_sound(&t.solid);
    assert_eq!(t.solid.euler(), part.euler());
}

#[test]
fn a_skin_does_not_close_where_a_ring_was_cut() {
    let edge = Loop::ellipse(4.0, 6.0)
        .unwrap()
        .moved(Affine2::shift(20.0, 0.0))
        .unwrap();
    let ring = revolve(&Profile::new(edge).unwrap(), 360.0, PLAIN).unwrap();
    let at = v3(24.0, 0.0, 0.0);
    let all = ring.whole_skin_at(at, Direction::Z).unwrap().length;
    let part = ring
        .intersect(&around(80.0, 80.0, 20.0, v3(0.0, 0.0, 7.0)))
        .unwrap();
    let on = part.whole_skin_at(at, Direction::Z).unwrap();
    // half of the ring is above the middle, and the rest reaches down to z = -3 on both sides
    let below = on.length - 0.5 * all;
    assert!(all > 31.0 && below > 6.0 && below < 7.5, "{all} {below}");
    let t = Way::Engraved.put(&part, &even(0.0), &on.skin, open(8, on.length, 0.6, 0.8));
    assert_one_body(&t.solid, &part);
}

#[test]
fn an_open_texture_ends_before_the_tip_of_a_steep_cone() {
    let part = pointed(20.0, 3.0, 8.0, PLAIN);
    let on = part
        .whole_skin_at(v3(0.0, -11.5, 4.0), Direction::Z)
        .unwrap();
    let t = Way::Engraved.put(&part, &bumps(1), &on.skin, open(12, on.length, 1.0, 0.6));
    assert_sound(&t.solid);
    assert_eq!(t.solid.euler(), 2);
    let steep = pointed(20.0, 2.0, 12.0, PLAIN);
    let side = standing(&steep, v3(0.0, -11.0, 6.0));
    let o = TextureOptions {
        span: Width(1.0),
        ..open(1, hypot(18.0, 12.0), 1.0, 0.6)
    };
    let patch = Way::Engraved.put(&steep, &bumps(1), &side, o);
    assert_sound(&patch.solid);
    assert_eq!(patch.solid.euler(), 2);
    // here the floor would meet the axis, and the place is on the part
    let blunt = pointed(20.0, 1.0, 8.0, PLAIN);
    let top = blunt
        .whole_skin_at(v3(0.0, -10.5, 4.0), Direction::Z)
        .unwrap();
    let o = open(12, top.length, 1.0, 0.6);
    let e = blunt
        .engraved_texture(&bumps(1), &top.skin, o, PLAIN)
        .unwrap_err();
    assert_eq!(e.kind, TooDeep);
    let place = e.spot().unwrap();
    assert_near(place.z, 8.0, 0.5);
    assert_near(radius_of(place), 1.0, 1.2);
}

#[test]
fn an_open_texture_is_refused_over_a_cavity_and_a_hole_but_not_over_the_ends_of_a_part() {
    let drum = upright(10.0, 20.0);
    let on = standing(&drum, v3(10.0, 0.0, 10.0));
    let o = open(1, 20.0, 1.5, 0.8);
    let t = Way::Engraved.put(&drum, &even(0.0), &on, o);
    assert_eq!(t.solid.euler(), 2);
    // a bubble below the surface, a hole through it, a bore that leaves less wall than the depth, a
    // notch in the rim, and a dish that leaves no rim, so that the end would get lower
    let bubble = ball_at(0.7, v3(8.5, 0.0, 10.0));
    let bar = rod(2.0, 24.0, v3(12.0, 0.0, 10.0), Direction::X);
    let bore = post(9.0, 12.0, -1.0, PLAIN);
    let notch = around(4.0, 3.0, 4.0, v3(10.0, 0.0, 20.0));
    let dish = ball_at(20.0, v3(0.0, 0.0, 37.0));
    for hole in [bubble, bar, bore, notch, dish] {
        assert_off_face(&drum.cut(&hole).unwrap(), &even(0.0), &on, o);
    }
    // these are no obstacle: a narrow bore, a smaller dish in the lid and a bevel on the rim
    let small = ball_at(20.0, v3(0.0, 0.0, 38.5));
    let narrow = drill(6.0, v3(0.0, 0.0, -1.0), Direction::Z);
    let ends = drum.cut(&small).unwrap().cut(&narrow).unwrap();
    let t = Way::Engraved.put(&ends, &even(0.0), &on, o);
    assert_sound(&t.solid);
    assert_eq!(t.solid.euler(), 0);
    let shallow = lathed(&[v2(10.0, 0.0), v2(10.0, 19.5), v2(9.5, 20.0), v2(0.0, 20.0)]);
    let t = Way::Engraved.put(&shallow, &even(0.0), &on, o);
    assert_one_body(&t.solid, &shallow);
}

#[test]
fn a_dish_takes_an_open_texture_up_to_its_rim() {
    // the rim is a ring around the outside, so the end looks away from the axis
    let mut side = Path::start(v2(0.0, 0.0)).unwrap();
    side.line_to(v2(20.0, 0.0))
        .unwrap()
        .line_to(v2(20.0, 4.0))
        .unwrap()
        .arc_through(v2(12.0, 3.0), v2(3.0, 2.0))
        .unwrap()
        .line_to(v2(0.0, 2.0))
        .unwrap();
    let dish = turned(side, PLAIN);
    let on = dish
        .whole_skin_at(v3(12.0, 0.0, 3.0), Direction::X)
        .unwrap();
    let o = TextureOptions {
        low: Inside,
        ..open(12, on.length, 0.6, 0.8)
    };
    let t = Way::Engraved.put(&dish, &bumps(2), &on.skin, o);
    assert_one_body(&t.solid, &dish);
}

#[test]
fn an_open_end_off_the_part_leaves_no_rim() {
    let plate = stood(20.0, 20.0, 5.0);
    let on = plate.skin_at(v3(10.0, 10.0, 5.0), Direction::Y).unwrap();
    let o = TextureOptions {
        span: Width(8.0),
        ..open(1, 20.0, 1.0, 1.0)
    };
    let t = Way::Engraved.put(&plate, &even(0.0), &on, o);
    assert_one_body(&t.solid, &plate);
    // a groove of 8 mm from end to end, 1 mm deep
    assert_near(plate.volume() - t.solid.volume(), 160.0, 1e-6);
}

/// The lowest place of the rim of a cup that ends at `z = top`, around the z axis
///
/// Endless where nothing is left of the last millimeter
fn lowest_rim(cup: &Solid, top: f64) -> f64 {
    const PLACES: u32 = 720;
    let high: Vec<[V3; 3]> = cup
        .triangles()
        .map(|t| cup.triangle(t))
        .filter(|t| t.iter().any(|p| p.z > top - 1.0))
        .collect();
    (0..PLACES).fold(f64::INFINITY, |lowest, i| {
        let (s, c) = sin_cos(TAU * (f64::from(i) + 0.37) / f64::from(PLACES));
        let (along, across) = (v3(c, s, 0.0), v3(-s, c, 0.0));
        let sides = high.iter().flat_map(|&[a, b, c]| [(a, b), (b, c), (c, a)]);
        let here = sides.fold(f64::NEG_INFINITY, |here, (a, b)| {
            let (from, to) = (a.dot(across), b.dot(across));
            let passes = (from > 0.0) != (to > 0.0);
            if !passes {
                return here;
            }
            let p = a + (b - a) * (from / (from - to));
            if p.dot(along) > 0.0 {
                here.max(p.z)
            } else {
                here
            }
        });
        lowest.min(here)
    })
}

#[test]
fn an_open_texture_leaves_the_rim_of_a_thin_funnel_or_is_refused() {
    // grooves of 4 mm down to 0.5 mm, and bumps that reach half as deep at the rim
    let grooves = map(20, 2, |x, _| if (x - 0.5).abs() < 0.1 { 0.0 } else { 1.0 });
    let cuts = [
        (even(0.0), 1, 1.0),
        (grooves.clone(), 3, 1.0),
        (grooves.clone(), 9, 1.0),
        (grooves, 24, 1.0),
        (bumps(1), 5, 0.5),
    ];
    for (rim, low) in [(0.3, 2.0), (0.9, 9.0)] {
        let cup = lathed(&[
            v2(10.0, 0.0),
            v2(10.0, 20.0),
            v2(10.0 - rim, 20.0),
            v2(low, 6.0),
            v2(0.0, 6.0),
        ]);
        let on = cup.whole_skin_at(v3(10.0, 0.0, 9.0), Direction::Z).unwrap();
        for (map, copies, share) in &cuts {
            for over in [-0.2, -0.02, 0.02, 0.2] {
                let o = open(*copies, on.length, (rim + over) / share, 0.5);
                let what = format!("rim {rim}, hollow from {low}, {copies} copies, {over} mm over");
                let made = cup.engraved_texture(map, &on.skin, o, PLAIN);
                // bumps get deeper below the rim, and can come out there first
                let may_fail = over > 0.0 || *share < 1.0;
                match made {
                    Ok(t) => {
                        // cells of 0.5 mm miss the floor of a narrow groove, but not of an even cut
                        assert!(over < 0.0 || *copies > 1, "{what}");
                        assert_near(lowest_rim(&t.solid, 20.0), 20.0, 1e-9);
                    }
                    Err(e) => assert!(may_fail && e.kind == OffFace, "{what}: {e:?}"),
                }
            }
        }
    }
}
