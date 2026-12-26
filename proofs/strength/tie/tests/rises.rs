//! Roundings, sharp inner edges, held-face rims, wall-line pull and unknown stacking
//!
//! Ties `Strength/Edge.lean` and `Strength/Net.lean` to the real solver on parts with sharp and
//! rounded grooves, held-face rims, wall-line pull and unknown print orientation

use std::sync::Arc;

use feruscad_kernel::{
    Affine, BoxPosition, Direction, RoundOptions, Solid, V3, block, cylinder, v3,
};
use feruscad_strength::{
    Answer, Ask, Assumption, Known, Lasts, LineWay, Lines, Load, Place, Print, Profile, Property,
    Pulled, Question, Safety, Stacked, Supports, Verdict, Weakness,
};
use feruscad_strength_ties::{average, black, measured, room};
use feruscad_units::{Force, Length, Positive};

fn boxed(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Center((low + high) * 0.5)).expect("a block")
}

fn mm(count: f64) -> Positive<Length> {
    Positive::new(Length::mm(count)).expect("a length")
}

fn profile_with(in_layers: f64, across_layers: f64, stiffness: f64) -> Arc<Profile> {
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    let all = vec![
        measured(Property::Strength(
            crossed.clone(),
            average(1.5 * in_layers),
        )),
        measured(Property::Strength(
            Pulled::AcrossLayers,
            average(1.5 * across_layers),
        )),
        measured(Property::Stiffness(crossed, average(stiffness))),
    ];
    Arc::new(black(all))
}

fn profile_in_layers(in_layers: f64, stiffness: f64) -> Arc<Profile> {
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    let all = vec![
        measured(Property::Strength(
            crossed.clone(),
            average(1.5 * in_layers),
        )),
        measured(Property::Stiffness(crossed, average(stiffness))),
    ];
    Arc::new(black(all))
}

fn full_print(stacked: Stacked) -> Print {
    Print {
        stacked,
        lines: Lines::Crossed,
        walls: 2,
        line_width: mm(0.4),
        lids: mm(0.8),
        filled: 1.0,
    }
}

fn ask_carries(
    part: &Solid,
    held: Place,
    on: Place,
    toward: Direction,
    newtons: f64,
    print: Print,
    profile: &Arc<Profile>,
) -> Answer {
    let load = Load {
        force: Positive::new(Force::newtons(newtons)).expect("a force"),
        toward,
        on: vec![on],
    };
    let supports = Supports {
        held: vec![held],
        against: Vec::new(),
    };
    Question::new(
        &Arc::new(part.clone()),
        Ask::Carries(vec![load]),
        supports,
        room(Lasts::Moment),
        print,
        profile,
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer()
}

/// An arm 40 by 8 by 5 mm with a groove leaving 2 mm, either sharp (width `2 * half`) or with a
/// rounded semicircular bottom of `radius` mm (width `2 * radius`)
fn grooved_arm(half: f64, radius: Option<f64>) -> Solid {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(40.0, 8.0, 5.0));
    let above = |low: f64| boxed(v3(18.0 - half, -1.0, low), v3(18.0 + half, 9.0, 6.0));
    let Some(r) = radius else {
        return part.cut(&above(2.0)).expect("a sharp groove");
    };
    let pin = cylinder(r, 10.0, RoundOptions::default()).expect("a pin");
    let middle = 0.5 * (pin.bounds().low.z + pin.bounds().high.z);
    let lie = Affine::shift(v3(0.0, 0.0, -middle))
        .then(Affine::turn_x(90.0))
        .then(Affine::shift(v3(18.0, 4.0, 2.0 + r)));
    let tool = above(2.0 + r)
        .union(&pin.moved(lie).expect("moved pin"))
        .expect("a rounded tool");
    part.cut(&tool).expect("a rounded groove")
}

