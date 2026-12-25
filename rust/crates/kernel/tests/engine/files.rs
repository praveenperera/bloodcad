use feruscad_kernel::{
    Affine, Direction, FileError, FileMesh, Mesh, Path, Plane, RoundOptions, ShapeErrorKind, Solid,
    Tolerance, V3, cylinder, extrude, trig::sin_cos_degrees, v2, v3,
};

use crate::support::{
    assert_near, assert_refused, assert_sound, cornered, cube, mesh_of_two, polygon, profile,
    shift, stood,
};

fn refusal(s: &Solid) -> Option<FileError> {
    FileMesh::new([s]).err()
}

fn solid_of(points: Vec<V3>, triangles: Vec<[u32; 3]>) -> Solid {
    Mesh::new(points, triangles).unwrap().to_solid().unwrap()
}

/// What a slicer reads out of a binary STL file: the corners of each triangle
fn read_back(file: &[u8]) -> Vec<[V3; 3]> {
    let number = |at: usize| f64::from(f32::from_le_bytes(file[at..at + 4].try_into().unwrap()));
    let place = |at: usize| v3(number(at), number(at + 4), number(at + 8));
    let count = u32::from_le_bytes(file[80..84].try_into().unwrap());
    assert_eq!(file.len(), 84 + 50 * count as usize);
    (0..count as usize)
        .map(|t| [12, 24, 36].map(|k| place(84 + 50 * t + k)))
        .collect()
}

fn read_solid(file: &[u8]) -> Solid {
    Mesh::from_places(&read_back(file))
        .unwrap()
        .to_solid()
        .unwrap()
}

/// The two triangles of each wall of a prism over `corners` corners, where the second ring of
/// points follows the first
fn walls(corners: u32, forward: bool) -> impl Iterator<Item = [u32; 3]> {
    let n = corners;
    (0..n).flat_map(move |i| {
        let j = (i + 1) % n;
        if forward {
            [[i, j, j + n], [i, j + n, i + n]]
        } else {
            [[j, i, i + n], [j, i + n, j + n]]
        }
    })
}

/// A block with a lip 5 mm long and `thin` high along one side, at 800 mm, where steps are
/// 0.00006 mm
///
/// `back` is the height at the other side. With `is_pointed` the two ends of the lip's rim meet at
/// one corner, so that a single needle closes the rim
fn lip(thin: f64, back: f64, is_pointed: bool) -> Solid {
    let side = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, back),
        (5.0, thin),
        (0.0, thin),
    ];
    let mut points: Vec<V3> = [0.0, 10.0]
        .iter()
        .flat_map(|&y| side.map(|(x, z)| v3(800.0 + x, y, z)))
        .collect();
    let mut triangles = vec![
        [0, 1, 3],
        [1, 2, 3],
        [0, 3, 4],
        [8, 6, 5],
        [8, 7, 6],
        [9, 8, 5],
    ];
    triangles.extend(walls(5, false));
    if is_pointed {
        triangles = triangles
            .iter()
            .map(|t| t.map(|c| if c == 9 { 5 } else { c }))
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect();
        points.truncate(9);
    }
    solid_of(points, triangles)
}

#[test]
fn a_wedge_that_closes_behind_needles_is_refused_and_a_thicker_one_is_written() {
    for is_pointed in [false, true] {
        assert_eq!(
            refusal(&lip(0.00006, 5.0, is_pointed)),
            Some(FileError::FoldedTriangles)
        );
        assert_eq!(refusal(&lip(0.001, 5.0, is_pointed)), None);
    }
    // a plate has nothing but needles around it, in a ring
    assert_eq!(
        refusal(&lip(0.00006, 0.00006, false)),
        Some(FileError::FoldedTriangles)
    );
    assert_eq!(refusal(&lip(0.001, 0.001, false)), None);
}

/// A part of a ring around the origin that reaches the same angle to both sides
fn sector(inner: f64, outer: f64, from: f64, to: f64, half: f64) -> Solid {
    let (sin, cos) = sin_cos_degrees(half);
    let mut path = Path::start(v2(inner * cos, -inner * sin)).unwrap();
    path.line_to(v2(outer * cos, -outer * sin))
        .unwrap()
        .arc_through(v2(outer, 0.0), v2(outer * cos, outer * sin))
        .unwrap()
        .line_to(v2(inner * cos, inner * sin))
        .unwrap()
        .arc_through(v2(inner, 0.0), v2(inner * cos, -inner * sin))
        .unwrap();
    extrude(
        &profile(path.close().unwrap()),
        to - from,
        Tolerance::STANDARD,
    )
    .unwrap()
    .moved(shift(0.0, 0.0, from))
    .unwrap()
}

