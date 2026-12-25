//! The cases of this folder on the real checker and the real machine

use std::process::Command;

/// Runs the program with words and gives back what it said, if it is content
fn is_content(words: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_semantics"))
        .args(words)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("the program runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn programs_do_what_the_core_says() {
    is_content(&["cases", "cases/programs.fcad"]);
}

#[test]
fn a_failure_that_nobody_reads_is_refused() {
    is_content(&["cases", "cases/refused.fcad"]);
}

#[test]
fn what_can_get_lost_is_what_the_proof_leaves_out() {
    is_content(&["cases", "cases/limits.fcad"]);
}

#[test]
fn functions_are_the_ones_that_have_a_model() {
    is_content(&["stamps"]);
}

#[test]
fn requirements_reach_the_report_and_the_files() {
    is_content(&["designs", "--count", "60"]);
}

#[test]
fn values_at_the_ends_of_a_range_are_in_it() {
    is_content(&["ranges", "--count", "60"]);
}

#[test]
fn the_usual_look_keeps_meaning_and_comments() {
    is_content(&[
        "looks",
        "cases/programs.fcad",
        "../../../models",
        "--count",
        "80",
    ]);
}

#[test]
fn each_run_says_the_same_with_any_number_of_threads() {
    is_content(&[
        "cases",
        "../../../models",
        "../../../models/ladder",
        "cases/ends-edits.fcad",
        "cases/refused.fcad",
        "--times",
        "5",
    ]);
}

#[test]
fn a_lost_requirement_is_told() {
    is_content(&["cases", "cases/lost-requirements.fcad"]);
}

#[test]
fn a_requirement_on_an_earlier_shape_is_told() {
    is_content(&["cases", "cases/earlier-shapes.fcad"]);
}

#[test]
fn a_lost_failure_is_told() {
    is_content(&["cases", "cases/lost-failures.fcad"]);
}

#[test]
fn a_bare_underscore_gives_nothing_up() {
    is_content(&["cases", "cases/given-up.fcad"]);
}

#[test]
fn a_failure_that_no_step_of_the_run_reads_is_told() {
    is_content(&["cases", "cases/unmarked.fcad"]);
}

#[test]
fn a_model_that_loses_nothing_is_accepted() {
    is_content(&["cases", "cases/kept.fcad"]);
}

#[test]
fn a_failed_try_leaves_nothing_behind() {
    is_content(&["cases", "cases/failed-tries.fcad"]);
}

#[test]
fn arguments_go_where_the_text_says() {
    is_content(&["cases", "cases/arguments.fcad"]);
}

#[test]
fn many_requirements_take_no_longer_than_the_limit() {
    is_content(&["cases", "cases/many-limits.fcad"]);
}

#[test]
fn a_failure_without_an_answer_is_told_at_the_end() {
    is_content(&["cases", "cases/marks.fcad"]);
}

#[test]
fn the_end_tells_what_the_model_of_the_marks_says() {
    is_content(&["cases", "cases/random-marks.fcad"]);
}

#[test]
fn a_long_look_at_shared_lists_ends_with_the_time() {
    is_content(&["cases", "cases/shared-lists.fcad"]);
}

#[test]
fn a_value_at_the_end_of_its_range_is_taken() {
    is_content(&["cases", "cases/range-ends.fcad"]);
}

#[test]
fn copies_of_a_large_value_are_paid_for() {
    is_content(&["cases", "cases/memory.fcad"]);
}

#[test]
#[ignore = "open: a time that ends during the checks makes them panic in two places"]
fn a_time_that_ends_during_the_checks_is_told() {
    is_content(&["stops", "cases/ended.fcad", "--seconds", "10"]);
}

#[test]
#[ignore = "open: the checks panic on some of the ends, and nobody has counted yet for the builds"]
fn a_time_that_ends_anywhere_is_told() {
    is_content(&[
        "stops",
        "cases/ends.fcad",
        "cases/ends-edits.fcad",
        "--seconds",
        "2",
    ]);
}

#[test]
#[ignore = "open: answers about one part share a name, so one exception opens several of them"]
fn each_answer_has_a_name_of_its_own() {
    is_content(&[
        "names",
        "cases/shared-names.fcad",
        "../../../models",
        "../../../models/ladder",
    ]);
}

#[test]
#[ignore = "open: two limits of one kind are taken, and the answers about several bodies share a name"]
fn a_question_has_one_answer() {
    is_content(&["cases", "cases/shared-names.fcad"]);
}

#[test]
fn each_run_tells_the_same_errors() {
    is_content(&["cases", "cases/one-order.fcad", "--times", "24"]);
}

#[test]
#[ignore = "open: `check` accepts a piece of a split part with the name of another part, and `export` refuses it"]
fn a_piece_with_the_name_of_a_part_is_told() {
    is_content(&["cases", "cases/piece-names.fcad"]);
}