/// Ties `rounder_is_never_worse`, `across_is_never_milder` and `raised_only_takes_holds` to the real
/// solver: across layers a sharp edge is stricter than a rounding and stricter than in layers, names
/// `EdgeAcrossNotMeasured`, and never causes `Fails` when the section balance is below average
#[test]
fn roundings_and_sharp_edges_match_the_model_rules() {
    let held = Place::Face {
        at: v3(0.0, 4.0, 2.5),
    };
    let on = Place::Face {
        at: v3(40.0, 4.0, 2.5),
    };
    // section balance under the groove is ~45.4 MPa; average is 1.5 * 55 = 82.5 MPa (well above 45.4)
    let p_across = profile_with(55.0, 55.0, 12_000.0);
    // plastic-only profile so `Plastic` (using in-layer `EVENS`) governs sharp, 1 mm, and 0.1 mm alike
    let p_in = profile_in_layers(55.0, 12_000.0);
    let standing = full_print(Stacked::Along(Direction::X));
    let flat = full_print(Stacked::Along(Direction::Z));

    let sharp_across = ask_carries(
        &grooved_arm(1.0, None),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        standing,
        &p_across,
    );
    let round_across = ask_carries(
        &grooved_arm(1.0, Some(1.0)),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        standing,
        &p_across,
    );
    let sharp_in = ask_carries(
        &grooved_arm(1.0, None),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        flat,
        &p_in,
    );
    let round_in = ask_carries(
        &grooved_arm(1.0, Some(1.0)),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        flat,
        &p_in,
    );
    // a tiny 0.1 mm rounding (0.2 mm wide U-groove) has surface factor > sharp edge unless capped
    // by its sharp twin of the same 0.2 mm groove width
    let tiny_sharp_in = ask_carries(
        &grooved_arm(0.1, None),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        flat,
        &p_in,
    );
    let tiny_round_in = ask_carries(
        &grooved_arm(0.1, Some(0.1)),
        held,
        on,
        Direction::Z.reversed(),
        11.0,
        flat,
        &p_in,
    );

    // none fails, because the high-end rises never move the low end above the average (82.5 MPa)
    for (name, ans) in [
        ("sharp_across", &sharp_across),
        ("round_across", &round_across),
        ("sharp_in", &sharp_in),
        ("round_in", &round_in),
        ("tiny_sharp_in", &tiny_sharp_in),
        ("tiny_round_in", &tiny_round_in),
    ] {
        assert_ne!(ans.verdict(), Verdict::Fails, "{name}: {ans:?}");
        assert!(
            ans.assumptions()
                .iter()
                .any(|a| matches!(a, Assumption::EvensOutOver(_))),
            "{name} should state EvensOutOver"
        );
    }

    // verify each comparison compares like with like: Layers across, Plastic in layers
    assert_eq!(
        sharp_across.weakest().expect("weakest").what,
        Weakness::Layers
    );
    for (name, ans) in [
        ("sharp_in", &sharp_in),
        ("round_in", &round_in),
        ("tiny_sharp_in", &tiny_sharp_in),
        ("tiny_round_in", &tiny_round_in),
    ] {
        assert_eq!(
            ans.weakest().expect("weakest").what,
            Weakness::Plastic,
            "{name} should be governed by Plastic: {ans:?}"
        );
    }

    let high = |a: &Answer| a.weakest().expect("weakest").stress.high();
    let low = |a: &Answer| a.weakest().expect("weakest").stress.low();
    // across layers: sharp edge is strictly worse than rounding, and strictly worse than in layers
    assert!(high(&sharp_across) > high(&round_across));
    assert!(high(&sharp_across) > high(&sharp_in));
    // sharp edge across layers names the unmeasured edge assumption; rounding does not
    assert!(
        sharp_across
            .assumptions()
            .iter()
            .any(|a| matches!(a, Assumption::EdgeAcrossNotMeasured { .. }))
    );
    assert!(
        !round_across
            .assumptions()
            .iter()
            .any(|a| matches!(a, Assumption::EdgeAcrossNotMeasured { .. }))
    );
    // in layers (Plastic governing all four): a 1 mm rounding is strictly below the 2 mm sharp
    // groove, and the sharp-edge cap keeps a tiny 0.1 mm rounding bounded near its same-width
    // 0.2 mm sharp twin (~63.9 vs ~55.9 MPa; the ~14% conservatism comes from oblique facet rays
    // around the semicircle into the 2 mm ligament, whereas removing the cap pushes it past 120 MPa)
    assert!(
        high(&round_in) < high(&sharp_in),
        "1 mm rounding {} should be below sharp {}",
        high(&round_in),
        high(&sharp_in)
    );
    assert!(
        high(&tiny_round_in) < 1.25 * high(&tiny_sharp_in),
        "tiny rounding {} should stay capped near its same-width sharp twin {}",
        high(&tiny_round_in),
        high(&tiny_sharp_in)
    );

    // on a thicker 6 mm ligament (`long = LONGEST = 4.0 mm`) with a 1.5 mm rounded groove,
    // `EVENS = 0.25 mm` gives a ~2.04x in-layer rise whereas `10.0 * EVENS = 2.5 mm` collapses the
    // sharp-edge cap to 1.0x (dropping `high / low` dramatically on the same mesh)
    let thick_pin = cylinder(1.5, 18.0, RoundOptions::default()).expect("thick groove pin");
    let thick_mid = 0.5 * (thick_pin.bounds().low.z + thick_pin.bounds().high.z);
    let thick_lie = Affine::shift(v3(0.0, 0.0, -thick_mid))
        .then(Affine::turn_x(90.0))
        .then(Affine::shift(v3(36.0, 8.0, 7.5)));
    let thick_tool = boxed(v3(34.5, -1.0, 7.5), v3(37.5, 17.0, 13.0))
        .union(&thick_pin.moved(thick_lie).expect("moved thick pin"))
        .expect("thick groove tool");
    let thick_groove = boxed(v3(0.0, 0.0, 0.0), v3(80.0, 16.0, 12.0))
        .cut(&thick_tool)
        .expect("thick rounded groove");
    let thick_in = ask_carries(
        &thick_groove,
        Place::Face {
            at: v3(0.0, 8.0, 6.0),
        },
        Place::Face {
            at: v3(80.0, 8.0, 6.0),
        },
        Direction::Z.reversed(),
        90.0,
        flat,
        &profile_in_layers(200.0, 12_000.0),
    );
    assert_eq!(thick_in.weakest().expect("weakest").what, Weakness::Plastic);
    assert!(
        high(&thick_in) > 1.70 * low(&thick_in),
        "thick rounded groove {} should exceed 1.70 * low {} (~2.04 under EVENS vs ~1.34 under 10*EVENS)",
        high(&thick_in),
        low(&thick_in)
    );
}

