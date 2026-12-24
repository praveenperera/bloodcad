//! Booleans, measured against what arithmetic says

use std::collections::HashSet;

use bloodcad_kernel::{
    Affine, BoxPosition, FileError, FileMesh, Look, Loop, ORIGIN, Operation, Plane, PlaneName,
    Profile, RingOptions, RoundOptions, ShapeError, ShapeErrorKind, Solid, Surface, Tolerance, V3,
    block, cylinder, extrude, sphere, torus, v2, v3,
};

type Made = Result<Solid, ShapeError>;

/// A cube around a point
fn cube(size: f64, x: f64, y: f64, z: f64) -> Solid {
    block(v3(size, size, size), BoxPosition::Center(v3(x, y, z))).unwrap()
}

/// A box around the origin
fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

/// The solid between two corners
fn between(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Corner(low)).unwrap()
}

/// A box with its lowest corner in a place
fn stood(x: f64, y: f64, z: f64, at: V3) -> Solid {
    block(v3(x, y, z), BoxPosition::Corner(at)).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Affine {
    Affine::shift(v3(x, y, z))
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// Every edge has two triangles that run along it in opposite ways, and no other one does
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
fn assert_refused(made: Made, kind: ShapeErrorKind) {
    assert_eq!(
        made.map(|s| s.triangle_count()).map_err(|e| e.kind),
        Err(kind)
    );
}

/// Whether a file can hold it
fn fits_a_file(s: &Solid) -> bool {
    FileMesh::new([s]).is_ok()
}

#[test]
fn overlapping_blocks() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let b = cube(2.0, 1.0, 0.7, 0.3);
    let shared = 1.0 * 1.3 * 1.7;
    let both = a.union(&b).unwrap();
    let less = a.cut(&b).unwrap();
    let common = a.intersect(&b).unwrap();
    for (s, volume) in [
        (&both, 16.0 - shared),
        (&less, 8.0 - shared),
        (&common, shared),
    ] {
        assert_near(s.volume(), volume, 1e-9);
        assert_eq!(s.euler(), 2);
        assert_sound(s);
    }
    assert_eq!(common.triangle_count(), 12);
}

#[test]
fn faces_that_lie_on_each_other_join_part_and_vanish_cleanly() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let beside = cube(2.0, 2.0, 0.0, 0.0);
    let bar = a.union(&beside).unwrap();
    assert_near(bar.volume(), 16.0, 1e-12);
    // 12 corners, because the flush faces of the two blocks keep their own numbers
    assert_eq!((bar.triangle_count(), bar.euler()), (20, 2));
    assert_refused(a.intersect(&beside), ShapeErrorKind::Nothing);
    assert_near(a.cut(&beside).unwrap().volume(), 8.0, 1e-12);
    // a tool flush with two faces leaves an open notch
    let notch = a.cut(&cube(1.0, 0.5, 0.5, 0.0)).unwrap();
    assert_near(notch.volume(), 7.0, 1e-12);
    assert_eq!(notch.euler(), 2);
    assert_sound(&notch);
    // a flush tool as deep as the block makes a clean hole
    let hole = a.cut(&centered(1.0, 1.0, 2.0)).unwrap();
    assert_near(hole.volume(), 6.0, 1e-12);
    assert_eq!((hole.triangle_count(), hole.euler()), (32, 0));
    assert_near(a.union(&a).unwrap().volume(), 8.0, 1e-12);
}

#[test]
fn a_block_on_the_corner_of_a_face_grows_onto_it_at_any_angle() {
    // the contact patch touches the rim of the face, where rounding puts it inside or outside
    let floor = centered(3.0, 2.0, 1.0);
    let post = cube(1.0, 0.5, 0.0, 1.0);
    for step in 0..60 {
        let turn = f64::from(step) * 6.0;
        let place = Affine::turn_x(turn)
            .then(Affine::turn_z(2.0 * turn))
            .then(shift(3.0, -7.0, 0.1 * turn));
        let both = floor
            .moved(place)
            .unwrap()
            .union(&post.moved(place).unwrap())
            .unwrap();
        assert_near(both.volume(), 7.0, 1e-9);
        assert_eq!((both.shell_count(), both.euler()), (1, 2));
        assert_sound(&both);
        // every triangle still looks the way of the face it names
        for t in both.triangles() {
            let Some(Surface::Flat { outward, .. }) = both.surface(both.face_numbers()[t]) else {
                panic!("a face of two blocks is flat");
            };
            assert!(both.normal(t).unit().dot(outward.vector()) > 1.0 - 1e-9);
        }
    }
}

