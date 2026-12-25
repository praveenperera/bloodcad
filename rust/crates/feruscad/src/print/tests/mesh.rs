//! Which triangles are a solid that a file can hold

use feruscad_kernel::{Affine, FileMesh, RoundOptions, Solid, V3, cylinder, trig, v3};

use super::super::mesh::Traced;
use super::{BLOCK, Mesh, Result, between, block, corners, reversed, said, two};

#[test]
fn a_closed_mesh_is_accepted_and_measured() {
    let mesh = between(v3(-1.0, -2.0, 0.0), v3(1.0, 2.0, 3.0));
    assert_eq!(
        format!("{mesh:?}"),
        "Mesh(12 triangles from (-1, -2, 0) to (1, 2, 3))"
    );
    assert_eq!((mesh.triangle_count(), mesh.volume()), (12, 24.0));
    let bounds = mesh.bounds();
    assert_eq!(
        (bounds.low, bounds.high),
        (v3(-1.0, -2.0, 0.0), v3(1.0, 2.0, 3.0))
    );

    // corners that repeat become one, also zero and negative zero, and a triangle without a size is
    // left out
    let once = corners(v3(0.0, 0.0, 0.0), v3(1.0, 1.0, 1.0));
    let mut points: Vec<V3> = BLOCK.iter().flatten().map(|&c| once[c as usize]).collect();
    points[0].x = -0.0;
    let mut triangles: Vec<[u32; 3]> = (0..12).map(|t| [3 * t, 3 * t + 1, 3 * t + 2]).collect();
    triangles.push([0, 1, 1]);
    let joined = Mesh::new(&points, &triangles).unwrap();
    let counts = (joined.points.len(), joined.triangle_count());
    assert_eq!((counts, joined.volume()), ((8, 12), 1.0));

    // a hole inside of the material counts against the volume
    let hole = corners(v3(4.0, 4.0, 4.0), v3(6.0, 6.0, 6.0));
    assert_eq!(two(hole, &reversed(&BLOCK)).unwrap().volume(), 992.0);
    // two bodies that touch along nothing are one mesh too
    let beside = corners(v3(20.0, 0.0, 0.0), v3(21.0, 1.0, 1.0));
    assert_eq!(two(beside, &BLOCK).unwrap().volume(), 1001.0);
}

