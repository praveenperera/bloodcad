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
fn parts_from_joined_halves_change_like_whole_ones() {
    all_right(Edited::DialsFromHalves, 15, 15);
    all_right(Edited::SoftFromHalves, 10, 8);
    all_right(Edited::WorkshopFromHalves, 20, 8);
}

#[test]
fn edits_that_are_hard_to_judge_are_judged() {
    let hard = [
        // holes with a round floor that move, and one that gets wider
        (Edited::Workshop, vec![65, 168, 290, 378, 391]),
        // a wide boss moves, and the holes in it stay
        (Edited::Workshop, vec![112, 314]),
        // a bevel beside a wall too short for it to be a chamfer
        (Edited::Workshop, vec![199, 359]),
        // the middle of a round is told somewhere else after the way back
        (Edited::Workshop, vec![216, 250, 263]),
        // heads that move, and round walls that get wider as a whole
        (Edited::Workshop, vec![10038, 10765, 11233, 10181, 10596]),
        // pins and cores that stay where they stand when the hole around them moves
        (Edited::Workshop, vec![20445, 21422]),
        // holes of one drill, of which one changes
        (Edited::Workshop, vec![20642]),
        // a slanted end that meets its wall farther on
        (Edited::Workshop, vec![21424]),
        (Edited::WorkshopFromFile, vec![20114, 21092]),
        // flat ends of a round boss that are pushed
        (Edited::Workshop, vec![10147, 10292, 10354]),
        // holes with a slanted end, and one that crosses another
        (Edited::Workshop, vec![10294, 10640, 10261]),
        // two bosses that start at one place
        (Edited::Workshop, vec![10667]),
        // a bevel wide enough to be a cone stays where it is
        (Edited::Soft, vec![126, 130, 220, 274, 345]),
        // a wall that gets wider keeps its facets
        (Edited::Dials, vec![10133, 11159]),
        // a pocket that gets very shallow
        (Edited::Soft, vec![10229, 11036]),
    ];
    for (family, seeds) in hard {
        for seed in seeds {
            let EditedVerdict::Judged(found) = edited_judge(family, seed) else {
                panic!("no edit of {} {seed}", family.name());
            };
            assert_eq!(found.faults, [""; 0], "{} {seed}", family.name());
        }
    }
}

#[test]
fn tools_take_and_leave_what_they_say() {
    all_right(Edited::Tools, 30, 24);
}

#[test]
fn every_slope_of_a_roof_rises_from_one_side() {
    all_right(Edited::Roofs, 60, 55);
}
