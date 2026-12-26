//! Where an earlier solver failed, the real one against a bound that Lean proves
//!
//! An arm is cut in a plane, at its hold or where a groove leaves little of it. Whatever the stress
//! looks like there, the balance of the piece that hangs beyond asks for `floor` somewhere. A solver
//! that glues a groove shut ends below it, which was seen by planting that mistake. One that holds a
//! face only on average does not have to: planted here, it changes the ranges and leaves them above

use std::sync::Arc;

use feruscad_kernel::{BoxPosition, Direction, Solid, V3, block, v3};
use feruscad_strength::{
    Answer, Ask, Known, Lasts, LineWay, Lines, Load, Place, Print, Property, Pulled, Question,
    Safety, Stacked, Supports, Verdict,
};
use feruscad_strength_ties::{average, black, measured, number, room, rows};
use feruscad_units::{Force, Length, Positive};

/// From the plane of the cut to the load, in mm
const ARM: f64 = 12.0;

/// A cut of the examples: the moment in it in N mm, its size in mm, and in MPa the bound and what
/// the formula for a bent bar gives
struct Cut {
    moment: f64,
    wide: f64,
    high: f64,
    floor: f64,
    formula: f64,
}

/// One moment is enough, as the stress grows evenly with the load
fn cuts() -> Vec<Cut> {
    let all: Vec<Cut> = (rows("cuts.txt").iter())
        .map(|row| {
            let [moment, wide, high, floor, formula] = [0, 1, 2, 3, 4].map(|i| number(&row[i]));
            Cut {
                moment,
                wide,
                high,
                floor,
                formula,
            }
        })
        .filter(|cut| cut.moment == 768.0)
        .collect();
    assert_eq!(all.len(), 6);
    all
}

fn boxed(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Center((low + high) * 0.5)).expect("a block")
}

/// The answer for an arm that is held at one end, with the moment of the cut in the cut
fn bent(cut: &Cut, groove: Option<f64>, careful: f64) -> Answer {
    // what lies before the cut, and how thick the arm is beside a groove
    let before = groove.map_or(0.0, |gap| 6.0 + gap);
    let thick = cut.high + groove.map_or(0.0, |_| 1.4);
    let long = before + ARM;
    let mut part = boxed(v3(0.0, 0.0, 0.0), v3(long, cut.wide, thick));
    if let Some(gap) = groove {
        let slot = boxed(
            v3(before - gap, -1.0, cut.high),
            v3(before, cut.wide + 1.0, thick + 1.0),
        );
        part = part.cut(&slot).expect("a groove");
    }
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    // so stiff that no arm gets another shape
    let all = vec![
        measured(Property::Strength(crossed.clone(), average(1.5 * careful))),
        measured(Property::Strength(
            Pulled::AcrossLayers,
            average(1.5 * careful),
        )),
        measured(Property::Stiffness(crossed, average(1e6))),
    ];
    let face = |x: f64| Place::Face {
        at: v3(x, cut.wide / 2.0, cut.high / 2.0),
    };
    let mm = |count: f64| Positive::new(Length::mm(count)).expect("a length");
    let load = Load {
        force: Positive::new(Force::newtons(cut.moment / ARM)).expect("a force"),
        toward: Direction::Z,
        on: vec![face(long)],
    };
    let supports = Supports {
        held: vec![face(0.0)],
        against: Vec::new(),
    };
    let print = Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 2,
        line_width: mm(0.4),
        lids: mm(0.8),
        filled: 1.0,
    };
    let ask = Ask::Carries(vec![load]);
    let profile = Arc::new(black(all));
    Question::new(
        &Arc::new(part),
        ask,
        supports,
        room(Lasts::Moment),
        print,
        &profile,
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer()
}

/// No high end below the bound, no `Holds` for a plastic that takes less, and one that takes much
/// more than the formula asks for does hold, so this is not about answers that say nothing
fn is_never_below(groove: Option<f64>) {
    for cut in cuts() {
        let name = format!("{groove:?} beside {} x {}", cut.wide, cut.high);
        let weak = bent(&cut, groove, 0.99 * cut.floor);
        assert_ne!(weak.verdict(), Verdict::Holds, "{name}");
        let strong = bent(&cut, groove, 6.0 * cut.formula);
        assert_eq!(
            strong.verdict(),
            Verdict::Holds,
            "{name}: {:?}",
            strong.gaps()
        );
        let most = strong.weakest().expect("a weakest place").stress.high();
        println!(
            "CUT {name}: {most:.1}, bound {}, formula {}",
            cut.floor, cut.formula
        );
        assert!(most >= cut.floor, "{name}: {most} below {}", cut.floor);
    }
}

