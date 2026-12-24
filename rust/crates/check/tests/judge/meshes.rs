//! Closed surfaces, crossings and folds

use bloodcad_check::{
    Answer, InsideOut, Limits, ReadError, StlError, Unchecked, Verdict, read_bytes,
};

use crate::shapes::{P, Shape, all, block, faces, file, inside_out, mesh, moved, wedge};

fn folds(shape: &[[P; 3]]) -> u64 {
    mesh(shape).report().folded.found().copied().unwrap_or(0)
}

fn is_clean(shape: &[[P; 3]]) -> bool {
    mesh(shape).report().is_clean()
}

#[test]
fn a_clean_solid_reports_its_measures() {
    let m = mesh(&wedge(0.0, 6.0));
    let r = m.report();
    let Verdict::Clean(sound) = r.verdict() else {
        panic!("{r:?}")
    };
    assert_eq!(
        (sound.volume(), sound.pieces(), sound.hollows()),
        (36.0, 1, 0)
    );
    assert_eq!((r.parts, r.euler, r.triangles), (1, 2, 4));
    assert_eq!((r.bounds.high.x, r.bounds.low.z), (6.0, 0.0));
    assert_eq!(
        format!("{m:?}"),
        "Mesh(4 triangles from (0.0000, 0.0000, 0.0000) to (6.0000, 6.0000, 6.0000))"
    );
}

