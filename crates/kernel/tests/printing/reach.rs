//! How far overhangs reach out from what holds them

use feruscad_kernel::{Affine, OverhangHold, RingOptions, Solid, V2, sphere, trig, v2, v3};

use super::super::*;

const LAYER: f64 = 0.2;

/// What a test looks for: a distance, or that nothing holds it
#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
    Nothing,
    Far(f64),
    Loose,
}

fn hangs_with(s: &Solid, first_layer: Option<f64>) -> Found {
    match s.overhang_reach(angle(STANDARD), first_layer.map(layer)) {
        Some(OverhangHold::Reaches { far, .. }) => Found::Far(far),
        Some(OverhangHold::Loose { .. }) => Found::Loose,
        None => Found::Nothing,
    }
}

fn hangs_out(s: &Solid) -> Found {
    hangs_with(s, Some(LAYER))
}

/// At most what is true, and less by at most half a percent and the step of the search
#[track_caller]
fn assert_far(found: Found, truth: f64) {
    let Found::Far(far) = found else {
        panic!("{found:?} instead of {truth}");
    };
    assert!(
        far <= truth + 1e-9 && far >= truth * 0.995 - 0.011,
        "{far} instead of {truth}"
    );
}

#[track_caller]
fn assert_about(found: Found, truth: f64, off: f64) {
    let Found::Far(far) = found else {
        panic!("{found:?} instead of {truth}");
    };
    assert_near(far, truth, off);
}

/// Half as wide as what hangs below a round side of this radius
fn below_round(radius: f64) -> f64 {
    radius * trig::sin_cos_degrees(STANDARD).0
}

#[test]
fn a_ledge_reaches_as_far_as_it_is_wide_and_a_bridge_half_as_far_as_it_is_long() {
    let post = slab([0.0, 20.0], [0.0, 20.0], [0.0, 30.0]);
    assert_eq!(hangs_out(&post), Found::Nothing);
    for (wide, long) in [(3.0, 20.0), (3.0, 200.0), (12.0, 20.0)] {
        // the ledge is on one side, and a longer one than the post hangs over its ends too
        let ledge = union(
            &slab([0.0, 20.0], [0.0, long], [0.0, 30.0]),
            &slab([0.0, 20.0 + wide], [0.0, long], [25.0, 30.0]),
        );
        assert_far(hangs_out(&ledge), wide);
        let gate = cut(
            &slab([0.0, 40.0 + wide], [0.0, long], [0.0, 30.0]),
            &slab([20.0, 20.0 + wide], [-1.0, long + 1.0], [-1.0, 25.0]),
        );
        assert_far(hangs_out(&gate), wide / 2.0);
    }
    // the corner of a plate on a post is the farthest
    let table = union(&post, &slab([-5.0, 25.0], [-5.0, 25.0], [28.0, 32.0]));
    assert_far(hangs_out(&table), 50.0_f64.sqrt());
    // a round hole on its side hangs from 40 degrees on each side of its top
    let tunnel = cut(
        &slab([-20.0, 20.0], [0.0, 20.0], [0.0, 40.0]),
        &rod_along_y(10.0, 30.0, v3(0.0, -5.0, 20.0)),
    );
    assert_about(hangs_out(&tunnel), below_round(10.0), 0.4);
    // a round hole that ends in a flat roof is held all around
    let blind = cut(
        &slab([-20.0, 20.0], [-20.0, 20.0], [0.0, 20.0]),
        &round_post(8.0, 11.0, v3(0.0, 0.0, -1.0)),
    );
    assert_about(hangs_out(&blind), 8.0, 0.06);
}

#[test]
fn what_lies_on_a_round_side_is_held_by_the_bed_and_what_starts_in_the_air_by_nothing() {
    // a rod that lies down touches the bed along an edge, or with a facet. Its first layer is 2 mm
    // wide to each side
    let rod = rod_along_y(10.0, 30.0, v3(0.0, 0.0, 10.0));
    let lying = shifted(&rod, 0.0, 0.0, -rod.bounds().low.z);
    assert_about(hangs_out(&lying), below_round(10.0) - 3.96_f64.sqrt(), 0.7);
    // a ball touches it at a corner
    let ball = sphere(20.0, RingOptions::default()).unwrap();
    let ball = shifted(&ball, 0.0, 0.0, -ball.bounds().low.z);
    assert_about(hangs_out(&ball), below_round(20.0) - 7.96_f64.sqrt(), 1.0);
    // a hook whose tip comes down again from its arm
    let post = slab([0.0, 10.0], [0.0, 10.0], [0.0, 40.0]);
    let arm = union(&post, &slab([0.0, 40.0], [0.0, 10.0], [35.0, 40.0]));
    assert_far(hangs_out(&arm), 30.0);
    let tip = union(&arm, &slab([35.0, 40.0], [0.0, 10.0], [20.0, 40.0]));
    assert_eq!(hangs_out(&tip), Found::Loose);
    // specks do not count
    let speck = union(&post, &slab([0.0, 10.05], [0.0, 10.0], [35.0, 40.0]));
    assert!(speck.overhang(angle(STANDARD)) > 0.0);
    assert_eq!(hangs_out(&speck), Found::Nothing);
}