/// The smallest height of a triangle
fn height([a, b, c]: [V3; 3]) -> f64 {
    let longest = a.distance_to(b).max(b.distance_to(c)).max(c.distance_to(a));
    (b - a).cross(c - a).len() / longest
}

#[test]
fn a_needle_that_rounding_turns_over_is_no_fold() {
    // a curved channel 600 mm long, cut across with two pin holes in the walls. One hole leaves a
    // needle 0.00002 mm high
    let channel = sector(520.0, 580.0, 0.0, 35.0, 32.0)
        .cut(&sector(524.0, 576.0, 10.0, 36.0, 33.0))
        .unwrap();
    let (sin, cos) = sin_cos_degrees(-32.0 / 3.0);
    let across = Plane::facing(
        v3(550.0 * cos, 550.0 * sin, 0.0),
        Direction::new(v3(-sin, cos, 0.0)).unwrap(),
    )
    .unwrap();
    let c = across.to_local(v3(500.0, 0.0, 17.5));
    let mut tool = cube(1300.0, c.x, c.y, -650.0);
    for p in [
        v2(-25.49460163720951, 5.4946070800835205),
        v2(25.50609503508656, 5.497394329960244),
    ] {
        let pin = RoundOptions {
            at: v3(p.x, p.y, 0.0),
            centered: true,
            ..RoundOptions::default()
        };
        tool = tool.union(&cylinder(2.6, 25.0, pin).unwrap()).unwrap();
    }
    let part = channel
        .cut(&tool.moved(Affine::onto(across)).unwrap())
        .unwrap();
    let lowest = part.places().map(height).fold(f64::INFINITY, f64::min);
    assert!(lowest < 0.00003, "{lowest}");
    let back = read_back(&FileMesh::new([&part]).unwrap().to_stl());
    assert_eq!(back.len(), part.triangle_count());
    let there = Mesh::from_places(&back).unwrap();
    assert_near(there.volume(), part.volume(), 1e-3 * part.volume());
    assert_eq!(there.to_solids().unwrap().len(), 1);
    assert_eq!(part.bodies().unwrap().len(), 1);
}

/// A plate 10 mm wide and `thin` high, whose rim leans out by `lean` all around
fn plate(thin: f64, lean: f64) -> Solid {
    let points = [(0.0, 0.0), (thin, lean)].into_iter().flat_map(|(z, out)| {
        let (low, high) = (-out, 10.0 + out);
        [
            v3(low, low, z),
            v3(high, low, z),
            v3(high, high, z),
            v3(low, high, z),
        ]
    });
    let mut triangles = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
    triangles.extend(walls(4, true));
    solid_of(points.collect(), triangles)
}

#[test]
fn a_plate_too_thin_for_a_file_is_refused() {
    for lean in [0.0, 0.00003, 0.003] {
        assert_eq!(
            refusal(&plate(0.000015, lean)),
            Some(FileError::FoldedTriangles)
        );
        assert_eq!(refusal(&plate(0.0001, lean)), None);
    }
}

#[test]
fn touching_along_an_edge_is_refused_by_the_exporter() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let b = cube(2.0, 2.0, 2.0, 0.0);
    assert_eq!(
        FileMesh::new([&a, &b]).err(),
        Some(FileError::TouchingSurfaces)
    );
    assert_eq!(
        refusal(&a.union(&b).unwrap()),
        Some(FileError::TouchingSurfaces)
    );
    assert_eq!(FileMesh::new([]).err(), Some(FileError::Empty));
}

#[test]
fn an_stl_file_holds_the_triangles_of_all_its_solids() {
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let bytes = FileMesh::new([&a, &cube(1.0, 5.0, 0.0, 0.0)])
        .unwrap()
        .to_stl();
    assert_eq!((bytes.len(), bytes[80]), (84 + 50 * 24, 24));
    assert_eq!(&bytes[..8], b"FerusCAD");
    assert_eq!(FileMesh::new([&a]).unwrap().to_stl().len(), 84 + 50 * 12);
}

