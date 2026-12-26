//! How a part stands, and which overhangs supports answer

use feruscad_kernel::{Affine, ORIGIN, RoundOptions, Solid, cylinder};
use feruscad_units::Area;

use super::super::Outcome::{Failed, Passed, Warned};
use super::*;
use crate::part::{Brim, Supports};

fn foot(p: Part) -> Answer {
    look(Subject::Foot, p)
}

#[test]
fn a_tall_part_on_a_small_foot_is_warned_about_until_it_asks_for_a_brim() {
    // a square foot of 15 mm holds up to 15 * 15 * 15 * 0.11785 / 3 = 132.6 mm of height, and a
    // part up to 5 times as high as its foot is wide does not tip
    for (side, height, came) in [
        (15.0, 132.0, Passed),
        (15.0, 133.0, Warned),
        (4.0, 20.0, Passed),
        (4.0, 20.1, Warned),
    ] {
        assert_is(&foot(thing(&post(side, height))), Subject::Foot, came, side);
    }
    let tall = thing(&post(5.0, 100.0));
    let told = foot(tall.clone());
    // the cube root of 100 * 3 / 0.11785
    assert_eq!(least(&told), Some(13.65));
    assert_eq!(
        told.text,
        "warning: wide is the square foot that would hold as well as what lies on the bed, inside 5 x 5 x 0 mm around (2.5, 2.5, 0), with the part turned the way it prints. The part is 100 mm high. That is tall for its foot, so it may come loose or tip over while it prints. `print` lays it down, and a `brim`, automatic or 5 mm wide, holds it on the bed"
    );
    // turned on the bed, the weakest side is still the same
    for degrees in [17.0, 45.0] {
        let told = foot(turned(&tall, Affine::turn_z(degrees)));
        assert!((number(&told).unwrap() - 5.0).abs() < 0.01);
    }
    for brim in [Brim::Auto, Brim::Width(mm(4.0))] {
        let told = foot(tall.with_brim(brim).unwrap());
        assert_eq!((outcome(&told), told.limits), (Some(Passed), None));
    }
    let bare = foot(tall.with_brim(Brim::Off).unwrap());
    assert_eq!(outcome(&bare), Some(Warned));

    // a thin wall holds as little as a small post: 100 x 2 mm of foot has 66.7 mm³
    let wall = span((0.0, 100.0), (0.0, 2.0), (0.0, 200.0));
    let thin = foot(thing(&wall));
    assert_eq!(outcome(&thin), Some(Warned));
    assert!((number(&thin).unwrap() - 8.2697).abs() < 1e-3);
    // bent around, the same wall stands by itself
    let tube = |radius| cylinder(radius, 200.0, RoundOptions::default()).unwrap();
    let bent = without(&tube(17.0), &tube(15.0));
    assert_eq!(outcome(&foot(thing(&bent))), Some(Passed));
}

#[test]
fn of_several_pieces_the_one_that_stands_worst_counts() {
    let both = joined(
        &post(20.0, 80.0),
        &shifted(&post(4.0, 60.0), 30.0, 0.0, 0.0),
    );
    let told = foot(thing(&both).with_pieces(2).unwrap());
    assert_is(&told, Subject::Foot, Warned, 4.0);
    assert_says(&told, "around (32, 2, 0)");
    assert_says(&told, "60 mm high");
    // the arm hangs over, and only the post stands
    let arm = span((0.0, 60.0), (0.0, 12.0), (55.0, 60.0));
    let crane = thing(&joined(&post(12.0, 60.0), &arm));
    let held = foot(crane.with_supports(Supports::Everywhere).unwrap());
    assert_is(&held, Subject::Foot, Passed, 12.0);
}

fn top() -> Solid {
    span((-40.0, 20.0), (-10.0, 10.0), (30.0, 35.0))
}

/// A plate with a post, and a larger plate on top. Half of the upper one is over the lower one
fn wide_top() -> Solid {
    let base = span((-10.0, 20.0), (-10.0, 10.0), (0.0, 5.0));
    let stem = span((-5.0, 5.0), (-5.0, 5.0), (4.0, 30.0));
    joined(&joined(&base, &stem), &top())
}

#[test]
fn supports_answer_an_overhang_but_not_where_they_cannot_stand() {
    let over = |p: Part| look(Subject::Overhang, p);
    // the lower side of the top without the post, of which 30 x 20 mm less the post lies over the
    // foot
    let hangs = 60.0 * 20.0 - 100.0;
    let table = thing(&wide_top());
    let said = over(table.clone());
    assert_is(&said, Subject::Overhang, Warned, hangs);
    assert_eq!(most(&said), Some(1.0));
    assert_says(&said, "`supports` turns them on in the 3MF file");
    let everywhere = over(table.with_supports(Supports::Everywhere).unwrap());
    assert_is(&everywhere, Subject::Overhang, Passed, hangs);
    assert_eq!(everywhere.limits, None);
    let from_bed = over(table.with_supports(Supports::FromBed).unwrap());
    assert_is(&from_bed, Subject::Overhang, Warned, hangs);
    assert_says(
        &from_bed,
        "supports from the bed only, which cannot stand below 499.5 mm2 with the part under them. `supports` everywhere lets",
    );

    // without the foot, all of it is over the bed
    let stem = span((-5.0, 5.0), (-5.0, 5.0), (0.0, 30.0));
    let bare = thing(&joined(&stem, &top()));
    let from_bed = over(bare.with_supports(Supports::FromBed).unwrap());
    assert_eq!(outcome(&from_bed), Some(Passed));
    let off = over(bare.with_supports(Supports::Off).unwrap());
    assert_eq!(off.text, over(bare.clone()).text);
    // a limit of the model holds with supports too
    let limited = bare.with_supports(Supports::Everywhere).unwrap();
    let limited = over(limited.with_most_overhang(Area::mm2(100.0)).unwrap());
    assert_is(&limited, Subject::Overhang, Failed, hangs);
}

#[test]
fn a_part_that_has_no_faults_has_a_foot_with_a_place() {
    let told = foot(thing(&cube(10.0, 10.0, 10.0, ORIGIN)));
    assert_eq!(told.place, Some(crate::Point3::ORIGIN));
    assert_is(&told, Subject::Foot, Passed, 10.0);
}
