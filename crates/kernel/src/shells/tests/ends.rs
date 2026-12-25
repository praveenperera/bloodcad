//! Where walls from a grid end at open faces, against a definition that shares nothing with
//! [`WallReach`]

use std::f64::consts::PI;

use super::{
    Covered, assert_near, below_highest, below_top, beside, by_grid, distance, held, middle,
    round_to_oval, spots,
};
use crate::affine::Affine;
use crate::primitive::{BoxPosition, block};
use crate::shells::level::{Look, Search};
use crate::shells::miss::{Measured, is_on};
use crate::shells::reach::{ReachSide, WallReach};
use crate::shells::{WallUse, Walled};
use crate::solid::Solid;
use crate::test_support::stood;
use crate::tolerance::Tolerance;
use crate::trig::{hypot, sin_cos_degrees};
use crate::vector::{ORIGIN, V3, v3};

/// A block whose top is moved sideways by `by`, and how it would go on above and below
fn slanted_block(size: V3, by: V3, times: f64) -> Solid {
    let up = (by + v3(0.0, 0.0, size.z)) * times;
    let feet = [
        ORIGIN,
        v3(size.x, 0.0, 0.0),
        v3(size.x, size.y, 0.0),
        v3(0.0, size.y, 0.0),
    ];
    Solid::hull_of_points(&feet.map(|p| [p, p + up]).concat()).unwrap()
}