#[test]
fn holes_flat_triangles_crossings_and_inside_out_solids_are_all_found() {
    let open = mesh(&wedge(0.0, 6.0)[..3]).report();
    assert_eq!(open.edges, Answer::Found(3));
    // an open surface has no inside, and that is told apart from one that passed
    assert_eq!(open.inside_out, Answer::NotChecked(Unchecked::Open));
    assert_eq!(open.crossing, Answer::NotChecked(Unchecked::Open));

    let mut flat = wedge(0.0, 6.0);
    flat.push([[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
    assert_eq!(mesh(&flat).report().flat, Answer::Found(1));

    // lifted off the shared planes, with its tip poking out of the slanted side
    let lifted = moved(&wedge(1.0, 6.0), |[x, y, z]| [x, y + 1.0, z + 1.0]);
    let crossed = mesh(&all(&[wedge(0.0, 6.0), lifted])).report();
    assert_eq!((crossed.parts, crossed.edges), (2, Answer::Passed));
    assert!(crossed.crossing.found().is_some_and(|p| p.count > 0) && !crossed.is_clean());

    let inward = mesh(&inside_out(&wedge(0.0, 6.0))).report();
    assert_eq!(inward.inside_out, Answer::Found(InsideOut::Whole));
    assert!(!inward.is_clean());
}

#[test]
fn too_much_contact_is_not_a_pass() {
    // a stack of copies in one place, which a small limit ends early
    let stack: Shape = (0..200).flat_map(|_| block([10.0; 3], [0.0; 3])).collect();
    let r = mesh(&stack).report_within(1000);
    assert_eq!(r.crossing, Answer::NotChecked(Unchecked::TooMuchContact));
    assert_eq!(r.folded, Answer::NotChecked(Unchecked::TooMuchContact));
    let sound = mesh(&block([10.0; 3], [0.0; 3])).report_within(0);
    assert!(
        matches!(
            sound.verdict(),
            Verdict::NotChecked(Unchecked::TooMuchContact)
        ) && !sound.is_clean()
    );
}

/// Two triangles that share an edge and face opposite ways, the second tip `drop` below the first
fn flap(drop: f64) -> Shape {
    vec![
        [[0.0, 0.0, 0.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]],
        [[4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, -drop]],
    ]
}

#[test]
fn a_flap_folded_back_onto_its_neighbor_is_found_and_a_thicker_wedge_is_not() {
    assert_eq!(folds(&flap(0.0)), 1);
    assert_eq!(folds(&flap(1e-5)), 1);
    let wedge = mesh(&flap(1e-4)).report();
    assert_eq!(
        (wedge.folded, wedge.crossing.found()),
        (Answer::Passed, None)
    );
}

#[test]
fn a_hair_of_a_triangle_at_a_square_corner_is_no_fold() {
    // 0.00001 mm high and tilted by the last bit of its corner
    let hair = [[4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1e-6, -1e-5]];
    assert_eq!(folds(&[flap(0.0)[0], hair]), 0);
}

#[test]
fn a_part_far_away_does_not_invent_a_fold() {
    // the steps at 524 m are 0.06 mm, so this wedge would count as folded there
    let mut shape = flap(0.03);
    let far = 524_288.0;
    shape.push([[far, 0.0, 0.0], [far + 1.0, 0.0, 0.0], [far, 1.0, 0.0]]);
    assert_eq!(folds(&shape), 0);
    shape.push([[4.0, 0.0, 0.0], [0.0, 0.0, 0.0], [1.0, 1.0, 0.0]]);
    assert!(folds(&shape) > 0);
}

#[test]
fn deviation_finds_a_shift_and_a_missing_part() {
    let a = mesh(&wedge(0.0, 6.0));
    let same = a.deviation(&a, 0.5).unwrap();
    assert!(same.largest < 1e-12 && same.samples > 300);
    let moved = a.deviation(&mesh(&wedge(-0.25, 6.0)), 0.5).unwrap();
    assert!((moved.largest - 0.25).abs() < 1e-6);
    let extra = mesh(&all(&[wedge(0.0, 6.0), wedge(20.0, 1.0)]));
    assert!(extra.deviation(&a, 0.5).unwrap().largest > 14.0);
    // the other way round nothing is missing
    assert!(a.deviation(&extra, 0.5).unwrap().largest < 1e-12);
    assert!(a.deviation(&a, 1e-6).is_err());
}

#[test]
fn broken_files_are_refused() {
    let why = |data: &[u8]| match read_bytes(data, "a.stl", &Limits::USUAL) {
        Err(ReadError::Stl { why, .. }) => why,
        other => panic!("{other:?}"),
    };
    let good = file(&wedge(0.0, 1.0));
    assert_eq!(why(&good[..100]), StlError::WrongLength);
    assert_eq!(why(&file(&[])), StlError::Empty);
    let mut bad = good.clone();
    bad[96..100].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(why(&bad), StlError::NotFinite);
}

/// A block with a lip 5 mm long and `thin` high along one side, whose other side is `back` high
///
/// With `is_pointed` the two ends of the lip's rim meet at one corner, so that a single needle closes the rim
fn lip(thin: f64, back: f64, is_pointed: bool) -> Shape {
    let profile = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0, back],
        [5.0, thin],
        [0.0, thin],
    ];
    let mut points: Vec<P> = [0.0, 10.0]
        .iter()
        .flat_map(|&y| profile.map(|[x, z]| [x, y, z]))
        .collect();
    if is_pointed {
        points[9] = points[5];
    }
    let mut corners = vec![
        [0, 1, 3],
        [1, 2, 3],
        [0, 3, 4],
        [8, 6, 5],
        [8, 7, 6],
        [9, 8, 5],
    ];
    for i in 0..5 {
        let j = (i + 1) % 5;
        corners.extend([[j, i, i + 5], [j, i + 5, j + 5]]);
    }
    let mut out = faces(&points, &corners);
    out.retain(|[a, b, c]| a != b && b != c && c != a);
    out
}

#[test]
fn a_wedge_that_closes_behind_needles_is_a_fold_and_a_thicker_one_is_not() {
    for is_pointed in [false, true] {
        let r = mesh(&lip(0.00001, 5.0, is_pointed)).report();
        assert!(r.folded.found().is_some() && r.edges.has_passed() && r.crossing.has_passed());
        assert!(is_clean(&lip(0.001, 5.0, is_pointed)));
    }
    // a plate has nothing but needles around it, in a ring
    assert!(folds(&lip(0.00001, 0.00001, false)) > 0);
    assert!(is_clean(&lip(0.001, 0.001, false)));
}

/// A wedge 10 mm long and 0.0001 mm high at its back, with its sharp edge at x = 20
fn blade() -> Shape {
    let points: Vec<P> = [0.0, 10.0]
        .iter()
        .flat_map(|&y| [[20.0, y, 0.0], [30.0, y, 0.0], [30.0, y, 0.0001]])
        .collect();
    faces(
        &points,
        &[
            [0, 1, 2],
            [3, 5, 4],
            [0, 3, 4],
            [0, 4, 1],
            [1, 4, 5],
            [1, 5, 2],
            [0, 2, 5],
            [0, 5, 3],
        ],
    )
}

#[test]
fn a_needle_that_rounding_turned_over_is_no_fold() {
    for (out, is_folded) in [(1e-5, false), (1.0, true)] {
        // the bottom reaches out under one side, and a triangle that lies upside down on it leads back
        let tip = [3.0, -out, 0.0];
        let mut shape = wedge(0.0, 6.0);
        shape[0] = [[6.0, 0.0, 0.0], [0.0; 3], tip];
        shape.push([[0.0; 3], [0.0, 6.0, 0.0], tip]);
        shape.push([[0.0, 6.0, 0.0], [6.0, 0.0, 0.0], tip]);
        let r = mesh(&shape).report();
        assert!(r.edges.has_passed());
        assert_eq!(r.folded.found().is_some(), is_folded);
        // a slim wedge is close to itself along its edge. That says nothing about the needle of another surface
        let both = mesh(&all(&[shape, blade()])).report();
        assert!(both.parts == 2 && both.edges.has_passed());
        assert_eq!(both.folded.found().is_some(), is_folded);
    }
    assert!(is_clean(&blade()));
}

#[test]
fn a_sliver_along_a_sharp_edge_that_is_open_is_no_fold() {
    // the sliver is 0.000037 mm high and rises at 31 degrees, so its far side is less than 0.00002 mm over the bottom
    let profile = [[0.0, 0.0], [10.0, 0.0], [10.0, 7.0], [0.0000317, 0.0000191]];
    let points: Vec<P> = [0.0, 5.0]
        .iter()
        .flat_map(|&y| profile.map(|[x, z]| [x, y, z]))
        .collect();
    let mut corners = vec![[0, 1, 2], [0, 2, 3], [6, 5, 4], [7, 6, 4]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        corners.extend([[j, i, i + 4], [j, i + 4, j + 4]]);
    }
    assert!(is_clean(&faces(&points, &corners)));
}

/// A plate 10 mm wide and `thin` high, whose rim leans out by `lean` all around
fn plate(thin: f64, lean: f64) -> Shape {
    let ring = |z: f64, out: f64| {
        let (low, high) = (-out, 10.0 + out);
        [
            [low, low, z],
            [high, low, z],
            [high, high, z],
            [low, high, z],
        ]
    };
    let points = [ring(0.0, 0.0), ring(thin, lean)].concat();
    let mut corners = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        corners.extend([[i, j, j + 4], [i, j + 4, i + 4]]);
    }
    faces(&points, &corners)
}

