use super::contour::Samples;
use super::grid::{Grid, Sampling};
use super::lost::rows_across;
use super::{Exact, Field};
use crate::Implicit;
use crate::affine::Affine;
use crate::bounds::Bounds;
use crate::budget::{Budget, Limit};
use crate::field::error::FieldErrorKind;
use crate::primitive::{RingOptions, sphere};
use crate::test_support::cube;
use crate::vector::{ORIGIN, v3};

#[test]
fn random_fields_always_give_a_closed_solid_without_crossings() {
    let grid = Grid {
        first: ORIGIN,
        cell: 1.0,
        count: [9, 8, 7],
    };
    // a value for each place that has nothing to do with its neighbors is the worst case
    for seed in 1..60u64 {
        let mut state = seed * 7919;
        let values = (0..grid.samples())
            .map(|i| {
                state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
                let v = (state / 65_536 % 2000) as f64 / 1000.0 - 1.0;
                let at = [i % 9, i / 9 % 8, i / 72];
                let v = if grid.is_within(at) {
                    v
                } else {
                    v.abs() + 0.001
                };
                v as f32
            })
            .collect();
        let s = Field::new(grid, values, Exact::NEITHER).to_solid().unwrap();
        assert_eq!(s.self_crossing().unwrap(), None);
        assert!(s.volume() > 0.0);
        for (h, &g) in s.pair().numbered() {
            assert_eq!(s.corners()[h.after()], s.corners()[g]);
        }
    }
}

#[test]
fn a_small_grid_looks_at_no_more_of_a_huge_face_than_it_covers() {
    let z = 500_000.0;
    let near = Bounds {
        low: v3(-0.05, -0.05, z - 0.05),
        high: v3(0.05, 0.05, z + 0.05),
    };
    let up = v3(0.0, 1.0, 0.0);
    let rows = rows_across(near, v3(-z, -z, z), up, 1e6, 1e8);
    assert!((10..=12).contains(&rows.len()));
    assert!(rows_across(near, v3(0.0, 1.0, z), up, 1e6, 1e8).is_empty());
    let huge = cube(1e6, 0.0, 0.0, 0.0);
    let grid = Grid::over(near, Sampling::cell(0.01).unwrap()).unwrap();
    // the rim holds material, as the solid goes on beyond the grid
    let open = huge.sampled_on(grid).unwrap().to_solid().unwrap_err();
    assert_eq!(open.kind, FieldErrorKind::LeavesGrid);
}

#[test]
fn a_refused_offset_leaves_every_distance_as_it_was() {
    let ball = Implicit::sphere(5.0).unwrap();
    let next = ball.moved(Affine::shift(v3(2.0, 0.0, 0.0))).unwrap();
    let mut f = ball
        .intersect(&next)
        .to_field(Sampling::cell(0.5).unwrap())
        .unwrap();
    let before = f.values.clone();
    assert_eq!(f.offset(3.0).unwrap_err().kind, FieldErrorKind::LeavesGrid);
    assert_eq!(f.values, before);
}

#[test]
fn distances_stop_at_a_limit_and_are_the_same_below_it() {
    let s = sphere(5.0, RingOptions::default()).unwrap();
    let grid = Grid::over(s.bounds().grown(4.0), Sampling::cell(0.7).unwrap()).unwrap();
    let f = s.facets();
    let rows = f.hits_along(grid, 0).unwrap();
    let all = s.signed_on(&f, grid, &rows, f64::INFINITY).unwrap();
    let short = s.signed_on(&f, grid, &rows, 2.0).unwrap();
    let mut cut_off = 0;
    for (&whole, &short) in all.iter().zip(&short) {
        if whole.abs() < 2.0 {
            assert_eq!(short, whole);
        } else {
            assert_eq!(short, 2f32.copysign(whole));
            cut_off += 1;
        }
    }
    assert!(cut_off > 1000 && cut_off < all.len() / 10 * 9);
}

#[test]
fn the_grouped_winding_number_agrees_with_the_exact_one() {
    let s = sphere(10.0, RingOptions::default())
        .unwrap()
        .cut(&cube(8.0, 0.0, 0.0, 9.0))
        .unwrap();
    let f = s.facets();
    let grid = Grid::over(s.bounds(), Sampling::across(12).unwrap()).unwrap();
    let mut stack = Vec::new();
    for r in 0..grid.count[1] * grid.count[2] {
        for p in grid.row(r) {
            let exact = s.winding_at(p);
            assert!((f.winding(p, &mut stack) - exact).abs() < 0.02);
        }
    }
}

#[test]
fn a_budget_stops_the_threads_of_a_field() {
    let s = sphere(10.0, RingOptions::default()).unwrap();
    let few = Budget {
        triangles: Some(5000),
        ..Budget::default()
    };
    let sampling = Sampling::cell(0.2).unwrap();
    let made = few.run(|| {
        let refused = s.voxel_offset(1.0, sampling).unwrap_err();
        assert!(matches!(refused.kind, FieldErrorKind::Shape(_)));
    });
    assert_eq!(made, Err(Limit::Triangles));
}

#[test]
fn material_at_the_rim_is_found_on_every_side() {
    let grid = Grid {
        first: ORIGIN,
        cell: 1.0,
        count: [4, 5, 6],
    };
    for (at, is_rim) in [
        ([0, 2, 2], true),
        ([3, 2, 2], true),
        ([1, 0, 2], true),
        ([1, 4, 2], true),
        ([1, 2, 0], true),
        ([1, 2, 5], true),
        ([2, 3, 4], false),
    ] {
        let mut values = vec![1.0; grid.samples()];
        values[grid.index(at)] = -1.0;
        let samples = Samples {
            grid,
            values: &values,
        };
        assert_eq!(samples.at_rim(0.0), is_rim.then(|| grid.place(at)));
    }
}
