use std::f64::consts::{PI, TAU};
use std::time::Duration;

use super::fill::{GRID, Spot, filled_area};
use super::{MOST_TEXT_POINTS, TextError, TextOptions};
use crate::budget::{Budget, Limit};
use crate::error::ShapeErrorKind::TooFine;
use crate::font::Font;
use crate::font::test_support::{Tables, cff_glyph, simple_glyph, small, words};
use crate::profile::Profile;
use crate::region::{encloses, segment_gap};
use crate::sweep::extrude;
use crate::tolerance::Tolerance;
use crate::trig::{atan2, sin_cos_degrees};
use crate::vector::{V2, v2};

#[track_caller]
fn assert_near(found: f64, wanted: f64, off: f64) {
    assert!((found - wanted).abs() <= off, "{found} instead of {wanted}");
}

/// The filled area of straight contours in mm
fn filled(contours: &[Vec<V2>]) -> Result<Vec<Profile>, TextError> {
    let spots = |c: &Vec<V2>| c.iter().map(|&p| Spot::on_grid(p).unwrap()).collect();
    filled_area(contours.iter().map(spots).collect())
}

fn points(places: &[(f64, f64)]) -> Vec<V2> {
    places.iter().map(|&(x, y)| v2(x, y)).collect()
}

/// A square around a center, clockwise for a negative size
fn square(x: f64, y: f64, size: f64) -> Vec<V2> {
    let (h, k) = (size.abs() / 2.0, size / 2.0);
    points(&[
        (x - h, y - k),
        (x + h, y - k),
        (x + h, y + k),
        (x - h, y + k),
    ])
}

fn area(profiles: &[Profile]) -> f64 {
    profiles.iter().map(Profile::area).sum()
}

/// Fails unless the walls of a solid stay apart
#[track_caller]
fn assert_sweeps(p: &Profile) {
    let s = extrude(p, 1.0, Tolerance::STANDARD).unwrap();
    assert_eq!(s.self_crossing().unwrap(), None);
    assert_near(s.volume(), p.area(), 1e-6);
}

