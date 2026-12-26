//! What evidence against a part does to the answer of the whole program, with the real solver

use std::sync::Arc;

use feruscad_kernel::{BoxPosition, Direction, block, v3};
use feruscad_strength::{
    Ask, Date, Known, Lasts, LineWay, Lines, Load, Measurement, Outcome, Place, Print, Property,
    Pulled, Question, Reading, Safety, Stacked, Supports, Temperature, Verdict,
};
use feruscad_strength_ties::{average, black, endured, hours, measured, room};
use feruscad_units::{Force, Length, Positive};

/// A block of 4 by 4 by 6 mm that 80 N pull across its layers, which is 5 MPa. Good bars took
/// 60 MPa at once, and 30 MPa for 200 hours
fn verdict(more: Option<Measurement>, lasts: Lasts) -> Verdict {
    let crossed = || Pulled::InLayers(Known::Is(LineWay::Crossed));
    let in_layers = |mut m: Measurement| {
        if let Property::Endured(pulled, _) = &mut m.property {
            *pulled = crossed();
        }
        m
    };
    let mut all = vec![
        measured(Property::Strength(crossed(), average(60.0))),
        measured(Property::Strength(Pulled::AcrossLayers, average(60.0))),
        measured(Property::Stiffness(crossed(), average(2000.0))),
        endured(30.0, 200.0, Outcome::Held),
        in_layers(endured(30.0, 200.0, Outcome::Held)),
    ];
    all.extend(more);
    let part = block(v3(4.0, 4.0, 6.0), BoxPosition::Center(v3(2.0, 2.0, 3.0))).expect("a block");
    let face = |z| Place::Face {
        at: v3(2.0, 2.0, z),
    };
    let mm = |count| Positive::new(Length::mm(count)).expect("a length");
    let load = Load {
        force: Positive::new(Force::newtons(80.0)).expect("a force"),
        toward: Direction::Z,
        on: vec![face(6.0)],
    };
    let supports = Supports {
        held: vec![face(0.0)],
        against: Vec::new(),
    };
    let print = Print {
        stacked: Stacked::Along(Direction::Z),
        lines: Lines::Crossed,
        walls: 3,
        line_width: mm(0.4),
        lids: mm(0.8),
        filled: 1.0,
    };
    let (ask, profile) = (Ask::Carries(vec![load]), Arc::new(black(all)));
    Question::new(&Arc::new(part), ask, supports, room(lasts), print, &profile)
        .expect("a question")
        .with_safety(Safety::new(1.0).expect("a safety"))
        .answer()
        .verdict()
}

/// The ways in which a low value is not good enough to carry an answer, and one in which nothing is
/// wrong with it
fn doubts(low: &Measurement) -> [(&'static str, Measurement); 5] {
    let with = |change: &dyn Fn(&mut Measurement)| {
        let mut m = low.clone();
        change(&mut m);
        m
    };
    let unsaid = |m: &mut Measurement| match &mut m.property {
        Property::Strength(pulled, _) | Property::Endured(pulled, _) => *pulled = Pulled::NotSaid,
        _ => unreachable!("a pull"),
    };
    let day = Date::new(2026, 12, 24).expect("a day");
    [
        ("nothing wrong", low.clone()),
        (
            "colder",
            with(&|m| m.temperature = Known::Is(Temperature::celsius(10.0).expect("a warmth"))),
        ),
        ("warmth not said", with(&|m| m.temperature = Known::NotSaid)),
        ("direction not said", with(&unsaid)),
        (
            "not found",
            with(&|m| m.source.read = Reading::NotFound(day)),
        ),
    ]
}

#[test]
fn a_low_value_takes_a_holds_back_whatever_is_wrong_with_it() {
    let low = measured(Property::Strength(Pulled::AcrossLayers, average(3.0)));
    assert_eq!(verdict(None, Lasts::Moment), Verdict::Holds);
    for (doubt, one) in doubts(&low) {
        // other bars took 60 MPa, so it does not break for sure either
        let found = verdict(Some(one), Lasts::Moment);
        assert_eq!(found, Verdict::NotClear, "{doubt}");
    }
}

/// Each of the doubts for a bar that broke after that time, where 100 hours are asked for
fn broke_after(time: f64) {
    for (doubt, one) in doubts(&endured(3.0, time, Outcome::Broke)) {
        let found = verdict(Some(one), Lasts::For(hours(100.0)));
        assert_eq!(found, Verdict::NotClear, "{doubt}, {time} h");
    }
}

#[test]
fn a_bar_that_broke_sooner_takes_a_holds_back() {
    broke_after(50.0);
}

#[test]
fn a_bar_that_broke_just_then_takes_a_holds_back() {
    broke_after(100.0);
}

/// Otherwise the two above could be about a part that never holds
#[test]
fn a_bar_that_broke_later_leaves_it() {
    let later = endured(3.0, 100.5, Outcome::Broke);
    for more in [None, Some(later)] {
        assert_eq!(verdict(more, Lasts::For(hours(100.0))), Verdict::Holds);
    }
}
