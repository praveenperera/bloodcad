use std::f64::consts::PI;

use bloodcad_kernel::trig::cos;
use bloodcad_kernel::{
    ExternalGearOptions, GearSpec, Motion, MotionReport, PartMove, external_gear, mesh_gears,
};

use super::super::*;

#[test]
fn gears_keep_their_gap_over_a_whole_tooth_pitch() {
    let want = 0.1 * cos(20.0 * PI / 180.0);
    for (few, many) in [(5usize, 30usize), (12, 19)] {
        let gear = |teeth| {
            let spec = GearSpec {
                flank_thinning: 0.05,
                ..GearSpec::new(teeth, 2.0)
            };
            external_gear(spec, 2.0, ExternalGearOptions::default()).unwrap()
        };
        let (first, second) = (gear(few), gear(many));
        let mesh = mesh_gears(&first.geometry, &second.geometry, 2.0).unwrap();
        let placed = second.solid.moved(mesh.place.map()).unwrap();
        let run = |to: f64, follow| {
            Motion::new(0.0, to)
                .and_then(|m| m.with_part("small", first.solid.clone(), &[SPIN]))
                .and_then(|m| m.with_part("large", placed.clone(), &[follow]))
                .unwrap()
        };
        let near = closest(&run(360.0 / few as f64, mesh.follow), 0.002);
        assert!(near.gap > want - 1e-6 && near.gap < want + 0.01, "{near:?}");
        // a gear with one more tooth would turn slower, and with that ratio the teeth run into each
        // other
        let PartMove::Turn { around, ratio } = mesh.follow else {
            panic!("a gear turns");
        };
        let ratio = ratio * many as f64 / (many as f64 + 1.0);
        let wrong = run(360.0, PartMove::Turn { around, ratio });
        assert!(matches!(wrong.check(FINE), Ok(MotionReport::Collides(_))));
    }
}