#[test]
fn cutting_everything_away_fails_and_a_sealed_cavity_is_a_second_surface() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    assert_refused(a.cut(&cube(3.0, 0.0, 0.0, 0.0)), ShapeErrorKind::Nothing);
    assert_refused(a.cut(&a), ShapeErrorKind::Nothing);
    let hollow = a.cut(&cube(1.0, 0.0, 0.0, 0.0)).unwrap();
    assert_eq!(
        (hollow.shell_count(), hollow.bodies().unwrap().len()),
        (2, 1)
    );
    assert_near(hollow.volume(), 7.0, 1e-12);
    let apart = a.union(&cube(1.0, 5.0, 0.0, 0.0)).unwrap();
    assert_eq!((apart.shell_count(), apart.bodies().unwrap().len()), (2, 2));
    assert_near(apart.volume(), 9.0, 1e-12);
}

/// Repeatable random numbers from 0 to 1 (Lehmer)
struct Draws(u64);

impl Draws {
    fn next(&mut self) -> u64 {
        self.0 = self.0 * 48271 % 2_147_483_647;
        self.0
    }

    fn share(&mut self) -> f64 {
        self.next() as f64 / 2_147_483_647.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() / 64 % n
    }
}

#[test]
fn volumes_add_up_for_solids_at_awkward_angles() {
    let tolerance = Tolerance::new(0.05, 15.0).unwrap();
    let ring = RingOptions {
        tolerance,
        ..RingOptions::default()
    };
    let round = RoundOptions {
        tolerance,
        ..RoundOptions::default()
    };
    let shapes = [
        torus(5.0, 2.0, ring).unwrap(),
        sphere(4.0, ring).unwrap(),
        centered(7.0, 5.0, 6.0),
        cylinder(3.0, 8.0, round).unwrap(),
    ];
    for seed in [1, 2, 3] {
        let mut d = Draws(seed * 7919 + 17);
        let mut three = |low: f64, high: f64| [(); 3].map(|()| low + (high - low) * d.share());
        let [x, z, y] = three(0.0, 360.0);
        let [right, back, up] = three(-2.0, 2.0);
        let place = Affine::turn_x(x)
            .then(Affine::turn_z(z))
            .then(Affine::turn_y(y))
            .then(shift(right, back, up));
        for a in &shapes {
            for b in &shapes {
                let b = b.moved(place).unwrap();
                let both = a.union(&b).unwrap();
                let shared = a.intersect(&b).map_or(0.0, |s| s.volume());
                assert_near(both.volume() + shared, a.volume() + b.volume(), 1e-8);
                assert_sound(&both);
                // the exporter repeats the check for closed edges on rounded coordinates
                let file = FileMesh::new([&both]).unwrap();
                assert_eq!(file.to_stl().len(), 84 + 50 * both.triangle_count());
                let left = a.volume() - shared;
                if left > 1e-6 {
                    let less = a.cut(&b).unwrap();
                    assert_near(less.volume(), left, 1e-8);
                    assert_sound(&less);
                }
            }
        }
    }
}

