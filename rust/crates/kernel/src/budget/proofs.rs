//! Proofs that Kani checks about limits. The clock is left out, so no budget here has a time

use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

use super::{Limit, Watch};

fn any_watch(outer: Option<Arc<Watch>>) -> Watch {
    Watch {
        ends: None,
        triangles: kani::any(),
        stop: kani::any::<bool>().then(|| Arc::new(AtomicBool::new(kani::any()))),
        reached: OnceLock::new(),
        outer,
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn too_many_triangles_are_told_and_never_forgotten() {
    let outer = Arc::new(any_watch(None));
    let watch = any_watch(Some(outer.clone()));
    let is_over = |w: &Watch, count: usize| w.triangles.is_some_and(|most| count > most);
    let is_stopped = |w: &Watch| {
        let stop = w.stop.as_ref();
        stop.is_some_and(|s| s.load(std::sync::atomic::Ordering::Relaxed))
    };
    let count: usize = kani::any();
    let found = watch.look_at(count);
    assert_eq!(
        found.is_some(),
        is_over(&watch, count) || is_over(&outer, count)
    );
    // the end of the run looks again, without a number of triangles
    let later = watch.look();
    let is_out = found.is_some() || is_stopped(&watch) || is_stopped(&outer);
    assert_eq!(later.is_some(), is_out);
    if is_over(&watch, count) {
        assert_eq!(later, Some(Limit::Triangles));
    }
    kani::cover!(is_over(&outer, count) && !is_over(&watch, count));
    kani::cover!(later == Some(Limit::Stopped));
}
