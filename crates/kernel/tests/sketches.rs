//! Sketches from rules, points and solids, and what comes out of them again

mod sketches {
    mod rules;
    mod scanned;
    mod shadows;
    mod sheets;
    mod texts;
}

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}
