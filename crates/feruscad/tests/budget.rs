//! Limits of one run beside other runs on the same threads

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread;

use feruscad::{Budget, Design, Exceptions, Part, Point3, Printer, Solid, mm};

/// Whether a thread takes on another run while it waits is up to chance. So this passes now and then
/// without the rule too, and the test beside `in_parallel` of the kernel is the one that shows it
/// each time
#[test]
fn a_verify_with_limits_never_refuses_a_run_beside_it() {
    let ball = Solid::sphere(mm(10.0), Point3::ORIGIN).unwrap();
    let part = Part::new("ball", &ball).unwrap();
    let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
    let small = Budget::new().triangles(10_000);
    // it has more triangles than the small budget allows
    let large = || Solid::sphere(mm(60.0), Point3::ORIGIN);
    assert!(small.run(large).is_err());

    let pool = rayon::ThreadPoolBuilder::new().num_threads(3).build();
    let pool = pool.unwrap();
    let is_over = AtomicBool::new(false);
    let begun = thread::scope(|scope| {
        let others = scope.spawn(|| {
            let mut begun = 0;
            while !is_over.load(Relaxed) {
                let made = pool.install(|| Budget::new().run(large));
                begun += 1;
                if let Err(e) = made {
                    return Err((begun, e));
                }
            }
            Ok(begun)
        });
        for _ in 0..100 {
            let verify = || Ok(design.clone().verify(&Exceptions::none()).is_ok());
            assert!(pool.install(|| small.run(verify)).is_ok());
        }
        is_over.store(true, Relaxed);
        others.join().unwrap()
    });
    assert!(begun.unwrap() > 0);
}