#[test]
fn a_narrow_groove_is_not_glued() {
    is_never_below(Some(0.02));
}

/// Regression tie for the six narrow-groove arms (widths 4 and 8 mm, remaining thickness 0.9, 1.0,
/// and 1.2 mm, 0.02 mm groove) loaded at 1.17 times the beam formula `6 M / (w h^2)`: all six must
/// return `NotClear` (never `Holds`, and never `Fails` since 1.17 * careful < 1.5 * careful)
#[test]
fn narrow_groove_regression_arms_are_not_clear() {
    let careful = 30.0;
    for wide in [4.0, 8.0] {
        for high in [0.9, 1.0, 1.2] {
            let formula = 1.17 * careful;
            let cut = Cut {
                moment: formula * wide * high * high / 6.0,
                wide,
                high,
                floor: (2.0 / 3.0) * formula,
                formula,
            };
            let ans = bent(&cut, Some(0.02), careful);
            assert_eq!(
                ans.verdict(),
                Verdict::NotClear,
                "0.02 mm groove beside {wide} x {high} at 1.17x formula: {ans:?}"
            );
        }
    }
}

#[test]
fn a_wide_groove_is_not_overlooked() {
    is_never_below(Some(0.5));
}

#[test]
fn a_held_face_carries_the_moment() {
    is_never_below(None);
}

/// Ties the 26-direction one-sided tensile equilibrium search (`section.rs::share_that_counts`,
/// `one_sided_tensile_floor`) to the real solver: on a square column under axial compression and
/// biaxial bending, both `slope` and `turns` lie along the diagonal (26.6 deg) where
/// `pull + M / (A * (-w_min)) < 0`, while the 0 deg direction from the 24 uniform angles proves a
/// positive tensile floor (`> 2 MPa`) and yields `Fails` against a 1.5 MPa average bond limit
#[test]
fn a_compressed_column_under_biaxial_bending_checks_uniform_directions() {
    let part = boxed(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 40.0));
    let held = Place::Face {
        at: v3(5.0, 5.0, 0.0),
    };
    let on = Place::Face {
        at: v3(5.0, 5.0, 40.0),
    };
    let load = |newtons: f64, toward: Direction| Load {
        force: Positive::new(Force::newtons(newtons)).expect("a force"),
        toward,
        on: vec![on],
    };
    let loads = vec![
        load(1_750.0, Direction::Z.reversed()),
        load(250.0, Direction::X),
        load(125.0, Direction::Y),
    ];
    let crossed = Pulled::InLayers(Known::Is(LineWay::Crossed));
    // bond average 1.5 MPa (careful 1.0 MPa), plastic strong enough that Layers governs
    let all = vec![
        measured(Property::Strength(crossed.clone(), average(150.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(1.5))),
        measured(Property::Stiffness(crossed, average(1e6))),
    ];
    let mm = |count: f64| Positive::new(Length::mm(count)).expect("a length");
    let print = Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 2,
        line_width: mm(0.4),
        lids: mm(0.8),
        filled: 1.0,
    };
    let profile = Arc::new(black(all));
    let ans = Question::new(
        &Arc::new(part),
        Ask::Carries(loads),
        Supports {
            held: vec![held],
            against: Vec::new(),
        },
        room(Lasts::Moment),
        print,
        &profile,
    )
    .expect("a question")
    .with_safety(Safety::new(1.0).expect("a safety"))
    .answer();
    assert_eq!(ans.verdict(), Verdict::Fails, "{ans:?}");
    let stress = ans.weakest().expect("weakest").stress;
    assert!(
        stress.low() > 1.5,
        "uniform direction search should prove > 1.5 MPa tension (~1.63 MPa from 0 deg, while slope/turns give 0): {stress:?}"
    );
}
