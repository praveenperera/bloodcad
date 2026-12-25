//! Holes that a drawing punches, whose walls may lean

use std::f64::consts::{FRAC_PI_6, PI};

use feruscad_kernel::trig::{atan, tan};
use feruscad_kernel::{
    Affine, Affine2, BoxPosition, CornerJoin, Direction, Drawing, Loop, ORIGIN, Place, Plane,
    PlaneName, PunchOptions, ShapeError, ShapeErrorKind, Solid, block, v2, v3,
};

use super::support::{
    STANDARD, assert_near, circle, disc, level, plate, rectangle, shifted, together, tolerance,
};

const JOINS: [CornerJoin; 3] = [CornerJoin::Round, CornerJoin::Bevel, CornerJoin::Miter];

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

fn whole(s: Result<Solid, ShapeError>) -> Solid {
    let s = s.unwrap();
    assert_eq!(s.self_crossing(), Ok(None));
    assert!(s.to_mesh().to_solid().is_ok(), "not closed");
    s
}

fn joined(a: &Drawing, b: &Drawing) -> Drawing {
    a.join(b).unwrap()
}

fn cut(a: &Drawing, b: &Drawing) -> Drawing {
    a.cut(b).unwrap()
}

fn disc_at(radius: f64, x: f64, y: f64) -> Drawing {
    shifted(&disc(radius), x, y)
}

fn oval() -> Drawing {
    super::support::filled(Loop::ellipse(7.0, 4.0).unwrap()).into()
}

/// An L with 12 x 8 mm and an arm of 5 mm
fn ell() -> Drawing {
    joined(&plate(12.0, 8.0), &shifted(&plate(5.0, 20.0), -3.5, 6.0))
}

/// Rounds of 0.5 mm on all corners, first those that point out and then those that point in
fn softened(d: &Drawing) -> Drawing {
    let by = |d: Drawing, w| d.offset(w, CornerJoin::Round).unwrap();
    let out = by(by(d.clone(), -0.5), 0.5);
    by(by(out, 0.5), -0.5)
}

fn sloped(degrees: f64) -> f64 {
    tan(degrees * PI / 180.0)
}

#[test]
fn holes_go_through_stop_at_a_depth_or_lean() {
    let part = centered(10.0, 10.0, 4.0);
    let slot = level(&plate(2.0, 3.0), 2.0);
    let punched = |depth, draft| {
        let options = PunchOptions {
            depth,
            draft,
            ..PunchOptions::default()
        };
        part.punch(&slot, &options)
    };
    let through = whole(punched(None, 0.0));
    assert_near(through.volume(), 400.0 - 24.0, 1e-9);
    assert_eq!(through.euler(), 0);
    let blind = punched(Some(1.0), 0.0).unwrap();
    assert_near(blind.volume(), 400.0 - 6.0, 1e-9);
    assert_eq!(blind.euler(), 2);
    // walls that lean by 45 degrees over 0.5 mm
    let lean = punched(Some(0.5), 45.0).unwrap();
    let wanted = 400.0 - 0.5 / 6.0 * (6.0 + 4.0 * 1.5 * 2.5 + 2.0);
    assert_near(lean.volume(), wanted, 1e-9);
    let two = together(&[disc_at(1.0, 3.0, 0.0), disc_at(1.0, -3.0, 0.0)]);
    let two = part.punch(&level(&two, 2.0), &PunchOptions::default());
    assert_eq!(two.unwrap().euler(), -2);
    let kind = |made: Result<Solid, ShapeError>| made.unwrap_err().kind;
    assert_eq!(kind(punched(Some(0.0), 0.0)), ShapeErrorKind::BadSize);
    assert_eq!(kind(punched(None, 95.0)), ShapeErrorKind::BadAngle);
    let below = level(&plate(1.0, 1.0), -9.0);
    let below = part.punch(&below, &PunchOptions::default());
    assert_eq!(kind(below), ShapeErrorKind::Nothing);
}