/// A block of 10 mm with some of its triangles or points changed
fn changed(change: impl FnOnce(&mut Vec<V3>, &mut Vec<[u32; 3]>)) -> String {
    let mut points = corners(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
    let mut triangles = BLOCK.to_vec();
    change(&mut points, &mut triangles);
    said(Mesh::new(&points, &triangles))
}

#[test]
fn a_mesh_that_is_not_a_solid_is_refused() {
    let open = changed(|_, t| t.truncate(11));
    assert_eq!(open, "mesh: the edge from (0, 10, 0) to (0, 0, 10) is open");
    let twisted = changed(|_, t| t[0] = [0, 1, 2]);
    assert!(twisted.ends_with("disagree on which side is out"));
    let crowded = changed(|_, t| t.push([0, 2, 5]));
    assert!(crowded.ends_with("joins 3 triangles in place of 2"));
    let turned = changed(|_, t| *t = reversed(t));
    assert!(turned.ends_with("is inside out"));
    let beside = corners(v3(20.0, 0.0, 0.0), v3(21.0, 1.0, 1.0));
    assert!(said(two(beside, &reversed(&BLOCK))).ends_with("is inside out"));

    // a gap that is far smaller than any print shows is still a gap
    let gap = changed(|p, t| {
        p.push(v3(0.0, 0.0, 0.00001));
        t[0] = [8, 2, 1];
    });
    assert!(gap.ends_with("is open"), "{gap}");
    // a corner on the line between two others
    let flat = changed(|p, t| {
        p.push(v3(5.0, 5.0, 0.0));
        t[0] = [0, 2, 8];
    });
    assert_eq!(flat, "mesh: the triangle at (0, 0, 0) is flat");

    let none = changed(|_, t| t.clear());
    assert_eq!(none, "mesh: it has no triangles");
    let stray = changed(|_, t| t[0] = [0, 2, 9]);
    assert_eq!(
        stray,
        "mesh: triangle 0 names point 9, which does not exist"
    );
    for bad in [f64::NAN, f64::INFINITY, -200_000.0] {
        assert_eq!(
            changed(|p, _| p[3].y = bad),
            "mesh: point 3 is not a position within 100000 mm"
        );
    }
    // both sides of a sheet close each other without any material
    let sheet = changed(|_, t| *t = vec![[0, 1, 2], [0, 2, 1]]);
    assert!(sheet.contains("lie folded onto each other"));
}

/// A blade 10 mm wide and long with its sharp edge at `x`, and `thick` at its back
fn blade(x: f64, thick: f64) -> Result<Mesh> {
    Mesh::new(&blade_points(x, thick), &BLADE)
}

fn blade_points(x: f64, thick: f64) -> [V3; 6] {
    [
        v3(x, 0.0, 0.0),
        v3(x + 10.0, 0.0, 0.0),
        v3(x + 10.0, 0.0, thick),
        v3(x, 10.0, 0.0),
        v3(x + 10.0, 10.0, 0.0),
        v3(x + 10.0, 10.0, thick),
    ]
}

const BLADE: [[u32; 3]; 8] = [
    [0, 1, 2],
    [3, 5, 4],
    [0, 3, 4],
    [0, 4, 1],
    [1, 4, 5],
    [1, 5, 2],
    [0, 2, 5],
    [0, 5, 3],
];

const FOLD: &str = "lie folded onto each other";

#[test]
fn a_blade_that_rounding_could_fold_is_refused() {
    let refused = said(blade(0.0, 0.00001));
    let wanted = format!("triangles at (0, 5, 0) {FOLD}. A wall");
    assert!(refused.contains(&wanted), "{refused}");
    let sharp = blade(0.0, 0.0001).unwrap();
    assert!((sharp.volume() - 0.005).abs() < 1e-8);
    // steps are 0.00012 mm at a distance of 1000 mm
    assert!(said(blade(1000.0, 0.0001)).contains(FOLD));
    assert!((blade(1000.0, 0.001).unwrap().volume() - 0.05).abs() < 0.01);
}

/// A block with a lip 5 mm long and `thin` high along one side, whose other side is `back` high
///
/// With `is_pointed` the two ends of the lip's rim meet at one corner, so that a single needle
/// closes the rim
fn lip(thin: f64, back: f64, is_pointed: bool) -> Result<Mesh> {
    let side = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, back),
        (5.0, thin),
        (0.0, thin),
    ];
    let mut points: Vec<V3> = [0.0, 10.0]
        .iter()
        .flat_map(|&y| side.map(|(x, z)| v3(x, y, z)))
        .collect();
    let mut all = vec![
        [0, 1, 3],
        [1, 2, 3],
        [0, 3, 4],
        [8, 6, 5],
        [8, 7, 6],
        [9, 8, 5],
    ];
    for i in 0..5 {
        let j = (i + 1) % 5;
        all.extend([[j, i, i + 5], [j, i + 5, j + 5]]);
    }
    if is_pointed {
        points.truncate(9);
        let mut kept: Vec<[u32; 3]> = Vec::new();
        for t in all {
            let [a, b, c] = t.map(|p| if p == 9 { 5 } else { p });
            if a != b && b != c && c != a {
                kept.push([a, b, c]);
            }
        }
        all = kept;
    }
    Mesh::new(&points, &all)
}

