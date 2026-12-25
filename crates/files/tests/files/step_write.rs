use std::collections::{HashMap, HashSet};

use feruscad_files::{
    PartName, RoundFaces, StepChild, StepFile, StepForm, StepGroup, StepPart, StepWriteError,
    write_step,
};
use feruscad_kernel::{
    Affine, Color, Direction, Id, Loop, Mesh, ORIGIN, Painted, Placement, Profile, RingOptions,
    RoundOptions, Solid, Tolerance, V3, cylinder, extrude, sphere, v2, v3,
};

use super::support::{assert_near, plate, stood};

/// The lines of a STEP file by their numbers
struct Lines {
    kinds: HashMap<usize, String>,
    names: HashMap<usize, Vec<usize>>,
    all: Vec<String>,
}

impl Lines {
    fn of(f: &StepFile) -> Self {
        let mut lines = Self {
            kinds: HashMap::new(),
            names: HashMap::new(),
            all: f.text().lines().map(str::to_owned).collect(),
        };
        for line in f.text().lines().filter(|l| l.starts_with('#')) {
            let number = |piece: &str| {
                let end = piece.find(|c: char| !c.is_ascii_digit());
                piece[..end.unwrap_or(piece.len())].parse().ok()
            };
            let ids: Vec<usize> = line.split('#').filter_map(number).collect();
            let (_, body) = line.split_once('=').unwrap();
            let kind = body.split('(').next().unwrap();
            lines.kinds.insert(ids[0], kind.into());
            lines.names.insert(ids[0], ids[1..].to_vec());
        }
        lines
    }

    fn all_of(&self, kind: &str) -> Vec<usize> {
        let found = self.kinds.iter().filter(|(_, k)| *k == kind);
        found.map(|(id, _)| *id).collect()
    }

    fn count(&self, kind: &str) -> usize {
        self.all_of(kind).len()
    }

    /// The lines of one kind that a line names
    fn named(&self, id: usize, kind: &str) -> Vec<usize> {
        let ids = self.names[&id].iter().copied();
        ids.filter(|i| self.kinds.get(i).is_some_and(|k| k == kind))
            .collect()
    }

    /// Every edge has exactly one face on each side, and no face meets itself at a corner, which
    /// more than two of its edges would share then
    #[track_caller]
    fn assert_closed(&self) {
        let mut sides: HashMap<&str, usize> = HashMap::new();
        for line in &self.all {
            if let Some((_, side)) = line.split_once("=ORIENTED_EDGE('',*,*,") {
                *sides.entry(side).or_default() += 1;
            }
        }
        for id in self.all_of("EDGE_CURVE") {
            for way in ["T", "F"] {
                let side = format!("#{id},.{way}.);");
                assert_eq!(sides.get(side.as_str()), Some(&1), "{side}");
            }
        }
        for face in self.all_of("ADVANCED_FACE") {
            let mut ends: HashMap<usize, usize> = HashMap::new();
            let outer = self.named(face, "FACE_OUTER_BOUND");
            assert_eq!(outer.len(), 1);
            for bound in outer.into_iter().chain(self.named(face, "FACE_BOUND")) {
                let sides = self
                    .named(bound, "EDGE_LOOP")
                    .into_iter()
                    .flat_map(|ring| self.named(ring, "ORIENTED_EDGE"))
                    .flat_map(|side| self.named(side, "EDGE_CURVE"));
                for corner in sides.flat_map(|edge| self.named(edge, "VERTEX_POINT")) {
                    *ends.entry(corner).or_default() += 1;
                }
            }
            assert!(ends.values().all(|&n| n == 2), "face {face} meets itself");
        }
    }
}

fn named(name: &str) -> PartName {
    name.parse().unwrap()
}

fn group<'a>(name: &str, children: Vec<StepChild<'a>>) -> StepGroup<'a> {
    let name = named(name);
    StepGroup { name, children }
}

fn part<'a>(name: &str, shape: &'a Painted, places: &[Placement]) -> StepChild<'a> {
    StepChild::Part(StepPart {
        name: named(name),
        shape,
        places: places.to_vec(),
    })
}

fn try_step(s: &Solid) -> Result<StepFile, StepWriteError> {
    let shape = s.painted();
    write_step(
        &group("part", vec![part("part", &shape, &[Placement::STILL])]),
        RoundFaces::Facets,
    )
}

fn step(s: &Solid) -> StepFile {
    try_step(s).unwrap()
}

