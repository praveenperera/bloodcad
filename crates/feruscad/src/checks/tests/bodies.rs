//! Parts of several bodies, each of which is in a file of its own

use feruscad_units::Clearance;

use super::super::Outcome::{Failed, Passed};
use super::*;
use crate::{Color, FaultCode, PartGap};

/// A part whose first body is white and whose second one is red
fn of_two(name: &str, first: (&str, Solid), second: (&str, Solid)) -> Part {
    let ink = |slot, name, color| Filament::new(slot, name, color).unwrap();
    let white = ink(1, "PLA white", Color::rgb(255, 255, 255));
    let red = ink(2, "PLA red", Color::rgb(200, 20, 20));
    let bodies = vec![
        body(first.0, &first.1, Some(&white)),
        body(second.0, &second.1, Some(&red)),
    ];
    Part::of_bodies(name, bodies).unwrap()
}

#[test]
fn bodies_of_a_part_that_share_material_are_told_with_both_names_and_may_touch() {
    let tower = |deep: f64| {
        let low = cube(20.0, 20.0, 5.0, v3(0.0, 0.0, 2.5));
        let high = cube(10.0, 10.0, 5.0, v3(0.0, 0.0, 7.5 - deep));
        let part = of_two("tower", ("low", low), ("high", high));
        of(Subject::Overlap, answers(vec![part]))
    };
    let touching = tower(0.0);
    assert_eq!(touching.len(), 1);
    assert_is(&touching[0], Subject::Overlap, Passed, 0.0);
    // two proofs that share no code, and the one with the kernel knows the volume
    let sunk = tower(0.5);
    assert_eq!(sunk.len(), 2);
    for told in &sunk {
        assert_eq!(outcome(told), Some(Failed), "{told}");
        assert_says(told, "\"low\"");
        assert_says(told, "\"high\"");
    }
    assert_says(&sunk[1], "shares 50 mm3");
}

#[test]
fn bodies_that_a_file_would_join_do_not_count_as_separate() {
    for (gap, wanted, came) in [
        (0.000_03, 2, Failed),
        (0.000_03, 1, Failed),
        (0.4, 2, Passed),
    ] {
        let block = |x: f64| span((x, x + 10.0), (0.0, 10.0), (0.0, 3.0));
        let (left, right) = (block(1024.0), block(1034.0 + gap));
        let pair = of_two("pair", ("left", left), ("right", right));
        let told = look(Subject::Bodies, pair.with_pieces(wanted).unwrap());
        assert_eq!(outcome(&told), Some(came), "{told}");
        assert_eq!(
            told.text.contains("Gaps under 0.001 mm close in a file"),
            came == Failed,
            "{told}"
        );
    }
}

#[test]
fn a_gap_between_parts_of_several_bodies_is_measured_as_the_files_round_it() {
    let halves = |name: &str, x: f64| {
        let half = |x: f64| span((x, x + 5.0), (0.0, 10.0), (0.0, 3.0));
        of_two(name, ("first", half(x)), ("second", half(x + 5.0)))
    };
    let exact = |x| Clearance::new(mm(x)).unwrap();
    // from 65536 on a file only holds every 0.0078 mm, so 0.03 mm become 0.03125 mm
    for (gap, came) in [(0.03, Failed), (0.031_25, Passed)] {
        let parts = [halves("left", 65526.0), halves("right", 65536.0 + gap)];
        let fit = PartFit::clearance(&parts[0], &parts[1], exact(gap)).unwrap();
        let fit = fit.within(exact(0.0001)).unwrap();
        let all = answers_with(&Printer::unmeasured(), parts.to_vec(), vec![fit]);
        let told = of(Subject::Clearance, all);
        assert_eq!(told.len(), 1);
        assert_is(&told[0], Subject::Clearance, came, 0.031_25);
    }
}

#[test]
fn a_definite_overlap_outweighs_contact_on_several_sides_in_either_order() {
    let sleeve = without(
        &post(10.0, 10.0),
        &shifted(&post(4.0, 12.0), 3.0, 3.0, -1.0),
    );
    let plug = shifted(&post(4.0, 10.0), 3.0, 3.0, 0.0);
    let pin = shifted(&post(1.0, 10.0), 1.0, 1.0, 0.0);
    let gap = |insert| {
        let parts = vec![part("sleeve", &sleeve), insert];
        Design::new(&Printer::unmeasured(), parts, vec![], vec![])
            .unwrap()
            .part_gap("sleeve", "insert")
    };
    assert_eq!(
        gap(part("insert", &plug)).unwrap_err().code,
        FaultCode::Undecided
    );
    let plug = ("plug", plug);
    let pin = ("pin", pin);
    assert_eq!(
        gap(of_two("insert", plug.clone(), pin.clone())).unwrap(),
        PartGap::Overlap
    );
    assert_eq!(gap(of_two("insert", pin, plug)).unwrap(), PartGap::Overlap);
}