#[test]
fn a_wedge_that_closes_behind_needles_is_refused_and_a_thicker_one_is_not() {
    for is_pointed in [false, true] {
        assert!(said(lip(0.00001, 5.0, is_pointed)).contains(FOLD));
        assert_eq!(said(lip(0.001, 5.0, is_pointed)), "accepted");
    }
    // a plate has nothing but needles around it, in a ring
    assert!(said(lip(0.00001, 0.00001, false)).contains(FOLD));
    assert_eq!(said(lip(0.001, 0.001, false)), "accepted");
}

#[test]
fn a_needle_that_rounding_turned_over_is_no_fold() {
    let mut points = corners(v3(0.0, 0.0, 0.0), v3(10.0, 10.0, 10.0));
    // the edge from 4 to 5 is the front one on top, and [4, 5, 6] the face beside it. A needle
    // there lies upside down on that face
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    for t in BLOCK {
        if t == [4, 5, 6] {
            triangles.extend([[4, 8, 6], [8, 5, 6], [4, 5, 8]]);
        } else {
            triangles.push(t);
        }
    }
    points.push(v3(5.0, -0.00001, 10.0));
    let needle = Mesh::new(&points, &triangles).unwrap();
    assert_eq!(needle.triangle_count(), 14);
    // a slim wedge is close to itself along its edge. That says nothing about the needle of another
    // surface
    let mut both = points.clone();
    both.extend(blade_points(20.0, 0.0001));
    let mut all = triangles.clone();
    all.extend(BLADE.map(|t| t.map(|p| p + 9)));
    assert_eq!(Mesh::new(&both, &all).unwrap().triangle_count(), 22);
    // a triangle that is no needle is a fold there
    points[8] = v3(5.0, -1.0, 10.0);
    assert!(said(Mesh::new(&points, &triangles)).contains(FOLD));
}

/// A plate 10 mm wide and `thin` high, whose rim leans out by `lean` all around
fn thin_plate(thin: f64, lean: f64) -> Result<Mesh> {
    let points: Vec<V3> = [(0.0, 0.0), (thin, lean)]
        .iter()
        .flat_map(|&(z, out)| {
            let around = [
                (-out, -out),
                (10.0 + out, -out),
                (10.0 + out, 10.0 + out),
                (-out, 10.0 + out),
            ];
            around.map(|(x, y)| v3(x, y, z))
        })
        .collect();
    let mut all = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        all.extend([[i, j, j + 4], [i, j + 4, i + 4]]);
    }
    Mesh::new(&points, &all)
}

#[test]
fn a_plate_too_thin_for_a_file_is_refused_also_when_no_neighbors_fold() {
    for lean in [0.0, 0.00003] {
        assert!(said(thin_plate(0.000015, lean)).contains(FOLD));
        let plate = thin_plate(0.0001, lean).unwrap();
        assert!((plate.volume() - 0.01).abs() < 1e-6);
    }
}

/// A wedge of one degree, 100 mm long, whose edge has this many pieces. At its front a needle lies
/// upside down
fn slim_wedge(pieces: u32) -> Result<Mesh> {
    let mut points: Vec<V3> = Vec::new();
    let mut all = vec![[0, 1, 2]];
    for i in 0..=pieces {
        let y = 100.0 * f64::from(i) / f64::from(pieces);
        points.extend([v3(0.0, y, 0.0), v3(10.0, y, 0.0), v3(10.0, y, 0.1746)]);
        if i < pieces {
            let k = 3 * i;
            all.extend([
                [k, k + 3, k + 4],
                [k, k + 4, k + 1],
                [k + 1, k + 4, k + 5],
                [k + 1, k + 5, k + 2],
                [k, k + 2, k + 5],
                [k, k + 5, k + 3],
            ]);
        }
    }
    all.push([3 * pieces, 3 * pieces + 2, 3 * pieces + 1]);
    let needle = points.len() as u32;
    points.push(v3(5.0, -0.00001, 0.0));
    all[2] = [1, needle, 4];
    all.extend([[needle, 0, 4], [1, 0, needle]]);
    Mesh::new(&points, &all)
}

