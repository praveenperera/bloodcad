//! Turns of single pieces, beside the common one

use crate::report::Basis;

use feruscad_units::Angle;

use crate::fault::FaultCode;
use crate::joint::{Joint, Pins, Seam};
use crate::part::Part;
use crate::piece::PieceSet;
use crate::place::{Direction, Move, Plane};
use crate::printer::Printer;
use crate::relief::Relief;
use crate::report::{Subject, Verdict};
use crate::solid::Solid;
use crate::{Design, FaceName, Point3, mm};

/// A bar of 300 x 20 x 10 mm that seams cut into even pieces
fn bar(pieces: u32, joint: &Joint) -> Part {
    let solid = Solid::block(mm(300.0), mm(20.0), mm(10.0), Point3::ORIGIN).unwrap();
    let solid = solid.named("bar").unwrap();
    let seams = (1..pieces).map(|i| {
        let x = 300.0 * f64::from(i) / f64::from(pieces) - 150.0;
        let at = Point3::new(mm(x), mm(0.0), mm(0.0));
        let plane = Plane::facing(at, Direction::X).unwrap();
        Seam::new(plane, *joint).unwrap()
    });
    Part::split("bar", &solid, seams.collect()).unwrap()
}

fn turn(degrees: f64) -> Move {
    Move::turn(Angle::degrees(degrees), Direction::X)
}

fn cut(part: &Part) -> PieceSet {
    let design = Design::new(&Printer::unmeasured(), vec![part.clone()], vec![], vec![]);
    design.unwrap().piece_set()
}

fn assert_heights(part: &Part, wanted: &[f64]) {
    let made = cut(part);
    let failed = made.answers.iter().find(|a| a.verdict.is_open());
    assert!(failed.is_none(), "{failed:?}");
    let heights = made.pieces.iter().map(|p| p.lying.bounds().size().z);
    let heights: Vec<f64> = heights.collect();
    assert_eq!(heights.len(), wanted.len(), "{heights:?}");
    let is_near = |(a, b): (&f64, &f64)| (a - b).abs() < 1e-9;
    assert!(heights.iter().zip(wanted).all(is_near), "{heights:?}");
}

#[test]
fn a_turn_of_a_piece_counts_in_place_of_the_common_one() {
    let bar = bar(2, &Joint::Flat);
    let side = FaceName::feature("bar").side(0, 4);
    let bed = bar.with_bed(&side).unwrap();
    let print = bar.with_print(turn(90.0)).unwrap();
    for common in [bed, print] {
        assert_heights(&common, &[20.0, 20.0]);
        // the second piece has a turn of its own, and lies as it was modeled
        let own = common.with_prints(vec![turn(90.0), Move::NONE]).unwrap();
        assert_heights(&own, &[20.0, 10.0]);
        // pieces after the last turn print as the others do
        let first = common.with_prints(vec![Move::NONE]).unwrap();
        assert_heights(&first, &[10.0, 20.0]);
        // the last call counts, and the order of the two wishes does not matter
        assert_heights(&own.with_prints(vec![]).unwrap(), &[20.0, 20.0]);
    }
    let late = bar.with_prints(vec![Move::NONE]).unwrap();
    assert_heights(&late.with_bed(&side).unwrap(), &[10.0, 20.0]);
}

#[test]
fn a_piece_without_the_face_for_the_bed_can_have_a_turn() {
    // only the last piece has this end of the bar
    let end = FaceName::feature("bar").side(1, 4);
    let on_end = bar(2, &Joint::Flat).with_bed(&end).unwrap();
    assert!(cut(&on_end).pieces.is_empty());
    let own = on_end.with_prints(vec![Move::NONE]).unwrap();
    assert_heights(&own, &[10.0, 150.0]);
}

#[test]
fn a_turn_changes_neither_the_finished_object_nor_loose_pins() {
    let joint = Joint::Pins(Pins {
        diameter: mm(4.0),
        depth: mm(8.0),
        count: 1,
        ..Pins::default()
    });
    let bar = bar(3, &joint);
    let turned = bar.with_prints(vec![turn(90.0); 3]).unwrap();
    let (plain, turned) = (cut(&bar), cut(&turned));
    assert_eq!(plain.pieces.len(), 5);
    assert_eq!(plain.fits.len(), turned.fits.len());
    for (a, b) in plain.pieces.iter().zip(&turned.pieces) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.placed.bounds(), b.placed.bounds());
        let is_pin = a.name.as_str().contains("pin");
        assert_eq!(a.lying.bounds() == b.lying.bounds(), is_pin, "{}", a.name);
    }
}

#[test]
fn turns_that_would_do_nothing_or_change_the_shape_are_refused() {
    let bar = bar(2, &Joint::Flat);
    // only the cut tells how many pieces there are
    let three = bar.with_prints(vec![turn(90.0); 3]).unwrap();
    let made = cut(&three);
    assert!(made.pieces.is_empty());
    let [answer] = &made.answers[..] else {
        panic!("{:?}", made.answers);
    };
    assert_eq!(
        (answer.subject, answer.verdict),
        (Subject::Pieces, Verdict::Fails(Basis::Exhaustive))
    );
    let told = "it has turns for 3 pieces, and its seams give 2, so some would do nothing";
    assert!(answer.text.contains(told), "{}", answer.text);

    let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
    let whole = Part::split("whole", &solid, vec![]).unwrap();
    let refused = whole.with_prints(vec![turn(90.0)]).unwrap_err();
    assert_eq!(refused.code, FaultCode::BadOptions);
    assert_eq!(
        refused.reason,
        "only the pieces of a split part have turns of their own"
    );
    assert!(whole.with_prints(vec![]).is_ok());

    let wide = Move::stretch(2.0, 1.0, 1.0, Point3::ORIGIN);
    let refused = bar.with_prints(vec![Move::NONE, wide]).unwrap_err();
    assert_eq!(refused.code, FaultCode::BadOptions);
    assert!(
        refused.reason.contains("may only turn and move"),
        "{refused}"
    );
}

#[test]
fn a_relief_goes_around_each_piece_the_way_it_lies() {
    let bar = bar(2, &Joint::Flat).with_prints(vec![turn(90.0)]).unwrap();
    let made = cut(&bar.with_relief(Relief::By(mm(0.5))).unwrap());
    // the first one stands on a side of 150 x 10 mm, and the other one lies on 150 x 20 mm
    for (piece, deep) in made.pieces.iter().zip([10.0, 20.0]) {
        let step = 0.2 * (150.0 * deep - 149.0 * (deep - 1.0));
        let lost = 30_000.0 - piece.lying.volume();
        assert!((lost - step).abs() < 1e-6, "{}: {lost}", piece.name);
    }
}
