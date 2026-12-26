use feruscad_kernel::{
    Affine, Direction, Meeting, ORIGIN, RoundOptions, SPECK, ShapeErrorKind, Solid, V3, cylinder,
    v3,
};

use crate::support::{
    Rolls, assert_near, assert_refused, assert_sound, cornered, shift, stood, tolerance,
};

/// Base and post of the report that brought up rounding between faces that should meet
struct NearMiss {
    base: Solid,
    post: Solid,
    tool: Solid,
}

/// A post on top of a block and a tool that cuts through it, each with a gap to the face it should
/// meet
fn near_miss(gap: f64, place: Affine) -> NearMiss {
    let boxed = |size: V3, at: V3| stood(size.x, size.y, size.z, at).moved(place).unwrap();
    NearMiss {
        base: boxed(v3(10.0, 10.0, 7.6), v3(0.0, 0.0, -20.0)),
        post: boxed(v3(4.0, 4.0, 2.5), v3(3.0, 3.0, -12.4 + gap)),
        tool: boxed(v3(4.0, 4.0, 9.0), v3(3.0, 3.0, -20.0 + gap)),
    }
}

/// Along the axes, and turned so that no coordinate stays exact
fn places() -> [Affine; 2] {
    let tilted = Affine::turn_x(37.0)
        .then(Affine::turn_z(71.0))
        .then(shift(11.0, -3.0, 40.0));
    [Affine::shift(ORIGIN), tilted]
}

#[test]
fn faces_that_miss_each_other_by_rounding_meet() {
    for place in places() {
        for gap in [
            0.0, 2e-15, 1e-12, 1e-9, 1e-7, 9e-7, -2e-15, -1e-12, -1e-9, -9e-7,
        ] {
            let NearMiss { base, post, tool } = near_miss(gap, place);
            for both in [base.union(&post).unwrap(), post.union(&base).unwrap()] {
                assert_eq!((both.shell_count(), both.euler()), (1, 2), "{gap}");
                assert_near(both.volume(), 800.0, 1e-4);
                assert_sound(&both);
            }
            assert_refused(base.intersect(&post), ShapeErrorKind::Nothing);
            // the tool goes through, and leaves no film at the end that it should reach
            let open = base.cut(&tool).unwrap();
            assert_eq!((open.shell_count(), open.euler()), (1, 0), "{gap}");
            assert_near(open.volume(), 760.0 - 16.0 * 7.6, 1e-4);
            assert_sound(&open);
        }
    }
}

#[test]
fn a_gap_wider_than_rounding_stays_and_can_be_asked_for() {
    for place in places() {
        for gap in [2e-6, 1e-5, 1e-4, 0.1] {
            let NearMiss { base, post, tool } = near_miss(gap, place);
            assert_eq!(base.union(&post).unwrap().shell_count(), 2, "{gap}");
            // the floor that the tool leaves stays where a file can hold it. One thinner than a speck
            // opens, as no file could tell its two sides apart
            let floor = if gap > SPECK { 16.0 * gap } else { 0.0 };
            let less = base.cut(&tool).unwrap();
            let is_open = floor == 0.0;
            assert_eq!(less.shell_count(), 1, "{gap}");
            assert_eq!(less.euler(), if is_open { 0 } else { 2 }, "{gap}");
            assert_near(less.volume(), 760.0 - 16.0 * 7.6 + floor, 1e-9);
            assert_sound(&less);
            let Meeting::Apart { gap: found } = base.meeting(&post).unwrap() else {
                panic!("{gap} mm between them are no gap");
            };
            assert_near(found, gap, 1e-9);
        }
    }
}

/// A stack of six parts whose heights are tenths of a millimeter, so that hardly any sum of them is
/// exact, and a shaft through all of it
fn assert_stack_is_one_body(d: &mut Rolls) {
    let place = if d.between(0.0, 1.0) < 0.3 {
        Affine::shift(ORIGIN)
    } else {
        Affine::turn_x(d.between(0.0, 360.0))
            .then(Affine::turn_z(d.between(0.0, 360.0)))
            .then(shift(d.between(0.0, 200.0), 0.0, d.between(-90.0, 0.0)))
    };
    let tenths = [(); 6].map(|()| d.between(0.0, 60.0).floor() + 3.0);
    let start = -d.between(0.0, 300.0).floor() / 10.0;
    let (mut bottom, mut below, mut volume) = (start, 0.0, 0.0);
    let mut stack: Option<Solid> = None;
    for (i, tenth) in tenths.into_iter().enumerate() {
        let height = tenth / 10.0;
        // the same height, added up part by part, from the sum of the tenths or by a third way
        let at = match i % 3 {
            0 => bottom,
            1 => start + below / 10.0,
            _ => start + below * 0.1,
        };
        let wide = 3.0 + d.between(0.0, 8.0).floor();
        let part = if d.between(0.0, 1.0) < 0.5 {
            stood(wide, wide + 1.0, height, v3(-wide / 2.0, -wide / 3.0, at))
        } else {
            let options = RoundOptions {
                at: v3(0.0, 0.0, at),
                tolerance: tolerance(0.1, 20.0),
                ..RoundOptions::default()
            };
            cylinder(wide / 2.0, height, options).unwrap()
        };
        volume += part.volume();
        let part = part.moved(place).unwrap();
        stack = Some(match stack {
            None => part,
            Some(s) if d.between(0.0, 1.0) < 0.5 => s.union(&part).unwrap(),
            Some(s) => part.union(&s).unwrap(),
        });
        bottom += height;
        below += tenth;
    }
    let s = stack.unwrap();
    assert_eq!((s.shell_count(), s.euler()), (1, 2));
    assert_near(s.volume(), volume, 1e-6);
    assert_sound(&s);
    // a shaft from the bottom to the top, with its length from another sum
    let high = bottom - start;
    let shaft = stood(1.0, 1.0, high, v3(-0.5, -0.5, start));
    let bored = s.cut(&shaft.moved(place).unwrap()).unwrap();
    assert_eq!((bored.shell_count(), bored.euler()), (1, 0));
    assert_near(bored.volume(), volume - high, 1e-6);
    assert_sound(&bored);
}

#[test]
fn a_stack_becomes_one_body_whichever_way_its_heights_were_added_up() {
    for seed in 0..12 {
        let mut d = Rolls(seed * 7919 + 17);
        for _ in 0..8 {
            assert_stack_is_one_body(&mut d);
        }
    }
}

#[test]
fn a_rod_that_ends_inside_of_a_slab_joins_it_where_their_upright_edges_are_one_line() {
    // a rod along a diagonal, trimmed to the outline of the slab, reaches 1 mm into it
    let room = stood(12.0, 12.0, 18.0, v3(0.0, 0.0, 1.0));
    let slab = cornered(12.0, 12.0, 2.0);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let way = v3(6.0 * x, 6.0 * y, 8.0);
        let options = RoundOptions {
            at: v3(6.0, 6.0, 10.0),
            axis: Direction::new(way).unwrap(),
            centered: true,
            ..RoundOptions::default()
        };
        let rod = cylinder(1.2, 2.0 * way.len() + 2.0, options).unwrap();
        let trimmed = rod.intersect(&room).unwrap();
        let shared = slab.intersect(&trimmed).unwrap().volume();
        assert!(shared > 1.0);
        for both in [slab.union(&trimmed).unwrap(), trimmed.union(&slab).unwrap()] {
            assert_eq!(both.shell_count(), 1);
            assert_near(both.volume(), 288.0 + trimmed.volume() - shared, 1e-6);
            assert_sound(&both);
        }
    }
}