/// The place where a solid is too thin for a file
#[track_caller]
fn too_thin(s: &Solid) -> V3 {
    match try_step(s) {
        Err(StepWriteError::TooThin(at)) => at,
        other => panic!("not too thin: {other:?}"),
    }
}

fn mesh(points: Vec<V3>, corners: Vec<[u32; 3]>) -> Solid {
    Mesh::new(points, corners).unwrap().to_solid().unwrap()
}

/// A solid with the other one as a hollow, also where a Boolean would refuse the wall between them
pub fn hollowed(outer: &Solid, inner: &Solid) -> Solid {
    let (outer, inner) = (outer.to_mesh(), inner.to_mesh());
    let first = outer.points().len() as u32;
    let row = |m: &Mesh| -> Vec<[u32; 3]> {
        let rows = m.triangles().iter();
        rows.map(|t| t.map(|p| p.row() as u32)).collect()
    };
    let points = outer.points().iter().chain(inner.points().iter()).copied();
    let mut corners = row(&outer);
    corners.extend(
        row(&inner)
            .iter()
            .map(|[a, b, c]| [a + first, c + first, b + first]),
    );
    mesh(points.collect(), corners)
}

/// A plate from z = 0 up to `height`, which gets the numbers of a column and a row from 0 to 5
fn uneven(size: f64, height: impl Fn(usize, usize) -> f64) -> Solid {
    let grid = [0.0, 0.1, 0.7, 0.8, 0.9, 1.0];
    let mut points = Vec::new();
    for top in [false, true] {
        for y in 0..6 {
            for x in 0..6 {
                let z = if top { height(x, y) } else { 0.0 };
                points.push(v3(size * grid[x], size * grid[y], z));
            }
        }
    }
    let mut corners = Vec::new();
    for y in 0..5 {
        for x in 0..5 {
            let (i, j) = (6 * y + x, 36 + 6 * y + x);
            corners.extend([
                [i, i + 6, i + 1],
                [i + 1, i + 6, i + 7],
                [j, j + 1, j + 6],
                [j + 1, j + 7, j + 6],
            ]);
        }
    }
    for k in 0..5 {
        for (a, b) in [
            (k, k + 1),
            (6 * k + 5, 6 * k + 11),
            (35 - k, 34 - k),
            (30 - 6 * k, 24 - 6 * k),
        ] {
            corners.extend([[a, b, b + 36], [a, b + 36, a + 36]]);
        }
    }
    mesh(points, corners)
}

#[test]
fn a_box_is_six_flat_faces_between_eight_corners() {
    let brick = plate(10.0, 20.0, 30.0);
    let f = step(&brick);
    let r = Lines::of(&f);
    for (kind, count) in [
        ("MANIFOLD_SOLID_BREP", 1),
        ("CLOSED_SHELL", 1),
        ("ADVANCED_FACE", 6),
        ("FACE_OUTER_BOUND", 6),
        ("FACE_BOUND", 0),
        ("EDGE_CURVE", 12),
        ("VERTEX_POINT", 8),
        ("NEXT_ASSEMBLY_USAGE_OCCURRENCE", 0),
    ] {
        assert_eq!(r.count(kind), count, "{kind}");
    }
    r.assert_closed();
    assert_eq!((f.bodies, f.faces, f.off), (1, 6, 0.0));
    assert_eq!(f.form, StepForm::Edges);
    // the same box gives the same file
    assert_eq!(f.text(), step(&brick).text());
}

