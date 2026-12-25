//! Distances and movements between parts

use std::f64::consts::PI;

use crate::asking::{cup, expect_right, expect_told, expect_wrong, lathe, shifted, told, wrongs};
use crate::dice::Dice;
use crate::shapes::{P, Shape, all, block, faces, moved, post};

const CUBE: [f64; 3] = [10.0; 3];

fn cube(x: f64, y: f64) -> Shape {
    block(CUBE, [x, y, 0.0])
}

#[test]
fn distances_and_movements_between_parts() {
    // a pin of 7.6 mm in the hole of the cup, 0.5 mm above its floor
    let pin = lathe(&[(0.0, 0.0), (3.8, 0.0), (3.8, 20.0), (0.0, 20.0)]);
    let parts = [("cup", cup()), ("pin", shifted(&pin, [0.0, 0.0, 3.5]))];
    expect_right(
        &parts,
        "gap cup pin 0.2
gap all min 0.15
free pin slide 0 0 30
free pin turn 360 around z 0 0 min 0.1
stopped pin slide +-3 0 0
stopped pin slide 0 0 -2 after 0.5
gap cup pin min 1 when pin slide 0 0 20
part pin
bounds -3.8 -3.8 3.5 to 3.8 3.8 23.5
part cup, pin
bodies 1
part cup + pin
air at 0 0 from 3 to 3.5
volume 3300 to 4300",
    );
    expect_wrong(
        &parts,
        &[
            (
                "gap cup pin 0.4",
                "cup and pin are 0.2 mm apart at 3.694, 1.25, 12",
            ),
            (
                "gap cup pin max 0.1",
                "cup and pin are 0.2 mm apart at 3.694, 1.25, 12",
            ),
            (
                "free pin slide 0 0 -2",
                "pin slide 0, 0, -2: pin runs into cup after 0.517 mm, at 3.742, -0.618, 2.995",
            ),
            (
                "free pin turn 360 around z 0 0 min 0.3",
                "pin turn 360: pin and cup are 0.2 mm apart after 0 degrees, at 3.694, 1.25, 12",
            ),
            (
                "stopped pin slide 0 0 30",
                "pin slide 0, 0, 30: nothing stops it",
            ),
            (
                "stopped pin slide 0 0 -2 after 1",
                "pin slide 0, 0, -2: pin runs into cup after 0.51 mm, at 3.742, -0.618, 2.995",
            ),
            (
                "gap all min 0 when pin slide 3 0 0",
                "cup and pin overlap at 6.734, -0.67, 11.995",
            ),
        ],
    );
}

#[test]
fn a_gap_that_no_pair_keeps_is_wrong() {
    let parts = [
        ("a", block([1.0; 3], [0.0; 3])),
        ("b", block([1.0; 3], [11.0, 0.0, 0.0])),
    ];
    expect_wrong(
        &parts,
        &[
            ("gap all max 1", "a and b are more than 2 mm apart"),
            ("gap all 1", "a and b are more than 2.05 mm apart"),
            ("gap all 1 to 3", "a and b are more than 4 mm apart"),
        ],
    );
    expect_right(&parts, "gap all min 9\ngap all 9 to 11\ngap all max 10.1");
}

#[test]
fn each_body_of_a_part_counts_where_parts_meet() {
    // one body touches the wall of the block b, or stays away from it, and the other one lies inside of b
    let b = block([40.0, 30.0, 30.0], [10.0, -10.0, -10.0]);
    for x in [0.0, -2.0] {
        let parts = [
            ("a", all(&[cube(x, 0.0), cube(30.0, 0.0)])),
            ("b", b.clone()),
        ];
        for line in ["gap a b min 0", "gap b a min 0"] {
            expect_told(&parts, line, &["FAIL ", " overlap at 3"]);
        }
        expect_told(
            &parts,
            "free a slide -1 0 0",
            &["FAIL ", " runs into b after 0 mm, at 3"],
        );
    }
    expect_right(
        &[("a", cube(0.0, 0.0)), ("b", b)],
        "gap a b 0\nfree a slide -1 0 0",
    );
}

