//! Joins, offsets and shells of fields

use std::f64::consts::PI;

use bloodcad_kernel::{
    Affine, Bounds, CellLimit, FieldErrorKind, Grid, Implicit, Mesh, ORIGIN, RingOptions,
    RoundOptions, Sampling, ShapeErrorKind, Solid, V3, cylinder, sphere, v3, voxel_cut,
    voxel_intersect, voxel_union,
};

use super::{
    assert_near, assert_sound, assert_too_thin, boxed, cells, centered, cornered, kind_of, miss,
};

/// The greatest distance from the surface of a solid to that of a shape with exact distances
fn stray(s: &Solid, shape: &Implicit) -> f64 {
    s.places()
        .flat_map(|[a, b, c]| [a, (a + b) * 0.5, (a + b + c) * (1.0 / 3.0)])
        .fold(0.0, |most, p| most.max(shape.at(p).abs()))
}

#[test]
fn volumes_come_closer_to_the_exact_ones_as_cells_shrink() {
    let shapes = [
        (Implicit::sphere(10.0), 4000.0 * PI / 3.0),
        (Implicit::cylinder(8.0, 20.0), 1280.0 * PI),
        (Implicit::cone(10.0, 20.0), 2000.0 * PI / 3.0),
        (Implicit::torus(10.0, 3.0), 2.0 * PI * PI * 90.0),
        (
            Implicit::capsule(v3(-8.0, 0.0, 0.0), v3(4.0, 6.0, 3.0), 4.0),
            16.0 * PI * 189f64.sqrt() + 256.0 * PI / 3.0,
        ),
        (Implicit::block(v3(20.0, 14.0, 9.0)), 2520.0),
    ];
    for (shape, volume) in shapes {
        let shape = shape.unwrap();
        let misses = [1.0, 0.5, 0.25].map(|cell| {
            let out = shape.to_solid(cells(cell)).unwrap();
            assert_sound(&out);
            assert!(stray(&out, &shape) <= 0.45 * cell);
            // the solid says how far off it can be, and that is no less than it is
            assert_near(out.most_grid_error(), 3f64.sqrt() * cell, 1e-12);
            miss(&out, volume)
        });
        // rounded edges take a share that shrinks with the square of the cell
        assert!(misses[1] < 0.4 * misses[0] || misses[1] < 1e-3);
        assert!(misses[2] < 0.4 * misses[1] || misses[2] < 1e-3);
        assert!(misses[2] < 3e-3);
    }
}

#[test]
fn joined_cut_and_shared_solids_match_the_exact_kernel() {
    let fine = cells(0.25);
    let a = centered(12.0, 10.0, 8.0);
    let rod = RoundOptions {
        at: v3(1.0, 0.0, -10.0),
        ..RoundOptions::default()
    };
    // the first tool shares four faces with the part, the second only touches an edge
    for b in [
        boxed(v3(4.0, 10.0, 8.0), v3(4.0, 0.0, 0.0)),
        cylinder(3.0, 20.0, rod).unwrap(),
    ] {
        let both = voxel_union(&a, &b, fine).unwrap();
        let less = voxel_cut(&a, &b, fine).unwrap();
        let common = voxel_intersect(&a, &b, fine).unwrap();
        for (made, exact) in [
            (both, a.union(&b)),
            (less, a.cut(&b)),
            (common, a.intersect(&b)),
        ] {
            assert_sound(&made);
            assert!(miss(&made, exact.unwrap().volume()) < 0.01);
        }
    }
}

#[test]
fn solids_that_touch_are_joined_and_nothing_left_is_an_error() {
    let (a, fine) = (centered(12.0, 10.0, 8.0), cells(0.25));
    let corner = cornered(v3(4.0, 4.0, 4.0), v3(6.0, 5.0, 0.0));
    let touching = voxel_union(&a, &corner, fine).unwrap();
    assert_sound(&touching);
    assert!(miss(&touching, 1024.0) < 0.01);
    let away = boxed(v3(2.0, 2.0, 2.0), v3(30.0, 0.0, 0.0));
    assert_eq!(
        kind_of(voxel_intersect(&a, &away, fine)),
        FieldErrorKind::Nothing
    );
    assert_eq!(
        kind_of(voxel_cut(&a, &centered(14.0, 12.0, 10.0), fine)),
        FieldErrorKind::Nothing
    );
}