#[test]
fn contours_that_overlap_touch_and_cross_fill_the_right_area() {
    // a corner that steps back by 0.002 tilts the two sides at it, which are up to 10 long
    let gap = 0.03;
    let star = (0..5).map(|i| {
        let (s, c) = sin_cos_degrees(144.0 * f64::from(i));
        v2(10.0 * c, 10.0 * s)
    });
    let ten = || square(0.0, 0.0, 10.0);
    // contours, their area, how many outlines and holes, and the room for the area
    type Case = (&'static str, Vec<Vec<V2>>, f64, (usize, usize), f64);
    let cases: [Case; 18] = [
        (
            "overlap",
            vec![ten(), square(5.0, 5.0, 10.0)],
            175.0,
            (1, 0),
            0.0,
        ),
        ("the same twice", vec![ten(), ten()], 100.0, (1, 0), 0.0),
        (
            "a shared side",
            vec![ten(), square(10.0, 0.0, 10.0)],
            200.0,
            (1, 0),
            0.0,
        ),
        (
            "half a shared side",
            vec![ten(), square(10.0, 5.0, 10.0)],
            200.0,
            (1, 0),
            0.0,
        ),
        (
            "a hole",
            vec![ten(), square(1.0, 1.0, -4.0)],
            84.0,
            (1, 1),
            0.0,
        ),
        (
            "the other way around",
            vec![square(0.0, 0.0, -10.0), square(1.0, 1.0, 4.0)],
            84.0,
            (1, 1),
            0.0,
        ),
        (
            "a square within, in the same direction",
            vec![ten(), square(1.0, 1.0, 4.0)],
            100.0,
            (1, 0),
            0.0,
        ),
        (
            "an island in a hole",
            vec![ten(), square(0.0, 0.0, -6.0), square(0.0, 0.0, 2.0)],
            68.0,
            (2, 1),
            0.0,
        ),
        (
            "a hole in an island",
            vec![
                ten(),
                square(0.0, 0.0, -8.0),
                square(0.0, 0.0, 6.0),
                square(0.0, 0.0, -2.0),
            ],
            68.0,
            (2, 2),
            0.0,
        ),
        (
            "a corner on a corner",
            vec![ten(), square(10.0, 10.0, 10.0)],
            200.0,
            (2, 0),
            gap,
        ),
        // where a hole touches, a slit opens it
        (
            "a hole that touches the outline",
            vec![
                ten(),
                points(&[(5.0, 0.0), (0.0, -2.0), (-3.0, 0.0), (0.0, 2.0)]),
            ],
            84.0,
            (1, 0),
            gap,
        ),
        (
            "holes that touch",
            vec![ten(), square(-1.0, -1.0, -2.0), square(1.0, 1.0, -2.0)],
            92.0,
            (1, 1),
            gap,
        ),
        (
            "a bow tie",
            vec![points(&[
                (0.0, 0.0),
                (10.0, 10.0),
                (10.0, 0.0),
                (0.0, 10.0),
            ])],
            50.0,
            (2, 0),
            gap,
        ),
        // five long lines, with the middle filled as well
        (
            "a star",
            vec![star.collect()],
            100.0 * 5.0 * 0.587_785_252_292 * 0.381_966_011_250,
            (1, 0),
            1e-2,
        ),
        (
            "a line there and back",
            vec![points(&[(0.0, 0.0), (10.0, 3.0), (5.0, 1.5)])],
            0.0,
            (0, 0),
            0.0,
        ),
        (
            "a thread",
            vec![points(&[
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 0.0005),
                (0.0, 0.0005),
            ])],
            0.0,
            (0, 0),
            0.0,
        ),
        (
            "a thread on a square",
            vec![ten(), points(&[(0.0, 0.0), (20.0, 0.0), (0.0, 0.0)])],
            100.0,
            (1, 0),
            0.0,
        ),
        (
            "far away",
            vec![square(7990.0, -7990.0, 10.0), square(7995.0, -7985.0, 10.0)],
            175.0,
            (1, 0),
            0.0,
        ),
    ];
    for (what, contours, wanted, counts, room) in cases {
        let got = filled(&contours).unwrap();
        let holes = got.iter().map(|p| p.loops().len() - 1).sum::<usize>();
        assert_eq!((got.len(), holes), counts, "{what}");
        assert_near(area(&got), wanted, room + 1e-6);
        // touching areas stay apart, so that every edge of a solid has two walls
        for p in &got {
            assert_sweeps(p);
        }
    }
}

#[test]
fn hooks_smaller_than_the_grid_are_cut_off() {
    // the side goes up past the corner and comes back by 6 steps, almost on top of itself. Such
    // walls look folded to the kernel. This one is from a real letter
    let hook = [
        (97878.0, -10416.0),
        (97950.0, -7310.0),
        (97950.0, -7316.0),
        (110_000.0, -7400.0),
        (110_000.0, -10416.0),
    ];
    for side in [1.0, -1.0] {
        let ring = hook.map(|(x, y)| v2(side * x / GRID, y / GRID));
        let got = filled(&[ring.to_vec()]).unwrap();
        assert_eq!((got.len(), got[0].loops()[0].curves().len()), (1, 4));
        assert_near(area(&got), 0.137_688_6, 1e-6);
        assert_sweeps(&got[0]);
    }
}

/// How often straight contours run around a point, from the angles that their sides take up
fn turns_around(contours: &[Vec<V2>], p: V2) -> i32 {
    let mut sum = 0.0;
    for c in contours {
        for (i, &from) in c.iter().enumerate() {
            let (a, b) = (from - p, c[(i + 1) % c.len()] - p);
            sum += atan2(a.cross(b), a.dot(b));
        }
    }
    (sum / TAU).round() as i32
}