#[test]
fn a_file_starts_and_ends_as_the_format_wants_in_millimeters() {
    let shape = stood(1.0, 2.0, 3.0, v3(-1.0, 0.0, 0.5)).painted();
    let title = "Bob's \\ Ø 日";
    let f = write_step(
        &group(title, vec![part(title, &shape, &[Placement::STILL])]),
        RoundFaces::Facets,
    )
    .unwrap();
    let name = r"'Bob''s \\ \X2\00D8\X0\ \X2\65E5\X0\'";
    let start: Vec<&str> = f.text().lines().take(6).collect();
    let file_name =
        format!("FILE_NAME({name},'1970-01-01T00:00:00',(''),(''),'FerusCAD','FerusCAD','');");
    assert_eq!(
        start,
        [
            "ISO-10303-21;",
            "HEADER;",
            "FILE_DESCRIPTION(('solids with flat faces'),'2;1');",
            &file_name,
            "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));",
            "ENDSEC;",
        ]
    );
    assert!(f.text().ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
    for wanted in [
        "(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))",
        "LENGTH_MEASURE(1.0E-07)",
        &format!("PRODUCT({name},{name},"),
        &format!("MANIFOLD_SOLID_BREP({name},"),
        "CARTESIAN_POINT('',(-1.,2.,3.5))",
    ] {
        assert!(f.text().contains(wanted), "{wanted}");
    }
}

#[test]
fn triangles_in_one_plane_become_one_face_with_holes_and_no_corner_on_a_straight_edge() {
    // two bricks end to end, and one across them with its front flush
    let bar = plate(10.0, 5.0, 5.0)
        .union(&stood(10.0, 5.0, 5.0, v3(10.0, 0.0, 0.0)))
        .unwrap();
    let plain = step(&bar);
    assert_eq!(plain.faces, 6);
    assert_eq!(Lines::of(&plain).count("VERTEX_POINT"), 8);
    let tower = bar.union(&stood(4.0, 5.0, 5.0, v3(8.0, 0.0, 5.0))).unwrap();
    let tower = step(&tower);
    assert_eq!(tower.faces, 10);
    Lines::of(&tower).assert_closed();
    assert_eq!(Lines::of(&tower).count("VERTEX_POINT"), 16);
    let bored = [2.0, 12.0].into_iter().fold(bar, |s, x| {
        s.cut(&stood(2.0, 2.0, 9.0, v3(x, 1.0, -1.0))).unwrap()
    });
    let r = Lines::of(&step(&bored));
    assert_eq!((r.count("ADVANCED_FACE"), r.count("FACE_BOUND")), (14, 4));
    r.assert_closed();
}

#[test]
fn every_edge_has_two_faces_also_where_a_surface_touches_itself() {
    let slab = plate(20.0, 20.0, 2.0);
    let two_cuts = |low: f64, other: f64| {
        let first = slab.cut(&stood(5.0, 5.0, 4.0, v3(5.0, 5.0, low))).unwrap();
        first
            .cut(&stood(5.0, 5.0, 4.0, v3(10.0, 10.0, other)))
            .unwrap()
    };
    let drill = RoundOptions {
        at: v3(10.0, 10.0, 1.0),
        axis: Direction::new(v3(1.0, 0.4, 2.0)).unwrap(),
        centered: true,
        ..RoundOptions::default()
    };
    let slanted = slab.cut(&cylinder(2.0, 20.0, drill).unwrap()).unwrap();
    let ball = sphere(5.0, RingOptions::default()).unwrap();
    // through holes and pockets that meet at a corner, a hole on a slant and a rounded part
    for (s, volume) in [
        (two_cuts(-1.0, -1.0), 700.0),
        (two_cuts(1.0, 0.5), 737.5),
        (slanted.clone(), slanted.volume()),
        (ball.clone(), ball.volume()),
    ] {
        assert_near(s.volume(), volume, 1e-6);
        let f = step(&s);
        Lines::of(&f).assert_closed();
        assert!(f.off <= 1e-7 && f.bodies == 1, "{f:?}");
    }
}

#[test]
fn hollows_stay_inside_their_body_and_separate_bodies_are_separate_solids() {
    let shell = plate(30.0, 30.0, 30.0)
        .cut(&stood(10.0, 10.0, 10.0, v3(2.0, 2.0, 2.0)))
        .and_then(|s| s.cut(&stood(5.0, 5.0, 5.0, v3(20.0, 20.0, 20.0))))
        .and_then(|s| s.union(&stood(2.0, 2.0, 2.0, v3(6.0, 6.0, 6.0))))
        .unwrap();
    let f = step(&shell);
    let r = Lines::of(&f);
    assert_eq!((f.bodies, f.faces), (2, 24));
    for (kind, count) in [
        ("BREP_WITH_VOIDS", 1),
        ("ORIENTED_CLOSED_SHELL", 2),
        ("MANIFOLD_SOLID_BREP", 1),
        ("CLOSED_SHELL", 4),
    ] {
        assert_eq!(r.count(kind), count, "{kind}");
    }
    r.assert_closed();
}

#[test]
fn colors_split_a_flat_face_and_places_make_an_assembly() {
    let color = |text: &str| text.parse::<Color>().unwrap();
    let blue = plate(10.0, 5.0, 5.0).painted().with_color(color("#0000FF"));
    let red = stood(10.0, 5.0, 5.0, v3(10.0, 0.0, 0.0))
        .painted()
        .with_color(color("#FF0000"));
    let slab = blue.union(&red).unwrap();
    let still = Placement::STILL;
    let one = write_step(
        &group("part", vec![part("slab", &slab, &[still])]),
        RoundFaces::Facets,
    )
    .unwrap();
    let r = Lines::of(&one);
    // four long sides have two colors
    assert_eq!(one.faces, 10);
    assert_eq!(r.count("STYLED_ITEM"), 1);
    assert_eq!(r.count("OVER_RIDING_STYLED_ITEM"), 5);
    assert_eq!(r.count("PRODUCT"), 1);
    for wanted in [
        "COLOUR_RGB('',0.,0.,1.)",
        "COLOUR_RGB('',1.,0.,0.)",
        "PRODUCT('slab','slab',",
    ] {
        assert!(one.text().contains(wanted), "{wanted}");
    }
    let up = Placement::new(Affine::shift(v3(0.0, 0.0, 7.0))).unwrap();
    let twice = write_step(
        &group("pair", vec![part("slab", &slab, &[still, up])]),
        RoundFaces::Facets,
    )
    .unwrap();
    let r = Lines::of(&twice);
    assert_eq!(twice.bodies, 1);
    assert_eq!(r.count("NEXT_ASSEMBLY_USAGE_OCCURRENCE"), 2);
    assert_eq!((r.count("PRODUCT"), r.count("ADVANCED_FACE")), (2, 10));
    for wanted in ["CARTESIAN_POINT('',(0.,0.,7.))", "PRODUCT('pair','pair',"] {
        assert!(twice.text().contains(wanted), "{wanted}");
    }
}

#[test]
fn an_assembly_keeps_its_groups_and_leaves_out_empty_ones() {
    let (peg, arm) = (
        plate(1.0, 1.0, 1.0).painted(),
        plate(9.0, 1.0, 1.0).painted(),
    );
    let still = [Placement::STILL];
    let with_peg = group(
        "arm",
        vec![part("peg", &peg, &still), part("arm", &arm, &still)],
    );
    let empty = group(
        "empty",
        vec![StepChild::Group(group("bare", vec![]), Placement::STILL)],
    );
    let machine = group(
        "machine",
        vec![
            StepChild::Group(with_peg, Placement::STILL),
            StepChild::Group(empty, Placement::STILL),
        ],
    );
    let f = write_step(&machine, RoundFaces::Facets).unwrap();
    let r = Lines::of(&f);
    // the machine has the arm, which has the peg and its own shape
    assert_eq!(f.bodies, 2);
    assert_eq!(r.count("NEXT_ASSEMBLY_USAGE_OCCURRENCE"), 3);
    assert_eq!(r.count("PRODUCT"), 4);
    assert!(!f.text().contains("empty") && !f.text().contains("bare"));
}

#[test]
fn parts_of_one_shape_are_in_the_file_once_with_a_name_each() {
    let peg = plate(1.0, 1.0, 1.0).painted();
    let same = peg.clone();
    let up = Placement::new(Affine::shift(v3(0.0, 0.0, 7.0))).unwrap();
    let parts = vec![
        part("left", &peg, &[Placement::STILL]),
        part("right", &peg, &[up]),
        part("other", &same, &[up.inverse()]),
    ];
    let f = write_step(&group("pegs", parts), RoundFaces::Exact).unwrap();
    let r = Lines::of(&f);
    // only what is borrowed from one place is known to be one shape
    assert_eq!(f.bodies, 2);
    assert_eq!(r.count("MANIFOLD_SOLID_BREP"), 2);
    assert_eq!(r.count("PRODUCT"), 3);
    for name in ["left", "right", "other"] {
        let used = format!("'{name}','',");
        assert!(f.text().contains(&used), "{name}");
    }
}

#[test]
fn a_face_with_too_many_corners_comes_in_pieces() {
    let fine = RoundOptions {
        tolerance: Tolerance::new(0.0003, 0.28).unwrap(),
        ..RoundOptions::default()
    };
    let disc = cylinder(100.0, 2.0, fine).unwrap();
    let f = step(&disc);
    let sides = disc.points().len() / 2;
    assert!(sides > 1000, "{sides}");
    assert!(f.faces > sides + 8 && f.faces < sides + 40, "{}", f.faces);
    let r = Lines::of(&f);
    let loops = r.all_of("EDGE_LOOP");
    let most = loops.iter().map(|id| r.names[id].len()).max().unwrap();
    assert!(most > 4 && most < 300, "{most}");
    r.assert_closed();
}

#[test]
fn a_face_that_meets_itself_at_a_corner_comes_in_pieces_with_plain_outlines() {
    // the first hole touches the front of the slab in a line, the others touch each other in a line
    let corners = [(8.0, 0.0), (12.0, 4.0), (8.0, 8.0), (4.0, 4.0)].map(|(x, y)| v2(x, y));
    let diamond = Profile::new(Loop::polygon(&corners).unwrap()).unwrap();
    let diamond = extrude(&diamond, 6.0, Tolerance::STANDARD).unwrap();
    let bored = plate(30.0, 20.0, 2.0)
        .cut(&diamond.moved(Affine::shift(v3(0.0, 0.0, -2.0))).unwrap())
        .and_then(|s| s.cut(&stood(5.0, 5.0, 4.0, v3(15.0, 5.0, -1.0))))
        .and_then(|s| s.cut(&stood(5.0, 5.0, 4.0, v3(20.0, 10.0, -1.0))))
        .unwrap();
    let f = step(&bored);
    let r = Lines::of(&f);
    r.assert_closed();
    assert_eq!(f.bodies, 1);
    // 16 sides, and a top and a bottom that would be one face each
    assert!(r.count("ADVANCED_FACE") > 18);
}

#[test]
fn nothing_to_write_and_shapes_that_are_too_thin_are_refused() {
    let words = StepWriteError::TooThin(v3(-2.5, 3.0, 8.0)).to_string();
    assert!(words.ends_with("near (-2.5, 3, 8)"), "{words}");
    let shape = plate(1.0, 1.0, 1.0).painted();
    for children in [vec![], vec![part("nowhere", &shape, &[])]] {
        let refused = write_step(&group("nothing", children), RoundFaces::Facets).err();
        assert_eq!(refused, Some(StepWriteError::Empty));
    }
    let at = too_thin(&uneven(9.0, |_, _| 0.000_000_1));
    assert!(at.z.abs() < 1e-6 && (0.0..=9.0).contains(&at.x), "{at:?}");
}

#[test]
fn a_hollow_may_touch_the_outside_in_a_point_but_no_wall_may_be_thinner_than_programs_can_tell() {
    let outer = plate(10.0, 10.0, 10.0);
    let raised = |wall| hollowed(&outer, &stood(8.0, 8.0, 8.0, v3(1.0, 1.0, wall)));
    for wall in [0.0, 0.000_000_1] {
        let at = too_thin(&raised(wall));
        assert!(at.z.abs() < 1e-6 && (0.0..=10.0).contains(&at.x), "{at:?}");
    }
    let f = step(&raised(0.001));
    assert_eq!((f.faces, f.bodies), (12, 1));
    let base = [
        (3.0, 3.0, 5.0),
        (7.0, 3.0, 5.0),
        (7.0, 7.0, 5.0),
        (3.0, 7.0, 5.0),
    ];
    let mut points: Vec<V3> = base.map(|(x, y, z)| v3(x, y, z)).to_vec();
    points.push(v3(5.0, 5.0, 10.0));
    let sides = vec![
        [0, 2, 1],
        [0, 3, 2],
        [0, 1, 4],
        [1, 2, 4],
        [2, 3, 4],
        [3, 0, 4],
    ];
    let f = step(&hollowed(&outer, &mesh(points, sides)));
    assert_eq!((f.faces, f.bodies), (11, 1));
    assert_eq!(Lines::of(&f).count("BREP_WITH_VOIDS"), 1);
}

#[test]
fn a_wall_of_nothing_is_refused_without_hollows_as_well() {
    // a pocket through to the bottom, whose floor keeps both of its sides
    let pocket = |floor: f64| {
        let is_low = |x, y| (1..=3).contains(&x) && (1..=3).contains(&y);
        uneven(10.0, |x, y| if is_low(x, y) { floor } else { 5.0 })
    };
    for floor in [0.0, 0.000_000_1] {
        let at = too_thin(&pocket(floor));
        assert!(at.z.abs() < 1e-6 && (1.0..=7.0).contains(&at.x), "{at:?}");
    }
    step(&pocket(0.000_000_5));
}

#[test]
fn a_wall_of_nothing_is_refused_under_the_smallest_hollow() {
    let cube = plate(10.0, 10.0, 10.0);
    let speck = hollowed(&cube, &stood(0.000_05, 0.000_05, 1.0, v3(5.0, 5.0, 0.0)));
    for far in [0.0, 900_000.0] {
        let there = speck.moved(Affine::shift(v3(far, 0.0, 0.0))).unwrap();
        let at = too_thin(&there);
        assert!(at.distance_to(v3(5.0 + far, 5.0, 0.0)) < 0.001, "{at:?}");
    }
    // too narrow to tell whether it touches the bottom
    let thin = Affine::scale(0.000_001, 0.000_001, 1.0, ORIGIN);
    let hair = plate(1.0, 1.0, 1.0)
        .moved(thin.then(Affine::shift(v3(5.0, 5.0, 2.0))))
        .unwrap();
    let at = too_thin(&hollowed(&cube, &hair));
    assert!(at.distance_to(v3(5.0, 5.0, 2.0)) < 1.001, "{at:?}");
}

#[test]
fn a_narrow_slit_is_written() {
    // 0.0000005 mm between two arms
    let low = 5.0;
    let high = 5.000_000_5;
    let arms = [
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, low),
        (2.0, low),
        (2.0, high),
        (10.0, high),
        (10.0, 10.0),
        (0.0, 10.0),
    ];
    let row = |y: f64| arms.map(|(x, z)| v3(x, y, z));
    let points = [row(0.0), row(10.0)].concat();
    let mut corners = Vec::new();
    for [a, b, c] in [
        [3, 0, 1],
        [3, 1, 2],
        [3, 7, 0],
        [3, 4, 7],
        [4, 5, 6],
        [4, 6, 7],
    ] {
        corners.extend([[a, b, c], [a + 8, c + 8, b + 8]]);
    }
    for k in 0..8 {
        let n = (k + 1) % 8;
        corners.extend([[k, k + 8, n], [n, k + 8, n + 8]]);
    }
    let f = step(&mesh(points, corners));
    assert_eq!(f.faces, 10);
    Lines::of(&f).assert_closed();
}

