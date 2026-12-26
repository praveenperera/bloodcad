//! What joining, cutting and intersecting give, judged with whole numbers of any length

use feruscad_kernel::trig::sin_cos;
use feruscad_kernel::{
    Affine, BoxPosition, FaceName, FileError, FileMesh, Look, Loop, Operation, Profile,
    RingOptions, RoundOptions, ShapeErrorKind, Solid, Tolerance, V3, block, cone, extrude, sphere,
    v2, v3,
};
use feruscad_stress::hostile::judge::{HostileVerdict, MOST_ASTRAY};
use feruscad_stress::hostile::recipes::{Hostile, Recipe};

/// Whether each triangle has the name of a face that reaches to its middle but for 0.0004 mm
fn is_named_right(v: &HostileVerdict) -> bool {
    v.misnamed.is_none_or(|(off, _)| off < 4e-4)
}

/// The verdicts of the first seeds of a family
fn verdicts(family: Hostile, seeds: u64) -> Vec<HostileVerdict> {
    let all: Vec<HostileVerdict> = (1..=seeds)
        .filter_map(|seed| Some(Recipe::build(family, seed).ok()?.judged(seed, 100)))
        .collect();
    assert!(all.len() as u64 > seeds / 8, "{family:?}: {}", all.len());
    all
}

/// What has to hold for every result, however hostile the solids are
fn assert_sound(family: Hostile, seeds: u64) -> Vec<HostileVerdict> {
    let all = verdicts(family, seeds);
    for v in &all {
        assert!(!v.is_unsound() && !v.is_unanswered(), "{family:?}: {v:?}");
        assert!(!v.zero_edge, "{family:?} left a zero-length edge: {v:?}");
        assert!(!v.is_volume_wrong(), "{family:?}: {v:?}");
    }
    all
}

#[test]
fn blocks_with_whole_corners_give_the_exact_solid() {
    for v in assert_sound(Hostile::Whole, 120) {
        assert_eq!(v.astray_by(), 0.0, "{v:?}");
        // nothing is left of some, and they stop there
        assert!(v.places > 20, "{v:?}");
        assert!(
            v.volume_off.map_or(v.named == 0, |off| off.abs() < 1e-10),
            "{v:?}"
        );
        assert!(v.misnamed.is_none_or(|(off, _)| off < 1e-12), "{v:?}");
    }
}

#[test]
fn plates_that_people_draw_have_no_wrong_place() {
    for v in assert_sound(Hostile::Ordinary, 40) {
        assert!(v.places > 80 && v.named > 20, "{v:?}");
        assert_eq!(v.astray_by(), 0.0, "{v:?}");
        assert!(v.books_off < 1e-6 && v.swapped_off < 1e-5, "{v:?}");
        assert!(!v.swapped_refused, "{v:?}");
        assert!(v.misnamed.is_some_and(|(off, _)| off < 1e-5), "{v:?}");
    }
}

#[test]
fn hostile_solids_go_wrong_by_less_than_a_thin_wall() {
    // walls and tips of a few specks can go, and nothing deeper does
    for (family, seeds) in [
        (Hostile::Planes, 1500),
        (Hostile::TurnedPlanes, 1500),
        (Hostile::Hinge, 300),
        (Hostile::Tips, 400),
        (Hostile::Slivers, 300),
        (Hostile::Tangent, 30),
        (Hostile::Walls, 150),
        (Hostile::Hollow, 150),
    ] {
        for v in assert_sound(family, seeds) {
            assert!(!v.is_wrong(), "{family:?}: {v:?}");
        }
    }
    // steps that each move a border by less than a speck add up over a long chain
    for v in assert_sound(Hostile::LongPlanes, 1500) {
        assert!(v.astray_by() < MOST_ASTRAY, "LongPlanes: {v:?}");
        assert!(is_named_right(&v), "LongPlanes: {v:?}");
    }
}

#[test]
fn shapes_of_every_other_family_go_wrong_by_no_more_either() {
    for (family, seeds) in [
        (Hostile::Sizes, 40),
        (Hostile::Holes, 6),
        (Hostile::Far, 20),
        (Hostile::Shapes, 40),
        (Hostile::Same, 4),
        (Hostile::Curves, 6),
        (Hostile::Many, 40),
    ] {
        for v in assert_sound(family, seeds) {
            assert!(!v.is_wrong(), "{family:?}: {v:?}");
        }
    }
    // a border can move a bit farther than any surface
    for (family, seeds) in [(Hostile::Fine, 20), (Hostile::Ramps, 200)] {
        for v in assert_sound(family, seeds) {
            assert!(v.astray_by() < MOST_ASTRAY, "{family:?}: {v:?}");
            assert!(is_named_right(&v), "{family:?}: {v:?}");
        }
    }
    // probe the previously worst Fine seeds with 300 samples as well
    for seed in [11, 13] {
        let v = Recipe::build(Hostile::Fine, seed)
            .unwrap()
            .judged(seed, 300);
        assert!(!v.is_unsound() && !v.is_unanswered(), "Fine {seed}: {v:?}");
        assert!(!v.zero_edge, "Fine {seed} left a zero-length edge: {v:?}");
        assert!(v.astray_by() < MOST_ASTRAY, "Fine {seed}: {v:?}");
        if seed == 11 {
            assert!(v.unfiled.is_none(), "Fine 11 could not be filed: {v:?}");
        }
    }
}

