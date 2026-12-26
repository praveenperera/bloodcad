use std::collections::HashMap;

use super::*;
use crate::mesh::Mesh;
use crate::simplify::thinning::{Caution, Thinning};
use crate::simplify::{FewerOptions, SimplifyErrorKind};
use crate::test_support::{Beside, both_of, cube, stood};
use crate::vector::v3;

/// A flat block whose top and bottom are a grid of this many squares each way
fn flat_grid(n: usize, size: f64) -> Solid {
    let mut places: Vec<[V3; 3]> = Vec::new();
    let place = |i: usize| size * i as f64 / n as f64;
    let up = v3(0.0, 0.0, 5.0);
    for i in 0..n {
        let (x, near) = (place(i), place(i + 1));
        for j in 0..n {
            let (y, far) = (place(j), place(j + 1));
            let [a, b, c, d] = [
                v3(x, y, 0.0),
                v3(near, y, 0.0),
                v3(near, far, 0.0),
                v3(x, far, 0.0),
            ];
            places.extend([[a, b, c], [a, c, d]].map(|t| t.map(|p| p + up)));
            places.extend([[a, c, b], [a, d, c]]);
        }
        let sides = [
            (v3(x, 0.0, 0.0), v3(near, 0.0, 0.0)),
            (v3(near, size, 0.0), v3(x, size, 0.0)),
            (v3(0.0, near, 0.0), v3(0.0, x, 0.0)),
            (v3(size, x, 0.0), v3(size, near, 0.0)),
        ];
        places.extend(
            sides
                .iter()
                .flat_map(|&(p, q)| [[p, q, q + up], [p, q + up, p + up]]),
        );
    }
    Mesh::from_places(&places).unwrap().to_solid().unwrap()
}

#[test]
fn a_regular_grid_goes_away_and_leaves_no_pile_of_pieces() {
    let grid = flat_grid(64, 100.0);
    assert_eq!(grid.triangle_count(), 16896);
    let ground = Ground::new(&grid, 0.05, 30.0).unwrap();
    let caution = Caution {
        pinned: ground.corners_of_creases(),
        careful: Table::filled(grid.triangle_count(), false),
    };
    let mut t = Thinning::new(&ground, &caution);
    t.run().unwrap();
    let most = t.pieces().iter().flat_map(|list| {
        let mut own: HashMap<Triangle, usize> = HashMap::new();
        for piece in list {
            *own.entry(piece.from).or_default() += 1;
        }
        own.into_values()
    });
    // one new triangle needs one piece at most of each old one
    assert_eq!(most.max(), Some(1));
    assert_eq!(t.solid().unwrap().triangle_count(), 12);
}

#[test]
fn one_triangle_over_tens_of_thousands_is_close_to_all_of_them() {
    let grid = flat_grid(170, 100.0);
    let found = Ground::new(&grid, 0.05, 30.0)
        .unwrap()
        .judge(&stood(100.0, 100.0, 5.0, ORIGIN))
        .unwrap();
    assert_eq!(found.fault(), None);
    assert!(found.farthest < 1e-9);
    // a tenth of a millimeter too high, on one side only
    let high = Ground::new(&grid, 0.05, 30.0)
        .unwrap()
        .judge(&stood(100.0, 100.0, 5.1, ORIGIN))
        .unwrap();
    assert!(high.crossings.is_empty() && !high.far_off.is_empty());
    assert!(high.far_off.iter().all(|p| p.z >= 0.0));
}

#[test]
fn a_solid_that_passes_through_itself_is_refused_with_the_place() {
    // two blocks through each other, put together without a union
    let crossed = both_of(
        &cube(2.0, 0.0, 0.0, 0.0),
        &cube(2.0, 1.1, 0.9, 1.3),
        Beside::AsItIs,
    );
    let e = crossed
        .with_fewer_triangles(0.1, &FewerOptions::default())
        .unwrap_err();
    assert_eq!(e.kind, SimplifyErrorKind::Tangled);
    let at = e.place.unwrap();
    assert!(
        (at.x - 0.55).abs() <= 0.46 && (at.y - 0.45).abs() <= 0.56 && (at.z - 0.65).abs() <= 0.36
    );
}