#[test]
fn a_tiny_shape_that_lies_askew_keeps_its_angles() {
    // the sides of the hollow are 0.000006 mm wide, and rounding to 0.000000001 mm would tilt them
    // by a hundredth of a degree
    let thin = Affine::scale(0.000_006, 0.000_006, 1.0, ORIGIN);
    let hair = stood(1.0, 1.0, 8.0, v3(0.0, 0.0, 1.0))
        .moved(thin.then(Affine::shift(v3(5.0, 5.0, 0.0))))
        .unwrap();
    let turn = Affine::turn_x(33.0).then(Affine::turn_z(21.0));
    let s = hollowed(&plate(10.0, 10.0, 10.0), &hair)
        .moved(turn)
        .unwrap();
    let f = step(&s);
    assert_eq!(f.faces, 12);
    assert!(f.off < 1e-9, "{}", f.off);
    let written: HashSet<[i64; 3]> = f
        .text()
        .lines()
        .filter_map(|l| l.split_once("CARTESIAN_POINT('',("))
        .map(|(_, rest)| {
            let numbers = rest.trim_end_matches("));").split(',');
            let steps = numbers.map(|n| (n.parse::<f64>().unwrap() * 1e12).round() as i64);
            steps.collect::<Vec<_>>().try_into().unwrap()
        })
        .collect();
    for p in s.points() {
        let steps = [p.x, p.y, p.z].map(|x| (x * 1e12).round() as i64);
        assert!(written.contains(&steps), "{p:?}");
    }
}

#[test]
fn points_inside_of_a_face_count_for_how_far_it_is_off() {
    // the rim is 0.00000007 mm above the middle and one point as much below it. So only the plane
    // of the middle is near enough to all, and not one through the rim, where the corners of the
    // face are
    let bent = uneven(10.0, |x, y| {
        if x == 0 || y == 0 || x == 5 || y == 5 {
            10.000_000_07
        } else if x == 3 && y == 3 {
            9.999_999_93
        } else {
            10.0
        }
    });
    let f = step(&bent);
    assert_eq!(f.faces, 6);
    assert_near(f.off, 7e-8, 1e-9);
    assert!(f.text().contains(",10.));\n"));
    Lines::of(&f).assert_closed();
}