#[test]
fn chains_of_blocks_on_a_grid_match_a_count_of_cells() {
    let mut blocks = 0;
    for seed in [1, 2, 3] {
        let mut d = Draws(seed * 104_729 + 31);
        for _ in 0..12 {
            let mut full = vec![false; 216];
            let mut shape: Option<Solid> = None;
            for step in 0..6 {
                // corner and size of the next block, in whole cells so many faces coincide
                let sides = [(); 3].map(|()| {
                    let at = d.below(5);
                    (at, 1 + d.below(6 - at))
                });
                let adds = step == 0 || d.below(2) == 0;
                let [x, y, z] = sides.map(|(at, size)| at..at + size);
                for i in x {
                    for j in y.clone() {
                        for k in z.clone() {
                            full[(36 * i + 6 * j + k) as usize] = adds;
                        }
                    }
                }
                let low = sides.map(|(at, _)| at as f64);
                let size = sides.map(|(_, size)| size as f64);
                let tool = stood(size[0], size[1], size[2], v3(low[0], low[1], low[2]));
                blocks += 1;
                shape = match shape {
                    None => adds.then_some(tool),
                    Some(s) if adds => Some(s.union(&tool).unwrap()),
                    Some(s) => match s.cut(&tool) {
                        Ok(s) => Some(s),
                        Err(e) => {
                            assert_eq!(e.kind, ShapeErrorKind::Nothing);
                            None
                        }
                    },
                };
                let count = full.iter().filter(|&&f| f).count() as f64;
                assert_near(shape.as_ref().map_or(0.0, Solid::volume), count, 1e-9);
                if let Some(s) = &shape {
                    assert_sound(s);
                }
            }
        }
    }
    assert_eq!(blocks, 216);
}

/// A block with a shallow room, and `n` x `n` compartments whose outer sides lie on the sides of
/// the room
fn compartments(size: f64, n: u32, wall: f64, div: f64, room_first: bool) -> Solid {
    let inner = size - 2.0 * wall;
    let cell = (inner - (f64::from(n) - 1.0) * div) / f64::from(n);
    let up = |s: Solid, x: f64, y: f64, z: f64| s.moved(shift(x, y, z)).unwrap();
    let mut s = up(centered(size, size, 100.0), 0.0, 0.0, 50.0);
    let room = up(centered(inner, inner, 2.0), 0.0, 0.0, 100.0);
    if room_first {
        s = s.cut(&room).unwrap();
    }
    let middle = |i: u32| -inner / 2.0 + cell / 2.0 + f64::from(i) * (cell + div);
    for i in 0..n {
        for j in 0..n {
            let hole = centered(cell, cell, 99.0 - wall);
            s = s
                .cut(&up(hole, middle(i), middle(j), (99.0 + wall) / 2.0))
                .unwrap();
        }
    }
    if room_first { s } else { s.cut(&room).unwrap() }
}

#[test]
fn compartments_below_a_room_open_into_it() {
    // sides of the cells and of the room differ in the last bits. A skin of no thickness was left
    // between them, which the volume does not show
    for (size, n, wall, div) in [
        (250.0, 8, 5.0, 5.0),
        (120.0, 3, 2.0, 1.6),
        (173.0, 7, 2.3, 1.1),
    ] {
        let inner = size - 2.0 * wall;
        let cell = (inner - (f64::from(n) - 1.0) * div) / f64::from(n);
        let count = f64::from(n * n);
        let deep = 99.0 - wall;
        for room_first in [true, false] {
            let s = compartments(size, n, wall, div, room_first);
            assert_near(
                s.volume(),
                size * size * 100.0 - inner * inner - count * cell * cell * deep,
                1e-6,
            );
            assert_near(
                s.area(),
                2.0 * size * size + 400.0 * size + 4.0 * inner + count * 4.0 * cell * deep,
                1e-7,
            );
            assert_eq!(s.shell_count(), 1);
            assert_sound(&s);
        }
    }
}

/// The cells of 1 mm around a point whose numbers are given. Bits 1, 2 and 4 of a number pick the
/// side
fn cells_around(numbers: [u32; 5], by: V3) -> Solid {
    let side = |k: u32, bit: u32| f64::from(k >> bit & 1) - 1.0;
    let mut cells =
        numbers.map(|k| stood(1.0, 1.0, 1.0, v3(side(k, 0), side(k, 1), side(k, 2)) + by));
    let [first, rest @ ..] = &mut cells;
    rest.iter()
        .fold(first.clone(), |all, c| all.union(c).unwrap())
}