#[test]
fn a_sharp_edge_in_many_pieces_is_as_wide_as_one_in_a_single_piece() {
    for pieces in [1, 20, 200] {
        let wedge = slim_wedge(pieces).unwrap();
        assert_eq!(wedge.triangle_count(), 6 * pieces as usize + 4);
    }
}

#[test]
fn a_broken_stl_file_is_refused() {
    let good = block(10.0, 10.0, 10.0).to_stl();
    let read = |bytes: &[u8]| Traced::read_stl(bytes).map(|t| t.mesh);
    assert_eq!(read(&good).unwrap(), block(10.0, 10.0, 10.0));
    assert_eq!(
        said(read(&good[..83])),
        "mesh: it is too short for an STL file"
    );
    assert_eq!(
        said(read(&good[..good.len() - 1])),
        "mesh: its length does not fit the 12 triangles that it states"
    );
    let text = "solid box".repeat(20);
    assert!(said(read(text.as_bytes())).ends_with("Text STL files are not supported"));
}

/// Numbers from 0 to 1 that are the same in every run
fn random(seed: u64) -> impl FnMut() -> f64 {
    let mut state = seed;
    move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = state;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// A small round part with a hole, turned any way and far from the origin, where rounding takes many
/// of its triangles away
fn far_part(seed: u64) -> Solid {
    let mut next = random(seed);
    let mut between = |low: f64, high: f64| low + (high - low) * next();
    let radius = trig::pow(10.0, between(-1.6, 0.0));
    let rod = cylinder(radius, radius * between(0.2, 3.0), RoundOptions::default()).unwrap();
    let hole = RoundOptions {
        at: v3(between(0.0, radius), 0.0, -1.0),
        ..RoundOptions::default()
    };
    let hole = cylinder(radius * between(0.1, 0.9), 9.0, hole).unwrap();
    let part = rod.cut(&hole).unwrap();
    // each step is as likely to be small as to be large
    let far = trig::pow(10.0, between(4.5, 4.95));
    let turn = Affine::turn_x(between(0.0, 360.0)).then(Affine::turn_z(between(0.0, 360.0)));
    let place = v3(far, far * between(0.0, 1.0), far * between(0.0, 1.0));
    part.moved(turn.then(Affine::shift(place))).unwrap()
}

/// The triangles by the bits of their corners, each from its lowest corner on
fn by_bits(all: impl Iterator<Item = [[f32; 3]; 3]>) -> Vec<[[u32; 3]; 3]> {
    let mut all: Vec<[[u32; 3]; 3]> = all
        .map(|t| {
            let mut t = t.map(|p| p.map(f32::to_bits));
            let low = (0..3).min_by_key(|&i| t[i]).unwrap();
            t.rotate_left(low);
            t
        })
        .collect();
    all.sort_unstable();
    all
}

#[test]
fn text_files_take_what_the_export_takes_and_hold_the_same_triangles() {
    let (mut whole, mut fewer, mut refused) = (0, 0, 0);
    for seed in 0..600 {
        let part = far_part(seed);
        let (export, text) = (Mesh::of(&part), FileMesh::new([&part]));
        match (export, text) {
            (Ok(export), Ok(text)) => {
                let spots = |t: [V3; 3]| t.map(|p| [p.x as f32, p.y as f32, p.z as f32]);
                let of_text = |t: &[u32; 3]| t.map(|p| text.points()[p as usize]);
                assert_eq!(
                    by_bits(export.places().map(spots)),
                    by_bits(text.triangles().iter().map(of_text)),
                    "seed {seed}"
                );
                if export.triangle_count() < part.triangle_count() {
                    fewer += 1;
                } else {
                    whole += 1;
                }
            }
            (Err(_), Err(_)) => refused += 1,
            (export, text) => panic!("seed {seed}: {export:?} and {:?}", text.err()),
        }
    }
    assert!(
        whole > 50 && fewer > 50 && refused > 50,
        "{whole} {fewer} {refused}"
    );
}
