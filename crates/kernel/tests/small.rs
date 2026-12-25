//! A few small operations that end soon under Miri, which looks for undefined behavior in our code
//! and in the crates that we use
//!
//! ```text
//! cargo +nightly miri test -p feruscad-kernel --features libm/force-soft-floats --test small
//! ```
//!
//! That takes about a minute. The feature takes the square roots of `libm` in Rust in place of one
//! instruction, which Miri cannot run and which gives the same bits
//!
//! The kernel has no `unsafe` code of its own, so this is about `libm` and the standard library, and
//! about overflow in the parts of the kernel that these run through

use feruscad_kernel::{
    Affine, BoxPosition, FileMesh, Look, ORIGIN, Operation, RoundOptions, Tolerance, block,
    cylinder, v3,
};

#[test]
fn a_block_loses_a_corner_to_a_turned_one() {
    let whole = block(v3(4.0, 4.0, 4.0), BoxPosition::Center(ORIGIN)).unwrap();
    let corner = block(v3(2.0, 2.0, 2.0), BoxPosition::Center(v3(2.0, 2.0, 2.0)))
        .and_then(|s| s.moved(Affine::turn_z(90.0)))
        .unwrap();
    // the turned block reaches from -3 to -1 along x, with a face in none of the others
    let cut = whole.cut(&corner).unwrap();
    assert!((cut.volume() - 63.0).abs() < 1e-9, "{}", cut.volume());
    let all = whole
        .combine(&corner, Operation::Union, Look::All)
        .unwrap()
        .volume();
    assert!((all - 71.0).abs() < 1e-9, "{all}");
    assert_eq!(FileMesh::new([&cut]).unwrap().to_stl().len() % 50, 34);
}

#[test]
fn a_rough_rod_goes_through_a_plate() {
    let plate = block(v3(4.0, 4.0, 1.0), BoxPosition::Center(ORIGIN)).unwrap();
    let options = RoundOptions {
        centered: true,
        tolerance: Tolerance::new(0.2, 60.0).unwrap(),
        ..RoundOptions::default()
    };
    let rod = cylinder(1.0, 3.0, options).unwrap();
    let hole = plate.cut(&rod).unwrap();
    let shared = plate.intersect(&rod).unwrap();
    assert!((hole.volume() + shared.volume() - 16.0).abs() < 1e-9);
    assert_eq!(hole.self_crossing().unwrap(), None);
}