/// Checks a wall around a slanted block with an open top. Everything outside that is at most `depth`
/// from the block as it goes on through its top belongs to it, up to the plane of the top
fn check_slanted_wall(by: V3, depth: f64, cell: f64) {
    let size = v3(12.0, 10.0, 8.0);
    let s = slanted_block(size, by, 1.0);
    let made = s
        .layer_on_grid(&below_top(&s), WallUse::Around, depth, Some(cell))
        .unwrap();
    let grid = by_grid(&made);
    let long = slanted_block(size, by, 3.0).facets();
    let (old, new) = (s.facets(), made.solid.facets());
    for t in made.solid.triangles() {
        let [a, b, c] = made.solid.triangle(t);
        let sides = [(a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5];
        for p in [a, b, c, middle([a, b, c])].into_iter().chain(sides) {
            if distance(&old, p) < 1e-6 {
                continue;
            }
            // no farther than this from the end of the wall
            let past = (p.z - size.z).max(distance(&long, p) - depth);
            assert!(past.abs() <= grid.error + 1e-6, "{past} mm off at {p:?}");
        }
    }
    let around = s.bounds().grown(1.2 * depth);
    let step = 0.4;
    let row = |from: f64, to: f64| {
        std::iter::successors(Some(from), move |&x| Some(x + step)).take_while(move |&x| x < to)
    };
    let mut work = Vec::new();
    let mut seen = 0;
    for x in row(around.low.x, around.high.x) {
        for y in row(around.low.y, around.high.y) {
            for z in row(around.low.z, around.high.z) {
                let p = v3(x, y, z);
                if old.encloses(p, &mut work) {
                    continue;
                }
                let wanted =
                    p.z < size.z && !long.encloses(p, &mut work) && distance(&long, p) < depth;
                seen += usize::from(wanted);
                if wanted != new.encloses(p, &mut work) {
                    let off = distance(&new, p);
                    assert!(off <= cell.max(grid.left_out), "{off} mm wrong at {p:?}");
                }
            }
        }
    }
    assert!(seen > 1000, "only {seen} places in the wall");
}

#[test]
fn around_a_block_that_leans_to_one_side() {
    check_slanted_wall(v3(3.0, 0.0, 0.0), 1.2, 0.3);
    check_slanted_wall(v3(8.0, 0.0, 0.0), 1.2, 0.3);
}

#[test]
fn around_a_block_that_leans_along_both_axes() {
    check_slanted_wall(v3(-4.0, 4.0, 0.0), 1.2, 0.3);
    check_slanted_wall(v3(5.0, -5.0, 0.0), 1.2, 0.3);
}

#[test]
fn around_a_leaning_block_with_small_cells() {
    check_slanted_wall(v3(8.0, 0.0, 0.0), 1.2, 0.15);
}

#[test]
fn a_thick_wall_around_a_leaning_block() {
    check_slanted_wall(v3(3.0, 3.0, 0.0), 3.0, 0.5);
}

/// A step whose riser leans back by 3 mm
fn leaning_step() -> Solid {
    let side = [(0.0, 0.0), (0.0, 11.0), (6.0, 0.0), (6.0, 5.0), (3.0, 11.0)];
    let points = [0.0, 8.0].map(|y| side.map(|(x, z)| v3(x, y, z))).concat();
    stood(14.0, 8.0, 5.0, ORIGIN)
        .union(&Solid::hull_of_points(&points).unwrap())
        .unwrap()
}

/// How deep a place is in the layer, below zero beyond it
fn level(reach: &WallReach, p: V3, slack: f64) -> f64 {
    reach.level(p, Look::plain(slack), &mut Search::default())
}

#[test]
fn the_round_over_an_edge_goes_on_where_a_face_ends_at_an_open_one() {
    let s = leaning_step();
    let kept = beside(&s, |n, c| n.z > 0.99 && c.z < 6.0);
    let reach = WallReach::new(&s, &kept, ReachSide::Outside, 1.2, 0.2);
    // beside the front of the step and right above the tread, the nearest edge is that of the riser
    let from_edge = hypot(1.1 / 5.0_f64.sqrt(), 0.15);
    assert_near(
        level(&reach, v3(6.5, -0.15, 5.1), 0.4),
        1.2 - from_edge,
        1e-3,
    );
    assert!(level(&reach, v3(6.5, -0.15, 4.9), 0.4) > 0.0);
    assert!(level(&reach, v3(6.5, 0.2, 5.6), 0.4) > 0.0);
}

#[test]
fn a_place_right_above_a_corner_is_in_the_layer_like_the_ones_beside_it() {
    let s = leaning_step();
    let kept = beside(&s, |n, c| n.x > 0.5 && c.x < 13.0);
    let reach = WallReach::new(&s, &kept, ReachSide::Outside, 1.2, 0.2);
    let next = level(&reach, v3(6.001, -0.15, 5.5), 0.4);
    assert!(next > 0.5, "{next}");
    assert_near(level(&reach, v3(6.0, -0.15, 5.5), 0.4), next, 0.01);
}

#[test]
fn no_round_goes_on_beside_a_face_that_ends_square() {
    // the front of the lower block is almost in line with the open one of the block above it
    let upper = slanted_block(v3(7.0, 5.5, 10.0), v3(0.0, -2.0, 0.0), 1.0)
        .moved(Affine::shift(v3(4.0, 0.1, -1.5)))
        .unwrap();
    let s = slanted_block(v3(12.0, 11.0, 9.0), v3(0.0, -5.4, 0.0), 1.0)
        .union(&upper)
        .unwrap();
    let kept = beside(&s, |n, _| n.y < -0.8 && n.y > -0.9);
    let reach = WallReach::new(&s, &kept, ReachSide::Outside, 1.3, 0.3);
    assert!(level(&reach, v3(3.6, -1.3, 1.5), 0.6) < 0.0);
}

/// A block with a second one through its top, turned in one of many ways
fn turned_blocks(k: f64) -> Solid {
    let turn = Affine::turn_x(13.0 * k + 7.0)
        .then(Affine::turn_z(29.0 * k))
        .then(Affine::shift(v3(2.0 + k / 4.0, 4.0, 7.0)));
    let second = block(v3(8.0, 8.0, 8.0), BoxPosition::Center(ORIGIN))
        .unwrap()
        .moved(turn)
        .unwrap();
    stood(12.0, 9.0, 8.0, ORIGIN).union(&second).unwrap()
}

/// Tries places all over the new faces of a layer that ends at open faces, and whether one is
/// farther off than the wall says
#[track_caller]
fn assert_error_covers(s: &Solid, kept: &Covered, side: ReachSide, made: &Walled) {
    let grid = by_grid(made);
    let reach = WallReach::new(s, kept, side, 1.2, grid.cell);
    let old = s.facets();
    let measured = Measured {
        reach: &reach,
        old: &old,
        cell: grid.cell,
    };
    let mut search = Search::default();
    let mut tried = 0;
    for t in made.solid.triangles() {
        let corners = made.solid.triangle(t);
        if corners
            .iter()
            .all(|&p| is_on(&old, p, grid.cell, &mut search))
        {
            continue;
        }
        let way = made.solid.normal(t).unit();
        let row: Vec<(V3, f64)> = spots(corners, 3)
            .map(|p| (p, measured.miss(p, way, &mut search)))
            .collect();
        for (p, _) in &row {
            // a place is no farther off than another one and the way to it. Beside a step in the
            // end of the layer that is less than what a search along a few directions finds
            let off = row
                .iter()
                .map(|(q, far)| far + (*p - *q).len())
                .fold(f64::INFINITY, f64::min);
            assert!(off <= grid.error + 1e-9, "{off} mm off at {p:?}");
            tried += 1;
        }
    }
    assert!(tried > 1000, "only {tried} places");
}

/// Checks that no place on the end of a wall is farther off than it says
///
/// Where the turned block comes through the open top, planes meet that end the wall over different
/// faces
#[track_caller]
fn assert_end_covered(turn: f64, what: WallUse) {
    let s = turned_blocks(turn);
    let kept = below_top(&s);
    let made = s.layer_on_grid(&kept, what, 1.2, Some(0.5)).unwrap();
    assert_error_covers(&s, &kept, what.side(), &made);
}

#[test]
fn no_place_on_the_end_of_a_wall_is_farther_off_than_it_says() {
    assert_end_covered(2.0, WallUse::Wall);
}

#[test]
fn no_place_on_the_end_of_a_wall_around_a_part_is_farther_off_than_it_says() {
    assert_end_covered(11.0, WallUse::Around);
}

#[test]
fn a_wall_around_a_thin_plate_does_not_come_through_its_open_face() {
    // the plate is thinner than the wall
    let s = stood(20.0, 14.0, 1.0, ORIGIN);
    let made = held(&s, &below_highest(&s), WallUse::Around, [1.6, 0.3], None);
    assert_eq!(made.solid.shell_count(), 1);
    assert_near(made.solid.bounds().high.z, 1.0, 0.03);
    // the plates below and beside it, the rounds over the edges, and those over the corners
    let round = PI * 1.6 * 1.6;
    let want = 20.0 * 14.0 * 1.6
        + 2.0 * (20.0 + 14.0) * (1.6 + round / 4.0)
        + round
        + 2.0 / 3.0 * round * 1.6;
    assert_near(made.solid.volume(), want, 5.0);
}

#[test]
fn a_wall_that_runs_on_through_an_open_face_stays_on_its_side() {
    // the open lower face lies between the sides of the post, and one of them is close to the far
    // side
    let s = stood(20.0, 14.0, 2.0, ORIGIN)
        .union(&stood(6.0, 14.0, 9.0, v3(13.0, 0.0, 0.0)))
        .unwrap();
    let kept = beside(&s, |n, c| n.z > 0.9 && c.z < 3.0);
    let made = held(&s, &kept, WallUse::Around, [1.6, 0.3], None);
    let solid = &made.solid;
    assert_eq!(solid.shell_count(), 1);
    // on both open strips there is only the wall of the post
    assert!(solid.bounds().low.x > -1.7);
    assert!(!solid.contains(v3(6.0, 7.0, 2.8)));
    assert!(solid.contains(v3(12.0, 7.0, 2.8)) && solid.contains(v3(6.0, 7.0, -0.8)));
}

#[test]
fn a_wall_ends_beside_a_long_triangle_that_touches_the_open_face_with_one_corner() {
    // straight from a circle to an oval, so that the triangles between them lean more or less than
    // those at the rim
    let s = round_to_oval(22.0, Tolerance::new(0.1, 15.0).unwrap());
    let kept = beside(&s, |n, _| n.z.abs() > 0.99999);
    let reach = WallReach::new(&s, &kept, ReachSide::Outside, 2.4, 0.6);
    for turn in (0..72).map(|i| 5.0 * f64::from(i)) {
        let (y, x) = sin_cos_degrees(turn);
        let at = |z| level(&reach, v3(13.0 * x, 13.0 * y, z), 1.2);
        assert!(at(0.4) > 0.0, "{turn}");
        for z in [-0.1, -0.4, -1.2, -2.0] {
            assert!(at(z) < 0.0, "{turn} {z}");
        }
    }
}