#[test]
fn a_part_with_open_edges_is_not_measured_also_where_no_name_says_that_it_is_in_the_way() {
    let mut open = cube(30.0, 0.0);
    open.truncate(11);
    let said = told(
        &[("a", cube(0.0, 0.0)), ("b", open)],
        "free a slide 25 0 0\ngap a b min 0",
    );
    for line in ["1 free a slide 25 0 0", "2 gap a b min 0"] {
        assert!(
            said.contains(&format!("FAIL    {line}\n          b has open edges")),
            "{said}"
        );
    }
}

#[test]
fn how_far_a_part_slides_has_the_tolerance_of_a_length() {
    let parts = [("a", cube(0.0, 0.0)), ("b", cube(15.0, 0.0))];
    expect_right(
        &parts,
        "stopped a slide 20 0 0 after 5
stopped a slide 20 0 0 after 5.5 within 0.6
within 0.6
stopped a slide 20 0 0 after 5.5",
    );
    for line in [
        "stopped a slide 20 0 0 after 4.1",
        "stopped a slide 20 0 0 after 5.9",
        "within 0.05\nstopped a slide 20 0 0 after 5.5",
    ] {
        expect_told(&parts, line, &["FAIL "]);
    }
    expect_told(
        &parts,
        "gap a b 5 when a slide 2 0 0, a slide 0 1 0",
        &["`a` moves twice here"],
    );
}

fn slab(x: (f64, f64), y: (f64, f64), z: (f64, f64)) -> Shape {
    block([x.1 - x.0, y.1 - y.0, z.1 - z.0], [x.0, y.0, z.0])
}

fn spun(shape: &Shape, degrees: f64) -> Shape {
    let (s, c) = (degrees * PI / 180.0).sin_cos();
    moved(shape, |[x, y, z]| [x * c - y * s, x * s + y * c, z])
}

/// An arm that turns around z above a floor, with a fin of 0.1 mm that goes down to `low`
///
/// Its two bodies leave a gap between them, since a clean file has no faces that cross
fn arm(low: f64) -> Shape {
    all(&[
        slab((-5.0, 50.0), (-5.0, 5.0), (5.0, 10.0)),
        slab((42.0, 48.0), (-0.05, 0.05), (low, 4.9)),
    ])
}

/// A floor with a nose of 0.1 mm at an angle, which is 1 mm high
fn floor_with_nose(degrees: f64) -> Shape {
    let nose = slab((44.0, 46.0), (-0.05, 0.05), (0.1, 1.0));
    all(&[
        slab((-100.0, 100.0), (-100.0, 100.0), (-5.0, 0.0)),
        spun(&nose, degrees),
    ])
}

#[test]
fn a_turn_finds_a_thin_nose_anywhere_on_its_way() {
    // the fin and the nose share a place for a quarter of a degree, which steps of some degrees go over
    for at in [3.3, 47.1, 91.7, 178.0, 179.9] {
        for low in [0.0, 0.4] {
            let parts = [("arm", arm(low)), ("floor", floor_with_nose(at))];
            let (from, to) = (at - 0.2, at - 0.1);
            expect_right(
                &parts,
                &format!("stopped arm turn 180 around z 0 0 after {from} to {to}"),
            );
            expect_told(
                &parts,
                "free arm turn 180 around z 0 0",
                &["arm runs into floor after"],
            );
            // the other way around, and far beyond it
            let (least, most) = (360.0 - at - 0.2, 360.0 - at - 0.1);
            expect_right(
                &parts,
                &format!(
                    "stopped arm turn -360 around z 0 0 after {least} to {most}\nfree arm turn {from} around z 0 0"
                ),
            );
        }
    }
    expect_wrong(
        &[("arm", arm(1.05)), ("floor", floor_with_nose(91.7))],
        &[
            (
                "stopped arm turn 180 around z 0 0",
                "arm turn 180: nothing stops it",
            ),
            (
                "stopped arm turn 720 around z 0 0",
                "arm turn 720: nothing stops it",
            ),
        ],
    );
}

