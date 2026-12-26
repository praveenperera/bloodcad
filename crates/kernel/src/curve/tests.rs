use std::f64::consts::FRAC_PI_2;

use crate::affine::Affine2;
use crate::path::{ChainPen, Loop};
use crate::region::segment_gap;
use crate::tolerance::Tolerance;
use crate::trig::cos;
use crate::vector::v2;

#[test]
fn facets_stay_within_the_tolerance_of_the_circle() {
    let t = Tolerance::new(0.02, 30.0).unwrap();
    let quarter = Loop::circle(10.0).unwrap().curves()[0];
    let n = quarter.facets(t);
    let gap = 10.0 * (1.0 - cos(FRAC_PI_2 / n as f64 / 2.0));
    assert!(gap <= 0.02 && n < 20, "{n} facets leave {gap}");
}

#[test]
fn a_sheared_circle_keeps_the_chord_on_its_long_radius() {
    // the farther radius is 1618 mm, though neither of the two vectors is longer than 1415 mm
    let shear = Affine2 {
        x: v2(1.0, 0.0),
        y: v2(1.0, 1.0),
        origin: v2(0.0, 0.0),
    };
    let t = Tolerance::new(0.01, 90.0).unwrap();
    let mut most = 0f64;
    for c in Loop::circle(1000.0).unwrap().moved(shear).unwrap().curves() {
        let all = c.facets(t);
        let at = |k: f64| c.at(k / all as f64);
        for i in 0..all {
            let k = i as f64;
            most = most.max(segment_gap(at(k + 0.5), at(k), at(k + 1.0)));
        }
    }
    assert!(most <= 0.01 && most > 0.0098, "{most}");
}

#[test]
fn a_cusp_and_a_loop_need_few_facets() {
    // the control points cross over, which gives a loop for the first two, a cusp in the middle of
    // the third and a plain hump
    for ends in [30.0, 12.0, 10.0, 4.0] {
        let mut pen = ChainPen::new(Affine2::shift(0.0, 0.0), v2(0.0, 0.0)).unwrap();
        pen.cubic_to(v2(10.0 + ends, 20.0), v2(10.0 - ends, 20.0), v2(20.0, 0.0))
            .unwrap();
        let chain = pen.finish(false).unwrap().unwrap();
        let [c] = *chain.curves() else {
            panic!("one curve went in");
        };
        let all = c.facets(Tolerance::STANDARD);
        assert!(all < 400, "{all} facets for {ends}");
        let at = |k: f64| c.at(k / all as f64);
        for i in 0..all {
            let k = i as f64;
            let gap = segment_gap(at(k + 0.5), at(k), at(k + 1.0));
            assert!(gap <= Tolerance::STANDARD.chord, "{gap} for {ends}");
        }
    }
}