#[test]
fn a_wall_that_starts_in_the_air_itself_holds_nothing() {
    let post = slab([0.0, 30.0], [0.0, 30.0], [0.0, 40.0]);
    let arm = union(&post, &slab([0.0, 60.0], [0.0, 30.0], [35.0, 40.0]));
    assert_far(hangs_out(&arm), 30.0);
    // a wedge below the end of the arm, which comes down to an edge or to a narrow face 20 mm above
    // the bed
    let sharp: &[V2] = &[v2(50.0, 36.0), v2(60.0, 20.0), v2(60.0, 36.0)];
    let blunt: &[V2] = &[
        v2(50.0, 36.0),
        v2(59.98, 20.0),
        v2(60.0, 20.0),
        v2(60.0, 36.0),
    ];
    for outline in [sharp, blunt] {
        let by = Affine::turn_x(90.0).then(Affine::shift(v3(0.0, 30.0, 0.0)));
        let wedge = moved(&prism(outline, 30.0), by);
        // up to where the wedge meets the arm
        assert_far(hangs_out(&union(&arm, &wedge)), 20.625);
    }
    let leg = union(&arm, &slab([55.0, 60.0], [0.0, 30.0], [0.0, 36.0]));
    assert_far(hangs_out(&leg), 12.5);
    // the ceiling of a closed room stands on its floor
    let room = cut(
        &slab([0.0, 30.0], [0.0, 60.0], [0.0, 30.0]),
        &slab([5.0, 25.0], [5.0, 55.0], [5.0, 25.0]),
    );
    assert_far(hangs_out(&room), 10.0);
}

#[test]
fn a_wall_holds_only_what_is_printed_after_it() {
    // a roof that sags starts in the air at its lowest edge, and one that rises to the middle does
    // not
    let sags = roofed(20.0, 15.0, 20.0).overhang_reach(angle(STANDARD), Some(layer(LAYER)));
    let Some(OverhangHold::Loose { at }) = sags else {
        panic!("{sags:?} holds nothing");
    };
    assert_near(at.z, 15.0, 1e-9);
    assert_near(at.x, 20.0, 1e-9);
    for (first, middle, other, far) in [
        (15.0, 20.0, 15.0, 10.0),
        (20.0, 20.0, 20.0, 10.0),
        // a slope grows out of its lower wall alone, until it is one layer below the top of the
        // other
        (15.0, 17.5, 20.0, 19.2),
        // less than a layer of sag is still the same layer
        (20.0, 19.9, 20.0, 10.0),
    ] {
        assert_far(hangs_out(&roofed(first, middle, other)), far);
    }
    // so does a ledge that slopes down to its rim
    let rim = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(10.0, 20.0),
        v2(18.0, 17.0),
        v2(18.0, 30.0),
        v2(0.0, 30.0),
    ];
    let sloped = moved(&prism(&rim, 10.0), Affine::turn_x(90.0));
    assert_eq!(hangs_out(&sloped), Found::Loose);
}

#[test]
fn what_the_first_layer_prints_lies_on_the_bed() {
    // a foot whose side is a ledge 4 mm wide at a height
    for (low, first, far) in [
        (0.0, 0.2, None),
        (0.1, 0.2, None),
        (0.1, 0.05, Some(4.0)),
        (0.2, 0.2, Some(4.0)),
        (0.19, 0.2, None),
    ] {
        let post = slab([0.0, 10.0], [0.0, 20.0], [0.0, 10.0]);
        let flat = union(&post, &slab([0.0, 14.0], [0.0, 20.0], [low, 10.0]));
        let found = hangs_with(&flat, Some(first));
        match far {
            Some(far) => assert_far(found, far),
            None => assert_eq!(found, Found::Nothing, "{low} with {first}"),
        }
    }
    // 1 mm up over 10 mm, so the first layer reaches 2 mm out and carries the other 8
    let sole = [
        v2(0.0, 0.0),
        v2(10.0, 0.0),
        v2(20.0, 1.0),
        v2(20.0, 5.0),
        v2(0.0, 5.0),
    ];
    let slope = moved(&prism(&sole, 10.0), Affine::turn_x(90.0));
    assert_far(hangs_out(&slope), 8.0);
    let found = slope.overhang_reach(angle(STANDARD), Some(layer(LAYER)));
    let Some(OverhangHold::Reaches { at, .. }) = found else {
        panic!("{found:?} has no place");
    };
    assert_near(at.z, 1.0, 1e-9);
    assert_far(hangs_with(&slope, None), 10.0);
    // a pad that starts within the first layer stands like one on the bed, and so does its wall
    for (low, far) in [(0.1, Some(10.0)), (0.3, None)] {
        let pad = union(
            &slab([30.0, 40.0], [0.0, 20.0], [low, 30.0]),
            &slab([0.0, 40.0], [0.0, 20.0], [25.0, 30.0]),
        );
        let gate = union(&slab([0.0, 10.0], [0.0, 20.0], [0.0, 30.0]), &pad);
        match far {
            Some(far) => assert_far(hangs_out(&gate), far),
            None => assert_eq!(hangs_out(&gate), Found::Loose),
        }
    }
}
