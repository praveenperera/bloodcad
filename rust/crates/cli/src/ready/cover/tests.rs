use bloodcad_check::Point;

use super::{Findings, Placed, left_out};
use crate::ready::gcode::{Layer, Line};

/// A block with its corner at 20, 20 on the bed
fn block(size: [f64; 3], slot: u32) -> Placed {
    let corner = |n: usize| {
        let at = |axis: usize, from: f64| from + if n >> axis & 1 == 1 { size[axis] } else { 0.0 };
        Point::new(at(0, 20.0), at(1, 20.0), at(2, 0.0))
    };
    let faces = [
        [0, 2, 1],
        [1, 2, 3],
        [4, 5, 6],
        [5, 7, 6],
        [0, 1, 4],
        [1, 5, 4],
        [2, 6, 3],
        [3, 6, 7],
        [0, 4, 2],
        [2, 4, 6],
        [1, 3, 5],
        [3, 7, 5],
    ];
    Placed {
        name: "plate".into(),
        slot,
        paint: Vec::new(),
        triangles: faces.map(|own: [usize; 3]| own.map(corner)).into(),
    }
}

/// Layers of 0.2 mm full of lines along x, but for those that `is_there` leaves out by their layer and their y over the corner
fn layers(size: [f64; 3], is_there: impl Fn(usize, f64) -> bool) -> Vec<Layer> {
    let count = (size[2] / 0.2_f64).round() as usize;
    let layer = |n: usize| {
        let rows = (size[1] / 0.4_f64).round() as usize;
        let ys = (0..rows).map(|row| (row as f64 + 0.5) * 0.4);
        let lines = ys.filter(|&y| is_there(n, y)).map(|y| Line {
            from: [20.2, 20.0 + y],
            to: [19.8 + size[0], 20.0 + y],
            width: 0.44,
            height: 0.2,
            is_over_air: false,
            slot: 1,
        });
        Layer {
            top: (n + 1) as f64 * 0.2,
            height: 0.2,
            lines: lines.collect(),
        }
    };
    (0..count).map(layer).collect()
}

const SIZE: [f64; 3] = [20.0, 12.0, 1.0];

#[test]
fn a_body_that_is_printed_everywhere_has_nothing_to_tell() {
    let found = left_out(&[block(SIZE, 1)], &layers(SIZE, |_, _| true), false);
    assert_eq!(found, Findings::default());
}

#[test]
fn a_strip_without_plastic_is_a_problem_with_its_first_layer() {
    let printed = layers(SIZE, |layer, y| layer < 2 || !(4.0..6.0).contains(&y));
    let found = left_out(&[block(SIZE, 1)], &printed, false);
    assert_eq!(
        found.problems,
        ["plate is left out by filament 1 in 3 of 5 layers, first at z = 0.6"]
    );
}

#[test]
fn layers_that_the_slicer_skips_are_missing_too() {
    let mut printed = layers(SIZE, |_, _| true);
    printed.truncate(3);
    let found = left_out(&[block(SIZE, 1)], &printed, false);
    assert_eq!(
        found.problems,
        ["plate is left out by filament 1 in 2 of 5 layers, first at z = 0.8"]
    );
    // no layer at all is no reason to be content
    let found = left_out(&[block(SIZE, 1)], &[], false);
    assert_eq!(
        found.problems,
        ["plate is left out by filament 1 in 5 of 5 layers, first at z = 0.2"]
    );
}

#[test]
fn a_sliver_in_one_layer_is_a_note_and_in_two_a_problem() {
    // wide lines leave less than 0.3 mm where one of them is missing
    let with_gap = |is_there: &dyn Fn(usize) -> bool| {
        let mut all = layers(SIZE, |layer, y| is_there(layer) || !(4.0..4.4).contains(&y));
        for line in all.iter_mut().flat_map(|own| &mut own.lines) {
            line.width = 0.52;
        }
        all
    };
    let found = left_out(&[block(SIZE, 1)], &with_gap(&|layer| layer != 2), false);
    assert_eq!(found.problems, [""; 0]);
    assert_eq!(found.notes.len(), 1);
    assert!(
        found.notes[0].starts_with(
            "plate has a sliver narrower than a line, which is not printed, in a single layer at z = 0.6. "
        ),
        "{found:?}"
    );
    let found = left_out(
        &[block(SIZE, 1)],
        &with_gap(&|layer| !(2..4).contains(&layer)),
        false,
    );
    assert_eq!(
        found.problems,
        ["plate is left out by filament 1 in 2 of 5 layers, first at z = 0.6"]
    );
}

#[test]
fn plastic_of_another_filament_does_not_count() {
    let printed = layers(SIZE, |_, _| true);
    let found = left_out(&[block(SIZE, 2)], &printed, false);
    assert_eq!(
        found.problems,
        ["plate is left out by filament 2 in 5 of 5 layers, first at z = 0.2"]
    );
    let painted = Placed {
        paint: vec![3, 3],
        ..block(SIZE, 1)
    };
    let found = left_out(&[painted], &printed, false);
    assert_eq!(
        found.problems,
        ["plate has faces in filament 3, which prints nothing"]
    );
}

#[test]
fn what_nobody_can_tell_is_a_problem() {
    let found = left_out(
        &[block([3000.0, 3000.0, 1.0], 1)],
        &layers(SIZE, |_, _| true),
        false,
    );
    assert!(found.problems[0].contains("nobody can tell"), "{found:?}");
    let sheet = [20.0, 12.0, 0.02];
    let found = left_out(&[block(sheet, 1)], &layers(SIZE, |_, _| true), false);
    assert_eq!(found.problems, ["plate is too low for a layer"]);
}

#[test]
fn a_part_on_a_raft_stands_higher() {
    let mut printed = layers(SIZE, |_, _| true);
    for layer in &mut printed {
        layer.top += 0.7;
    }
    let found = left_out(&[block(SIZE, 1)], &printed, true);
    assert_eq!(found, Findings::default());
}