/// Ties `held_rim_only_takes_holds` to the real solver: a held-face rim (0.25 mm) widens the high end
/// and can turn `Holds` into `NotClear`, without making a part fail below what force balance proves
#[test]
fn a_held_face_rim_never_makes_a_part_fail_early() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(30.0, 10.0, 4.0));
    let held = Place::Face {
        at: v3(0.0, 5.0, 2.0),
    };
    let on = Place::Face {
        at: v3(30.0, 5.0, 2.0),
    };
    // 6 F l / (w t^2) = 1.125 MPa/N -> 12 N gives 13.5 MPa; bars have careful 10, average 15 MPa
    let p = profile_with(10.0, 10.0, 3_000.0);
    let standing = full_print(Stacked::Along(Direction::X));
    let ans = ask_carries(&part, held, on, Direction::Z, 12.0, standing, &p);
    assert_eq!(ans.verdict(), Verdict::NotClear);
    let stress = ans.weakest().expect("weakest").stress;
    assert!(stress.low() <= 13.6 && stress.low() > 12.0, "{stress:?}");
    assert!(
        stress.high() > 1.04 * stress.low(),
        "held-face rim should raise high end above low end: {stress:?}"
    );

    // at 28 N the thicker arm has a nominal bending stress of 8.75 MPa. The high limit
    // keeps the same two refinements in both turns with and without the rim correction
    let thick = boxed(v3(0.0, 0.0, 0.0), v3(40.0, 12.0, 8.0));
    let thick_held = Place::Face {
        at: v3(0.0, 6.0, 4.0),
    };
    let thick_on = Place::Face {
        at: v3(40.0, 6.0, 4.0),
    };
    let p_clear = profile_with(50.0, 50.0, 3_000.0);
    let clear = ask_carries(
        &thick,
        thick_held,
        thick_on,
        Direction::Z,
        28.0,
        standing,
        &p_clear,
    );
    assert_eq!(clear.verdict(), Verdict::Holds, "{clear:?}");
    let clear_stress = clear.weakest().expect("weakest").stress;
    assert!(
        clear_stress.high() > 1.56 * clear_stress.low(),
        "held-face rim should raise high/low above 1.56: {clear_stress:?}"
    );
    // the two-mesh envelope itself widens high / low. Compare each end with the
    // unraised control (held_times = 1) on those meshes, in MPa. For a stress field
    // x^(-p) with p = 0.32, the fitted line starts at 4/(1-p) - 6/(2-p). At 0.25 mm
    // on a 4 mm line the factor is 16^p divided by that value, or 1.0508
    let unraised = [8.6055, 13.8490];
    assert!(
        (clear_stress.low() - unraised[0]).abs() < 0.001,
        "{clear_stress:?}"
    );
    let increase = clear_stress.high() / unraised[1];
    assert!((increase - 1.0508).abs() < 0.001, "{clear_stress:?}");

    // near the limit, the two calculations can refine different places
    let p_rim = profile_with(12.0, 12.0, 3_000.0);
    let edge = ask_carries(
        &thick,
        thick_held,
        thick_on,
        Direction::Z,
        28.0,
        standing,
        &p_rim,
    );
    assert_eq!(edge.verdict(), Verdict::NotClear, "{edge:?}");
    let edge_stress = edge.weakest().expect("weakest").stress;
    assert!(edge_stress.low() < 9.0, "{edge_stress:?}");
    assert!(edge_stress.high() > 12.0, "{edge_stress:?}");
}

