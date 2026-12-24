//! The two proofs of the triangles in a file, of which neither excuses the other

use bloodcad_check::NamedMesh;
use bloodcad_kernel::{Mesh as Triangles, ORIGIN, RoundOptions, ShapeErrorKind, cylinder};

use super::super::Outcome::{Failed, Passed};
use super::super::file::{OfFile, judged, sharing_bodies};
use super::*;

/// An STL file of triangles, as some other program could write it
fn stl(places: &[[V3; 3]]) -> Vec<u8> {
    let mut file = vec![0; 80];
    file.extend((places.len() as u32).to_le_bytes());
    for t in places {
        file.extend([0; 12]);
        let numbers = t.iter().flat_map(|p| [p.x, p.y, p.z]);
        file.extend(numbers.flat_map(|x| (x as f32).to_le_bytes()));
        file.extend([0; 2]);
    }
    file
}

fn triangles_of(blocks: &[Solid]) -> Vec<[V3; 3]> {
    blocks.iter().flat_map(Solid::places).collect()
}

fn rounded(p: V3) -> V3 {
    let [x, y, z] = [p.x, p.y, p.z].map(|x| f64::from(x as f32));
    v3(x, y, z)
}

/// What the judge reads in a file, and all that it says about it
fn read(file: &[u8]) -> (Option<NamedMesh>, Vec<Answer>) {
    let block = thing(&cube(1.0, 1.0, 1.0, ORIGIN));
    let design = Design::new(&Printer::unmeasured(), vec![block], vec![], vec![]).unwrap();
    let set = design.piece_set();
    let piece = &set.pieces[0];
    let mut answers = Vec::new();
    let mesh = judged(file, OfFile::new(piece, &piece.bodies[0]), &mut answers).unwrap();
    (mesh, answers)
}

/// All that the judge says about triangles
fn answers_to(places: &[[V3; 3]]) -> Vec<Answer> {
    of_file(&stl(places))
}

fn of_file(file: &[u8]) -> Vec<Answer> {
    let (mesh, answers) = read(file);
    assert!(mesh.is_some());
    answers
}

fn told(answers: &[Answer]) -> Vec<(Subject, Option<Outcome>)> {
    answers.iter().map(|a| (a.subject, outcome(a))).collect()
}

const SOUND: [(Subject, Option<Outcome>); 2] = [
    (Subject::Closed, Some(Passed)),
    (Subject::Crossing, Some(Passed)),
];

fn of_kernel(places: &[[V3; 3]]) -> Option<ShapeErrorKind> {
    let made = Triangles::from_places(places).and_then(|m| m.to_solid());
    made.err().map(|e| e.kind)
}

#[test]
fn triangles_that_only_the_kernel_finds_faulty_are_refused() {
    // a sound block, but so far away that the kernel promises nothing about it
    let block = cube(10.0, 10.0, 10.0, ORIGIN);
    let far = |t: [V3; 3]| t.map(|p| p + v3(1.5e6, 0.0, 0.0));
    let places: Vec<[V3; 3]> = block.places().map(far).collect();
    assert_eq!(told(&answers_to(&places)), SOUND);
    assert_eq!(of_kernel(&places), Some(ShapeErrorKind::OutOfReach));
}

#[test]
fn bodies_in_one_file_that_share_material_are_refused_also_where_nothing_crosses() {
    let block = cube(10.0, 10.0, 10.0, ORIGIN);
    // one inside of the other. To the kernel the inner one is a hollow that faces the wrong way
    let inside = triangles_of(&[block.clone(), cube(4.0, 4.0, 4.0, ORIGIN)]);
    let [closed, crossing] = SOUND;
    let answers = answers_to(&inside);
    assert_eq!(
        told(&answers),
        [closed, crossing, (Subject::Overlap, Some(Failed))]
    );
    assert_eq!(of_kernel(&inside), Some(ShapeErrorKind::InsideOut));
    let at = V3::from(answers[2].place.unwrap());
    assert!([at.x, at.y, at.z].iter().all(|x| x.abs() <= 2.0), "{at:?}");

    // the same body twice has two triangles at each edge, so nothing is inside of it or outside
    let twice = triangles_of(&[block.clone(), block.clone()]);
    assert_eq!(
        told(&answers_to(&twice)),
        [
            (Subject::Closed, Some(Failed)),
            (Subject::Crossing, Some(Failed)),
            (Subject::Overlap, None)
        ]
    );
    assert_eq!(of_kernel(&twice), Some(ShapeErrorKind::Open));

    // bodies that touch or lie apart share nothing, and one alone has no such answer
    for way in [v3(10.0, 3.0, 3.0), v3(10.0, 10.0, 10.0), v3(11.0, 0.0, 0.0)] {
        let beside = triangles_of(&[block.clone(), shifted(&block, way.x, way.y, way.z)]);
        assert_eq!(
            told(&answers_to(&beside)),
            [closed, crossing, (Subject::Overlap, Some(Passed))]
        );
        assert_eq!(of_kernel(&beside), None);
    }
    assert_eq!(told(&answers_to(&triangles_of(&[block]))), SOUND);
}

