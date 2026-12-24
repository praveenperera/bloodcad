//! The two proofs of the triangles in a file, of which neither excuses the other

use bloodcad_check::{
    self as check, InsideOut, Limits as Reads, Pairs, Point, Unchecked, read_bytes,
};
use bloodcad_kernel::{Mesh as Triangles, ORIGIN, ShapeErrorKind};

use super::super::Outcome::{Failed, Passed};
use super::super::file::{Filed, closed, crossing, judged};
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
    assert!(judged(file, &design.assembly().pieces[0], "", &mut answers));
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

/// Every answer to one question of the judge, with `found` for what it can find
fn every<F: Copy>(found: &[F]) -> Vec<check::Answer<F>> {
    let why = [Unchecked::Open, Unchecked::TooMuchContact, Unchecked::Sides];
    let found = found.iter().map(|&f| check::Answer::Found(f));
    let unknown = why.into_iter().map(check::Answer::NotChecked);
    [check::Answer::Passed]
        .into_iter()
        .chain(found)
        .chain(unknown)
        .collect()
}

/// A verdict holds when all three questions passed and in no other case, and fails only when
/// something was found
fn assert_honest<A, B, C>(
    verdict: Verdict,
    a: &check::Answer<A>,
    b: &check::Answer<B>,
    c: &check::Answer<C>,
) {
    let passed = a.has_passed() && b.has_passed() && c.has_passed();
    assert_eq!(verdict == Verdict::Holds, passed);
    let found = a.found().is_some() || b.found().is_some() || c.found().is_some();
    assert!(found || verdict != Verdict::Fails);
}

/// These are all combinations there are, but for how many of something were found
#[test]
fn what_the_judge_does_not_know_never_passes() {
    let block = thing(&cube(1.0, 1.0, 1.0, ORIGIN));
    let design = Design::new(&Printer::unmeasured(), vec![block], vec![], vec![]).unwrap();
    let piece = &design.assembly().pieces[0];
    let file = stl(&[cube(1.0, 1.0, 1.0, ORIGIN)]);
    let sound = read_bytes(&file, "body.stl", &Reads::USUAL).unwrap()[0]
        .mesh
        .report();
    let numbers = every(&[1_u64, 1 << 40]);
    let sides = every(&[InsideOut::Whole, InsideOut::Pieces(1), InsideOut::Pieces(9)]);
    let at = Point::new(1.0, 2.0, 3.0);
    let pairs = every(&[1, 1 << 40].map(|count| Pairs { count, at }));
    let mut looked = 0;
    for &a in &numbers {
        for &b in &numbers {
            for &inside_out in &sides {
                let found = check::Report {
                    edges: a,
                    flat: b,
                    inside_out,
                    ..sound.clone()
                };
                let verdict = closed(&found, piece, "").verdict;
                assert_honest(verdict, &a, &b, &inside_out);
                looked += 1;
            }
        }
        for &c in &pairs {
            for &skins in &pairs {
                let found = check::Report {
                    crossing: c,
                    folded: a,
                    skins,
                    ..sound.clone()
                };
                let verdict = crossing(&found, piece, "").verdict;
                assert_honest(verdict, &c, &a, &skins);
                looked += 1;
            }
        }
    }
    assert_eq!(looked, 6 * 6 * 7 + 6 * 6 * 6);
}

/// Gaps, fits and overlaps are measured on `lying`, which rounds its points on its own
#[test]
fn what_is_measured_has_the_points_of_the_file() {
    for far in [0.0, 200.0, 2000.0, 90_000.0] {
        // none of these corners is a number of 32 bits
        let slanted = extrude(
            &outline(&[(0.1, 0.1), (17.3, 2.7), (9.9, 13.3)]),
            7.7,
            Tolerance::STANDARD,
        )
        .unwrap();
        let part = thing(&shifted(&slanted, far, -far / 7.0, 0.0));
        let design = Design::new(&Printer::unmeasured(), vec![part], vec![], vec![]).unwrap();
        let piece = &design.assembly().pieces[0];
        let file = piece.body_for_file(&piece.bodies[0]).unwrap();
        let read = read_bytes(&file.mesh().to_stl(), "body.stl", &Reads::USUAL).unwrap();
        let printed: Vec<[f64; 9]> = read[0]
            .mesh
            .faces()
            .map(|[a, b, c]| [a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z])
            .collect();
        let measured: Vec<[f64; 9]> = Filed::of(piece)
            .lying
            .places()
            .map(|[a, b, c]| [a.x, a.y, a.z, b.x, b.y, b.z, c.x, c.y, c.z])
            .collect();
        assert_eq!(measured.len(), 8);
        assert_eq!(measured, printed, "at {far} mm");
    }
}
