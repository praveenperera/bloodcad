//! Names of flush faces beside a wall, gap or step that is too thin to stay

use std::collections::HashSet;

use feruscad_kernel::{
    Affine, Axis, BoxPosition, Direction, FaceName, FileMesh, Look, ORIGIN, Operation, Solid, V3,
    block, v3,
};

/// Widths in mm below a speck of 0.00002 mm, so that nothing is left of what is as thin as that
const GONE: [f64; 3] = [1e-6, 1e-5, 1.5e-5];
/// How far a face may reach over the place where it ended, in mm. A border can move by a speck where
/// something goes away on either side of it
const LOOSE: f64 = 4e-5;

/// Along the axes, a quarter turn, and three ways in which no face lies along an axis
fn turns() -> [Affine; 5] {
    let about = |degrees, x, y, z| {
        let direction = Direction::new(v3(x, y, z)).unwrap();
        let through = v3(3.0, -7.0, 11.0);
        Affine::turn(degrees, Axis { through, direction })
    };
    [
        Affine::shift(ORIGIN),
        Affine::turn_x(90.0),
        about(28.0, 3.0, 1.0, 2.0),
        about(117.3, -1.0, 4.0, 0.7),
        about(45.0, 0.0, 1.0, 1.0),
    ]
}

/// Boxes between two corners each, named after their place in the row, and turned
fn boxes(corners: &[[V3; 2]], turn: Affine) -> Vec<Solid> {
    let made = |(i, &[low, high]): (usize, &[V3; 2])| {
        let s = block(high - low, BoxPosition::Corner(low)).unwrap();
        s.moved(turn).unwrap().named(&format!("box {i}")).unwrap()
    };
    corners.iter().enumerate().map(made).collect()
}

fn joined(parts: &[Solid]) -> Solid {
    let (first, rest) = parts.split_first().unwrap();
    (rest.iter()).fold(first.clone(), |all, s| all.union(s).unwrap())
}

/// How far a point lies from a triangle in space
fn gap(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let sides = [(a, b), (b, c), (c, a)];
    let is_over = |&(a, b): &(V3, V3)| (b - a).cross(p - a).dot(n) >= 0.0;
    if sides.iter().all(is_over) {
        return (p - a).dot(n).abs() / n.len();
    }
    let to_side = |(a, b): (V3, V3)| {
        let way = b - a;
        let along = ((p - a).dot(way) / way.dot(way)).clamp(0.0, 1.0);
        (p - a - way * along).len()
    };
    (sides.map(to_side).into_iter()).fold(f64::INFINITY, f64::min)
}

/// How far a point lies from the closest of some triangles
fn gap_to(p: V3, of: &[[V3; 3]]) -> f64 {
    of.iter().map(|&t| gap(p, t)).fold(f64::INFINITY, f64::min)
}

/// Points all over a triangle, with its corners
fn places([a, b, c]: [V3; 3]) -> impl Iterator<Item = V3> {
    let at = |n: u32| f64::from(n) / 8.0;
    (0..=8).flat_map(move |i| (0..=8 - i).map(move |j| a + (b - a) * at(i) + (c - a) * at(j)))
}

/// How far a triangle reaches out of the face that it names at most, when a solid comes from `parts`
fn reach(made: &Solid, parts: &[Solid]) -> f64 {
    let mut faces: Vec<Vec<[V3; 3]>> = Vec::new();
    for s in parts {
        let first = faces.len();
        faces.resize(first + s.face_count(), Vec::new());
        for (t, f) in s.places().zip(s.face_numbers()) {
            faces[first + f.index()].push(t);
        }
    }
    (made.places().zip(made.face_numbers()))
        .flat_map(|(t, f)| places(t).map(move |p| (p, f)))
        .map(|(p, f)| gap_to(p, &faces[f.index()]))
        .fold(0.0, f64::max)
}

