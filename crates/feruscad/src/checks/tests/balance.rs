//! Parts whose weight is beside their foot

use std::f64::consts::PI;

use feruscad_kernel::{Affine, RoundOptions, Solid, cylinder, trig};
use feruscad_units::Typed;

use super::super::Outcome::{Passed, Warned};
use super::super::balance::balances;
use super::super::overhang_angle;
use super::*;
use crate::part::{Brim, Supports};

/// A post of 12 x 20 mm with an arm that reaches out at its top, a twelfth of the height thick.
/// With 60 mm of arm, the center of mass is at x = 13.5, which is 1.5 mm past the post
fn crane(height: f64, reach: f64) -> Solid {
    let arm = height / 12.0;
    joined(
        &span((0.0, 12.0), (0.0, 20.0), (0.0, height)),
        &span((0.0, reach), (0.0, 20.0), (height - arm, height)),
    )
}

fn leaning(margin: f64, height: f64) -> f64 {
    trig::atan2(margin, height) * 180.0 / PI
}

fn foot(p: Part) -> Answer {
    look(Subject::Foot, p)
}

/// Whether the answer is about the weight, and not about the size of the foot
fn is_about_weight(a: &Answer) -> bool {
    a.measured.unwrap().dimension == <crate::Angle as Typed>::DIMENSION
}

fn with_brim(p: &Part, wide: f64) -> Part {
    p.with_brim(Brim::Width(mm(wide))).unwrap()
}

#[test]
fn a_part_whose_weight_is_beside_its_foot_gets_one_warning_that_says_so() {
    let part = thing(&crane(60.0, 60.0));
    let told = foot(part.clone());
    // the center is 36.875 mm up, and tan(10 degrees) of that and the 1.5 mm are 8.002 mm
    assert_eq!((outcome(&told), least(&told)), (Some(Warned), Some(10.0)));
    assert!(is_about_weight(&told));
    assert!((number(&told).unwrap() - leaning(-1.5, 36.875)).abs() < 1e-4);
    assert_eq!(
        told.text,
        "warning: is how far it can lean before its own weight tips it over. The weight of the part is beside its foot: the center of mass is at (13.5, 10, 36.875), with the part turned the way it prints, and that is 1.5 mm past the edge of what holds it. `print` turns it another way up, `supports` everywhere hold up what reaches out, a `brim` of 9 mm holds it down, or let the foot reach 9 mm further on that side"
    );
    // the brim that it names is enough, and a little less is not. An automatic one may be left out
    // by the slicer
    assert_eq!(outcome(&foot(with_brim(&part, 9.0))), Some(Passed));
    let less = foot(with_brim(&part, 8.0));
    assert_eq!(outcome(&less), Some(Warned));
    assert_says(&less, "a `brim` of 9 mm");
    let automatic = foot(part.with_brim(Brim::Auto).unwrap());
    assert_eq!(outcome(&automatic), Some(Warned));
    assert_says(&automatic, "An automatic brim does not count");
    // supports hold the arm, and upside down the part stands on it
    for supports in [Supports::Everywhere, Supports::FromBed] {
        let held = foot(part.with_supports(supports).unwrap());
        assert_eq!(outcome(&held), Some(Passed));
        assert!(!is_about_weight(&held));
        assert!(held.text.ends_with(
            "Its weight is beside the foot, and the supports that it asks for hold that"
        ));
    }
    let off = foot(part.with_supports(Supports::Off).unwrap());
    assert_eq!(outcome(&off), Some(Warned));
    let upside_down = foot(turned(&part, Affine::turn_x(180.0)));
    assert_eq!(outcome(&upside_down), Some(Passed));
    // the same shape in small does not fall over, as low as it is
    let small = foot(thing(&crane(24.0, 60.0)));
    assert_eq!(outcome(&small), Some(Passed));
    // supports are no answer for a foot that is also too small
    let high = thing(&crane(180.0, 60.0));
    let told = foot(high.clone());
    assert!(is_about_weight(&told) && !told.text.contains("`supports`"));
    assert_says(
        &told,
        ", a `brim` of 22 mm holds it down too, but such a wide one needs much of the bed, or let the foot reach 22 mm further",
    );
    assert_eq!(outcome(&foot(with_brim(&high, 22.0))), Some(Passed));
}

#[test]
fn weight_counts_as_beside_the_foot_only_when_it_is_nearer_to_the_edge_than_to_the_middle() {
    // a pole is tall and nothing else, and an automatic brim answers that
    let pole = thing(&post(5.0, 100.0));
    let told = foot(pole.clone());
    assert_eq!(outcome(&told), Some(Warned));
    assert!(!is_about_weight(&told));
    assert_says(&told, "That is tall for its foot");
    assert_eq!(
        outcome(&foot(pole.with_brim(Brim::Auto).unwrap())),
        Some(Passed)
    );
    // the arm grows until it matters. Up to 30 mm wide, 5 degrees are enough
    for (reach, is_beside) in [
        (24.0, false),
        (29.0, false),
        (31.0, false),
        (40.0, true),
        (50.0, true),
    ] {
        let (stem, arm) = (12.0 * 55.0, reach * 5.0);
        let x = (stem * 6.0 + arm * reach / 2.0) / (stem + arm);
        let z = (stem * 27.5 + arm * 57.5) / (stem + arm);
        let least = if reach > 30.0 { 10.0 } else { 5.0 };
        assert_eq!(12.0 - x < 3.0 && leaning(12.0 - x, z) < least, is_beside);
        let told = foot(thing(&crane(60.0, reach)));
        assert_eq!(is_about_weight(&told), is_beside, "{reach}");
        if is_beside {
            assert!((number(&told).unwrap() - leaning(12.0 - x, z)).abs() < 1e-4);
        }
    }
}