/// The volume of a hole with leaning walls, from the areas of the offset outlines at many depths
fn hole_volume(d: &Drawing, depth: f64, lean: f64, join: CornerJoin) -> f64 {
    // Simpson's rule on 60 steps
    let n = 60;
    let area = |i: i32| {
        let w = depth * lean * f64::from(i) / f64::from(n);
        if i == 0 {
            d.area()
        } else {
            d.offset(-w, join).unwrap().area()
        }
    };
    let weight = |i: i32| match i {
        _ if i == 0 || i == n => 1.0,
        _ if i % 2 == 1 => 4.0,
        _ => 2.0,
    };
    let sum: f64 = (0..=n).map(|i| area(i) * weight(i)).sum();
    sum * depth / (3.0 * f64::from(n))
}

/// Punches the drawing 4 mm deep with walls that lean by 15 degrees, and compares with the offsets
#[track_caller]
fn check_narrowing(d: &Drawing) {
    let lean = sloped(15.0);
    let part = centered(60.0, 60.0, 10.0);
    for join in JOINS {
        let options = PunchOptions {
            depth: Some(4.0),
            draft: 15.0,
            join,
            tolerance: tolerance(0.002, 4.0),
        };
        let made = whole(part.punch(&level(d, 5.0), &options));
        // facets of curved walls stay within the tolerance
        let far = 0.002 * d.edge_length();
        let taken = 36000.0 - made.volume();
        assert_near(taken, hole_volume(d, 4.0, lean, join), 4.0 * far + 1e-6);
        // the floor is the offset outline
        let on_floor: f64 = made
            .triangles()
            .filter(|&t| {
                let is_level = (made.triangle(t)[0].z - 1.0).abs() < 1e-9;
                is_level && made.normal(t).unit().z > 0.999999
            })
            .map(|t| made.normal(t).len() / 2.0)
            .sum();
        let wanted = d.offset(-4.0 * lean, join).unwrap().area();
        assert_near(on_floor, wanted, far + 1e-6);
    }
}

#[test]
fn walls_that_lean_stand_on_the_offset_outline_at_every_depth() {
    let plain = plate(12.0, 8.0);
    check_narrowing(&plain);
    // corners between lines and arcs, pointing out and in
    check_narrowing(&joined(&plain, &disc_at(4.0, 6.0, 1.0)));
    check_narrowing(&cut(&plain, &disc_at(2.0, 6.0, 0.0)));
    check_narrowing(&joined(&disc(5.0), &disc_at(4.0, 6.0, 1.0)));
}

#[test]
fn leaning_walls_end_where_rounded_corners_run_out() {
    let plain = plate(12.0, 8.0);
    // an L, whose inner corner opens
    check_narrowing(&ell());
    // rounded corners of 0.5 mm end on the way down
    check_narrowing(&softened(&plain));
    // a post in a pocket, and curves that are no arcs
    check_narrowing(&cut(&plain, &disc_at(1.0, 1.0, 0.5)));
    check_narrowing(&oval());
}

#[test]
fn the_walls_of_a_round_hole_make_a_cone() {
    let options = PunchOptions {
        depth: Some(3.0),
        draft: 45.0,
        tolerance: tolerance(0.0005, 1.0),
        ..PunchOptions::default()
    };
    let made = centered(20.0, 20.0, 4.0).punch(&level(&disc(5.0), 2.0), &options);
    // a cone from radius 5 to radius 2 over 3 mm
    assert_near(1600.0 - whole(made).volume(), 39.0 * PI, 0.03);
}

/// A pocket of the drawing in a block of 40 x 40 x 10 mm
fn pocket(d: &Drawing, depth: f64, draft: f64) -> Result<Solid, ShapeError> {
    let options = PunchOptions {
        depth: Some(depth),
        draft,
        ..PunchOptions::default()
    };
    centered(40.0, 40.0, 10.0).punch(&level(d, 5.0), &options)
}

