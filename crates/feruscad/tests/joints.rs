//! Joints through the calls of a model: the examples of the reference with their sizes, and what the
//! faults say

mod joints {
    mod blocks;
    mod faults;
    mod pairs;
}

use feruscad::{JointPair, Length, Point3, Solid, mm};
use feruscad_check::{Limits, read_bytes};
use feruscad_kernel::FileMesh;

fn at(x: f64, y: f64, z: f64) -> Point3 {
    Point3::new(mm(x), mm(y), mm(z))
}

/// A box of a size, by its low corner
fn boxed(size: [f64; 3], corner: [f64; 3]) -> Solid {
    let [x, y, z] = [0, 1, 2].map(|k| corner[k] + size[k] / 2.0);
    let [a, b, c] = size.map(mm);
    Solid::block(a, b, c, at(x, y, z)).unwrap()
}

#[track_caller]
fn assert_near(found: Length, wanted: f64, slack: f64) {
    assert!(
        (found - mm(wanted)).abs() <= mm(slack),
        "{found:?} and not {wanted}"
    );
}

/// The file of a part is one closed body on the bed, without crossings
#[track_caller]
fn assert_clean(s: &Solid) {
    let file = FileMesh::new([s.kernel()]).unwrap().to_stl();
    let read = read_bytes(&file, "part.stl", &Limits::USUAL).unwrap();
    let [part] = &read[..] else {
        panic!("{} parts", read.len())
    };
    let report = part.mesh.report();
    assert!(report.is_clean(), "{:?}", report.faults());
    assert_eq!(s.kernel().shell_count(), 1);
    assert_near(s.bounds().low().z, 0.0, 1e-4);
}

/// Both halves and the third part are clean, and the half that moves has this size
#[track_caller]
fn assert_made(j: &JointPair, size: [f64; 3]) {
    let extra = j.extra().map(|e| e.solid);
    for s in [j.first(), j.second()].iter().chain(&extra) {
        assert_clean(s);
    }
    let found = j.second().bounds().size();
    // facets take a little off a round part
    for (found, wanted) in [found.x, found.y, found.z].into_iter().zip(size) {
        assert_near(found, wanted, 0.05);
    }
}