#[test]
fn offsets_round_outer_edges_and_shells_keep_their_wall() {
    let fine = cells(0.25);
    let a = centered(12.0, 10.0, 8.0);
    // a box grown by r: faces, quarter cylinders along the edges and a ball in the corners
    let r = 2.0;
    let grown =
        960.0 + 2.0 * r * (120.0 + 96.0 + 80.0) + PI * r * r * 30.0 + 4.0 / 3.0 * PI * r * r * r;
    let out = a.voxel_offset(r, fine).unwrap();
    assert_sound(&out);
    assert!(miss(&out, grown) < 3e-3);
    assert!(miss(&a.voxel_offset(-r, fine).unwrap(), 192.0) < 0.02);
    let shell = a.voxel_shell(1.0, fine).unwrap();
    assert!(miss(&shell, 960.0 - 480.0) < 0.01);
    assert!(!shell.contains(ORIGIN));
    assert_eq!(shell.shell_count(), 2);
    assert_eq!(kind_of(a.voxel_offset(-4.5, fine)), FieldErrorKind::Nothing);
    assert_too_thin(a.voxel_shell(0.4, fine), 0.25);
    assert_eq!(kind_of(a.voxel_shell(0.0, fine)), FieldErrorKind::BadSize);
    assert_eq!(
        kind_of(a.voxel_offset(f64::NAN, fine)),
        FieldErrorKind::BadSize
    );
}

#[test]
fn growing_and_shrinking_again_closes_a_slot_and_keeps_the_rest() {
    let slot = boxed(v3(1.0, 20.0, 5.0), v3(0.0, 0.0, 3.0));
    let part = centered(20.0, 12.0, 8.0).cut(&slot).unwrap();
    let room = Sampling::cell(0.25).unwrap().padded(6).unwrap();
    let mut f = part.to_field(room).unwrap();
    f.offset(1.0).unwrap();
    f.offset(-1.0).unwrap();
    let s = f.to_solid().unwrap();
    assert_sound(&s);
    // 1920 with the slot closed. Its open end keeps a small groove where the two rounded edges met
    assert!((1910.0..1921.0).contains(&s.volume()));
    assert!(part.volume() < 1879.0);
    // the field measured its own surface once, which adds the error of a second grid
    assert_near(s.most_grid_error(), 2.0 * 3f64.sqrt() * 0.25, 1e-12);
}

#[test]
fn fields_refuse_other_grids_and_distances_without_room() {
    let ball = Implicit::sphere(5.0).unwrap();
    let mut a = ball.to_field(cells(0.5)).unwrap();
    let b = ball.to_field(cells(0.4)).unwrap();
    for refused in [a.union(&b), a.intersect(&b), a.cut(&b)] {
        assert_eq!(kind_of(refused), FieldErrorKind::DifferentGrids);
    }
    let refused = a.offset(3.0).unwrap_err();
    assert_eq!(refused.kind, FieldErrorKind::LeavesGrid);
    assert!(refused.place.is_some());
    // the refused offset changed nothing
    assert!(miss(&a.to_solid().unwrap(), 500.0 / 3.0 * PI) < 0.01);
    a.offset(0.5).unwrap();
    let grown = 5.5 * 5.5 * 5.5 * 4.0 / 3.0 * PI;
    assert!(miss(&a.to_solid().unwrap(), grown) < 0.01);
}