/// The names of all faces close to a point
fn names_at<'a>(s: &Solid, p: V3, of: &'a [FaceName]) -> Vec<&'a FaceName> {
    let is_near = |name: &&FaceName| {
        s.choose_named(name).is_ok_and(|chosen| {
            let triangles = chosen.triangles_on(s).unwrap();
            triangles.iter().any(|&t| gap(p, s.triangle(t)) < 1e-4)
        })
    };
    of.iter().filter(is_near).collect()
}

/// Every edge has two triangles that run along it in opposite ways, and nothing crosses
#[track_caller]
fn assert_sound(s: &Solid) {
    let mut seen = HashSet::new();
    for h in s.pair().ids() {
        let g = s.pair()[h];
        let (from, to) = (s.corners()[h], s.corners()[h.after()]);
        assert_eq!(s.pair()[g], h);
        assert_eq!((s.corners()[g], s.corners()[g.after()]), (to, from));
        assert!(seen.insert((from, to)), "an edge comes twice");
    }
    assert_eq!(s.self_crossing().unwrap(), None);
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

#[test]
fn both_sides_of_a_step_or_gap_that_goes_away_keep_their_names() {
    let (a, b) = (
        FaceName::feature("box 0").end(),
        FaceName::feature("box 1").end(),
    );
    let both = [a, b];
    for turn in turns() {
        for w in GONE {
            // the second top is a step higher, or beside the first with a gap between them
            for (low, high) in [
                (v3(7.0, 3.0, 0.0), v3(20.0, 8.0, 5.0 + w)),
                (v3(7.0, 3.0, 0.0), v3(20.0, 8.0, 5.0 - w)),
                (v3(10.0, 0.0, 0.0), v3(20.0, 10.0, 5.0 + w)),
                (v3(10.0 + w, 0.0, 0.0), v3(20.0, 10.0, 5.0)),
                (v3(10.0 - w, -w, 0.0), v3(20.0, 10.0 + w, 5.0 + w)),
            ] {
                let parts = boxes(&[[ORIGIN, v3(10.0, 10.0, 5.0)], [low, high]], turn);
                let made = joined(&parts);
                assert_sound(&made);
                assert!(FileMesh::new([&made]).is_ok());
                let shared = (10.0 - low.x).max(0.0) * (high.y - low.y) * 5.0;
                let whole = 500.0 + (high.x - low.x) * (high.y - low.y) * 5.0 - shared;
                assert_near(made.volume(), whole, 200.0 * w);
                assert!(reach(&made, &parts) <= LOOSE);
                for (x, y) in [(1.0, 1.0), (4.0, 9.0), (6.9, 5.0), (9.0, 2.9), (9.9, 9.9)] {
                    let p = turn.point(v3(x, y, 5.0));
                    let is_free = x < low.x - 1e-3 || y < low.y - 1e-3 || y > high.y + 1e-3;
                    assert!(
                        !is_free || names_at(&made, p, &both) == [&both[0]],
                        "{x} {y}"
                    );
                }
                for (x, y) in [(10.1, 4.0), (10.1, 7.0), (15.0, 5.0), (19.9, 7.9)] {
                    let p = turn.point(v3(x, y, 5.0));
                    assert_eq!(names_at(&made, p, &both), [&both[1]], "{x} {y}");
                }
            }
        }
    }
}

#[test]
fn the_floors_of_two_pockets_keep_their_names_when_the_wall_between_them_goes() {
    let names = ["box 1", "box 2"].map(|name| FaceName::feature(name).start());
    for turn in turns() {
        for w in [GONE[0], GONE[1], GONE[2], 0.05] {
            let parts = boxes(
                &[
                    [ORIGIN, v3(30.0, 20.0, 6.0)],
                    [v3(3.0, 3.0, 2.0), v3(12.0, 17.0, 9.0)],
                    [v3(12.0 + w, 5.0, 2.0), v3(27.0, 15.0, 9.0)],
                ],
                turn,
            );
            let [plate, one, other] = &parts[..] else {
                panic!("three boxes were made");
            };
            let made = plate.cut(one).unwrap().cut(other).unwrap();
            assert_sound(&made);
            assert!(FileMesh::new([&made]).is_ok());
            let rooms = 9.0 * 14.0 * 4.0 + (15.0 - w) * 10.0 * 4.0;
            assert_near(
                made.volume(),
                30.0 * 20.0 * 6.0 - rooms,
                100.0 * w.min(LOOSE),
            );
            assert!(reach(&made, &parts) <= LOOSE.min(w * 4.0));
            for (x, y, floor) in [
                (3.1, 10.0, 0),
                (11.9, 5.1, 0),
                (11.9, 14.9, 0),
                (12.1, 5.1, 1),
                (12.1, 14.9, 1),
                (26.0, 10.0, 1),
            ] {
                let p = turn.point(v3(x, y, 2.0));
                assert_eq!(names_at(&made, p, &names), [&names[floor]], "{x} {y}");
            }
        }
    }
}

/// Three boxes that meet around one corner, each less than a speck out of place
fn around_a_corner(w: f64) -> [[V3; 2]; 3] {
    let third = w / 3.0;
    [
        [v3(3.0 - w, 1.0, 2.0 + third), v3(4.0, 3.0 + w, 4.0 - w)],
        [
            v3(0.0, 3.0 - third, third),
            v3(3.0 - third, 4.0 + w, 4.0 + w),
        ],
        [
            v3(2.0 + w, 2.0 + third, 1.0),
            v3(4.0, 3.0 + third, 2.0 + third),
        ],
    ]
}

#[test]
fn many_steps_beside_each_other_keep_their_names() {
    for turn in turns() {
        for w in GONE {
            let parts = boxes(&around_a_corner(w), turn);
            let made = joined(&parts);
            assert_sound(&made);
            assert_near(made.volume(), 18.0, 50.0 * w);
            assert!(reach(&made, &parts) <= LOOSE);

            // a row where each box is higher or lower than the one before, and overlaps it or not
            let row: Vec<[V3; 2]> = (0..8_u8)
                .map(|i| {
                    let x = f64::from(i) * 4.0;
                    let [up, on] =
                        [[0.0, w, 0.0, -w], [w, 0.0, -1.0, 0.0]].map(|by| by[usize::from(i) % 4]);
                    let deep = 6.0 + f64::from(i % 3);
                    [v3(x + on, 0.0, 0.0), v3(x + 4.0, deep, 3.0 + up)]
                })
                .collect();
            let parts = boxes(&row, turn);
            let made = joined(&parts);
            assert_sound(&made);
            assert!(FileMesh::new([&made]).is_ok());
            // the third box also fills a corner of 1 mm by 1 mm beside the one before
            assert_near(made.volume(), 4.0 * 55.0 * 3.0 + 3.0, 500.0 * w);
            assert!(reach(&made, &parts) <= LOOSE);
        }
    }
}

#[test]
fn a_step_that_stays_changes_no_name_at_all() {
    for turn in turns() {
        for w in [0.0001, 0.05] {
            let corners = [
                [ORIGIN, v3(10.0, 10.0, 5.0)],
                [v3(7.0, 3.0, 0.0), v3(20.0, 8.0, 5.0 + w)],
            ];
            let parts = boxes(&corners, turn);
            let made = joined(&parts);
            assert_sound(&made);
            assert_near(made.volume(), 500.0 + 13.0 * 5.0 * (5.0 + w) - 75.0, 1e-9);
            assert!(reach(&made, &parts) < 1e-9);
            let wall = made.choose_named(&FaceName::feature("box 1").side(3, 4));
            let area: f64 = (wall.unwrap().triangles_on(&made).unwrap().iter())
                .map(|&t| made.normal(t).len() / 2.0)
                .sum();
            assert_near(area, 5.0 * w, 1e-9);
        }
    }
}

#[test]
fn two_floors_made_one_leave_no_trace_of_the_wall_between_them() {
    for turn in turns() {
        for w in GONE {
            let whole = [ORIGIN, v3(20.0, 10.0, 5.0)];
            // the wall between two slots goes, and so does the line between their floors once these
            // are one face
            let slot = |low, high| [v3(low, -1.0, 2.0), v3(high, 11.0, 6.0)];
            let two = boxes(&[whole, slot(4.0, 8.0), slot(8.0 + w, 12.0)], turn);
            let made = two[0].cut(&two[1]).unwrap().cut(&two[2]).unwrap();
            let one = boxes(&[whole, slot(4.0, 12.0)], turn);
            let wanted = one[0].cut(&one[1]).unwrap();
            assert_sound(&made);
            let made = made.with_flush_faces_joined().simplified().unwrap();
            assert_eq!(made.triangle_count(), wanted.triangle_count());
            assert_near(made.volume(), wanted.volume(), 100.0 * w);
        }
    }
}

/// Numbers from 0 to below 1 in no clear order, and the same ones each time
struct Dice(u64);

impl Dice {
    fn pick(&mut self, of: &[f64]) -> f64 {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let count = u64::try_from(of.len()).unwrap();
        of[usize::try_from(((self.0 >> 40) * count) >> 24).unwrap()]
    }

    /// Up to six boxes on a grid of 1 mm, each side of which can be off by less than a speck
    fn pile(&mut self, count: u64) -> Vec<[V3; 2]> {
        let w = self.pick(&GONE);
        let mut span = || {
            let low = self.pick(&[0.0, 1.0, 2.0, 3.0]);
            let high = low + self.pick(&[1.0, 2.0, 3.0]);
            [low, high].map(|x| x + self.pick(&[-w, 0.0, w]))
        };
        (0..count)
            .map(|_| {
                let [x, y, z] = [span(), span(), span()];
                [0, 1].map(|end| v3(x[end], y[end], z[end]))
            })
            .collect()
    }
}

#[test]
fn boxes_piled_at_random_keep_their_names() {
    let mut astray = Vec::new();
    for seed in 0..2000_u64 {
        let turn = turns()[usize::try_from(seed % 5).unwrap()];
        let corners = Dice(seed * 7919 + 13).pile(3 + seed / 5 % 4);
        let parts = boxes(&corners, turn);
        let made = joined(&parts);
        assert_sound(&made);
        // each of up to five steps can move a border on by a bit
        if reach(&made, &parts) > 2.0 * LOOSE {
            astray.push(seed);
        }
    }
    // where several corners of an outline lie within a speck of each other, a border can still get
    // lost. Without any borders in the outline that happens to 193 of these
    assert!(astray.len() <= 2, "{astray:?}");
}

#[test]
fn looking_at_all_triangles_gives_the_same_names() {
    for seed in 0..200_u64 {
        let turn = turns()[usize::try_from(seed % 5).unwrap()];
        let parts = boxes(&Dice(seed * 104_729 + 7).pile(4), turn);
        let (first, rest) = parts.split_first().unwrap();
        let made = |look| {
            rest.iter().fold(first.clone(), |all, s| {
                all.combine(s, Operation::Union, look).unwrap()
            })
        };
        assert!(made(Look::Changed).is_same_as(&made(Look::All)), "{seed}");
    }
}

#[test]
fn a_closed_border_keeps_the_island_and_surrounding_face_separate() {
    let names = ["box 0", "box 1"].map(|name| FaceName::feature(name).end());
    for turn in turns() {
        let parts = boxes(
            &[
                [v3(2.0, 3.0, 1.0), v3(8.0, 7.0, 5.0 + 1e-5)],
                [ORIGIN, v3(10.0, 10.0, 5.0)],
            ],
            turn,
        );
        let made = joined(&parts);
        assert_sound(&made);
        for (x, y, face) in [
            (5.0, 5.0, 0),
            (1.9, 5.0, 1),
            (8.1, 5.0, 1),
            (5.0, 2.9, 1),
            (5.0, 7.1, 1),
        ] {
            let point = turn.point(v3(x, y, 5.0));
            assert_eq!(names_at(&made, point, &names), [&names[face]]);
        }
        for (name, expected) in names.iter().zip([24.0, 76.0]) {
            let chosen = made.choose_named(name).unwrap();
            let triangles = chosen.triangles_on(&made).unwrap();
            let area = triangles.iter().map(|&t| made.normal(t).len() / 2.0).sum();
            assert_near(area, expected, 0.001);
        }
    }
}