#[test]
fn blocks_around_a_corner_that_miss_by_less_than_a_hair_leave_no_film() {
    let p = cells_around([0, 2, 5, 6, 7], v3(-7.29e-7, -2.6e-8, 2.61e-7));
    let q = cells_around([1, 2, 4, 5, 6], ORIGIN);
    // cells 2, 5 and 6 are in both, and only 2 and 6 share a side
    let both = p.intersect(&q).unwrap();
    assert_near(both.volume(), 3.0, 1e-4);
    assert_near(both.area(), 16.0, 1e-3);
    assert!(fits_a_file(&both));
    assert_near(p.cut(&q).unwrap().volume(), 2.0, 1e-4);
    assert_near(p.union(&q).unwrap().volume(), 7.0, 1e-4);
    // here the film had corners farther off than a hair
    let far = cells_around([0, 3, 4, 6, 7], v3(5.2e-7, 7.942e-7, -1.6785e-6))
        .intersect(&cells_around([2, 3, 4, 5, 7], ORIGIN))
        .unwrap();
    assert_near(far.volume(), 3.0, 1e-4);
    assert_near(far.area(), 16.0, 1e-3);
}

#[test]
fn a_film_far_from_a_corner_that_needs_another_try_is_not_returned() {
    // the first corner only works at the second try, and the other one not at the second
    let away = |s: Solid| s.moved(shift(50.0, 0.0, 0.0)).unwrap();
    let p = cells_around([0, 2, 5, 6, 7], v3(-7.29e-7, -2.6e-8, 2.61e-7))
        .union(&away(cells_around(
            [0, 3, 4, 6, 7],
            v3(5.2e-7, 7.942e-7, -1.6785e-6),
        )))
        .unwrap();
    let q = cells_around([1, 2, 4, 5, 6], ORIGIN)
        .union(&away(cells_around([2, 3, 4, 5, 7], ORIGIN)))
        .unwrap();
    // a pocket from below that ends 0.0000007 mm under the floor of one from above, which rises
    // beside it
    let below = stood(8.0, 8.0, 6.0, v3(98.0, -4.0, -3.0))
        .cut(&stood(6.0, 6.0, 4.9999993, v3(99.0, -3.0, -5.0)))
        .unwrap();
    let side = Loop::polygon(&[
        v2(0.0, 0.0),
        v2(2.0, 0.0),
        v2(4.0, 1.0),
        v2(4.0, 5.0),
        v2(0.0, 5.0),
    ]);
    let tool = extrude(
        &Profile::new(side.unwrap()).unwrap(),
        2.0,
        Tolerance::STANDARD,
    )
    .unwrap()
    .moved(Affine::turn_x(90.0).then(shift(100.0, 0.0, 0.0)))
    .unwrap();
    let above = stood(10.0, 10.0, 6.0, v3(97.0, -5.0, -4.0))
        .cut(&tool)
        .unwrap();
    let open = below.intersect(&above).unwrap();
    let corners = p.intersect(&q).unwrap();
    let all = p
        .union(&below)
        .unwrap()
        .intersect(&q.union(&above).unwrap())
        .unwrap();
    // six blocks. The second corner reaches 0.0000017 mm too far down, and no slit of 1 mm² stays
    // there
    assert_near(corners.area(), 32.0, 1e-3);
    assert_near(all.area(), open.area() + corners.area(), 1e-3);
}

#[test]
fn solids_whose_boxes_do_not_meet_stay_as_they_are() {
    let a = sphere(3.0, RingOptions::default()).unwrap();
    let b = cube(2.0, 10.0, 0.0, 0.0);
    let both = a.union(&b).unwrap();
    assert_eq!(both.shell_count(), 2);
    assert_near(both.volume(), a.volume() + b.volume(), 1e-9);
    assert_near(a.cut(&b).unwrap().volume(), a.volume(), 1e-12);
    assert_refused(a.intersect(&b), ShapeErrorKind::Nothing);
    // one of them can be done with while the other one is not
    let third = cube(1.0, 20.0, 0.0, 0.0);
    let more = both.union(&third).unwrap();
    assert_eq!(more.shell_count(), 3);
    let slow = both.combine(&third, Operation::Union, Look::All).unwrap();
    assert!(more.is_same_as(&slow));
}