#[test]
fn grids_are_refused_before_they_take_memory() {
    let part = Bounds {
        low: ORIGIN,
        high: v3(100.0, 100.0, 100.0),
    };
    let samples = |sampling| Grid::over(part, sampling).map(Grid::samples);
    assert_eq!(samples(cells(0.5)), Ok(204 * 204 * 204));
    assert_eq!(samples(Sampling::STANDARD), Ok(52 * 52 * 52));
    let limit = |sampling| match kind_of(samples(sampling)) {
        FieldErrorKind::TooManySamples(CellLimit { cell, fits }) => (cell, fits),
        other => panic!("{other}"),
    };
    let (cell, fits) = limit(cells(0.1));
    assert_eq!(cell, 0.1);
    assert_near(fits.unwrap(), 0.197, 0.001);
    assert_eq!(limit(Sampling::across(2000).unwrap()), (0.05, fits));
    let padded = Sampling::STANDARD.padded(1_000_000).unwrap();
    assert_eq!(limit(padded).1, None);
    for refused in [
        Sampling::cell(0.0),
        Sampling::cell(f64::NAN),
        Sampling::cell(0.0099),
        Sampling::across(0),
        Sampling::across(usize::MAX),
        Sampling::STANDARD.padded(0),
        Sampling::STANDARD.padded(usize::MAX),
    ] {
        assert_eq!(kind_of(refused), FieldErrorKind::BadSampling);
    }
}

#[test]
fn sizes_from_1_to_400_mm_come_out_the_same() {
    for size in [1.0, 20.0, 400.0] {
        let at = Affine::shift(v3(size, -size, size / 3.0));
        let ball = Implicit::sphere(size / 2.0).unwrap().moved(at).unwrap();
        let s = ball.to_solid(Sampling::across(64).unwrap()).unwrap();
        assert_sound(&s);
        assert!(miss(&s, size * size * size * PI / 6.0) < 2e-3);
        assert_near(s.bounds().size().x, size, 2e-3 * size);
    }
}

/// The triangles of several solids as one mesh, moved by these ways
fn heap(parts: &[(&Solid, V3)]) -> Mesh {
    let places: Vec<[V3; 3]> = parts
        .iter()
        .flat_map(|&(s, by)| s.places().map(move |t| t.map(|p| p + by)))
        .collect();
    Mesh::from_places(&places).unwrap()
}

#[test]
fn solids_whose_shells_overlap_are_sampled_as_one() {
    let a = centered(10.0, 10.0, 10.0);
    for (shift, volume) in [(5.0, 1500.0), (9.8, 1980.0)] {
        let both = heap(&[(&a, ORIGIN), (&a, v3(shift, 0.0, 0.0))]);
        // some faces of each shell lie inside of the other
        assert_eq!(
            both.clone().to_solid().unwrap_err().kind,
            ShapeErrorKind::Tangled
        );
        let s = both.to_field(cells(0.62)).unwrap().to_solid().unwrap();
        assert_sound(&s);
        assert_eq!(s.shell_count(), 1);
        assert!(miss(&s, volume) < 0.02);
    }
}

#[test]
fn fields_on_one_grid_combine_like_solids() {
    let a = centered(12.0, 10.0, 8.0);
    let b = boxed(v3(12.0, 4.0, 4.0), v3(6.0, 0.0, 0.0));
    let grid = Grid::over(a.bounds().join(b.bounds()), cells(0.25)).unwrap();
    // the second box lacks a triangle
    let b = open(&b);
    assert_eq!(b.clone().to_solid().unwrap_err().kind, ShapeErrorKind::Open);
    let (a, b) = (
        a.to_mesh().sampled_on(grid).unwrap(),
        b.sampled_on(grid).unwrap(),
    );
    let (mut both, mut common, mut less) = (a.clone(), a.clone(), a);
    both.union(&b).unwrap();
    common.intersect(&b).unwrap();
    less.cut(&b).unwrap();
    // the second box is 192 mm³ with half of it in the first. The skin over its hole bends in a
    // little
    let volumes = [
        (both, 1056.0, 25.0),
        (common, 96.0, 15.0),
        (less, 864.0, 15.0),
    ]
    .map(|(f, volume, slack)| {
        let s = f.to_solid().unwrap();
        assert_sound(&s);
        assert_near(s.volume(), volume, slack);
        s.volume()
    });
    assert_near(volumes[2], 960.0 - volumes[1], 9.6);
}

/// The mesh of a solid without its first triangle
fn open(s: &Solid) -> Mesh {
    Mesh::from_places(&s.places().skip(1).collect::<Vec<_>>()).unwrap()
}