#[test]
fn a_turn_tells_how_close_it_comes_to_a_thin_nose() {
    let parts = [("arm", arm(1.05)), ("floor", floor_with_nose(91.7))];
    expect_right(&parts, "free arm turn 180 around z 0 0 min 0.04");
    expect_told(
        &parts,
        "free arm turn 180 around z 0 0 min 0.1",
        &["FAIL ", "arm and floor are 0.0"],
    );
    // a gap that is too small by a hair counts too
    let parts = [("arm", arm(1.099)), ("floor", floor_with_nose(91.7))];
    let said = "arm and floor are 0.1 mm apart after 91.";
    expect_told(
        &parts,
        "free arm turn 180 around z 0 0 min 0.1",
        &["FAIL ", said],
    );
    expect_right(&parts, "free arm turn 180 around z 0 0 min 0.0985");
}

#[test]
fn a_part_that_begins_slowly_and_gets_faster_is_not_lost() {
    // the slide takes back what the turn does at first, so the sled stands almost still and then leaves
    let sled = slab((9999.95, 10000.05), (-0.05, 0.05), (0.0, 1.0));
    let bed = all(&[
        slab((9999.0, 10001.0), (-1.0, 1.0), (-5.0, 0.0)),
        slab((9999.5, 9999.7), (-0.2, 0.2), (0.1, 0.9)),
    ]);
    let parts = [("sled", sled), ("bed", bed)];
    let way = "sled turn 180 around z 0 0 slide 0 -31415.92653589793 0";
    expect_right(&parts, &format!("stopped {way} after 0.4 to 0.5"));
    let said = wrongs(&parts, &format!("free {way}"));
    assert!(said.contains("sled runs into bed after 0.4"), "{said}");
}

#[test]
fn a_slide_finds_a_thin_nose_anywhere_on_its_way() {
    let sled = all(&[
        slab((0.0, 20.0), (-5.0, 5.0), (4.0, 8.0)),
        slab((19.9, 20.0), (-5.0, 5.0), (0.0, 3.9)),
    ]);
    for at in [21.03, 97.41, 219.0, 319.9] {
        let bed = all(&[
            slab((-10.0, 400.0), (-20.0, 20.0), (-5.0, 0.0)),
            slab((at, at + 0.1), (0.0, 10.0), (0.1, 3.0)),
        ]);
        let parts = [("sled", sled.clone()), ("bed", bed)];
        let (far, half) = (at - 20.0, (at - 20.0) / 2.0);
        expect_right(
            &parts,
            &format!(
                "stopped sled slide 300 0 0 after {far} within 0.05\nfree sled slide {far} 0 0"
            ),
        );
        expect_told(
            &parts,
            "free sled slide 300 0 0",
            &["sled runs into bed after"],
        );
        // both move, and meet in the middle
        expect_right(
            &parts,
            &format!("free sled slide {half} 0 0, bed slide {} 0 0", -half),
        );
        expect_told(
            &parts,
            "free sled slide 200 0 0, bed slide -200 0 0",
            &["sled runs into bed after"],
        );
        // it goes over the nose
        expect_right(&parts, "free sled slide 300 0 0 when sled slide 0 0 3.2");
    }
}

/// The share of a slide of the first of two boxes at which they begin to overlap by so much along all axes
fn overlap_of(a: [P; 2], b: [P; 2], slide: P, deep: f64) -> Option<f64> {
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for k in 0..3 {
        // both ends have to reach that far into each other
        let (ahead, behind) = (b[0][k] - a[1][k] + deep, b[1][k] - a[0][k] - deep);
        if slide[k] == 0.0 {
            if ahead > 0.0 || behind < 0.0 {
                return None;
            }
        } else {
            let (p, q) = (ahead / slide[k], behind / slide[k]);
            (from, to) = (from.max(p.min(q)), to.min(p.max(q)));
        }
    }
    (from < to).then_some(from)
}

