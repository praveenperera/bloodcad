//! Walls that take the exact way or a grid, as far as a caller sees which one it was

use bloodcad_kernel::{
    FieldErrorKind, OffsetError, Sampling, ShapeErrorKind, Solid, WallError, WallWay, Walled,
};

use super::support::{STANDARD, UP, assert_near, centered, sides_facing, stood};

#[test]
fn the_exact_way_goes_first() {
    let b = stood(20.0, 10.0, 8.0);
    let top = sides_facing(&b, UP);
    let cup = b.any_shell(&top, 1.0, STANDARD, None).unwrap();
    assert_eq!(cup.way, WallWay::Exact);
    assert_near(cup.solid.volume(), 1600.0 - 18.0 * 8.0 * 7.0, 1e-6);
    for made in [
        b.any_hollow(1.0, STANDARD, None),
        b.any_offset(1.0, STANDARD, None),
        b.any_shell_around(&top, 1.0, STANDARD, None),
    ] {
        assert_eq!(made.unwrap().way, WallWay::Exact);
    }
    let same = b.any_offset(0.0, STANDARD, None).unwrap();
    assert_eq!(same.solid.volume().to_bits(), b.volume().to_bits());
}

#[test]
fn walls_that_no_way_can_build_are_refused() {
    let b = stood(20.0, 10.0, 8.0);
    let top = sides_facing(&b, UP);
    let field = |made: Result<Walled, WallError>| match made.unwrap_err() {
        WallError::Field(e) => e.kind,
        WallError::Offset(e) => panic!("{e}"),
    };
    let offset = |made: Result<Walled, WallError>| match made.unwrap_err() {
        WallError::Offset(e) => e,
        WallError::Field(e) => panic!("{e}"),
    };
    let nothing = FieldErrorKind::Nothing;
    assert_eq!(field(b.any_hollow(4.5, STANDARD, None)), nothing);
    assert_eq!(field(b.any_offset(-5.0, STANDARD, None)), nothing);
    for size in [0.0, f64::NAN] {
        let made = b.any_shell(&top, size, STANDARD, None);
        assert_eq!(offset(made), OffsetError::BadSize);
        assert_eq!(
            offset(b.any_hollow(size, STANDARD, None)),
            OffsetError::BadSize
        );
    }
    // the faces belong to another solid
    let other = stood(3.0, 3.0, 3.0).any_shell(&top, 1.0, STANDARD, None);
    assert!(matches!(offset(other), OffsetError::Shape(e) if e.kind == ShapeErrorKind::WrongSolid));
    // two cells have to fit into the wall
    for cell in [-1.0, 0.61, f64::NAN] {
        let made = b.any_hollow(1.2, STANDARD, Some(cell));
        assert_eq!(field(made), FieldErrorKind::BadSampling);
    }
}

#[test]
fn walls_know_how_far_a_grid_put_them_off() {
    let cube = centered(20.0, 20.0, 20.0);
    let on_grid = cube
        .voxel_offset(1.0, Sampling::cell(0.5).unwrap())
        .unwrap();
    let off = on_grid.most_grid_error();
    assert!(off > 0.0);
    // an exact wall over faces from a grid is as far off as they are
    let hollow = on_grid.hollow(2.0, STANDARD).unwrap();
    let inside = |s: &Solid| {
        let inner = s.triangles().filter(|&t| {
            s.triangle(t)
                .iter()
                .all(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()) < 9.5)
        });
        let errors: Vec<f64> = inner.map(|t| s.grid_error(s.face_numbers()[t])).collect();
        assert!(!errors.is_empty());
        errors.iter().fold(f64::MAX, |least: f64, &e| least.min(e))
    };
    assert_eq!(inside(&hollow), off);
    assert_eq!(cube.hollow(2.0, STANDARD).unwrap().most_grid_error(), 0.0);
}