#[test]
fn a_plate_thinner_than_a_file_can_show_is_a_fold_also_when_no_neighbors_fold() {
    for lean in [0.0, 0.00003, 0.003] {
        for (thin, is_folded) in [(0.000015, true), (0.0001, false)] {
            let r = mesh(&plate(thin, lean)).report();
            assert!(r.edges.has_passed() && r.crossing.has_passed());
            assert_eq!(
                r.folded.found().is_some(),
                is_folded,
                "{thin} thin, leaning by {lean}"
            );
        }
    }
}

/// A wedge of one degree, 100 mm long, whose edge has this many pieces. At its front a needle lies upside down
fn slim_wedge(pieces: usize) -> Shape {
    let mut points: Vec<P> = (0..=pieces)
        .map(|i| 100.0 * i as f64 / pieces as f64)
        .flat_map(|y| [[0.0, y, 0.0], [10.0, y, 0.0], [10.0, y, 0.1746]])
        .collect();
    let mut corners = vec![[0, 1, 2]];
    for k in (0..pieces).map(|i| 3 * i) {
        corners.extend([[k, k + 3, k + 4], [k, k + 4, k + 1], [k + 1, k + 4, k + 5]]);
        corners.extend([[k + 1, k + 5, k + 2], [k, k + 2, k + 5], [k, k + 5, k + 3]]);
    }
    corners.push([3 * pieces, 3 * pieces + 2, 3 * pieces + 1]);
    let needle = points.len();
    points.push([5.0, -0.00001, 0.0]);
    corners[2] = [1, needle, 4];
    corners.extend([[needle, 0, 4], [1, 0, needle]]);
    faces(&points, &corners)
}

#[test]
fn a_sharp_edge_in_many_pieces_is_as_wide_as_one_in_a_single_piece() {
    for pieces in [1, 20] {
        let r = mesh(&slim_wedge(pieces)).report();
        assert!(r.is_clean(), "{pieces}: {r:?}");
        assert_eq!(r.triangles, 6 * pieces + 4);
    }
}

#[test]
fn the_order_of_the_triangles_does_not_matter() {
    // a lip 0.0001 mm high is too thin at 1000 mm, where the block that it belongs to ends
    let profile = [
        [0.0, 0.0],
        [1000.0, 0.0],
        [1000.0, 5.0],
        [5.0, 0.0001],
        [0.0, 0.0001],
    ];
    let points: Vec<P> = (0..=14)
        .flat_map(|i| profile.map(|[x, z]| [x, 10.0 * f64::from(i), z]))
        .collect();
    let mut corners = vec![
        [0, 1, 3],
        [1, 2, 3],
        [0, 3, 4],
        [73, 71, 70],
        [73, 72, 71],
        [74, 73, 70],
    ];
    for (k, i) in (0..14).flat_map(|k| (0..5).map(move |i| (k, i))) {
        let (a, b) = (5 * k + i, 5 * k + (i + 1) % 5);
        corners.extend([[b, a, a + 5], [b, a + 5, b + 5]]);
    }
    let shape = faces(&points, &corners);
    let turned: Shape = shape.iter().rev().copied().collect();
    assert!(folds(&shape) > 0);
    assert_eq!(folds(&shape), folds(&turned));
}