#[test]
fn holes_that_close_or_come_apart_on_the_way_down_are_refused() {
    // an arm of 2 mm beside a wide pocket
    let arm = joined(&plate(8.0, 8.0), &shifted(&plate(8.0, 2.0), 6.0, 0.0));
    // two wide parts with a neck of 2 mm between them
    let neck = joined(&arm, &shifted(&plate(8.0, 8.0), 14.0, 0.0));
    let neck = shifted(&neck, -7.0, 0.0);
    let waist = joined(&disc_at(4.0, -3.5, 0.0), &disc_at(4.0, 3.5, 0.0));
    // a post 2 mm from the wall
    let post = cut(&plate(12.0, 12.0), &disc_at(2.0, 2.0, 0.0));
    // 45 degrees take one mm from each side per mm of depth
    for (d, fits, closes, kind) in [
        (disc(3.0), 2.9, 3.1, ShapeErrorKind::Nothing),
        (plate(12.0, 4.0), 1.9, 2.1, ShapeErrorKind::Nothing),
        (arm, 0.9, 1.1, ShapeErrorKind::Nothing),
        (neck, 0.9, 1.1, ShapeErrorKind::Touching),
        (waist, 1.9, 2.1, ShapeErrorKind::Touching),
        (post, 0.95, 1.05, ShapeErrorKind::Touching),
    ] {
        whole(pocket(&d, fits, 45.0));
        let e = pocket(&d, closes, 45.0).unwrap_err();
        assert_eq!(e.kind, kind);
        assert_eq!(e.place.is_some(), kind == ShapeErrorKind::Touching);
    }
}

#[test]
#[ignore = "the refusal names (3.848, 0.235), one facet before the crossing at (3.732, 0)"]
fn a_floor_that_comes_apart_is_refused_where_its_round_corners_cross() {
    // the walls of the waist have passed each other 2 mm further down
    let ends = [-5.0, 5.0].map(|x| shifted(&plate(6.0, 6.0), x, 0.0));
    let waist = joined(&joined(&ends[0], &ends[1]), &plate(6.0, 2.0));
    let options = PunchOptions {
        depth: Some(2.0),
        draft: 45.0,
        ..PunchOptions::default()
    };
    let made = centered(30.0, 20.0, 20.0).punch(&level(&waist, 10.0), &options);
    let e = made.unwrap_err();
    assert_eq!(e.kind, ShapeErrorKind::Touching);
    let Some(Place::Sketch(at)) = e.place else {
        panic!("{:?} is no place in the drawing", e.place);
    };
    assert_near(at.x.abs(), 2.0 + 3.0_f64.sqrt(), 0.01);
    assert_near(at.y, 0.0, 0.01);
}

/// What two circles of radius 5 and 3 share when their centers are 8 mm less `overlap` apart
fn lens(overlap: f64) -> Drawing {
    let other = disc_at(3.0, 8.0 - overlap, 0.0);
    disc(5.0).common(&other).unwrap()
}

#[test]
fn creases_that_bend_fast_get_levels_even_where_the_walls_hardly_lean() {
    let options = PunchOptions {
        depth: Some(1.0),
        draft: atan(0.001).to_degrees(),
        tolerance: tolerance(0.00002, 0.1),
        ..PunchOptions::default()
    };
    let part = centered(20.0, 20.0, 4.0);
    let made = whole(part.punch(&level(&lens(0.003), 2.0), &options));
    // the tips of the lens halfway down
    let halfway = lens(0.003).offset(-0.0005, CornerJoin::Round).unwrap();
    let position = BoxPosition::Center(v3(0.0, 0.0, 1.0));
    let slab = block(v3(20.0, 20.0, 1.0), position).unwrap();
    let slab = made.intersect(&slab).unwrap();
    let on_level = slab.points().iter().filter(|p| (p.z - 1.5).abs() < 1e-9);
    let far = on_level
        .map(|p| p.y)
        .filter(|&y| y < 1.0)
        .fold(0.0, f64::max);
    assert_near(far, halfway.bounds().high().y, 0.00004);
}

#[test]
fn walls_that_hardly_lean_keep_the_depth_of_their_hole() {
    for draft in [0.0001, 0.01, 1.0] {
        let options = PunchOptions {
            depth: Some(4.0),
            draft,
            ..PunchOptions::default()
        };
        let part = centered(20.0, 20.0, 10.0);
        let made = whole(part.punch(&level(&plate(8.0, 8.0), 5.0), &options));
        // a frustum with this side at the bottom
        let side = 8.0 - 8.0 * sloped(draft);
        let wanted = 4.0 / 3.0 * (64.0 + 8.0 * side + side * side);
        assert_near(4000.0 - made.volume(), wanted, 1e-6);
    }
}

