//! The two proofs of the triangles in a file, of which neither excuses the other

use bloodcad_kernel::{Mesh as Triangles, ORIGIN, ShapeErrorKind};

use super::super::Outcome::{Failed, Passed};
use super::super::file::judged;
use super::*;
use crate::print::Mesh;

/// An STL file of several blocks, as some other program could write it
fn stl(blocks: &[Solid]) -> Vec<u8> {
    let files: Vec<Vec<u8>> = blocks
        .iter()
        .map(|s| Mesh::of(s).unwrap().to_stl())
        .collect();
    let count = blocks
        .iter()
        .map(|s| s.triangle_count() as u32)
        .sum::<u32>();
    let mut all = files[0][..80].to_vec();
    all.extend(count.to_le_bytes());
    files.iter().for_each(|f| all.extend(&f[84..]));
    all
}

/// What the judge says about triangles
fn told(file: &[u8]) -> [(Subject, Option<Outcome>); 2] {
    let block = thing(&cube(1.0, 1.0, 1.0, ORIGIN));
    let design = Design::new(&Printer::unmeasured(), vec![block], vec![], vec![]).unwrap();
    let mut answers = Vec::new();
    assert!(judged(
        file,
        &design.piece_set().pieces[0],
        "",
        &mut answers
    ));
    assert_eq!(answers.len(), 2);
    [0, 1].map(|i| (answers[i].subject, outcome(&answers[i])))
}

#[test]
fn triangles_that_only_the_kernel_finds_faulty_are_refused() {
    // a block inside of another one. To the judge both are sound bodies, and to the kernel the inner
    // one is a hollow that faces the wrong way
    let blocks = [cube(10.0, 10.0, 10.0, ORIGIN), cube(4.0, 4.0, 4.0, ORIGIN)];
    let sound = [
        (Subject::Closed, Some(Passed)),
        (Subject::Crossing, Some(Passed)),
    ];
    assert_eq!(told(&stl(&blocks)), sound);
    // no part can hold what is no solid, so nothing gets as far as a file
    let places: Vec<[V3; 3]> = blocks.iter().flat_map(Solid::places).collect();
    let refused = Triangles::from_places(&places).unwrap().to_solid();
    assert_eq!(refused.unwrap_err().kind, ShapeErrorKind::InsideOut);
}

#[test]
fn triangles_that_only_the_judge_finds_faulty_are_refused() {
    let one = cube(10.0, 10.0, 10.0, ORIGIN);
    let both = stl(&[one.clone(), shifted(&one, 5.0, 5.0, 5.0)]);
    // the part itself is sound, and only the triangles of its file are not
    assert_eq!(
        told(&both),
        [
            (Subject::Closed, Some(Passed)),
            (Subject::Crossing, Some(Failed))
        ]
    );
    // without its last triangle, a block has three open edges
    let mut open = stl(&[one]);
    open.truncate(84 + 11 * 50);
    open[80] = 11;
    assert_eq!(told(&open)[0], (Subject::Closed, Some(Failed)));
}