#[test]
fn a_mesh_with_a_hole_is_offset() {
    let open = open(&centered(12.0, 12.0, 12.0));
    let sampling = cells(0.25).padded(10).unwrap();
    let plain = open
        .voxel_repair(sampling, Default::default())
        .unwrap()
        .volume();
    let mut f = open.to_field(sampling).unwrap();
    f.offset(1.0).unwrap();
    let grown = f.to_solid().unwrap();
    assert_sound(&grown);
    // six faces of 144 mm² move out by 1 mm, and the edges and corners fill up round
    let more = 864.0 + 36.0 * PI + 4.0 / 3.0 * PI;
    assert_near(grown.volume() - plain, more, 60.0);
}

#[test]
fn a_mesh_with_a_hole_is_hollowed() {
    let open = open(&centered(12.0, 12.0, 12.0));
    let mut g = open.to_field(cells(0.25).padded(10).unwrap()).unwrap();
    g.shell(1.0).unwrap();
    let wall = g.to_solid().unwrap();
    assert_sound(&wall);
    assert_near(wall.volume(), 728.0, 40.0);
    assert_eq!(wall.shell_count(), 2);
}

#[test]
fn a_crumb_that_was_left_out_stays_out_when_distances_are_measured_again() {
    let ball = |x, y| {
        let at = Affine::shift(v3(x, y, 4.0));
        Implicit::sphere(2.0).unwrap().moved(at).unwrap()
    };
    // two balls share a lens that is thinner than a cell
    let lens = ball(7.2, 2.2).intersect(&ball(7.2, 5.8));
    let room = Bounds {
        low: v3(1.5, 0.5, 1.5),
        high: v3(11.5, 8.5, 7.5),
    };
    let grid = Grid::over(room, cells(1.0)).unwrap();
    let mut f = ball(4.0, 4.0).union(&lens).sampled_on(grid).unwrap();
    assert_eq!(f.to_solid().unwrap().shell_count(), 1);
    f.measure().unwrap();
    assert_eq!(f.to_solid().unwrap().shell_count(), 1);
    f.offset(0.5).unwrap();
    assert_eq!(f.to_solid().unwrap().shell_count(), 1);
}

#[test]
fn a_ball_that_an_offset_leaves_smaller_than_two_cells_stays() {
    let small = RingOptions {
        at: v3(10.2, 0.2, 0.2),
        ..RingOptions::default()
    };
    let pair = sphere(5.0, RingOptions::default())
        .unwrap()
        .union(&sphere(2.25, small).unwrap())
        .unwrap();
    let mut field = pair.to_field(cells(1.0)).unwrap();
    field.offset(-1.5).unwrap();
    assert_eq!(field.to_solid().unwrap().shell_count(), 2);
}

#[test]
fn any_number_of_threads_gives_the_same_triangles() {
    let part = centered(12.0, 10.0, 8.0)
        .cut(&boxed(v3(3.0, 20.0, 5.0), v3(0.4, 0.0, 3.0)))
        .unwrap();
    let made = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let hollow = part.voxel_shell(1.0, cells(0.3)).unwrap();
            let refused = part.voxel_offset(0.5, cells(4.5)).unwrap_err();
            (hollow, refused)
        })
    };
    let (first, refused) = made(1);
    for threads in [2, 7, 32] {
        let (next, again) = made(threads);
        assert_eq!(next.points(), first.points());
        assert_eq!(next.corners(), first.corners());
        assert_eq!(again, refused);
    }
}

#[test]
fn the_faces_of_a_solid_from_a_grid_can_be_found_and_keep_its_error() {
    let grown = centered(10.0, 10.0, 10.0)
        .voxel_offset(1.0, cells(0.25))
        .unwrap();
    let error = grown.most_grid_error();
    assert!(error > 0.0);
    // six sides, twelve edges and eight corners. The rounds are four cells wide, and with two they
    // would fall apart into facets
    assert_eq!(grown.topology().unwrap().faces().len(), 26);
    let known = grown.with_surfaces_found(None).unwrap();
    assert_eq!(known.face_count(), 26);
    assert!(
        known
            .face_numbers()
            .iter()
            .all(|&f| known.grid_error(f) == error)
    );
}