#[test]
fn a_box_never_slides_through_another_one_and_may_slide_along_it() {
    // sizes and places from a few numbers, so that sides often lie in one plane
    let mut turn = 0_usize;
    let mut pick = |from: &[f64]| {
        turn += 1;
        from[turn * turn * 7 % 1013 % from.len()]
    };
    let (mut hits, mut misses) = (0, 0);
    for _ in 0..1500 {
        let mut size = || {
            [
                pick(&[0.3, 0.5, 4.0, 10.0]),
                pick(&[0.5, 4.0, 10.0]),
                pick(&[4.0, 10.0]),
            ]
        };
        let (own, other) = (size(), size());
        let far = pick(&[0.0, 0.1, 5.05, 99.1, 240.0]);
        let beside = [
            pick(&[-10.0, -4.0, 0.0, 0.0, 2.0, 4.0, 10.0]),
            pick(&[-4.0, 0.0, 0.0, 4.0, 10.0]),
        ];
        let slide = [
            pick(&[40.0, 150.0, 300.0]),
            pick(&[0.0, 0.0, 0.0, 7.0]),
            pick(&[0.0, 0.0, -3.0]),
        ];
        let at = [own[0] + far, beside[0], beside[1]];
        let boxes = [[[0.0; 3], own], [at, [0, 1, 2].map(|k| at[k] + other[k])]];
        let parts = [("sled", block(own, [0.0; 3])), ("wall", block(other, at))];
        let long = slide.iter().map(|x| x * x).sum::<f64>().sqrt();
        let [x, y, z] = slide;
        let way = format!("sled slide {x} {y} {z}");
        let overlap = |deep: f64| overlap_of(boxes[0], boxes[1], slide, deep);
        match overlap(0.01) {
            // between two looks a little more than what counts can pass
            Some(_) if overlap(0.0201).is_none() => {}
            Some(from) => {
                hits += 1;
                expect_right(
                    &parts,
                    &format!("stopped {way} after {} within 0.02", from * long),
                );
                expect_told(&parts, &format!("free {way}"), &["FAIL ", "runs into wall"]);
            }
            None => {
                misses += 1;
                expect_right(&parts, &format!("free {way}"));
                expect_told(
                    &parts,
                    &format!("stopped {way}"),
                    &["FAIL ", "nothing stops it"],
                );
            }
        }
    }
    assert!(hits > 300 && misses > 300, "{hits} and {misses}");
}

/// A bar around the x axis from 45 to 55 mm, with its sides in so many strips on top of each other
fn striped_bar(strips: usize) -> Shape {
    let ring = |k: usize| {
        let z = k as f64 / strips as f64;
        [
            [45.0, -0.75, z],
            [55.0, -0.75, z],
            [55.0, 0.75, z],
            [45.0, 0.75, z],
        ]
    };
    let mut out = Shape::new();
    for k in 0..strips {
        let (low, high) = (ring(k), ring(k + 1));
        for i in 0..4 {
            let j = (i + 1) % 4;
            out.extend([[low[i], low[j], high[j]], [low[i], high[j], high[i]]]);
        }
    }
    let (low, high) = (ring(0), ring(strips));
    out.extend([[low[0], low[2], low[1]], [low[0], low[3], low[2]]]);
    out.extend([[high[0], high[1], high[2]], [high[0], high[2], high[3]]]);
    out
}

#[test]
fn how_fine_the_triangles_are_does_not_decide_what_stops_a_turn() {
    // the lower outer corners meet after 92.25 - 2 atan(0.75 / 45) degrees
    let hit = 92.25 - 2.0 * (0.75_f64 / 45.0).atan().to_degrees();
    for strips in [1, 10, 250] {
        let bar = striped_bar(strips);
        let parts = [("arm", bar.clone()), ("post", spun(&bar, 92.25))];
        expect_right(
            &parts,
            &format!("stopped arm turn 180 around z 0 0 after {hit} within 0.03"),
        );
        expect_told(
            &parts,
            "free arm turn 180 around z 0 0",
            &["FAIL ", "arm runs into post"],
        );
    }
}