#[test]
fn steps_below_a_speck_add_up_to_a_few_thousandths_at_most() {
    // 100 steps that each reach a little farther can still add up past MOST_ASTRAY; seeds 4 and 11
    // are the worst of the first ones
    for (family, seeds, most) in [(Hostile::Creep, [4, 11], 1e-3)] {
        for seed in seeds {
            let v = Recipe::build(family, seed).unwrap().judged(seed, 300);
            assert!(!v.is_unsound() && !v.is_unanswered(), "{family:?}: {v:?}");
            // one that stays below was cured, and has to leave this test
            let is_known = v.astray_by() > MOST_ASTRAY && v.astray_by() < most;
            assert!(is_known, "{family:?}: {v:?}");
        }
    }
}

fn between(low: V3, high: V3) -> Solid {
    block(high - low, BoxPosition::Corner(low)).unwrap()
}

/// A round piece of pie with a radius of 1 mm, whose outline has points 0.000018 mm apart
fn dense(count: u32) -> Solid {
    let mut points: Vec<_> = (0..=count)
        .map(|i| {
            let (s, c) = sin_cos(1.8e-5 * f64::from(i));
            v2(c, s)
        })
        .collect();
    points.push(v2(0.0, 0.0));
    let outline = Profile::new(Loop::polygon(&points).unwrap()).unwrap();
    extrude(&outline, 2.0, Tolerance::STANDARD).unwrap()
}

#[test]
fn a_corner_stays_beside_a_run_of_short_edges() {
    let tip = between(v3(-0.005, -0.005, 1.5), v3(0.005, 0.005, 3.0));
    for count in [60, 300, 1000] {
        let part = dense(count);
        // less than a speck of it can be in the tip, and that counts as nothing
        let shared = part.intersect(&tip).map_or(0.0, |s| s.volume());
        let lost = part.volume() - part.cut(&tip).unwrap().volume() - shared;
        // no more than a speck off everywhere
        assert!(lost.abs() < 2.0 * 2.0 * 2e-5 * 2.1, "{count}: {lost:e}");
    }
}

#[test]
fn sheets_under_two_specks_can_count_as_nothing_in_one_order() {
    // a thick one and a flat one that stand at a right angle, with a step of 0.000015 mm
    let sheets = |a: f64, b: f64| {
        [
            between(v3(4.92446, 0.41796, 0.04), v3(4.92446 + a, 2.55398, 4.26)),
            between(
                v3(0.692134, 0.417945, 0.04),
                v3(4.92446, 0.417945 + b, 4.26),
            ),
        ]
    };
    let volume = |p: &Solid, q: &Solid| p.union(q).map(|s| s.volume()).map_err(|e| e.kind);
    let [one, other] = sheets(2.6e-5, 3e-5);
    assert!(volume(&other, &one).unwrap() > 7e-4);
    // under two specks, one order can drop part or all of the thinner sheet while keeping the rest
    match volume(&one, &other) {
        Ok(v) => assert!(v > 5e-4, "{v}"),
        Err(e) => assert_eq!(e, ShapeErrorKind::Nothing),
    }
    // from two and a half specks on, both orders keep them
    let [one, other] = sheets(5e-5, 5e-5);
    for (p, q) in [(&one, &other), (&other, &one)] {
        assert!(volume(p, q).unwrap() > 1.2e-3);
    }
}

/// Blocks with sloping sides by their corners, and how each joins the ones before
const WEDGES: [(Operation, [[f64; 3]; 6]); 7] = [
    (
        Operation::Union,
        [
            [16.59474, 13.92978, -10.12047],
            [14.11775, 14.69258, -12.20356],
            [11.31828, 15.89093, -13.53908],
            [9.86043, 13.40108, -12.7173],
            [12.6599, 12.20273, -11.38178],
            [15.13689, 11.43994, -9.29869],
        ],
    ),
    (
        Operation::Union,
        [
            [9.87686, 13.65793, -8.25933],
            [11.33471, 16.14778, -9.08111],
            [12.17393, 11.37279, -11.10786],
            [16.33492, 13.37808, -8.60237],
            [13.63178, 13.86264, -11.92964],
            [14.87707, 10.88823, -7.78059],
        ],
    ),
    (
        Operation::Intersect,
        [
            [15.17365, 12.45251, -13.4668],
            [13.63178, 13.86264, -11.92964],
            [13.97859, 14.48296, -9.43492],
            [12.52074, 11.99311, -8.61314],
            [12.17393, 11.37279, -11.10786],
            [13.7158, 9.96266, -12.64502],
        ],
    ),
    (
        Operation::Union,
        [
            [12.65988, 12.20274, -11.38178],
            [13.11154, 13.03692, -8.05312],
            [14.56939, 15.52677, -8.8749],
            [15.23222, 11.41539, -9.20395],
            [14.11773, 14.69259, -12.20356],
            [16.69007, 13.90524, -10.02573],
        ],
    ),
    (
        Operation::Cut,
        [
            [12.17393, 11.37279, -11.10786],
            [16.43413, 14.04276, -10.06311],
            [14.49033, 10.72296, -8.9674],
            [16.43336, 14.04357, -10.06203],
            [14.11773, 14.69259, -12.20356],
            [14.48956, 10.72377, -8.96632],
        ],
    ),
    (
        Operation::Union,
        [
            [14.11773, 14.69259, -12.20356],
            [9.40249, 13.78864, -8.70483],
            [12.17393, 11.37279, -11.10786],
            [9.40242, 13.78865, -8.70492],
            [11.34629, 17.10844, -9.80054],
            [11.34622, 17.10845, -9.80063],
        ],
    ),
    (
        Operation::Union,
        [
            [13.84174, 12.89512, -14.48856],
            [11.97251, 14.11787, -14.09988],
            [13.63177, 13.86263, -11.92963],
            [12.17393, 11.37279, -11.10786],
            [10.51467, 11.62802, -13.2781],
            [12.38389, 10.40528, -13.66678],
        ],
    ),
];