#[test]
fn a_cut_far_from_most_of_a_part_copies_the_rest_of_it_corner_for_corner() {
    let ball = sphere(10.0, RingOptions::default())
        .unwrap()
        .cut(&cube(1.0, 9.0, 0.0, 0.0))
        .unwrap();
    let at = RoundOptions {
        at: v3(0.0, 0.0, 8.0),
        ..RoundOptions::default()
    };
    let done = ball.cut(&cylinder(1.0, 4.0, at).unwrap()).unwrap();
    // a triangle may start at another of its corners
    let places = |s: &Solid| -> HashSet<[[u64; 3]; 3]> {
        s.places()
            .map(|t| {
                let mut bits = t.map(|p| [p.x, p.y, p.z].map(f64::to_bits));
                let first = (0..3).min_by_key(|&k| bits[k]).unwrap();
                bits.rotate_left(first);
                bits
            })
            .collect()
    };
    let copied = places(&ball).intersection(&places(&done)).count();
    assert!(10 * copied > 9 * ball.triangle_count());
    assert!(copied < ball.triangle_count());
}

#[test]
fn a_boolean_keeps_a_wall_that_a_file_can_just_hold() {
    for thin in [0.000021, 0.000024, 0.00003] {
        let s = stood(10.0, 10.0, 10.0, ORIGIN)
            .cut(&stood(4.0, 4.0, 4.0, v3(3.0, 3.0, 6.0 - thin)))
            .unwrap();
        assert_eq!((s.shell_count(), s.bodies().unwrap().len()), (2, 1));
        assert_near(s.volume(), 936.0, 1e-6);
        assert!(fits_a_file(&s));
    }
}

#[test]
fn closing_a_wall_that_is_too_thin_leaves_another_one_that_a_file_can_hold() {
    // on corners of 60 degrees a move along the normal takes some flats farther than others
    let side = Loop::polygon(&[v2(0.0, 0.0), v2(20.0, 0.0), v2(10.0, 10.0 * 3f64.sqrt())]);
    let p = extrude(
        &Profile::new(side.unwrap()).unwrap(),
        10.0,
        Tolerance::STANDARD,
    )
    .unwrap();
    let lost = stood(2.0, 2.0, 4.0, v3(7.0, 4.0, 6.0 - 0.00001));
    for thin in [0.000021, 0.000025, 0.00003] {
        let kept = stood(2.0, 2.0, 4.0, v3(9.0, 10.0, 6.0 - thin));
        let s = p.cut(&lost.union(&kept).unwrap()).unwrap();
        // the first pocket is open now, and the second one a cavity
        assert_eq!((s.shell_count(), s.bodies().unwrap().len()), (2, 1));
        assert_near(s.volume(), p.volume() - 32.0, 1e-3);
        assert!(fits_a_file(&s));
    }
}

#[test]
fn a_face_just_outside_the_box_of_the_other_solid_is_compared_too() {
    // the head of a post ends 0.000019 mm before a wall. Both faces come as they were, so only the
    // search compares them
    let base = between(v3(-10.0, 0.0, 0.0), v3(10.0, 10.0, 2.0))
        .union(&between(v3(-5.0, 0.0, 1.0), v3(0.0, 10.0, 12.0)))
        .unwrap();
    for gap in [1.5e-5, 1.7e-5, 1.9e-5, 2.2e-5] {
        let mut post = between(v3(2.0, 3.0, 1.0), v3(5.0, 7.0, 10.0))
            .union(&between(v3(gap, 2.0, 6.0), v3(4.0, 8.0, 11.0)))
            .unwrap();
        for i in 0..6 {
            let x = 0.2 * f64::from(i);
            post = post
                .cut(&between(v3(3.0 + x, 0.0, 7.0), v3(3.1 + x, 10.0, 8.0)))
                .unwrap();
        }
        let quick = base.union(&post).unwrap();
        let slow = base.combine(&post, Operation::Union, Look::All).unwrap();
        assert!(quick.is_same_as(&slow));
        assert!(fits_a_file(&quick));
        assert_near(quick.volume(), 1080.6, 0.001);
    }
}