/// The same surface with each triangle in four
pub fn finer(shape: &Shape) -> Shape {
    let middle = |a: P, b: P| [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0);
    shape
        .iter()
        .flat_map(|&[a, b, c]| {
            let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
            [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
        })
        .collect()
}

#[test]
fn a_blade_on_its_way_meets_what_it_meets_at_fixed_places() {
    const LOOKS: usize = 300;
    let mut dice = Dice(5);
    let mut between = |low: f64, high: f64| low + (high - low) * dice.roll(10_001) as f64 / 1e4;
    let (mut hits, mut misses) = (0, 0);
    for round in 0..60 {
        // two thin blades that lean, each somewhere between 15 and 30 mm from the axis
        let mut blade = || {
            let size = [between(4.0, 12.0), between(0.2, 0.8), between(2.0, 8.0)];
            let (lean, turn) = (between(-60.0, 60.0), between(0.0, 180.0));
            let at = [between(15.0, 30.0), between(-3.0, 3.0), between(-4.0, 4.0)];
            let (s, c) = (lean * PI / 180.0).sin_cos();
            let own = moved(&block(size, size.map(|x| -x / 2.0)), |[x, y, z]| {
                [x, y * c - z * s, y * s + z * c]
            });
            shifted(&spun(&own, turn), at)
        };
        let (mut a, mut b) = (blade(), spun(&blade(), 100.0));
        for _ in 0..round % 3 {
            (a, b) = (finer(&a), finer(&b));
        }
        let parts = [("a", a), ("b", b)];
        let rise = [0.0, 3.0][round % 2];
        let way = |share: f64| {
            let (turn, rise) = (180.0 * share, rise * share);
            format!("a turn {turn} around z 0 0 slide 0 0 {rise}")
        };
        let mut poses = "gap a b min 0\n".to_owned();
        for k in 1..=LOOKS {
            poses += &format!("gap a b min 0 when {}\n", way(k as f64 / LOOKS as f64));
        }
        let meets: Vec<bool> = told(&parts, &poses)
            .lines()
            .filter(|l| l.contains(" gap a b min 0"))
            .map(|l| l.starts_with("FAIL"))
            .collect();
        assert_eq!(meets.len(), LOOKS + 1);
        if meets[0] {
            continue;
        }
        let (free, stopped) = (
            format!("free {}", way(1.0)),
            format!("stopped {}", way(1.0)),
        );
        // what shares a place at two looks in a row does it for some tenths of a mm
        if let Some(k) = meets.windows(2).position(|w| w[0] && w[1]) {
            hits += 1;
            let most = 180.0 * k as f64 / LOOKS as f64;
            expect_right(&parts, &format!("{stopped} after 0 to {}", most + 0.01));
            expect_told(&parts, &free, &["FAIL ", "a runs into b"]);
        } else if !meets.contains(&true) {
            // nothing, or a contact between two looks. There both have to say where, and be right
            let said = told(&parts, &stopped);
            if said.contains("nothing stops it") {
                misses += 1;
                expect_right(&parts, &free);
            }
        }
    }
    assert!(hits > 20 && misses > 10, "{hits} and {misses}");
}

#[test]
fn posts_with_one_outline_do_not_go_into_each_other_unseen() {
    // the lower edge of the upper post touches after 1 mm. Then both share a wedge of 45 degrees at one side, and the ball
    // in it is 2 - sqrt(2) times as wide as it is deep. One of 0.02 mm fits at 0.0341 mm
    for wide in [0.1, 0.2, 0.4, 3.0, 20.0] {
        let parts = [
            ("lower", post(wide, 0.0, false, 5.0)),
            ("upper", post(wide, 6.0, true, 10.0 + 2.0 * wide)),
        ];
        expect_right(
            &parts,
            "free upper slide 0 0 -1
free upper slide 0 0 -1.0165
stopped upper slide 0 0 -1.0342 after 1.017",
        );
        for deep in [1.0342, 1.04, 1.044, 1.1] {
            let slide = format!("upper slide 0 0 -{deep}");
            let all = told(&parts, &format!("free {slide}"));
            assert!(
                all.contains(&format!("FAIL    1 free {slide}")),
                "{wide}: {all}"
            );
        }
    }
}

#[test]
fn a_gem_in_a_plate_up_to_its_sharp_edge_is_not_a_touch() {
    // four edges around, a tip above and one below. All of the lower half is in the plate. The plate's top cuts the lower
    // faces right below the edges, where the upper faces leave no room for a ball that touches both
    let around = [
        [5.0, 0.0, 0.0],
        [0.0, 5.0, 0.0],
        [-5.0, 0.0, 0.0],
        [0.0, -5.0, 0.0],
    ];
    let gem: Shape = (0..4)
        .flat_map(|k| {
            let (a, b) = (around[k], around[(k + 1) % 4]);
            [[a, b, [0.0, 0.0, 2.0]], [b, a, [0.0, 0.0, -2.0]]]
        })
        .collect();
    let plate = |top: f64| block([90.0, 80.0, 30.0], [-20.0, -25.0, top - 30.0]);
    for (top, others) in [
        (0.0, 0),
        (0.00001, 0),
        (0.0001, 0),
        (0.0002, 0),
        (0.01, 0),
        // others of the same part only stand on the plate with their tips, and come first
        (0.0, 3),
        (0.0001, 3),
    ] {
        let standing = (1..=others).map(|k| shifted(&gem, [12.0 * f64::from(k), 0.0, 2.0 + top]));
        let gems: Vec<Shape> = standing.chain([gem.clone()]).collect();
        let parts = [("gem", all(&gems)), ("plate", plate(top))];
        for line in [
            "free gem slide 3 0 0",
            "free gem slide 0 0 1.9",
            "gap gem plate 0",
        ] {
            let all = told(&parts, line);
            assert!(all.contains(&format!("FAIL    1 {line}")), "{top}: {all}");
        }
    }
    expect_right(
        &[("gem", gem), ("plate", plate(-2.0))],
        "free gem slide 3 0 0
free gem slide 0 0 1.9
gap gem plate 0",
    );
}

/// A leg of 1 by 1 mm that ends in a ridge of 90 degrees along y, 0.5 mm high
fn ridged_leg(at: P) -> Shape {
    let leg = block([1.0, 1.0, 5.5], [0.0, 0.0, 0.5]);
    let ridge = faces(
        &[
            [0.0, 0.0, 0.5],
            [1.0, 0.0, 0.5],
            [0.5, 0.0, 0.0],
            [0.0, 1.0, 0.5],
            [1.0, 1.0, 0.5],
            [0.5, 1.0, 0.0],
        ],
        &[
            [0, 2, 1],
            [3, 4, 5],
            [0, 3, 5],
            [0, 5, 2],
            [1, 2, 5],
            [1, 5, 4],
        ],
    );
    // without the lid between them, which are the first two faces of a box
    shifted(&all(&[leg[2..].to_vec(), ridge]), at)
}

#[test]
fn a_touch_at_more_places_than_a_look_follows_is_not_told_as_free() {
    // the ridge of each leg goes 0.0115 mm into the table. The ball in it is 2 (sqrt(2) - 1) times as
    // wide, 0.0095 mm. That is a touch, but the faces beside one line of it do not show it
    let table = block([200.0, 40.0, 5.0], [-10.0, -5.0, -5.0]);
    let words = |posts: usize, line: &str| {
        let legs =
            (0..posts).map(|k| ridged_leg([2.0 * (k % 90) as f64, 2.0 * (k / 90) as f64, 1.0]));
        let legs = all(&legs.collect::<Vec<_>>());
        told(&[("table", table.clone()), ("legs", legs)], line)
    };
    let lines = "free legs slide 0 0 -1.0115
stopped legs slide 0 0 -1.0115";
    let few = words(4, lines);
    assert!(few.contains("ok      1 free"), "{few}");
    assert!(few.contains("nothing stops it"), "{few}");
    let many = words(1100, lines);
    assert!(many.contains("????    1 free"), "{many}");
    assert!(many.contains("????    2 stopped"), "{many}");
    assert!(many.contains("so many places"), "{many}");
    // an overlap is one however many places there are
    let deep = words(1100, "free legs slide 0 0 -1.03");
    assert!(deep.contains("FAIL    1 free"), "{deep}");
    // at rest a ball far below 0.01 mm counts, so nobody can say that a few only touch. Many are not even looked at
    let gap = "gap legs table 0 when legs slide 0 0 -1.0115";
    for (posts, is_too_many) in [(4, false), (1100, true)] {
        let told = words(posts, gap);
        assert!(told.contains("????    1 gap"), "{told}");
        assert_eq!(told.contains("so many places"), is_too_many, "{told}");
    }
}