/// Whether a point lies in the area, and its distance from the nearest side
fn position_in(profiles: &[Profile], p: V2) -> (bool, f64) {
    let (mut is_inside, mut gap) = (false, f64::INFINITY);
    for l in profiles.iter().flat_map(Profile::loops) {
        let corners: Vec<V2> = l.curves().iter().map(|c| c.from_point()).collect();
        // an outline and each of its holes swap the side
        is_inside ^= encloses(&corners, p);
        for c in l.curves() {
            gap = gap.min(segment_gap(p, c.from_point(), c.to_point()));
        }
    }
    (is_inside, gap)
}

/// Numbers from 0 to 8 in steps of 1/8192
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> V2 {
        let turned = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = turned.wrapping_add(1_442_695_040_888_963_407);
        let part = |shift: u32| (self.0 >> shift & 0xffff) as f64 / 8192.0;
        v2(part(20), part(40))
    }
}

#[test]
fn random_tangles_are_filled_where_they_wind_around_a_point() {
    let mut dice = Dice(7);
    let (mut compared, mut several) = (0, 0);
    for round in 0..120 {
        let mut contours: Vec<Vec<V2>> = Vec::new();
        for _ in 0..=round % 3 {
            let corner = |_| {
                let p = dice.next();
                // every other tangle has whole numbers, so that sides and corners often meet
                if round % 2 == 0 {
                    v2(p.x.floor(), p.y.floor())
                } else {
                    p
                }
            };
            contours.push((0..3 + round % 8).map(corner).collect());
        }
        let got = filled(&contours).unwrap();
        several += usize::from(got.len() > 1);
        for p in &got {
            assert_sweeps(p);
        }
        for _ in 0..60 {
            let p = dice.next();
            let (is_inside, gap) = position_in(&got, p);
            // where areas touch they step back by 0.002, and rounding moves sides by far less
            if gap < 0.005 {
                continue;
            }
            compared += 1;
            assert_eq!(is_inside, turns_around(&contours, p) != 0);
        }
    }
    assert!(compared > 6000 && several > 20);
}

#[test]
fn a_crowd_of_crossing_lines_is_refused_in_time() {
    let corner = |i: u32| {
        let (s, c) = sin_cos_degrees(179.0 * f64::from(i));
        v2(c, s) * (100.0 + 0.01 * f64::from(i))
    };
    let ring = (0..700).map(corner).collect();
    assert_eq!(filled(&[ring]).unwrap_err(), TextError::TooComplex);
}

/// A font whose letter A is an arch from 0 to 1000, or as wide as it says
fn arch(width: i32, pull: i32) -> Font {
    let points = [(0, 0, 1), (width / 2, pull, 0), (width, 0, 1)];
    small(&[vec![], simple_glyph(&[&points])])
}

fn sized(size: f64, tolerance: Tolerance) -> TextOptions {
    TextOptions {
        size,
        tolerance,
        ..TextOptions::default()
    }
}

/// The widest gap and the largest turn in degrees of the facets along an arch as wide and high as
/// the text is large
fn arch_errors(size: f64, tolerance: Tolerance) -> (f64, f64) {
    let t = arch(1000, 2000).draw("A", &sized(size, tolerance)).unwrap();
    let curves = t.profiles()[0].loops()[0].curves();
    let (mut gap, mut turn): (f64, f64) = (0.0, 0.0);
    for (i, side) in curves.iter().enumerate() {
        let (a, b) = (side.from_point(), side.to_point());
        // the flat side at the bottom
        if a.y == 0.0 && b.y == 0.0 {
            continue;
        }
        let side = b - a;
        // halfway along a facet the arch is highest above it
        let x = 0.5 * (a.x + b.x);
        let above = 4.0 * x * (1.0 - x / size) - 0.5 * (a.y + b.y);
        gap = gap.max(above.abs() * side.x.abs() / side.len());
        if b.y == 0.0 {
            continue;
        }
        let next = curves[(i + 1) % curves.len()].to_point() - b;
        // moving the points to the grid turns a facet by less than this
        let moved = 1e-4 / side.len() + 1e-4 / next.len();
        turn = turn.max(atan2(side.cross(next), side.dot(next)).abs() - moved);
    }
    (gap, turn * 180.0 / PI)
}