#[test]
fn three_points_on_a_line_leave_no_triangle_that_a_file_cannot_hold() {
    // the point across from the long side is 0.00005 mm off the line, so a turn makes a sliver of
    // 0.000000007 mm
    let a = between(
        v3(3.0, 3.0, 0.9999182370829773),
        v3(4.000000732654611, 4.000047240858671, 4.0),
    );
    let b = between(
        v3(0.999699546540503, 3.0, 2.999987054784779),
        v3(4.0, 4.0, 3.9998931431663647),
    )
    .union(&between(
        v3(2.9999273544285754, 3.0, 1.0),
        v3(4.0, 4.0, 3.0),
    ))
    .unwrap();
    for s in [a.union(&b).unwrap(), b.union(&a).unwrap()] {
        assert_near(s.volume(), 5.000483, 2e-6);
        assert_eq!(s.bodies().unwrap().len(), 1);
        assert!(fits_a_file(&s));
    }
}

#[test]
fn cleaning_leaves_a_gap_and_a_sheet_that_a_file_can_hold() {
    // a bar across the top crosses the slit, which makes new edges as short as it is wide. Cleaning
    // can move their ends
    let whole = || stood(10.0, 10.0, 10.0, ORIGIN);
    for wide in [0.000025, 0.00003, 0.000035] {
        let s = whole()
            .cut(&stood(wide, 4.0, 10.0, v3(5.0, 3.0, 5.0)))
            .unwrap()
            .union(&stood(14.0, 2.0, 1.0, v3(1.0, 4.0, 9.5)))
            .unwrap();
        let open = 1019.0 - s.volume();
        assert!(open > 9.0 * wide && open < 20.0 * wide, "{open}");
        assert!(fits_a_file(&s));
    }
    for wide in [0.000021, 0.000025, 0.00003] {
        let sheets = stood(10.0, 10.0, wide, ORIGIN)
            .union(&stood(1.0, 1.0, 1.0, v3(20.0, 0.0, 0.0)))
            .unwrap();
        assert_eq!(sheets.shell_count(), 2);
        assert_near(sheets.volume(), 100.0 * wide + 1.0, 1e-7);
    }
}

#[test]
fn a_boolean_opens_a_cavity_rather_than_leave_a_film_over_it() {
    let open = stood(10.0, 10.0, 10.0, ORIGIN)
        .cut(&stood(4.0, 4.0, 4.0, v3(3.0, 3.0, 5.99999)))
        .unwrap();
    assert_eq!(open.shell_count(), 1);
    assert_near(open.volume(), 936.0, 0.001);
    assert!(fits_a_file(&open));
}

#[test]
fn a_file_refuses_what_its_numbers_cannot_hold() {
    assert_eq!(FileMesh::new([]).err(), Some(FileError::Empty));
    // two cubes that meet along an edge, where a file has four triangles at one place
    let edge = cube(2.0, 0.0, 0.0, 0.0)
        .union(&cube(2.0, 2.0, 2.0, 0.0))
        .unwrap();
    assert_eq!(
        FileMesh::new([&edge]).err(),
        Some(FileError::TouchingSurfaces)
    );
    // at 524 m the numbers of a file are 0.06 mm apart, and one side is shorter than that
    let corners = [v2(0.0, 0.0), v2(9.0, 0.0), v2(9.0, 9.0), v2(8.99, 9.0)];
    let side = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    let far = extrude(&side, 5.0, Tolerance::STANDARD)
        .unwrap()
        .moved(shift(524_288.0, 0.0, 0.0))
        .unwrap();
    assert_eq!(FileMesh::new([&far]).err(), Some(FileError::FlatTriangle));
    // a wall of a hundred thousandth of a millimeter
    let block = centered(10.0, 10.0, 1.0);
    let sheet = block
        .moved(Affine::scale(1.0, 1.0, 0.00001, ORIGIN))
        .unwrap();
    assert_eq!(
        FileMesh::new([&sheet]).err(),
        Some(FileError::FoldedTriangles)
    );
}

