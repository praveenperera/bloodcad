//! Seams that a ball fills

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Blend, ChosenFaces, Direction, FieldErrorKind, Implicit, ORIGIN, RingOptions,
    RoundOptions, ShapeErrorKind, Solid, V3, cylinder, sphere, v3,
};

use super::{assert_near, assert_sound, boxed, cells, centered, cornered, kind_of};

fn post(radius: f64, height: f64, at: V3) -> Solid {
    let options = RoundOptions {
        at,
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

fn rod(radius: f64, length: f64, axis: Direction) -> Solid {
    let options = RoundOptions {
        axis,
        centered: true,
        ..RoundOptions::default()
    };
    cylinder(radius, length, options).unwrap()
}

/// The whole face that a place lies on
fn face_at(s: &Solid, p: V3) -> ChosenFaces {
    let topology = s.topology().unwrap();
    let nearest = topology
        .faces()
        .iter()
        .min_by(|a, b| {
            let far = |f| (topology.nearest_on(f, p).unwrap() - p).len();
            far(a).total_cmp(&far(b))
        })
        .unwrap();
    nearest.chosen()
}

fn tilted() -> Affine {
    Affine::turn_z(30.0).then(Affine::turn_x(20.0))
}

/// Fails unless a blend is one closed body
#[track_caller]
fn assert_whole(s: &Solid) {
    assert_sound(s);
    assert_eq!(s.shell_count(), 1);
}

/// Fails unless a blend is one closed body that keeps the bounds of both solids, with every point
/// of their surface that is further than `reach` from the other solid
#[track_caller]
fn assert_keeps(made: &Solid, p: &Solid, q: &Solid, reach: f64) {
    let whole = p.union(q).unwrap();
    assert_whole(made);
    assert!(made.volume() > whole.volume());
    let (a, b) = (made.bounds(), whole.bounds());
    assert!((a.low - b.low).len() < 1e-9 && (a.high - b.high).len() < 1e-9);
    let is_near = |s: &Solid, at: V3| {
        let room = s.bounds();
        let far = v3(reach, reach, reach);
        let (low, high) = (room.low - far, room.high + far);
        (low.x..=high.x).contains(&at.x)
            && (low.y..=high.y).contains(&at.y)
            && (low.z..=high.z).contains(&at.z)
    };
    let mut kept = 0;
    for &corner in whole.points().iter() {
        if is_near(p, corner) && is_near(q, corner) {
            continue;
        }
        assert!(
            made.points().iter().any(|&at| (at - corner).len() < 1e-9),
            "{corner:?} is gone"
        );
        kept += 1;
    }
    assert!(kept > 0);
}

#[test]
fn a_blend_around_a_post_fills_the_volume_of_the_formula() {
    // what a ball of radius 3 cannot reach around a post of radius 6, by the rule of Pappus
    let (wall, r) = (6.0, 3.0);
    let area = r * r * (1.0 - PI / 4.0);
    let quarter = PI * r * r / 4.0;
    let out = (r * r * r / 2.0 - quarter * (r - 4.0 * r / (3.0 * PI))) / area;
    let ring = 2.0 * PI * (wall + out) * area;
    let turned = Affine::turn_x(17.0)
        .then(Affine::turn_y(25.0))
        .then(Affine::turn_z(40.0));
    for turn in [Affine::shift(ORIGIN), turned] {
        let p = boxed(v3(40.0, 30.0, 4.0), v3(0.0, 0.0, -2.0));
        let q = post(wall, 12.0, v3(0.0, 0.0, -1.0));
        let (p, q) = (p.moved(turn).unwrap(), q.moved(turn).unwrap());
        let made = p.blend(&q, Blend::of(r)).unwrap();
        assert_keeps(&made, &p, &q, r);
        let added = made.volume() - p.union(&q).unwrap().volume();
        assert_near(added / ring, 1.0, 0.005);
        // two diagonals of a cell of 0.3 mm, on the faces of the filling and no others
        assert_near(made.most_grid_error(), 2.0 * 3f64.sqrt() * 0.3, 1e-12);
        let top = turn.point(v3(0.0, 0.0, 11.0));
        let exact = made.face_numbers().numbered().filter(|&(t, _)| {
            made.triangle(t)
                .iter()
                .all(|&p| turn.vector(v3(0.0, 0.0, 1.0)).dot(p - top).abs() < 1e-9)
        });
        let numbers: Vec<_> = exact.map(|(_, &face)| face).collect();
        assert!(!numbers.is_empty());
        assert!(numbers.iter().all(|&face| made.grid_error(face) == 0.0));
    }
}

#[test]
fn the_filling_follows_the_ball_within_a_fifteenth_of_a_cell() {
    let plate = boxed(v3(24.0, 24.0, 4.0), v3(0.0, 0.0, -2.0));
    let made = plate
        .blend(&post(6.0, 12.0, v3(0.0, 0.0, -1.0)), Blend::of(3.0))
        .unwrap();
    let mut seen = 0;
    for p in made.points().iter() {
        let out = (p.x * p.x + p.y * p.y).sqrt();
        // the ball touches the plate and the post at the ends, where the filling dips into them
        if out < 6.1 || p.z < 0.1 || p.z > 2.9 {
            continue;
        }
        let off = ((out - 9.0) * (out - 9.0) + (p.z - 3.0) * (p.z - 3.0)).sqrt() - 3.0;
        assert_near(off, 0.0, 0.02);
        seen += 1;
    }
    assert!(seen > 1000);
}

#[test]
fn a_blend_between_crossing_cylinders_fills_what_the_ball_cannot_reach() {
    let p = rod(5.0, 30.0, Direction::X);
    let q = rod(5.0, 30.0, Direction::Y);
    let whole = p.union(&q).unwrap().volume();
    // the volumes are integrated along the path of the ball
    for (r, real) in [(2.0, 21.121), (3.0, 46.957)] {
        let made = p.blend(&q, Blend::of(r)).unwrap();
        assert_keeps(&made, &p, &q, r);
        assert_near((made.volume() - whole) / real, 1.0, 0.02);
    }
}

#[test]
fn the_top_of_a_post_beside_a_wall_stays_flat() {
    // the post stands on the foot, against the wall that goes on above it
    let whole = cornered(v3(30.0, 20.0, 4.0), v3(0.0, 0.0, -4.0))
        .union(&cornered(v3(30.0, 4.0, 20.0), v3(0.0, 16.0, 0.0)))
        .unwrap();
    let post = cornered(v3(8.0, 9.0, 12.0), v3(11.0, 8.0, -1.0));
    for m in [Affine::shift(ORIGIN), tilted()] {
        let (p, q) = (whole.moved(m).unwrap(), post.moved(m).unwrap());
        let top = face_at(&q, m.point(v3(15.0, 12.0, 11.0)));
        let how = Blend {
            flat: Some(&top),
            ..Blend::of(2.0)
        };
        let round = p.blend(&q, Blend::of(2.0)).unwrap();
        // the faces can also belong to the first solid
        for made in [p.blend(&q, how).unwrap(), q.blend(&p, how).unwrap()] {
            assert_whole(&made);
            let is_full = |s: &Solid, x: f64, y: f64, z: f64| s.contains(m.point(v3(x, y, z)));
            // open just above the top, and filled beside it just below
            for x in [11.5, 15.0, 18.5] {
                assert!(!is_full(&made, x, 15.8, 11.05));
                assert!(is_full(&round, x, 15.8, 11.05));
            }
            for x in [10.7, 19.3] {
                assert!(is_full(&made, x, 15.7, 10.9));
                assert!(!is_full(&made, x, 15.7, 11.05));
            }
            // the two upright seams to the wall, and what the round above the top takes away
            let upright = 2.0 * 4.0 * (1.0 - PI / 4.0) * 1.0;
            let high = round.volume() - made.volume();
            let low = 8.0 * 4.0 * (1.0 - PI / 4.0);
            assert!(high > low && high < low + 2.0 * upright, "{high}");
        }
    }
}

#[test]
fn only_the_chosen_one_of_two_tops_at_the_same_height_stays_flat() {
    let wall = cornered(v3(12.0, 2.0, 6.0), ORIGIN);
    let post = cornered(v3(2.0, 4.0, 3.0), v3(2.0, 1.0, 0.0));
    let beside = post.moved(Affine::shift(v3(6.0, 0.0, 0.0))).unwrap();
    let posts = post.union(&beside).unwrap();
    let top = face_at(&posts, v3(3.0, 3.0, 3.0));
    let how = Blend {
        radius: 1.0,
        cell: Some(0.25),
        flat: Some(&top),
    };
    for made in [
        wall.blend(&posts, how).unwrap(),
        posts.blend(&wall, how).unwrap(),
    ] {
        // just above each top, beside the wall
        assert!(!made.contains(v3(3.0, 2.2, 3.1)) && made.contains(v3(9.0, 2.2, 3.1)));
        // beside both posts the seam is filled up to the top
        assert!(made.contains(v3(4.1, 2.1, 2.7)) && made.contains(v3(7.9, 2.1, 2.7)));
    }
}

#[test]
fn only_flat_faces_of_the_two_solids_can_stay_flat() {
    let plate = boxed(v3(20.0, 20.0, 4.0), v3(0.0, 0.0, -2.0));
    let post = post(4.0, 9.0, v3(0.0, 0.0, -1.0));
    let with = |faces: &ChosenFaces| {
        let how = Blend {
            flat: Some(faces),
            ..Blend::of(1.0)
        };
        plate.blend(&post, how).unwrap_err()
    };
    let refused = with(&face_at(&post, v3(4.0, 0.0, 4.0)));
    assert_eq!(refused.kind, FieldErrorKind::NotFlat);
    let place = refused.place.unwrap();
    assert_near((place.x * place.x + place.y * place.y).sqrt(), 4.0, 1e-9);
    let other = cornered(v3(5.0, 5.0, 5.0), ORIGIN);
    assert_eq!(
        with(&face_at(&other, v3(2.0, 2.0, 5.0))).kind,
        FieldErrorKind::Shape(ShapeErrorKind::WrongSolid)
    );
}

#[test]
fn blends_meet_in_an_inner_corner_without_steps() {
    let foot = boxed(v3(30.0, 20.0, 4.0), v3(0.0, 0.0, -2.0));
    let wall = boxed(v3(30.0, 4.0, 16.0), v3(0.0, 8.0, 4.0));
    let angle = foot.blend(&wall, Blend::of(3.0)).unwrap();
    let post = post(5.0, 10.0, v3(0.0, 4.0, -1.0));
    let made = angle.blend(&post, Blend::of(3.0)).unwrap();
    assert_whole(&made);
    assert!((made.bounds().size() - v3(30.0, 20.0, 16.0)).len() < 1e-9);
    // the ball touches foot, wall and post at once, so a place that it cannot reach is solid
    assert!(made.contains(v3(5.0, 5.5, 0.5)) && !made.contains(v3(8.0, 3.0, 3.0)));
}

#[test]
fn a_gap_that_is_too_narrow_for_the_ball_fills_up() {
    let plate = boxed(v3(40.0, 30.0, 4.0), v3(0.0, 0.0, -2.0));
    let foot = boxed(v3(6.0, 6.0, 8.0), v3(-5.0, 0.0, 3.0));
    let arm = boxed(v3(20.0, 6.0, 3.0), v3(2.0, 0.0, 5.5));
    let hook = foot.union(&arm).unwrap();
    for (radius, is_full) in [(3.0, true), (1.0, false)] {
        let made = plate.blend(&hook, Blend::of(radius)).unwrap();
        assert_whole(&made);
        assert_eq!(made.contains(v3(5.0, 0.0, 2.0)), is_full);
    }
}

#[test]
fn a_solid_from_a_field_blends_with_an_exact_one() {
    let at = v3(0.0, 0.0, 4.0);
    let ball = Implicit::sphere(7.0).unwrap().moved(Affine::shift(at));
    let ball = ball.unwrap().to_solid(cells(0.8)).unwrap();
    let plate = boxed(v3(30.0, 30.0, 4.0), v3(0.0, 0.0, -2.0));
    let how = Blend {
        cell: Some(0.4),
        ..Blend::of(2.0)
    };
    let made = plate.blend(&ball, how).unwrap();
    assert_whole(&made);
    assert!((made.bounds().size() - v3(30.0, 30.0, 15.0)).len() < 0.03);
    let options = RingOptions {
        at,
        ..RingOptions::default()
    };
    let exact = plate.blend(&sphere(7.0, options).unwrap(), how).unwrap();
    assert_near(made.volume() / exact.volume(), 1.0, 0.002);
}

#[test]
fn a_blend_beside_a_leaning_wall_leaves_no_loose_bits_and_keeps_old_cavities() {
    // the rod runs into the sharp corner between the wall and the foot
    let foot = boxed(v3(20.0, 20.0, 4.0), v3(0.0, 0.0, -2.0));
    let wall = boxed(v3(20.0, 4.0, 14.0), v3(0.0, 6.0, 5.0));
    let wall = wall.moved(Affine::turn_x(35.0)).unwrap();
    let hole = boxed(v3(1.0, 1.0, 1.0), v3(-8.0, -8.0, -2.0));
    let hollow = foot.union(&wall).unwrap().cut(&hole).unwrap();
    let turn = Affine::turn_x(53.0)
        .then(Affine::turn_z(34.0))
        .then(Affine::shift(v3(0.0, 1.0, 2.0)));
    let rod = rod(2.5, 24.0, Direction::Z).moved(turn).unwrap();
    let how = Blend {
        cell: Some(0.4),
        ..Blend::of(2.0)
    };
    let made = hollow.blend(&rod, how).unwrap();
    assert_sound(&made);
    assert_eq!((made.shell_count(), made.bodies().unwrap().len()), (2, 1));
    assert!(!made.contains(v3(-8.0, -8.0, -2.0)));
}

#[test]
fn solids_without_a_seam_are_refused_or_simply_joined() {
    let p = cornered(v3(10.0, 10.0, 10.0), ORIGIN);
    let beside = |x: f64, y: f64, z: f64| p.moved(Affine::shift(v3(x, y, z))).unwrap();
    let with = |radius: f64, cell: f64| Blend {
        cell: Some(cell),
        ..Blend::of(radius)
    };
    let refused = |q: &Solid, how: Blend<'_>| kind_of(p.blend(q, how));
    let near = beside(5.0, 0.0, 0.0);
    assert_eq!(
        refused(&beside(30.0, 0.0, 0.0), Blend::of(1.0)),
        FieldErrorKind::Apart
    );
    for radius in [0.0, -1.0, f64::NAN, 2e6] {
        assert_eq!(refused(&near, Blend::of(radius)), FieldErrorKind::BadSize);
    }
    assert_eq!(
        refused(&near, with(1.0, 0.001)),
        FieldErrorKind::BadSampling
    );
    // cells that are too large for the ball would leave it out
    assert_eq!(
        refused(&beside(5.0, 5.0, 5.0), with(1.0, 0.3)),
        FieldErrorKind::BadSampling
    );
    // two equal bars end to end have no edge to fill
    let long = p.blend(&beside(10.0, 0.0, 0.0), Blend::of(1.0)).unwrap();
    assert_eq!(long.shell_count(), 1);
    assert_near(long.volume(), 2000.0, 1e-6);
}

#[test]
fn a_seam_with_too_many_places_says_which_cell_fits() {
    let plate = boxed(v3(400.0, 400.0, 4.0), v3(0.0, 0.0, -2.0));
    let block = boxed(v3(380.0, 380.0, 60.0), v3(0.0, 0.0, 29.0));
    let with = |cell: f64| {
        let how = Blend {
            cell: Some(cell),
            ..Blend::of(8.0)
        };
        plate.blend(&block, how)
    };
    let FieldErrorKind::TooManySamples(limit) = kind_of(with(0.1)) else {
        panic!("cells of 0.1 mm are too many");
    };
    assert_eq!(limit.cell, 0.1);
    assert!(
        limit.fits.is_some_and(|fits| (0.2..1.0).contains(&fits)),
        "{limit:?}"
    );
}

#[test]
fn a_chosen_top_that_is_lower_than_the_radius_changes_nothing_below_it() {
    let foot = boxed(v3(10.0, 10.0, 2.0), v3(0.0, 0.0, -1.0));
    for high in [0.4, 0.7] {
        let rib = boxed(v3(4.0, 4.0, high + 1.0), v3(0.0, 0.0, (high - 1.0) / 2.0));
        let how = Blend {
            cell: Some(0.25),
            ..Blend::of(1.0)
        };
        let top = face_at(&rib, v3(0.0, 0.0, high));
        let free = foot.blend(&rib, how).unwrap();
        let flat = foot
            .blend(
                &rib,
                Blend {
                    flat: Some(&top),
                    ..how
                },
            )
            .unwrap();
        assert_sound(&flat);
        let added = free.volume() - foot.union(&rib).unwrap().volume();
        assert!(added > 1.0);
        assert_near((free.volume() - flat.volume()) / added, 0.0, 0.03);
    }
}

#[test]
fn a_step_beside_a_taller_part_stays_free_and_is_filled_up_to_if_that_part_goes_first() {
    let wall = cornered(v3(12.0, 2.0, 12.0), v3(0.0, 6.0, 0.0));
    let low = cornered(v3(6.0, 5.0, 3.0), v3(3.0, 2.0, 0.0));
    let tall = cornered(v3(3.0, 5.0, 8.0), v3(3.0, 2.0, 0.0));
    let post = low.union(&tall).unwrap();
    let step = v3(8.0, 4.0, 3.0);
    let how = Blend {
        cell: Some(0.25),
        ..Blend::of(2.0)
    };
    let (of_post, of_low) = (face_at(&post, step), face_at(&low, step));
    let beside = |flat| Blend {
        flat: Some(flat),
        ..how
    };
    let at_once = wall.blend(&post, beside(&of_post)).unwrap();
    let first = wall.blend(&tall, how).unwrap();
    let in_turn = first.blend(&low, beside(&of_low)).unwrap();
    for made in [&at_once, &in_turn] {
        assert_whole(made);
        // the step away from the taller part, and the seam of that part farther up
        assert!(!made.contains(v3(8.5, 5.8, 3.1)) && made.contains(v3(6.3, 5.7, 5.0)));
    }
    // beside the taller part, just above the step
    let spot = v3(7.2, 5.93, 3.1);
    assert!(!at_once.contains(spot) && in_turn.contains(spot));
}

#[test]
fn a_chosen_top_changes_nothing_where_the_other_solid_ends_in_the_same_plane() {
    let foot = cornered(v3(8.0, 6.0, 2.0), ORIGIN);
    let wall = cornered(v3(8.0, 2.0, 6.0), ORIGIN);
    let side = face_at(&wall, v3(8.0, 1.0, 5.0));
    let how = Blend {
        cell: Some(0.3),
        ..Blend::of(1.5)
    };
    let free = foot.blend(&wall, how).unwrap();
    let how = Blend {
        flat: Some(&side),
        ..how
    };
    let flat = foot.blend(&wall, how).unwrap();
    assert_sound(&flat);
    assert_eq!(flat.triangle_count(), free.triangle_count());
    assert_near(flat.volume(), free.volume(), 1e-9);
}

#[test]
fn any_number_of_threads_gives_the_same_blend() {
    let plate = centered(30.0, 30.0, 4.0);
    let post = post(5.0, 12.0, ORIGIN);
    let made = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| plate.blend(&post, Blend::of(3.0)).unwrap())
    };
    let one = made(1);
    for threads in [3, 16] {
        let more = made(threads);
        assert_eq!(more.points(), one.points());
        assert_eq!(more.corners(), one.corners());
    }
}