#[test]
fn a_result_does_not_cross_itself_along_edges() {
    let [first, rest @ ..] = WEDGES.map(|(op, corners)| {
        let corners = corners.map(|[x, y, z]| v3(x, y, z));
        (op, Solid::hull_of_points(&corners).unwrap())
    });
    let made = rest.iter().fold(first.1, |part, (op, tool)| {
        part.combine(tool, *op, Look::Changed).unwrap()
    });
    assert!((made.volume() - 23.18497).abs() < 1e-5, "{}", made.volume());
    assert_eq!(made.self_crossing().unwrap(), None);
    // the non-crossing result still touches itself along a crease, which a file refuses
    assert!(matches!(
        FileMesh::new([&made]),
        Err(FileError::TouchingSurfaces)
    ));
}

#[test]
fn a_named_face_keeps_only_its_own_triangles() {
    let a = between(
        v3(2.999_997, 1.0, 2.000_001),
        v3(3.999_998, 3.000_004, 3.999_998),
    )
    .named("a")
    .unwrap();
    let b = between(
        v3(0.0, 2.999_999, 0.000_001),
        v3(2.999_999, 4.000_004, 4.000_002),
    )
    .named("b")
    .unwrap();
    let c = between(
        v3(2.000_004, 2.000_001, 1.0),
        v3(3.999_999, 3.000_001, 2.000_001),
    )
    .named("c")
    .unwrap();
    let made = a.union(&b).unwrap().union(&c).unwrap();
    let side = made
        .choose_named(&FaceName::feature("c").side(2, 4))
        .unwrap();
    let highest_z = side
        .triangles_on(&made)
        .unwrap()
        .iter()
        .map(|&t| {
            let [p, q, r] = made.triangle(t);
            (p.z + q.z + r.z) / 3.0
        })
        .fold(f64::NEG_INFINITY, f64::max);
    // `c` ends at z = 2.000001; a triangle at z = 2.333 belongs to `a`, not `c`
    assert!(highest_z <= 2.001, "highest_z = {highest_z}");
}

#[test]
#[ignore = "open: a stuck corner at an acute crease can let the second solid win a flush face"]
fn the_first_solid_keeps_its_name_on_a_flush_face_beside_a_crease() {
    let tolerance = Tolerance::new(0.05, 15.0).unwrap();
    let ball = sphere(
        4.0,
        RingOptions {
            tolerance,
            ..RingOptions::default()
        },
    )
    .unwrap()
    .named("sphere")
    .unwrap()
    .moved(Affine::shift(v3(-4.0, -3.0, 0.0)))
    .unwrap();
    let tip = cone(
        2.0,
        0.0,
        2.0,
        RoundOptions {
            tolerance,
            ..RoundOptions::default()
        },
    )
    .unwrap()
    .named("cone")
    .unwrap()
    .moved(Affine::turn_y(90.0).then(Affine::shift(v3(-2.0, 0.0, 2.0))))
    .unwrap();
    let both = ball.union(&tip).unwrap();
    let cutter = between(v3(-4.0, -5.0, 0.0), v3(-2.0, 2.0, 6.0))
        .named("cutter")
        .unwrap();
    let cut = both.cut(&cutter).unwrap();
    let face = cut
        .choose_named(&FaceName::feature("cutter").side(1, 4))
        .unwrap();
    // outside the sphere of radius 4 at (-4, -3, 0), `cutter` only touches `cone start` at x = -2
    let wrong_area: f64 = face
        .triangles_on(&cut)
        .unwrap()
        .iter()
        .filter_map(|&t| {
            let [p, q, r] = cut.triangle(t);
            let m = (p + q + r) * (1.0 / 3.0);
            ((m - v3(-4.0, -3.0, 0.0)).len() > 4.01).then(|| (q - p).cross(r - p).len() / 2.0)
        })
        .sum();
    assert!(
        wrong_area < 1e-6,
        "cutter took {wrong_area} mm^2 of cone start"
    );
}