#[test]
fn many_solids_join_and_cut_in_one_step() {
    let spread = |count: u32, step: f64| -> Vec<Solid> {
        (0..count)
            .map(|i| cube(2.0, step * f64::from(i), 0.0, 0.0))
            .collect()
    };
    let join = |all: &[Solid]| Solid::join_all(&all.iter().collect::<Vec<_>>());
    let bar = join(&spread(5, 1.5)).unwrap();
    assert_near(bar.volume(), 32.0, 1e-9);
    assert_sound(&bar);
    assert_eq!(bar.shell_count(), 1);
    // cubes that share a whole face
    let flush = join(&spread(4, 2.0)).unwrap();
    assert_near(flush.volume(), 32.0, 1e-9);
    let apart = join(&spread(3, 5.0)).unwrap();
    assert_eq!(apart.shell_count(), 3);

    let plate = centered(20.0, 4.0, 1.0);
    let pins = [-6.0, -2.0, 2.0, 6.0].map(|x| {
        let options = RoundOptions {
            at: v3(x, 0.0, -3.0),
            ..RoundOptions::default()
        };
        cylinder(0.5, 9.0, options).unwrap()
    });
    let holed = plate.cut_all(&pins.each_ref()).unwrap();
    assert_eq!(holed.euler(), 2 - 8);
    assert_sound(&holed);
    // row by row, the first four and the last one meet at the end
    let five = spread(5, 1.5);
    let pairs = [&five[0..2], &five[2..4]].map(|p| p[0].union(&p[1]).unwrap());
    let by_hand = pairs[0].union(&pairs[1]).unwrap().union(&five[4]).unwrap();
    assert!(bar.is_same_as(&by_hand));

    assert!(plate.cut_all(&[]).unwrap().is_same_as(&plate));
    let kind = |made: Made| made.unwrap_err().kind;
    assert_eq!(kind(Solid::join_all(&[])), ShapeErrorKind::Nothing);
    assert_eq!(
        kind(cube(1.0, 0.0, 0.0, 0.0).cut_all(&[&plate])),
        ShapeErrorKind::Nothing
    );
}

#[test]
fn a_plane_halves_a_solid() {
    let options = RoundOptions {
        centered: true,
        ..RoundOptions::default()
    };
    let part = block(v3(10.0, 8.0, 6.0), BoxPosition::Center(ORIGIN))
        .unwrap()
        .cut(&cylinder(2.0, 20.0, options).unwrap())
        .unwrap();
    let at = |height| Plane::named(PlaneName::Xy, height).unwrap();
    let halves = part.halved(at(1.0)).unwrap();
    let (front, back) = (halves.front.unwrap(), halves.back.unwrap());
    assert!((front.volume() - part.volume() / 3.0).abs() < 1e-9);
    assert!((back.volume() - part.volume() * 2.0 / 3.0).abs() < 1e-9);
    assert_eq!((front.bounds().low.z, back.bounds().high.z), (1.0, 1.0));
    let miss = part.halved(at(9.0)).unwrap();
    assert!(miss.front.is_none());
    assert_eq!(miss.back.unwrap().triangle_count(), part.triangle_count());
}

#[test]
fn a_cavity_stays_with_the_part_around_it() {
    let shell = cube(6.0, 0.0, 0.0, 0.0)
        .cut(&cube(4.0, 0.0, 0.0, 0.0))
        .unwrap();
    let both = shell.union(&cube(2.0, 0.0, 0.0, 0.0)).unwrap();
    assert_eq!(both.shell_count(), 3);
    let mut volumes: Vec<f64> = both.bodies().unwrap().iter().map(Solid::volume).collect();
    volumes.sort_by(f64::total_cmp);
    assert_eq!(volumes.len(), 2);
    assert_near(volumes[0], 8.0, 1e-9);
    assert_near(volumes[1], 152.0, 1e-9);
}

#[test]
fn a_point_in_a_hollow_is_outside_and_one_close_behind_a_wall_inside() {
    let whole = between(ORIGIN, v3(20.0, 20.0, 20.0));
    let hollow = between(v3(5.0, 5.0, 5.0), v3(15.0, 15.0, 15.0));
    let s = whole.cut(&hollow).unwrap();
    assert!(s.contains(v3(2.0, 3.0, 4.0)) && s.contains(v3(0.001, 3.0, 4.0)));
    // in the hollow, and beside the solid
    assert!(!s.contains(v3(7.0, 8.0, 9.0)) && !s.contains(v3(-1.0, 3.0, 4.0)));
    assert!(!s.contains(v3(-0.001, 3.0, 4.0)));
}