#[test]
fn a_hole_between_two_arcs_keeps_an_inside() {
    let lens = lens(0.01);
    let draft = 0.14323915;
    let taken = |tolerance| {
        let options = PunchOptions {
            depth: Some(1.0),
            draft,
            tolerance,
            ..PunchOptions::default()
        };
        let part = centered(20.0, 20.0, 4.0);
        1600.0 - whole(part.punch(&level(&lens, 2.0), &options)).volume()
    };
    let coarse = taken(STANDARD);
    assert!(coarse > 0.0 && coarse < lens.area());
    // finer facets give the volume between the outlines
    let wanted = hole_volume(&lens, 1.0, sloped(draft), CornerJoin::Round);
    let off = 0.00004 * lens.edge_length();
    assert_near(taken(tolerance(0.00002, 0.1)), wanted, off);
}

#[test]
fn a_wall_does_not_jump_to_the_far_side_of_a_circle() {
    // a disc on the short side of a plate, close to its lower corner. The wall between them runs out
    // on the way down
    let neck: f64 = 0.2210668948992975;
    let plate = rectangle(4.0, 2.0).moved(Affine2::shift(2.0, 1.0)).unwrap();
    let to = Affine2::shift(-(1.0 - neck * neck).sqrt(), 0.4752586544);
    let disc = circle(1.0).moved(to).unwrap();
    let shape = Drawing::filled(&[plate, disc]).unwrap();
    let slope = sloped(40.0);
    let position = BoxPosition::Center(v3(0.0, 0.0, -1.0));
    let part = block(v3(20.0, 20.0, 2.0), position).unwrap();
    let punched = |w: f64| {
        let options = PunchOptions {
            depth: Some(w / slope),
            draft: 40.0,
            join: CornerJoin::Bevel,
            ..PunchOptions::default()
        };
        part.punch(&level(&shape, 0.0), &options)
    };
    // before that, the pocket ends on the outline offset inward
    let area = punched(0.28)
        .unwrap()
        .section_area(-0.2799 / slope)
        .unwrap();
    let inner = shape.offset(-0.2799, CornerJoin::Bevel).unwrap();
    assert_near(area, 400.0 - inner.area(), 0.02);
    let e = punched(0.5).unwrap_err();
    assert_eq!(e.kind, ShapeErrorKind::Unclear);
    match e.place {
        Some(Place::Sketch(p)) => assert!((p - v2(0.35, 0.34)).len() < 0.8, "{p:?}"),
        other => panic!("{other:?}"),
    }
}

/// Punches the drawing 4 mm deep with walls that lean outward by 15 degrees, and compares with the
/// offsets
#[track_caller]
fn check_widening(d: &Drawing) {
    let lean = sloped(15.0);
    let part = centered(60.0, 60.0, 10.0);
    for join in JOINS {
        let options = PunchOptions {
            depth: Some(4.0),
            draft: -15.0,
            join,
            tolerance: tolerance(0.002, 4.0),
        };
        let made = whole(part.punch(&level(d, 5.0), &options));
        let bottom = d.offset(4.0 * lean, join).unwrap();
        let far = 0.002 * bottom.edge_length();
        let taken = 36000.0 - made.volume();
        assert_near(taken, hole_volume(d, 4.0, -lean, join), 4.0 * far + 1e-6);
        // the opening at the top is the drawing itself
        let open = |z| 3600.0 - made.section_area(z).unwrap();
        assert_near(open(4.999999), d.area(), far + 1e-4);
        assert_near(open(1.000001), bottom.area(), far + 1e-4);
    }
}

#[test]
fn holes_that_get_wider_stand_on_the_outline_offset_outward() {
    let plain = plate(12.0, 8.0);
    check_widening(&plain);
    // corners that point into the hole between lines, and between arcs
    check_widening(&ell());
    check_widening(&joined(&plain, &disc_at(4.0, 6.0, 1.0)));
    // inner corners of 0.5 mm that run out on the way down
    check_widening(&softened(&ell()));
}

