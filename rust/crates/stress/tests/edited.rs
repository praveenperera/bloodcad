//! Random edits of features, against the part that has the new size from the start and by points

use bloodcad_stress::edited::{Edited, EditedVerdict, edited_judge};

/// Judges the first seeds of a family, of which this many at least have to come out
#[track_caller]
fn all_right(family: Edited, seeds: u64, least: usize) {
    let mut done = 0;
    for seed in 1..=seeds {
        let name = family.name();
        if let EditedVerdict::Judged(found) = edited_judge(family, seed) {
            assert_eq!(found.faults, [""; 0], "{name} {seed}");
            done += 1;
        }
    }
    assert!(done >= least, "only {done} of {seeds} edits");
}

#[test]
fn a_plate_with_another_size_is_the_plate_built_with_it() {
    all_right(Edited::Dials, 30, 30);
    all_right(Edited::DialsFromFile, 15, 15);
}

#[test]
fn rounds_and_chamfers_go_along_with_an_edit() {
    all_right(Edited::Soft, 20, 18);
    all_right(Edited::SoftFromFile, 10, 8);
}

#[test]
fn parts_from_a_workshop_change_only_where_they_should() {
    all_right(Edited::Workshop, 30, 15);
    all_right(Edited::WorkshopFromFile, 15, 6);
}

#[test]
fn tools_take_and_leave_what_they_say() {
    all_right(Edited::Tools, 30, 24);
}

#[test]
fn every_slope_of_a_roof_rises_from_one_side() {
    all_right(Edited::Roofs, 60, 55);
}