/// Ties `low_zero_never_fails` to the real solver: wall-line pull and unknown stacking never produce
/// `Fails` from the bonds limit, even when the load far exceeds the average bond strength
#[test]
fn wall_line_pull_and_unknown_stacking_never_fail() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(6.0, 6.0, 30.0));
    let held = Place::Face {
        at: v3(3.0, 3.0, 0.0),
    };
    let on = Place::Face {
        at: v3(3.0, 3.0, 30.0),
    };
    // 15 MPa pull over 36 mm^2 = 540 N. Plastic takes 60 MPa (avg 90), bonds take only 4 MPa (avg 6)
    let p = profile_with(60.0, 4.0, 3_000.0);

    // stacked along X: pull along Z pulls wall lines apart -> never Fails
    let walls = ask_carries(
        &part,
        held,
        on,
        Direction::Z,
        540.0,
        full_print(Stacked::Along(Direction::X)),
        &p,
    );
    assert_eq!(walls.verdict(), Verdict::NotClear);
    assert_eq!(walls.weakest().expect("weakest").what, Weakness::Walls);

    // unknown stacking: pull may or may not cross layers -> never Fails
    let unknown = ask_carries(
        &part,
        held,
        on,
        Direction::Z,
        540.0,
        full_print(Stacked::Unknown),
        &p,
    );
    assert_eq!(unknown.verdict(), Verdict::NotClear);

    // contrast: stacked along Z pulls layers directly -> MUST Fail
    let layers = ask_carries(
        &part,
        held,
        on,
        Direction::Z,
        540.0,
        full_print(Stacked::Along(Direction::Z)),
        &p,
    );
    assert_eq!(layers.verdict(), Verdict::Fails);
    assert_eq!(layers.weakest().expect("weakest").what, Weakness::Layers);
}