#[test]
fn triangles_that_only_the_judge_finds_faulty_are_refused() {
    let one = cube(10.0, 10.0, 10.0, ORIGIN);
    let both = triangles_of(&[one.clone(), shifted(&one, 5.0, 5.0, 5.0)]);
    // the part itself is sound, and only the triangles of its file are not
    assert_eq!(
        told(&answers_to(&both)),
        [
            (Subject::Closed, Some(Passed)),
            (Subject::Crossing, Some(Failed)),
            (Subject::Overlap, Some(Failed))
        ]
    );
    // without its last triangle, a block has three open edges
    let mut open = stl(&triangles_of(&[one]));
    open.truncate(84 + 11 * 50);
    open[80] = 11;
    assert_eq!(told(&of_file(&open))[0], (Subject::Closed, Some(Failed)));
}

#[test]
fn bodies_that_share_a_tooth_beside_a_wide_and_thin_overlap_are_refused_by_the_judge_alone() {
    let round = |radius| cylinder(radius, 100.0, RoundOptions::default()).unwrap();
    let mesh = |s: &Solid| {
        read(&stl(&triangles_of(std::slice::from_ref(s))))
            .0
            .unwrap()
    };
    let hole = cube(100.0, 100.0, 100.0, v3(0.0, 0.0, 50.0));
    let hole = mesh(&hole.cut(&round(40.0)).unwrap());
    // the plug alone shares less with the block than a slicer cares about
    let plug = round(40.0005);
    let sharing = |plug: &Solid| sharing_bodies(&[hole.clone(), mesh(plug)]).unwrap();
    assert_eq!(sharing(&plug), []);
    for size in [2.0, 1.0, 0.2] {
        let tooth = cube(2.0 * size, size, size, v3(40.0, 0.0, 50.0));
        assert_eq!(sharing(&plug.union(&tooth).unwrap()), [(0, 1)], "{size} mm");
    }
}

/// Bodies are asked one by one, as the whole has no surface where two of them meet
#[test]
fn each_body_that_rounding_spoils_is_refused_also_where_the_whole_is_sound() {
    // a file has steps of this size here
    let (far, step) = (3000.0, 1.0 / 4096.0);
    // the walls of a slit. The corner in the middle of the right one goes to the left by rounding, and
    // the left wall goes to the right there
    let left = [(0.6, 2.0), (1.6, 10.0)];
    let right = [(2.55, 10.0), (1.45, 6.0), (1.55, 2.0)];
    let at = |(x, y): (f64, f64)| (far + 5.0 + x * step, y);
    let slit: Vec<(f64, f64)> = right.into_iter().chain(left).map(at).collect();
    let outline = |rest: [(f64, f64); 4], slit: &[(f64, f64)]| {
        let rest = rest.map(|(x, y)| (far + x, y));
        prism(&[&rest[..], slit].concat(), 5.0)
    };
    let slitted = outline([(0.0, 10.0), (0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], &slit);
    let filling: Vec<(f64, f64)> = slit.iter().rev().copied().collect();
    let filling = outline(
        [(10.0, 10.0), (10.0, 20.0), (0.0, 20.0), (0.0, 10.0)],
        &filling,
    );
    let beside = span((far, far + 10.0), (-10.0, 0.0), (0.0, 5.0));

    let refused = |other: &Solid| -> Vec<String> {
        let bodies = vec![body("slitted", &slitted, None), body("other", other, None)];
        let part = Part::of_bodies("pair", bodies).unwrap();
        let closed = of(Subject::Closed, answers(vec![part]));
        assert_eq!(closed.len(), 2, "{closed:#?}");
        let failed = closed.into_iter().filter(|a| outcome(a) != Some(Passed));
        failed.map(|a| a.text).collect()
    };
    let why = "in a file, its rounded points give no solid";
    let is_told = |texts: &[String], names: &[&str]| {
        assert_eq!(texts.len(), names.len(), "{texts:#?}");
        for (text, name) in texts.iter().zip(names) {
            assert!(text.contains(&format!("body \"{name}\"")), "{text}");
            assert!(text.contains(why), "{text}");
        }
    };
    is_told(&refused(&beside), &["slitted"]);
    let whole = joined(&slitted, &filling);
    let places: Vec<[V3; 3]> = whole.places().map(|t| t.map(rounded)).collect();
    assert_eq!(of_kernel(&places), None);
    is_told(&refused(&filling), &["slitted", "other"]);
}
