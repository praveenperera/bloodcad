use crate::error::ShapeErrorKind::Tangled;
use crate::solid::Solid;
use crate::test_support::{Beside, both_of, cube, flat_box};
use crate::vector::v3;

fn passes(s: Solid) -> bool {
    match s.proven_made() {
        Ok(_) => true,
        Err(e) => {
            assert_eq!(e.kind, Tangled);
            false
        }
    }
}

#[test]
fn a_second_layer_of_material_is_not_sound() {
    let block = cube(4.0, 0.0, 0.0, 0.0);
    assert!(passes(block.clone()));
    let shared = both_of(&block, &cube(2.0, 1.5, 0.2, 0.3), Beside::AsItIs);
    assert!(!passes(shared));
    let hollow = both_of(&block, &cube(2.0, 0.1, 0.2, 0.3), Beside::InsideOut);
    assert!(passes(hollow));
    let apart = both_of(&block, &cube(2.0, 9.0, 0.2, 0.3), Beside::AsItIs);
    assert!(passes(apart));
}

#[test]
fn a_wall_that_a_file_folds_is_not_sound() {
    // around its middle, a file has room for a wall of 1e-7 mm
    assert!(passes(flat_box(20.0, 1e-3)));
    let thin = both_of(
        &flat_box(20.0, 1.0),
        &flat_box(20.0, 1e-7)
            .moved(crate::affine::Affine::shift(v3(0.0, 0.0, 200.0)))
            .unwrap(),
        Beside::AsItIs,
    );
    assert!(!passes(thin));
}
