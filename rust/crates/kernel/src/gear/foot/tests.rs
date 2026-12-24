use super::*;
use crate::gear::{GearKind, GearSpec, ring_fit::RingFit};

fn gear(spec: GearSpec) -> GearGeometry {
    GearGeometry::new(spec, GearKind::External).unwrap()
}

fn cutter(g: &GearGeometry) -> Cutter {
    match g.foot {
        Foot::Cut(c) => c,
        other => panic!("{other:?}"),
    }
}

/// A rack tooth with a round tip, built from its flank, tip line and rounding here, without the code
/// under test
struct RackTooth {
    /// On the line that rolls
    half_width: f64,
    depth: f64,
    round: f64,
    square: f64,
}

impl RackTooth {
    /// How far a point is inside, or minus the distance to it. `u` counts from the middle of the
    /// tooth and `v` from the line that rolls
    fn depth_of(&self, u: f64, v: f64) -> f64 {
        let (s, c) = sin_cos(self.square);
        let (x, round) = (u.abs(), self.round);
        // the rounding lies between its two radii that are square to flank and tip line
        let center = v2(
            self.half_width + (round - self.depth) * s / c - round / c,
            round - self.depth,
        );
        let from = v2(x, v) - center;
        if from.x > 0.0 && -from.y > from.x * s / c {
            return round - from.len();
        }
        ((self.half_width + v * s / c - x) * c).min(v + self.depth)
    }

    /// How deep it goes over a point of a gear at the deepest, while it rolls by
    fn rolled_over(&self, p: Seen, g: &GearGeometry) -> f64 {
        // the space between the teeth around the point is half a tooth pitch from the x axis
        let from_space = PI / g.spec.count() - p.angle;
        let (mut best, mut low, mut high) = (f64::NEG_INFINITY, -3.0, 3.0);
        for _ in 0..4 {
            let step = (high - low) / 300.0;
            let mut found = low;
            for k in 0..=300 {
                let turn = low + f64::from(k) * step;
                let (s, c) = sin_cos(from_space + turn);
                let deep = self.depth_of(p.radius * s - g.pitch * turn, p.radius * c - g.pitch);
                if deep > best {
                    (best, found) = (deep, turn);
                }
            }
            (low, high) = (found - step, found + step);
        }
        best
    }
}

#[test]
fn a_root_is_what_a_rack_with_a_round_tip_leaves() {
    for (teeth, shift, pressure_angle) in [
        (5, 0.0, 20.0),
        (6, 0.3, 20.0),
        (9, 0.0, 20.0),
        (12, -0.2, 25.0),
        (17, 0.0, 20.0),
        (24, 0.5, 20.0),
        (60, -0.4, 14.5),
    ] {
        let g = gear(GearSpec {
            shift,
            pressure_angle,
            ..GearSpec::new(teeth, 2.0)
        });
        let c = cutter(&g);
        // the usual rounding for a clearance of 0.25 at 20 degrees is 0.38 modules
        if pressure_angle == 20.0 {
            assert!((c.round - 0.7598).abs() < 1e-3, "{}", c.round);
        }
        let rack = RackTooth {
            half_width: g.pitch * (PI / g.spec.count() - g.half_tooth),
            depth: g.pitch - g.root,
            round: c.round,
            square: g.angle,
        };
        for k in 0..=20 {
            let p = c.seen(c.mark(c.last * f64::from(k) / 20.0).at);
            // the rack touches every point of the root, and never reaches beyond it
            let deep = rack.rolled_over(p, &g);
            assert!(deep.abs() < 1e-5, "{teeth} teeth, {k}: {deep}");
            assert!(p.radius > g.root - 1e-9 && p.radius < g.flank_radius() + 1e-9);
        }
        // the facets leave a little more room, but not more than the tolerance
        for p in c.corners(Tolerance::new(0.005, 8.0).unwrap()).unwrap() {
            let deep = rack.rolled_over(p, &g);
            assert!((-0.0051..1e-5).contains(&deep), "{teeth} teeth: {deep}");
        }
        // outside of the root, the rack leaves the involute
        for k in 0..=5 {
            let roll = g.flank_start + (g.flank_end - g.flank_start) * f64::from(k) / 5.0;
            let p = Seen::at(g.base / cos(roll), g.half_angle(roll));
            let deep = rack.rolled_over(p, &g);
            assert!(deep.abs() < 1e-5, "{teeth} teeth, {roll}: {deep}");
        }
    }
}

#[test]
fn a_tooth_that_is_cut_through_from_both_sides_is_refused() {
    let shifted = |teeth, shift| GearSpec {
        shift,
        ..GearSpec::new(teeth, 1.0)
    };
    for (teeth, shift) in [(4, 0.0), (5, 0.0), (5, -0.3), (9, 0.0), (15, 0.0)] {
        let c = cutter(&gear(shifted(teeth, shift)));
        let thinnest = (0..=2000)
            .map(|k| {
                let p = c.seen(c.mark(c.last * f64::from(k) / 2000.0).at);
                p.radius * sin(p.angle)
            })
            .fold(9.0, f64::min);
        assert!((c.waist() - thinnest).abs() < 1e-5 && thinnest > 0.1);
    }
    for (teeth, shift) in [(4, -0.5), (5, -0.6)] {
        let refused = GearGeometry::new(shifted(teeth, shift), GearKind::External);
        assert_eq!(refused.err(), Some(GearError::CutOffTooth));
    }
}

#[test]
fn hollow_feet_let_ring_teeth_keep_their_height() {
    use crate::gear::{ExternalGearOptions, external_gear, mesh_gears};
    // the relief that these need follows from their thinning too, as the tips keep the gap that the
    // flanks have
    for (teeth, around, least, most) in [
        (9, 27, 0.4, 0.6),
        (15, 48, 0.2, 0.3),
        (40, 60, 0.15, 0.25),
        (100, 200, 0.03, 0.1),
    ] {
        let spec = GearSpec {
            flank_thinning: 0.1,
            ..GearSpec::new(teeth, 2.0)
        };
        let plain = gear(spec);
        let ring = GearSpec {
            teeth: around,
            ..spec
        };
        let ring = GearGeometry::new(ring, GearKind::Internal).unwrap();
        let before = mesh_gears(&plain, &ring, 3.0).unwrap();
        assert!(before.tip_cut > 0.005);
        let relief = before.foot_relief.unwrap();
        assert!(relief > least && relief < most, "{teeth} teeth: {relief}");
        let hollow = |foot_relief| GearSpec {
            foot_relief,
            ..spec
        };
        let made = |spec| external_gear(spec, 3.0, ExternalGearOptions::default()).unwrap();
        let hollowed = made(hollow(relief));
        // only the feet change
        let g = &hollowed.geometry;
        assert_eq!(
            (g.tip, g.root, g.half_tooth),
            (plain.tip, plain.root, plain.half_tooth)
        );
        assert!(hollowed.solid.self_crossing().unwrap().is_none());
        assert!(hollowed.solid.volume() < made(spec).solid.volume());
        let after = mesh_gears(g, &ring, 3.0).unwrap();
        assert_eq!((after.tip_cut, after.foot_relief), (0.0, Some(0.0)));
        // a little less is too little
        let fit = RingFit {
            gear: gear(hollow(relief - 0.002)),
            ring: &ring,
            distance: before.center_distance,
        };
        assert!(!fit.clears());
    }
}