/// The same triangles, turned about two axes and moved
fn tilted(shape: &[[P; 3]], by: f64) -> Shape {
    let ((s, c), (t, d)) = (0.7f64.sin_cos(), 0.4f64.sin_cos());
    moved(shape, |[x, y, z]| {
        let (u, v) = (c * x - s * y, s * x + c * y);
        [u + by, d * v - t * z, t * v + d * z]
    })
}

#[test]
fn bodies_that_overlap_in_line_are_found_and_those_that_touch_are_not() {
    let between = |low: P, high: P| block([0, 1, 2].map(|k| high[k] - low[k]), low);
    let first = block([10.0; 3], [0.0; 3]);
    // the second body, whether it overlaps the first, and what it is
    let cases = [
        (
            between([9.0, 0.0, 0.0], [19.0, 10.0, 10.0]),
            true,
            "1 mm in line",
        ),
        (
            between([9.99, 0.0, 0.0], [19.0, 10.0, 10.0]),
            true,
            "0.01 mm in line",
        ),
        (
            between([5.0, 0.0, 5.0], [15.0, 10.0, 15.0]),
            true,
            "with two sides in line",
        ),
        (
            between([2.0, 2.0, 5.0], [8.0, 8.0, 10.0]),
            true,
            "sunk into the first, flush with its top",
        ),
        (
            between([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]),
            false,
            "contact at a face",
        ),
        (
            between([10.0, 3.0, 3.0], [20.0, 7.0, 7.0]),
            false,
            "contact at a part of a face",
        ),
        (
            between([10.0, 10.0, 0.0], [20.0, 20.0, 10.0]),
            false,
            "contact at an edge",
        ),
        (between([10.0; 3], [20.0; 3]), false, "contact at a corner"),
        (
            between([10.0, 5.0, 0.0], [20.0, 15.0, 10.0]),
            false,
            "contact at half of a face",
        ),
        (
            between([10.01, 0.0, 0.0], [20.0, 10.0, 10.0]),
            false,
            "a gap of 0.01 mm",
        ),
    ];
    let mut seen = 0;
    for (second, is_bad, name) in cases {
        let both = all(&[first.clone(), second]);
        for (turned, how) in [
            (both.clone(), "as modeled"),
            (tilted(&both, 0.0), "turned"),
            (tilted(&both, 600.0), "far away"),
        ] {
            // two boxes with a common edge join four triangles there, which is a fault of its own
            let r = mesh(&turned).report();
            if r.edges.found().is_some() {
                assert!(
                    name == "contact at an edge" || name == "contact at a face",
                    "{name}, {how}"
                );
                continue;
            }
            seen += 1;
            assert_eq!(r.crossing.found().is_some(), is_bad, "{name}, {how}");
            if is_bad {
                let faults: Vec<String> = r.faults().iter().map(ToString::to_string).collect();
                assert!(
                    faults[0].contains(" pairs of its triangles cross, as at "),
                    "{faults:?}"
                );
            }
        }
    }
    assert!(seen >= 24, "{seen}");
}

#[test]
fn only_triangles_that_share_a_place_are_told_as_lying_on_each_other() {
    // two cubes that meet in an edge, each with a side in the same plane
    let two = all(&[
        block([10.0; 3], [0.0; 3]),
        block([10.0; 3], [10.0, 10.0, 0.0]),
    ]);
    let open = &two[..two.len() - 1];
    // a sheet without thickness that has a corner more on one side
    let p = [
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 0.0],
        [0.0, 10.0, 0.0],
        [3.0, 6.0, 0.0],
    ];
    let below = [[1, 0, 4], [2, 1, 4], [3, 2, 4], [0, 3, 4]];
    let sheet = [faces(&p, &[[0, 1, 2], [0, 2, 3]]), faces(&p, &below)].concat();
    for (shape, are_there) in [(open, false), (&sheet, true)] {
        let said = mesh(shape).explain(100);
        assert_eq!(said.contains("lying on each other"), are_there, "{said}");
    }
}