#[test]
fn the_hollows_of_a_part_count_for_its_weight_and_the_hole_in_a_foot_does_not() {
    let tube = |radius| cylinder(radius, 100.0, RoundOptions::default()).unwrap();
    let found = balances(&without(&tube(10.0), &tube(9.0)), 0.0, &[]);
    assert_eq!(found.len(), 1);
    assert!((found[0].margin - 10.0).abs() < 0.05 && !found[0].is_aside);
    let hollow = without(
        &post(20.0, 40.0),
        &span((1.0, 19.0), (1.0, 19.0), (21.0, 39.0)),
    );
    // 16000 mm³ around z = 20 less 5832 mm³ around z = 30
    let up = (16000.0 * 20.0 - 5832.0 * 30.0) / (16000.0 - 5832.0);
    let found = balances(&hollow, 0.0, &[]);
    assert_eq!(found.len(), 1);
    assert!((found[0].middle.z - up).abs() < 1e-6);
    assert!((found[0].degrees - leaning(10.0, up)).abs() < 1e-6);
}

#[test]
fn the_brim_that_the_warning_names_holds_all_loose_pieces() {
    // the low one leans more, and the high one needs the wider brim
    let high = shifted(&crane(84.0, 52.0), 0.0, 60.0, 0.0);
    let pair = thing(&joined(&crane(40.0, 66.0), &high));
    let pair = pair.with_pieces(2).unwrap();
    let told = foot(pair.clone());
    assert_eq!(outcome(&told), Some(Warned));
    let named = |i: &i32| told.text.contains(&format!("a `brim` of {i} mm holds"));
    let wide: Vec<i32> = (0..20).filter(named).collect();
    assert_eq!(wide.len(), 1);
    let held = foot(with_brim(&pair, f64::from(wide[0])));
    assert_eq!(outcome(&held), Some(Passed));
}

#[test]
fn of_loose_pieces_the_one_that_falls_counts_and_colors_of_one_part_stand_together() {
    // a low piece that leans does not hide the tall one, and a firm one does not either
    let low = crane(24.0, 60.0);
    let tall = shifted(&crane(60.0, 60.0), 80.0, 0.0, 0.0);
    let firm = shifted(&post(20.0, 60.0), 200.0, 0.0, 0.0);
    let all = joined(&joined(&low, &tall), &firm);
    let told = foot(thing(&all).with_pieces(3).unwrap());
    assert_eq!(outcome(&told), Some(Warned));
    assert_says(&told, "(93.5, 10, 36.875)");

    let low = body("low", &post(12.0, 30.0), None);
    let high = span((0.0, 40.0), (0.0, 12.0), (30.0, 40.0));
    let two = Part::of_bodies("two", vec![low, body("high", &high, None)]).unwrap();
    let told = foot(two);
    assert_eq!(outcome(&told), Some(Warned));
    // 4320 mm³ at x = 6 and 4800 mm³ at x = 20, where the post ends at 12
    assert_says(&told, "(13.3684, 6, ");
}

#[test]
fn supports_count_only_where_they_stand_on_the_bed() {
    // a sealed hollow in the post gets supports that stand on the part, and the arm still has its
    // own
    let hollow = without(
        &crane(60.0, 60.0),
        &span((5.0, 7.0), (5.0, 7.0), (20.0, 22.0)),
    );
    for supports in [Supports::Everywhere, Supports::FromBed] {
        let told = foot(thing(&hollow).with_supports(supports).unwrap());
        assert_eq!(outcome(&told), Some(Passed));
    }
    // a leaning post whose only overhang is the ceiling of a pocket, over the part itself
    let side = [(0.0, 0.0), (12.0, 0.0), (72.0, 100.0), (60.0, 100.0)];
    let leaning_post = prism(&side, 20.0).moved(Affine::turn_x(90.0)).unwrap();
    let room = span((49.0, 53.0), (-21.0, -5.0), (70.0, 80.0));
    let pocket = without(&leaning_post, &room);
    assert!(pocket.overhang(overhang_angle(&Printer::unmeasured())) > 1.0);
    assert!(
        pocket
            .held_from_bed(overhang_angle(&Printer::unmeasured()))
            .is_empty()
    );
    let pocket = thing(&pocket);
    for p in [
        pocket.clone(),
        pocket.with_supports(Supports::Everywhere).unwrap(),
        pocket.with_supports(Supports::FromBed).unwrap(),
    ] {
        let told = foot(p);
        assert_eq!(outcome(&told), Some(Warned));
        assert!(is_about_weight(&told) && !told.text.contains("`supports`"));
    }
}

#[test]
fn bodies_of_a_part_that_stand_apart_do_not_hold_each_other() {
    let block = shifted(&post(20.0, 60.0), 100.0, 0.0, 0.0);
    let bodies = vec![
        body("arm", &crane(60.0, 60.0), None),
        body("block", &block, None),
    ];
    let pair = Part::of_bodies("pair", bodies).unwrap();
    let told = foot(pair.with_pieces(2).unwrap());
    assert_eq!(outcome(&told), Some(Warned));
    assert_says(&told, "(13.5, 10, 36.875)");
}
