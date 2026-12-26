//! The two production nets: balance over cuts, and movement of held faces
//!
//! Ties `Strength/Net.lean` to the real solver on parts where a uniform pull checks rigid-body motion
//! of a held face and a narrow slit checks the balance of a cut

use std::sync::Arc;

use feruscad_kernel::{BoxPosition, Direction, Solid, V3, block, v3};
use feruscad_strength::{
    Ask, Known, Lasts, LineWay, Lines, Load, Place, Print, Profile, Property, Pulled, Question,
    Safety, Stacked, Supports, Verdict,
};
use feruscad_strength_ties::{average, black, measured, room};
use feruscad_units::{Force, Length, Positive};

fn boxed(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Center((low + high) * 0.5)).expect("a block")
}

fn mm(count: f64) -> Positive<Length> {
    Positive::new(Length::mm(count)).expect("a length")
}

fn plastic(careful: f64) -> Arc<Profile> {
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    let all = vec![
        measured(Property::Strength(crossed.clone(), average(1.5 * careful))),
        measured(Property::Strength(
            Pulled::AcrossLayers,
            average(1.5 * careful),
        )),
        measured(Property::Stiffness(crossed, average(3_000.0))),
    ];
    Arc::new(black(all))
}

fn print() -> Print {
    Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 2,
        line_width: mm(0.4),
        lids: mm(0.8),
        filled: 1.0,
    }
}

/// A bar pulled straight along X: every spot on the held face x = 0 sees the same pull, so a uniform
/// rigid shift of the held face is caught only by measuring movement magnitude, never by within-face
/// differences (`max - min`). When properly held, it holds with stress close to F / A = 10 MPa.
/// Planted faults (`faults.rs`) verify both that production `stage.rs::held_share` rejects a uniform
/// weak hold (`NotClear`) and that mutating `held_share` to within-face spread `(max - min) / farthest`
/// (`diffOnlyNet`) blinds the net and flips the same rigid shift back into `Holds`
#[test]
fn a_uniformly_pulled_bar_is_held_against_rigid_shift() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(20.0, 6.0, 4.0));
    let held = Place::Face {
        at: v3(0.0, 3.0, 2.0),
    };
    let on = Place::Face {
        at: v3(20.0, 3.0, 2.0),
    };
    // 240 N over 24 mm^2 = 10 MPa
    let load = Load {
        force: Positive::new(Force::newtons(240.0)).expect("a force"),
        toward: Direction::X,
        on: vec![on],
    };
    let supports = Supports {
        held: vec![held],
        against: Vec::new(),
    };
    let ans = Question::new(
        &Arc::new(part),
        Ask::Carries(vec![load]),
        supports,
        room(Lasts::Moment),
        print(),
        &plastic(30.0),
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer();
    assert_eq!(ans.verdict(), Verdict::Holds);
    let stress = ans.weakest().expect("weakest").stress;
    assert!(stress.low() >= 9.5 && stress.high() >= 10.0, "{stress:?}");
}

/// A partially filled cantilever (`filled = 0.8`) runs both `HOLLOW` (softer, higher stress under
/// force) and `filled` (stiffer, higher stress under displacement) and combines them via
/// `Bent::hull`. Under force (`Ask::Carries`), keeping only the second (`filled`) range drops the
/// higher `HOLLOW` stress and flips `NotClear` into a wrong `Holds`. Under opening (`Ask::Opens`),
/// keeping only the first (`HOLLOW`) range drops the stiffer `filled` work/stress and flips
/// `NotClear` into a wrong `Holds`. The true hull keeps both `NotClear`
#[test]
fn a_partially_filled_bar_hulls_hollow_and_filled_ranges() {
    let part = Arc::new(boxed(v3(0.0, 0.0, 0.0), v3(24.0, 8.0, 8.0)));
    let held = Place::Face {
        at: v3(0.0, 4.0, 4.0),
    };
    let on = Place::Face {
        at: v3(24.0, 4.0, 4.0),
    };
    let partial = Print {
        filled: 0.8,
        ..print()
    };
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    let profile = Arc::new(black(vec![
        measured(Property::Strength(crossed.clone(), average(90.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(90.0))),
        measured(Property::Stiffness(crossed, average(30_000.0))),
    ]));

    // Force-controlled: HOLLOW (~106 MPa) exceeds careful 60 MPa while filled = 0.8 is milder
    let load = Load {
        force: Positive::new(Force::newtons(100.0)).expect("a force"),
        toward: Direction::Z,
        on: vec![on],
    };
    let carries = Question::new(
        &part,
        Ask::Carries(vec![load]),
        Supports {
            held: vec![held],
            against: Vec::new(),
        },
        room(Lasts::Moment),
        partial,
        &profile,
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer();
    let carries_stress = carries.weakest().expect("weakest").stress;
    assert_eq!(carries.verdict(), Verdict::NotClear, "{carries:?}");
    assert!(
        carries_stress.high() > 75.0,
        "force hull must keep HOLLOW peak (~106 MPa): {carries_stress:?}"
    );

    // Displacement-controlled: filled = 0.8 is stiffer (smaller work.low) than HOLLOW, so the hull
    // reaches ~77 MPa (NotClear vs careful 60 MPa) while HOLLOW alone stays well below 60 MPa (Holds)
    let opens = Question::new(
        &part,
        Ask::Opens {
            by: mm(0.025),
            toward: Direction::Z,
            at: on,
            against: None,
        },
        Supports {
            held: vec![held],
            against: Vec::new(),
        },
        room(Lasts::Moment),
        partial,
        &profile,
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer();
    let opens_stress = opens.weakest().expect("weakest").stress;
    assert_eq!(opens.verdict(), Verdict::NotClear, "{opens:?}");
    assert!(
        opens_stress.high() > 65.0,
        "opening hull must keep stiffer filled work (~77 MPa): {opens_stress:?}"
    );
}