/// A pyramid on a triangle with legs of 10 mm
fn flat_pyramid(height: f64) -> Result<Solid, feruscad_kernel::ShapeError> {
    let points = vec![
        v3(0.0, 0.0, 0.0),
        v3(10.0, 0.0, 0.0),
        v3(0.0, 10.0, 0.0),
        v3(3.0, 3.0, height),
    ];
    Mesh::new(points, vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]])?.to_solid()
}

#[test]
fn a_shape_too_thin_for_32_bits_is_refused_instead_of_written_with_a_fold() {
    let low = flat_pyramid(1e-3).unwrap();
    assert_eq!(FileMesh::new([&low]).unwrap().to_stl().len(), 84 + 50 * 4);
    assert_eq!(
        refusal(&flat_pyramid(1.5e-5).unwrap()),
        Some(FileError::FoldedTriangles)
    );
    assert_refused(flat_pyramid(5e-8), ShapeErrorKind::Tangled);
}

#[test]
fn a_hair_of_a_triangle_at_a_square_corner_does_not_count_as_folded() {
    // a box whose floor is cut 0.00001 mm beside its front edge, where the last bit tilts the
    // narrow strip
    let points = vec![
        v3(26.0, 0.0, 0.0),
        v3(30.0, 0.0, 0.0),
        v3(30.0, 4.0, 0.0),
        v3(26.0, 4.0, 0.0),
        v3(28.0, 0.00001, 0.0000019),
        v3(26.0, 0.0, 4.0),
        v3(30.0, 0.0, 4.0),
        v3(30.0, 4.0, 4.0),
        v3(26.0, 4.0, 4.0),
    ];
    let sides = vec![
        [0, 4, 1],
        [1, 4, 2],
        [2, 4, 3],
        [3, 4, 0],
        [5, 6, 7],
        [5, 7, 8],
        [0, 1, 6],
        [0, 6, 5],
        [1, 2, 7],
        [1, 7, 6],
        [2, 3, 8],
        [2, 8, 7],
        [3, 0, 5],
        [3, 5, 8],
    ];
    let file = FileMesh::new([&solid_of(points, sides)]).unwrap().to_stl();
    assert_eq!(file.len(), 84 + 50 * 14);
}

/// Upright walls over an outline, at 524 m where the numbers of a file are 0.06 mm apart
fn far_plate(corners: &[(f64, f64)]) -> Solid {
    let corners: Vec<_> = corners.iter().map(|&(x, y)| v2(x, y)).collect();
    extrude(&profile(polygon(&corners)), 5.0, Tolerance::STANDARD)
        .unwrap()
        .moved(shift(524_288.0, 0.0, 0.0))
        .unwrap()
}

#[test]
fn a_triangle_that_rounding_takes_away_is_not_in_the_file() {
    // one side is 0.01 mm long, so its wall and a sliver of the floor and of the top go
    let part = far_plate(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (8.99, 9.0)]);
    assert_eq!(part.triangle_count(), 12);
    let made = FileMesh::new([&part]).unwrap();
    assert_eq!((made.points().len(), made.triangles().len()), (6, 8));
    assert_eq!(made.normals().len(), 8);
    let back = read_solid(&made.to_stl());
    assert_near(back.volume(), 202.5, 1e-9);
    assert_sound(&back);

    // beside another solid too, whose triangles all stay
    let two = FileMesh::new([&cube(1.0, 0.0, 0.0, 0.0), &part, &cube(1.0, 5.0, 0.0, 0.0)]);
    let two = two.unwrap();
    assert_eq!((two.points().len(), two.triangles().len()), (22, 32));
    assert_eq!(
        two.triangles()[12..20],
        made.triangles()
            .iter()
            .map(|t| t.map(|p| p + 8))
            .collect::<Vec<_>>()
    );
}

#[test]
fn three_corners_that_rounding_puts_on_one_line_are_refused() {
    // the third corner lies 0.007 mm beside the line between its neighbors
    let mut points = vec![
        v3(0.0, 0.0, 0.0),
        v3(9.0, 0.0, 0.0),
        v3(9.0, 9.0, 0.0),
        v3(4.5, 4.51, 0.0),
    ];
    points.extend(points.clone().iter().map(|p| v3(p.x, p.y, 5.0)));
    let mut sides = vec![[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]];
    for i in 0..4 {
        let j = (i + 1) % 4;
        sides.extend([[i, j, j + 4], [i, j + 4, i + 4]]);
    }
    let part = solid_of(points, sides);
    assert_eq!(refusal(&part), None);
    let far = part.moved(shift(524_288.0, 524_288.0, 0.0)).unwrap();
    assert_eq!(refusal(&far), Some(FileError::FlatTriangle));
}

