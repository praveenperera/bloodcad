//! What can only be seen from inside: the effort of a search and a single fall

mod bounds;
mod looks;

use super::drop::{Hanging, SUNK};
use super::search::Facets;
use super::*;
use crate::gap::Meeting;
use crate::plane::{Axis, Direction};
use crate::primitive::{BoxPosition, RoundOptions, block, cylinder};
use crate::tolerance::Tolerance;
use crate::vector::v3;

fn centered(x: f64, y: f64, z: f64) -> Solid {
    block(v3(x, y, z), BoxPosition::Center(ORIGIN)).unwrap()
}

/// A round part around the origin with coarse facets
fn round(radius: f64, height: f64) -> Solid {
    let options = RoundOptions {
        centered: true,
        tolerance: Tolerance::new(0.1, 10.0).unwrap(),
        ..RoundOptions::default()
    };
    cylinder(radius, height, options).unwrap()
}

#[test]
fn out_of_effort_a_check_names_the_parts_and_how_far_it_got() {
    let core = centered(2.0, 2.0, 2.0)
        .moved(Affine::shift(v3(-13.0, 0.0, 0.0)))
        .unwrap();
    let along = PartMove::Slide {
        along: Direction::X,
        ratio: 1.0,
    };
    let mut far = Motion::new(2.0, 6.0)
        .and_then(|m| m.with_part("block", centered(10.0, 10.0, 10.0), &[]))
        .and_then(|m| m.with_part("core", core, &[along]))
        .unwrap();
    assert!(matches!(
        far.check(0.01),
        Ok(MotionReport::Clear { closest: Some(_) })
    ));
    far.effort = 2;
    let (first, second) = ("block".to_owned(), "core".to_owned());
    let unproven = MotionError::Unproven {
        first,
        second,
        value: 2.0,
    };
    assert_eq!(far.check_clearance(1.5, 0.01), Err(unproven));
}

#[test]
fn round_parts_far_apart_are_proven_long_before_their_smallest_gap_is_known() {
    let ring = round(35.0, 12.0).cut(&round(28.0, 20.0)).unwrap();
    let around = Axis {
        through: ORIGIN,
        direction: Direction::Z,
    };
    let spin = PartMove::Turn { around, ratio: 1.0 };
    let mut m = Motion::new(0.0, 360.0)
        .and_then(|m| m.with_part("ring", ring, &[]))
        .and_then(|m| m.with_part("wheel", round(12.0, 12.0), &[spin]))
        .unwrap();
    m.effort = 200_000;
    assert_eq!(m.check_clearance(2.0, 0.05), Ok(()));
    assert!(matches!(m.check(0.05), Err(MotionError::Unproven { .. })));
}

#[test]
fn a_fall_ends_where_the_solids_start_to_share_a_volume() {
    let mut dice = 7u64;
    let mut next = |low: f64, high: f64| {
        dice = (dice * 48_271) % 2_147_483_647;
        low + (high - low) * dice as f64 / 2_147_483_647.0
    };
    let mut landed = 0;
    for _ in 0..30 {
        let mut lean = || Affine::turn_x(next(0.0, 90.0)).then(Affine::turn_y(next(0.0, 90.0)));
        let (one, two) = (lean(), lean());
        let by = v3(next(-6.0, 6.0), next(-6.0, 6.0), 14.0);
        let above = centered(4.0, 6.0, 8.0)
            .moved(one.then(Affine::shift(by)))
            .unwrap();
        let below = centered(8.0, 8.0, 8.0)
            .cut(&centered(5.0, 5.0, 20.0))
            .and_then(|s| s.moved(two))
            .unwrap();
        let after = |fall: f64| {
            let there = above.moved(Affine::shift(v3(0.0, 0.0, -fall))).unwrap();
            there.meeting(&below)
        };
        let facets = [Facets::of(&above), Facets::of(&below)];
        let a = Hanging::new(&above, &facets[0].tree);
        let b = Hanging::new(&below, &facets[1].tree);
        let Some(l) = a.landing(&b, f64::INFINITY, SUNK) else {
            for k in 0..60 {
                let met = after(0.5 * f64::from(k));
                assert!(!matches!(met, Ok(Meeting::Overlaps { .. })), "{met:?}");
            }
            continue;
        };
        landed += 1;
        for part in [0.3, 0.7, 1.0] {
            let met = after(l.fall * part - 0.01);
            assert!(matches!(met, Ok(Meeting::Apart { .. })), "{met:?}");
        }
        assert!(matches!(after(l.fall + 0.02), Ok(Meeting::Overlaps { .. })));
    }
    assert!(landed > 15, "{landed}");
}