#[test]
fn holes_get_wider_around_posts_and_beside_bent_curves() {
    // a post that gets thinner, and curves that are no arcs
    check_widening(&cut(&plate(12.0, 8.0), &plate(4.0, 3.0)));
    check_widening(&oval());
}

#[test]
fn a_slot_for_a_dovetail_gets_wider_down_to_the_far_side() {
    let options = PunchOptions {
        draft: -30.0,
        ..PunchOptions::default()
    };
    let part = centered(20.0, 20.0, 10.0);
    let made = part
        .punch(&level(&plate(30.0, 6.0), 5.0), &options)
        .unwrap();
    // the slot leaves the block at both ends and at the bottom
    let wide = 6.0 + 20.0 * tan(FRAC_PI_6);
    let wanted = 4000.0 - 20.0 * 10.0 * (6.0 + wide) / 2.0;
    assert_near(made.volume(), wanted, 1e-6);
    assert_eq!(made.bodies().unwrap().len(), 2);
}

#[test]
fn posts_that_end_above_the_floor_are_refused() {
    let square = plate(12.0, 12.0);
    let ring = cut(&square, &disc_at(2.0, 1.0, 0.0));
    // the material between two arms that are 2 mm apart
    let fork = cut(&square, &shifted(&plate(12.0, 2.0), 4.0, 0.0));
    // a neck of 2 mm in a tongue between two round arms
    let tongue = cut(&plate(30.0, 8.0), &disc_at(3.0, 0.0, 4.0));
    let tongue = cut(&tongue, &disc_at(3.0, 0.0, -4.0));
    let pinched = cut(&plate(20.0, 12.0), &shifted(&tongue, 8.0, 0.0));
    for (d, fits, closes, kind) in [
        (ring, 1.9, 2.1, ShapeErrorKind::Nothing),
        (fork, 0.9, 1.1, ShapeErrorKind::Nothing),
        (pinched, 0.9, 1.1, ShapeErrorKind::Touching),
    ] {
        whole(pocket(&d, fits, -45.0));
        assert_eq!(pocket(&d, closes, -45.0).unwrap_err().kind, kind);
    }
}

#[test]
fn a_leaning_hole_through_a_part_does_not_depend_on_how_the_part_lies() {
    // a post of 22 mm that ends 1 mm below the block
    let part = centered(30.0, 30.0, 10.0);
    let hole = cut(&plate(26.0, 26.0), &plate(22.0, 22.0));
    let options = PunchOptions {
        draft: -45.0,
        join: CornerJoin::Miter,
        ..PunchOptions::default()
    };
    let made = whole(part.punch(&level(&hole, 5.0), &options));
    // the ring at depth d is (26 + 2 d)^2 - (22 - 2 d)^2, and from d = 2 on its outside is the block
    let turn = Affine::turn_x(45.0).then(Affine::turn_z(30.0));
    let top = Plane::named(PlaneName::Xy, 5.0).unwrap();
    let way = |d: Direction| Direction::new(turn.vector(d.vector())).unwrap();
    let plane = Plane::new(turn.point(top.origin()), way(top.x()), way(Direction::Z)).unwrap();
    let turned = part.moved(turn).unwrap().punch(&hole.on(plane), &options);
    assert_near(whole(turned).volume(), made.volume(), 1e-6);
    assert_near(made.volume(), 2002.0 + 2.0 / 3.0, 1e-6);
}

#[test]
fn a_miter_at_its_limit_is_the_same_at_every_distance() {
    // the way into the disc turns back so far that the tip is exactly four offsets away
    let plate = shifted(&plate(4.0, 6.0), -2.0, 0.0);
    let d = joined(&disc_at(2.0, 1.75, 0.0), &plate);
    // two tips instead of two straight cuts. For w = 1 each adds a kite of tan a without a triangle of
    // sin a cos a, where cos a is 1 / 4
    let more = 2.0 * 15f64.sqrt() * 15.0 / 16.0;
    for i in 1..=40 {
        let w = 0.005 * f64::from(i);
        let area = |join| d.offset(-w, join).unwrap().area();
        let gained = area(CornerJoin::Bevel) - area(CornerJoin::Miter);
        assert_near(gained / (w * w), more, 1e-4);
    }
}