#[test]
fn facets_keep_to_the_asked_gap_and_turn_or_the_text_is_refused() {
    for (size, chord, degrees) in [
        (1000.0, 0.0005, 90.0),
        (1000.0, 10.0, 0.1),
        (100.0, 0.0001, 90.0),
        (100.0, 10.0, 0.2),
        (10.0, 0.0001, 90.0),
    ] {
        let (gap, turn) = arch_errors(size, Tolerance::new(chord, degrees).unwrap());
        assert!(gap > 0.0 && gap <= chord, "{gap} instead of {chord}");
        assert!(turn <= degrees, "{turn} instead of {degrees}");
    }
    let refusal = |f: &Font, size, chord, degrees| {
        let options = sized(size, Tolerance::new(chord, degrees).unwrap());
        f.draw("A", &options).err()
    };
    let too_fine = Some(TextError::Shape(TooFine.into()));
    // points on the grid cannot keep a gap below 0.0001 mm
    let round = arch(1000, 2000);
    assert_eq!(refusal(&round, 10.0, 0.0001, 90.0), None);
    assert_eq!(refusal(&round, 10.0, 0.00009, 90.0), too_fine);
    assert_eq!(refusal(&round, 1000.0, 0.00002, 90.0), too_fine);
    // 9,900 facets do for this one, close to the most that a curve may have
    assert_eq!(refusal(&arch(1000, 4200), 1000.0, 10.0, 0.1), None);
    // the tip of a needle takes most of the turn, and steps of 1 degree there make far too many
    // facets
    let needle = arch(100, 20000);
    assert_eq!(refusal(&needle, 500.0, 0.01, 45.0), None);
    assert_eq!(refusal(&needle, 500.0, 0.01, 1.0), too_fine);
}

#[test]
fn a_corner_within_one_curve_does_not_need_endless_facets() {
    // both ends of the curve pull past each other, so that it comes to a point on the way
    let f = cff_glyph("0 0 rmoveto 1000 1000 -1000 0 1000 -1000 rrcurveto endchar");
    for size in [0.5, 20.0, 2000.0] {
        let options = sized(size, Tolerance::new(0.01, 1.0).unwrap());
        let t = f.draw("A", &options).unwrap();
        assert!(t.profiles()[0].loops()[0].curves().len() < 5_000);
        // the exact area under the curve
        let s = size * 0.001;
        assert_near(t.area(), 300_000.0 * s * s, 0.03 * size);
    }
}

#[test]
fn a_font_cannot_fill_the_memory_or_outrun_the_budget() {
    // every second letter has the same 10,000 points in one place, which give no area
    let glyph = simple_glyph(&[&[(0, 0, 1); 10_000]]);
    let long = |n: usize| u32::try_from(n).unwrap().to_be_bytes();
    let places = [[0, glyph.len()].map(long).concat().as_slice(); 101].concat();
    let count = 201;
    let groups = words(&[
        0, 1, 3, 10, 0, 12, 12, 0, 0, 28, 0, 0, 0, 1, 0, 0x4e00, 0, 0x4eff, 0, 2,
    ]);
    let f = Tables::of(&vec![vec![]; count])
        .with(b"glyf", glyph)
        .with(b"loca", places)
        .with(b"cmap", groups)
        .font()
        .unwrap();
    let options = TextOptions::default();
    let letters = |n: u32| -> String {
        (0..n)
            .filter_map(|i| char::from_u32(0x4e00 + 2 * i))
            .collect()
    };
    assert_eq!(f.draw(&letters(40), &options), Err(TextError::Blank));
    assert_eq!(f.draw(&letters(60), &options), Err(TextError::TooLong));
    const { assert!(60 * 10_000 > MOST_TEXT_POINTS) };

    let no_time = Budget {
        time: Some(Duration::ZERO),
        ..Budget::default()
    };
    let round = arch(1000, 2000);
    let mut made = None;
    assert_eq!(
        no_time.run(|| made = Some(round.draw("A", &options))),
        Err(Limit::Time)
    );
    let over = TextError::Shape(Limit::Time.into());
    assert_eq!(made, Some(Err(over)));
}