#[test]
fn a_solid_that_rounding_presses_flat_or_into_a_point_is_refused() {
    // along x alone two walls are left, which are needles for a file so far out
    let there = |x: f64, y: f64, z: f64| cube(0.01, 524_288.0 * x, 524_288.0 * y, 524_288.0 * z);
    let (sheet, crumb) = (there(1.0, 0.0, 0.0), there(1.0, 1.0, 1.0));
    assert_eq!(refusal(&sheet), Some(FileError::FoldedTriangles));
    assert_eq!(refusal(&crumb), Some(FileError::FlatTriangle));
    let near = cube(1.0, 0.0, 0.0, 0.0);
    assert_eq!(
        FileMesh::new([&near, &crumb]).err(),
        Some(FileError::FlatTriangle)
    );
}

#[test]
fn a_part_far_away_does_not_make_a_thin_one_count_as_folded() {
    // the steps at 524 m are 0.06 mm, twice the height of the pyramid
    let low = flat_pyramid(0.03125).unwrap();
    let far = cube(1.0, 524_288.0, 0.0, 0.0);
    let file = FileMesh::new([&low, &far]).unwrap().to_stl();
    assert_eq!(file.len(), 84 + 50 * 16);
    let there = low.moved(shift(524_288.0, 0.0, 0.0)).unwrap();
    assert_eq!(refusal(&there), Some(FileError::FoldedTriangles));
}

#[test]
fn a_cylinder_comes_back_from_a_file_with_every_corner_in_place() {
    let at = RoundOptions {
        at: v3(100.0, -30.0, 0.4),
        ..RoundOptions::default()
    };
    let rod = cylinder(7.5, 40.0, at).unwrap();
    let back = read_solid(&FileMesh::new([&rod]).unwrap().to_stl());
    assert_eq!(back.points().len(), rod.points().len());
    assert_eq!(back.bodies().unwrap().len(), 1);
    assert_sound(&back);
    assert_near(back.volume(), rod.volume(), 1e-3);
    assert_near(back.bounds().low.z, 0.4, 1e-7);
    // each corner is off by less than a step of a 32-bit number at 128 mm
    for (one, other) in back.places().zip(rod.places()) {
        for (p, q) in one.iter().zip(other) {
            assert!(p.distance_to(q) < 8e-6);
        }
    }
}

#[test]
fn a_wall_of_0_4_mm_and_a_part_of_400_mm_survive_the_32_bit_file() {
    let tall = stood(0.4, 60.0, 400.0, v3(128.0, 0.0, 0.0));
    let back = read_solid(&FileMesh::new([&tall]).unwrap().to_stl());
    // coordinates near 128 mm have steps of 0.000015 mm
    assert_near(back.bounds().size().x, 0.4, 1.6e-5);
    assert_near(back.volume(), 9600.0, 0.4);
}

#[test]
fn a_file_may_hold_solids_that_overlap() {
    // a view of an assembly shows parts where they are
    let a = cube(2.0, 0.0, 0.0, 0.0);
    let b = cube(2.0, 1.0, 0.7, 0.3);
    let bytes = FileMesh::new([&a, &b]).unwrap().to_stl();
    assert_eq!((bytes.len(), bytes[80]), (84 + 50 * 24, 24));
    // the same triangles as one solid pass through each other, so nobody can make that solid
    assert_refused(
        mesh_of_two(&a, &b, false).to_solid(),
        ShapeErrorKind::Tangled,
    );
}

#[test]
fn what_a_file_holds_agrees_with_its_bytes() {
    let made = FileMesh::new([&cornered(1.0, 2.0, 3.0)]).unwrap();
    assert_eq!(
        (
            made.points().len(),
            made.triangles().len(),
            made.normals().len()
        ),
        (8, 12, 12)
    );
    let back = read_back(&made.to_stl());
    for (t, corners) in made.triangles().iter().zip(&back) {
        let there = t.map(|p| {
            let [x, y, z] = made.points()[p as usize].map(f64::from);
            v3(x, y, z)
        });
        assert_eq!(&there, corners);
    }
}
