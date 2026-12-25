//! Walls that are too thin, wherever they are, and tips that are no walls

use std::f64::consts::PI;

use crate::asking::{Parts, cup, lathe, shifted, told};
use crate::shapes::{P, Shape, all, block, faces, inside_out, moved};

/// What `wall min` says about a shape: how thin its thinnest wall is and where, or nothing when all are as thick as asked
fn thinnest_in(shape: &[[P; 3]], line: &str) -> Option<(f64, P)> {
    all_in(shape, line)[0]
}

/// The same for each of some lines
fn all_in(shape: &[[P; 3]], lines: &str) -> Vec<Option<(f64, P)>> {
    let said = told(&[("a", shape.to_vec())] as &Parts, lines);
    assert!(said.contains("a: closed and clean"), "{said}");
    let own = said.lines().filter_map(|l| {
        if l.trim_start().starts_with("a wall is only ") {
            let words: Vec<&str> = l.split_whitespace().collect();
            let number = |k: usize| words[k].trim_end_matches(',').parse().unwrap();
            return Some(Some((number(4), [number(8), number(9), number(10)])));
        }
        l.contains("no wall is thinner than").then_some(None)
    });
    let found: Vec<Option<(f64, P)>> = own.collect();
    assert_eq!(found.len(), lines.lines().count(), "{said}");
    let is_right = |l: &str| l.starts_with("ok") && l.contains(" wall min ");
    let right = said.lines().filter(|l| is_right(l)).count();
    assert_eq!(
        right,
        found.iter().filter(|f| f.is_none()).count(),
        "{said}"
    );
    found
}

fn thinnest(shape: &[[P; 3]], least: f64) -> Option<f64> {
    all_thinnest(shape, &[least])[0]
}

/// How thin the thinnest wall is, for each of some limits
pub fn all_thinnest(shape: &[[P; 3]], limits: &[f64]) -> Vec<Option<f64>> {
    let lines: Vec<String> = limits.iter().map(|l| format!("wall min {l}")).collect();
    all_in(shape, &lines.join("\n"))
        .into_iter()
        .map(|found| found.map(|(thick, _)| thick))
        .collect()
}

/// A turn by three angles in degrees, and a step to somewhere else
pub fn turned(shape: &[[P; 3]], angles: P) -> Shape {
    let turn = |p: P, k: usize| {
        let (s, c) = (angles[k] * PI / 180.0).sin_cos();
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        let mut out = p;
        (out[i], out[j]) = (c * p[i] - s * p[j], s * p[i] + c * p[j]);
        out
    };
    let shape = moved(shape, |p| (0..3).fold(p, turn));
    shifted(&shape, [3.1, -7.7, 12.3])
}

/// As it stands, and at odd angles
const TURNS: [P; 4] = [
    [0.0, 0.0, 0.0],
    [17.0, 0.0, 0.0],
    [31.3, 58.1, 11.9],
    [-73.7, 21.1, 160.3],
];

/// Fails unless the thinnest wall is `thick`, seen with a limit above it, and none is seen with one below it
#[track_caller]
fn expect_thin(shape: &[[P; 3]], thick: f64) {
    for turn in TURNS {
        let shape = turned(shape, turn);
        let found = thinnest(&shape, thick + 0.002);
        assert!(
            found.is_some_and(|t| (t - thick).abs() < 0.001),
            "turned by {turn:?}: {found:?} in place of {thick}"
        );
        let far = thinnest(&shape, 2.0 * thick).unwrap();
        assert!((far - thick).abs() < 0.001, "{far} in place of {thick}");
        assert_eq!(thinnest(&shape, thick - 0.002), None, "turned by {turn:?}");
    }
}

/// Fails if a shape has a wall that is thinner than this
#[track_caller]
fn expect_thick(shape: &[[P; 3]], least: f64) {
    for turn in TURNS {
        let shape = turned(shape, turn);
        let found = thinnest_in(&shape, &format!("wall min {least}"));
        assert_eq!(found, None, "turned by {turn:?}");
    }
}

pub type Flat = [f64; 2];

/// Where the outlines are at some x, from the lowest to the highest
fn heights(outlines: &[Vec<Flat>], x: f64, middle: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for o in outlines {
        for (i, &a) in o.iter().enumerate() {
            let b = o[(i + 1) % o.len()];
            // always from the left, so that both sides of an upright line find the same numbers
            let (a, b) = if a[0] < b[0] { (a, b) } else { (b, a) };
            if a[0] < middle && middle < b[0] {
                let at = if x == a[0] {
                    a[1]
                } else if x == b[0] {
                    b[1]
                } else {
                    a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0])
                };
                out.push((a[1] + (b[1] - a[1]) * (middle - a[0]) / (b[0] - a[0]), at));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, at)| at).collect()
}

/// A plate between two heights from its outline, which goes around to the left, and those of its holes, which may go either
/// way. Its upper and lower faces are cut into upright strips
pub fn plate(outlines: &[Vec<Flat>], [low, high]: Flat) -> Shape {
    let rounded = |x: f64| f64::from(x as f32);
    let outlines: Vec<Vec<Flat>> = outlines
        .iter()
        .map(|o| o.iter().map(|p| p.map(rounded)).collect())
        .collect();
    let mut stops: Vec<f64> = outlines.iter().flatten().map(|p| p[0]).collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup();
    // the places on each upright line, of the strips on both sides of it and of the corners
    let mut on_line: Vec<Vec<f64>> = stops
        .iter()
        .map(|&x| {
            outlines
                .iter()
                .flatten()
                .filter(|p| p[0] == x)
                .map(|p| p[1])
                .collect()
        })
        .collect();
    let strips: Vec<[Vec<f64>; 2]> = stops
        .windows(2)
        .map(|w| {
            let middle = f64::midpoint(w[0], w[1]);
            [w[0], w[1]].map(|x| {
                heights(&outlines, x, middle)
                    .into_iter()
                    .map(rounded)
                    .collect()
            })
        })
        .collect();
    for (i, s) in strips.iter().enumerate() {
        on_line[i].extend(&s[0]);
        on_line[i + 1].extend(&s[1]);
    }
    for l in &mut on_line {
        l.sort_by(f64::total_cmp);
        l.dedup();
    }
    let mut out = Shape::new();
    let mut flat = |[a, b, c]: [Flat; 3]| {
        let up = |[x, y]: Flat, z| [x, y, z];
        out.push([up(a, high), up(b, high), up(c, high)]);
        out.push([up(b, low), up(a, low), up(c, low)]);
    };
    let mut walls = Vec::new();
    for (i, [left, right]) in strips.iter().enumerate() {
        for k in (0..left.len()).step_by(2) {
            let along = |line: usize, from: f64, to: f64| -> Vec<Flat> {
                let ys = on_line[line].iter().filter(|&&y| from <= y && y <= to);
                ys.map(|&y| [stops[line], y]).collect()
            };
            let (l, r) = (
                along(i, left[k], left[k + 1]),
                along(i + 1, right[k], right[k + 1]),
            );
            walls.push([l[0], r[0]]);
            walls.push([r[r.len() - 1], l[l.len() - 1]]);
            let (mut a, mut b) = (0, 0);
            while a + 1 < l.len() || b + 1 < r.len() {
                let goes_left = b + 1 == r.len() || a + 1 < l.len() && l[a + 1][1] <= r[b + 1][1];
                if goes_left {
                    flat([l[a], r[b], l[a + 1]]);
                    a += 1;
                } else {
                    flat([l[a], r[b], r[b + 1]]);
                    b += 1;
                }
            }
        }
    }
    // upright pieces of the outlines, wherever the material is on one side of a line only
    for (i, line) in on_line.iter().enumerate() {
        let has = |s: Option<&[Vec<f64>; 2]>, side: usize, y: f64| {
            s.is_some_and(|s| s[side].chunks(2).any(|c| c[0] < y && y < c[1]))
        };
        for w in line.windows(2) {
            let y = f64::midpoint(w[0], w[1]);
            let before = has(i.checked_sub(1).map(|i| &strips[i]), 1, y);
            let after = has(strips.get(i), 0, y);
            let (a, b) = ([stops[i], w[0]], [stops[i], w[1]]);
            match (before, after) {
                (true, false) => walls.push([a, b]),
                (false, true) => walls.push([b, a]),
                _ => {}
            }
        }
    }
    for [[ax, ay], [bx, by]] in walls {
        let corners = [[ax, ay, low], [bx, by, low], [bx, by, high], [ax, ay, high]];
        out.extend(faces(&corners, &[[0, 1, 2], [0, 2, 3]]));
    }
    out
}

/// A regular outline
pub fn round(r: f64, [x, y]: Flat, sides: u32, from: f64) -> Vec<Flat> {
    (0..sides)
        .map(|k| {
            let (s, c) = (2.0 * PI * (f64::from(k) + from) / f64::from(sides)).sin_cos();
            [x + r * c, y + r * s]
        })
        .collect()
}

pub fn rect([x, y]: Flat, [wide, deep]: Flat) -> Vec<Flat> {
    vec![[x, y], [x + wide, y], [x + wide, y + deep], [x, y + deep]]
}

/// A plate 3 mm thick with a groove of 53 degrees that ends `web` over its other side, 20 mm long
fn grooved(web: f64) -> Shape {
    let half = (3.0 - web) * (26.5 * PI / 180.0).tan();
    plate(
        &[vec![
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 3.0],
            [20.0 + half, 3.0],
            [20.0, web],
            [20.0 - half, 3.0],
            [0.0, 3.0],
        ]],
        [0.0, 20.0],
    )
}

#[test]
fn a_groove_that_nearly_cuts_a_plate_leaves_a_thin_wall() {
    // the turns have the wall upright too
    for web in [0.05, 0.3, 1.7] {
        expect_thin(&grooved(web), web);
    }
}

#[test]
fn pockets_corner_to_corner_leave_a_thin_wall() {
    for web in [0.05, 0.3] {
        let at = 10.0 + web / 2.0_f64.sqrt();
        let pockets = [rect([5.0, 5.0], [5.0, 5.0]), rect([at, at], [5.0, 5.0])];
        let [a, b] = pockets;
        expect_thin(
            &plate(&[rect([0.0; 2], [40.0, 20.0]), a, b], [0.0, 20.0]),
            web,
        );
    }
}

#[test]
fn walls_beside_round_holes_are_as_thick_as_the_flat_pieces_leave_them() {
    // corner to corner, and flat to flat
    for (from, thick) in [(0.0, 0.7), (0.5, 0.7 + 5.0 * (1.0 - (PI / 24.0).cos()))] {
        let holes = [
            round(2.5, [10.0, 10.0], 24, from),
            round(2.5, [15.7, 10.0], 24, from),
        ];
        let [a, b] = holes;
        expect_thin(
            &plate(&[rect([0.0; 2], [30.0, 20.0]), a, b], [0.0, 9.0]),
            thick,
        );
    }
    // a bore beside the side of a block
    let hole = round(3.0, [10.0, 3.4], 32, 0.0);
    expect_thin(
        &plate(&[rect([0.0; 2], [30.0, 20.0]), hole], [0.0, 9.0]),
        0.4,
    );
}

#[test]
fn a_wall_that_narrows_is_as_thin_as_its_thin_end() {
    // between other material on both sides, and with an end of its own
    for (low, high) in [(0.6, 3.0), (1.0, 1.3), (0.3, 7.0)] {
        let taper = |x: f64| low + (high - low) * x / 40.0;
        let alone = vec![[0.0, 0.0], [40.0, 0.0], [40.0, taper(40.0)], [0.0, low]];
        // straight across the lower side
        expect_thin(&plate(&[alone], [0.0, 15.0]), low);
        let joined = vec![
            [-9.0, -9.0],
            [0.0, -9.0],
            [0.0, 0.0],
            [40.0, 0.0],
            [40.0, 9.0],
            [0.0, taper(-0.0)],
            [0.0, 9.0],
            [-9.0, 9.0],
        ];
        let joined: Vec<Flat> = joined
            .into_iter()
            .map(|p| if p == [40.0, 9.0] { [40.0, high] } else { p })
            .collect();
        expect_thin(&plate(&[joined], [0.0, 15.0]), low);
    }
}

#[test]
fn a_thin_rib_on_a_thick_plate_is_found() {
    let rib = vec![
        [0.0, 0.0],
        [30.0, 0.0],
        [30.0, 5.0],
        [15.4, 5.0],
        [15.4, 6.5],
        [15.0, 6.5],
        [15.0, 5.0],
        [0.0, 5.0],
    ];
    expect_thin(&plate(&[rib], [0.0, 20.0]), 0.4);
}

#[test]
fn a_wall_under_a_slanted_roof_is_measured_from_the_edge_of_its_room() {
    // a room whose ceiling is level, below a roof that leans by 50 degrees
    let slope = (50.0 * PI / 180.0).tan();
    let (corner, thick) = ([20.0, 10.0], 0.8);
    // the roof passes the upper right corner of the room at this distance
    let over = thick / (50.0 * PI / 180.0).cos();
    let roof = |x: f64| corner[1] + over + (corner[0] - x) * slope;
    let wide = corner[0] + (corner[1] + over) / slope;
    let house = vec![[0.0, 0.0], [wide, 0.0], [0.0, roof(0.0)]];
    let room = rect([4.0, 3.0], [16.0, 7.0]);
    expect_thin(&plate(&[house, room], [0.0, 12.0]), thick);
}

/// Eight faces around a middle, which reach out by these
pub fn gem([x, y, z]: P, [a, b, c]: P) -> Shape {
    let points = [
        [x + a, y, z],
        [x - a, y, z],
        [x, y + b, z],
        [x, y - b, z],
        [x, y, z + c],
        [x, y, z - c],
    ];
    let mut out = Shape::new();
    for i in 0..8_usize {
        let corners = [i & 1, 2 + (i >> 1 & 1), 4 + (i >> 2)];
        let [p, q, r] = corners;
        let is_odd = i.count_ones() % 2 == 1;
        out.extend(faces(
            &points,
            &[if is_odd { [q, p, r] } else { [p, q, r] }],
        ));
    }
    out
}

#[test]
fn a_place_that_is_thin_only_at_a_corner_is_found() {
    let around = block([20.0, 20.0, 20.0], [0.0; 3]);
    // the point of a hollow under the top, one beside another one, and one beside the corner of a room
    let to_face = all(&[
        around.clone(),
        inside_out(&gem([10.0, 10.0, 15.0], [2.0, 2.0, 4.6])),
    ]);
    expect_thin(&to_face, 0.4);
    let two = [
        gem([6.0, 10.0, 10.0], [3.0, 2.0, 2.0]),
        gem([12.5, 10.0, 10.0], [3.0, 2.0, 2.0]),
    ];
    expect_thin(&all(&[around.clone(), inside_out(&two.concat())]), 0.5);
    let step = 0.6 / 3.0_f64.sqrt();
    let rooms = [
        block([4.0, 4.0, 4.0], [5.0, 5.0, 5.0]),
        block([4.0, 4.0, 4.0], [9.0 + step, 9.0 + step, 9.0 + step]),
    ];
    expect_thin(&all(&[around, inside_out(&rooms.concat())]), 0.6);
}

#[test]
fn a_row_of_pins_that_grow_together_is_thin_between_them() {
    // four pins of 2 mm, 1.5 mm from each other, which stand 3 mm high
    let sides = 64;
    let neck = (0.75_f64 / 1.0).acos() * 180.0 / PI;
    let mut outline = Vec::new();
    for k in 0..4 {
        let from = if k == 0 { -180.0 } else { -180.0 + neck };
        let to = if k == 3 { 0.0 } else { -neck };
        outline.extend(arc([1.5 * f64::from(k), 0.0], 1.0, from, to, sides / 2));
    }
    let upper: Vec<Flat> = outline.iter().rev().map(|&[x, y]| [x, -y]).collect();
    outline.extend(upper);
    outline.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    outline.pop();
    let row = plate(&[outline], [0.0, 3.0]);
    expect_thin(&row, 2.0 * (1.0 - 0.75_f64.powi(2)).sqrt());
}

#[test]
fn a_ring_of_blocks_is_thin_where_two_of_them_overlap() {
    // five blocks of 4 x 1 mm around a middle, 2.5 mm out, and one after the other a fifth of a turn on
    let turn = |k: usize, [x, y]: Flat| {
        let (s, c) = (k as f64 * 0.4 * PI).sin_cos();
        [c * x - s * y, s * x + c * y]
    };
    let meet = |[a, b]: [Flat; 2], [c, d]: [Flat; 2]| {
        let (u, v) = ([b[0] - a[0], b[1] - a[1]], [d[0] - c[0], d[1] - c[1]]);
        let turned = u[0] * v[1] - u[1] * v[0];
        let share = ((c[0] - a[0]) * v[1] - (c[1] - a[1]) * v[0]) / turned;
        assert!((0.0..=1.0).contains(&share));
        [a[0] + share * u[0], a[1] + share * u[1]]
    };
    let corners = [[0.5, -0.5], [4.5, -0.5], [4.5, 0.5], [0.5, 0.5]];
    let block = |k: usize| corners.map(|p| turn(k, p));
    let (mut outer, mut inner) = (Vec::new(), Vec::new());
    for k in 0..5 {
        let (own, next) = (block(k), block(k + 1));
        // around the end of a block, and in where its upper side meets the lower one of the next
        outer.extend([own[1], own[2]]);
        outer.push(meet([own[3], own[2]], [next[0], next[1]]));
        // the inner ends of two neighbors cross each other
        inner.push(meet([own[0], own[3]], [next[0], next[3]]));
    }
    let neck = (outer[2][0] - inner[0][0]).hypot(outer[2][1] - inner[0][1]);
    assert!((neck - 0.2326).abs() < 1e-4, "{neck}");
    expect_thin(&plate(&[outer, inner], [0.0, 1.0]), neck);
}

#[test]
fn a_pocket_in_the_underside_is_thin_beside_it() {
    // a block of 6 x 5 x 4 mm with a pocket of three corners 0.8 mm deep, 1.1 mm from its side
    let outline = rect([0.0; 2], [6.0, 5.0]);
    let pocket = [[2.0, 3.5], [3.2, 1.1], [4.0, 3.5]];
    let whole = |p: &[Flat], z: f64| p.iter().map(|&[x, y]| [x, y, z]).collect::<Vec<P>>();
    let (o, low, high) = (
        whole(&outline, 0.0),
        whole(&pocket, 0.0),
        whole(&pocket, 0.8),
    );
    let points: Vec<P> = [o, whole(&outline, 4.0), low, high].concat();
    let mut corners: Vec<[usize; 3]> = vec![[4, 5, 6], [4, 6, 7], [11, 13, 12]];
    for k in 0..4 {
        let next = (k + 1) % 4;
        corners.extend([[k, next, next + 4], [k, next + 4, k + 4]]);
    }
    for k in 0..3 {
        let next = (k + 1) % 3;
        corners.extend([[8 + k, 11 + next, 8 + next], [8 + k, 11 + k, 11 + next]]);
    }
    // the underside around the pocket, whose corners go around to the left seen from above
    corners.extend([
        [0, 9, 1],
        [1, 9, 10],
        [1, 10, 2],
        [2, 10, 8],
        [2, 8, 3],
        [3, 8, 0],
        [0, 8, 9],
    ]);
    expect_thin(&faces(&points, &corners), 1.1);
}

#[test]
fn walls_that_lean_out_or_have_a_notch_are_thin_there() {
    // a dovetail slot whose lower corner nearly reaches the side
    for web in [0.25, 1.4] {
        let foot = 20.0 - web;
        let top = foot - 6.0 / 3.0_f64.sqrt();
        let bar = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 10.0],
            [top, 10.0],
            [foot, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ];
        expect_thin(&plate(&[bar], [0.0, 30.0]), web);
    }
    // a groove for a snap in a wall of 1.6 mm
    let wall = vec![
        [0.0, 0.0],
        [1.6, 0.0],
        [1.6, 6.45],
        [1.05, 7.0],
        [1.6, 7.55],
        [1.6, 20.0],
        [0.0, 20.0],
    ];
    expect_thin(&plate(&[wall], [0.0, 30.0]), 1.05);
}

/// A wedge that begins with this height and leads to a sharp edge
fn wedge(long: f64, high: f64) -> Shape {
    plate(&[vec![[0.0, 0.0], [long, 0.0], [0.0, high]]], [0.0, 12.0])
}

#[test]
fn tips_are_no_walls() {
    for angle in [8.0, 15.0, 25.0, 39.0, 45.0, 60.0_f64] {
        let high = 10.0;
        let long = high / (angle * PI / 180.0).tan();
        expect_thick(&wedge(long, high), 3.0);
        // the same with its point in the middle
        let both = plate(
            &[vec![[0.0, -high / 2.0], [long, 0.0], [0.0, high / 2.0]]],
            [0.0, 12.0],
        );
        expect_thick(&both, 3.0);
        // a cone with a point, and a flat one with a sharp rim
        let r = high * (angle / 2.0 * PI / 180.0).tan();
        expect_thick(&lathe(&[(0.0, 0.0), (r, 0.0), (0.0, high)]), 0.9 * r);
        let low = 20.0 * (angle * PI / 180.0).tan();
        expect_thick(&lathe(&[(0.0, 0.0), (20.0, 0.0), (0.0, low)]), 2.0);
    }
}

#[test]
fn a_countersink_and_a_bevel_make_no_wall() {
    // through a plate of 4 mm, down to a sharp edge at its lower side
    let sink = |r: f64, wide: f64, land: f64| {
        lathe(&[(r, 0.0), (20.0, 0.0), (20.0, 4.0), (wide, 4.0), (r, land)])
    };
    expect_thick(
        &lathe(&[(2.0, 0.0), (20.0, 0.0), (20.0, 4.0), (6.0, 4.0)]),
        3.9,
    );
    expect_thick(
        &lathe(&[(2.0, 0.0), (20.0, 0.0), (20.0, 4.0), (9.0, 4.0)]),
        3.9,
    );
    expect_thick(&sink(2.0, 5.0, 1.0), 3.9);
    // bevels of 45 degrees on a block and on a plate
    let beveled = |high: f64, c: f64| {
        plate(
            &[vec![
                [0.0, 0.0],
                [30.0, 0.0],
                [30.0, high - c],
                [30.0 - c, high],
                [c, high],
                [0.0, high - c],
            ]],
            [0.0, 15.0],
        )
    };
    expect_thick(&beveled(12.0, 0.4), 11.0);
    expect_thick(&beveled(3.0, 1.0), 2.9);
    expect_thick(&block([9.0, 8.0, 7.0], [0.0; 3]), 6.9);
}

/// The corners of a quarter of a circle, from one angle to the next in degrees
fn arc([x, y]: Flat, r: f64, from: f64, to: f64, steps: u32) -> Vec<Flat> {
    (0..=steps)
        .map(|k| {
            let a = (from + (to - from) * f64::from(k) / f64::from(steps)) * PI / 180.0;
            [x + r * a.cos(), y + r * a.sin()]
        })
        .collect()
}

#[test]
fn a_rounded_edge_is_no_wall_and_a_round_nose_is_as_thick_as_it_is() {
    for steps in [3, 6, 11, 40] {
        for r in [0.5, 1.0, 1.9] {
            // the upper edge of a plate of 2 mm
            let mut outline = vec![[0.0, 0.0], [30.0, 0.0]];
            outline.extend(arc([30.0 - r, 2.0 - r], r, 0.0, 90.0, steps));
            outline.extend([[0.0, 2.0]]);
            expect_thick(&plate(&[outline], [0.0, 15.0]), 2.0);
        }
    }
    // a bar that ends in half a circle of 0.6 mm, and a rod
    let mut nose = vec![[0.0, 0.3], [0.0, -0.3]];
    nose.extend(arc([12.0, 0.0], 0.3, -90.0, 90.0, 24));
    let nose = plate(&[nose], [0.0, 15.0]);
    assert!((thinnest(&nose, 1.0).unwrap() - 0.6).abs() < 0.01);
    expect_thick(&nose, 0.59);
    for sides in [8, 11, 15, 24, 63] {
        let rod = plate(&[round(1.0, [0.0; 2], sides, 0.0)], [0.0, 15.0]);
        let found = thinnest(&rod, 2.1).unwrap_or(99.0);
        let least = 2.0 * (PI / f64::from(sides)).cos().powi(2);
        assert!((least - 0.001..=2.0).contains(&found), "{sides}: {found}");
    }
}

#[test]
fn a_blunt_tip_is_as_thick_as_its_end() {
    for angle in [8.0, 20.0, 35.0_f64] {
        let slope = (angle * PI / 180.0).tan();
        let blunt = plate(
            &[vec![
                [0.0, 0.0],
                [20.0, 0.0],
                [20.0, 0.5],
                [0.0, 0.5 + 20.0 * slope],
            ]],
            [0.0, 12.0],
        );
        expect_thin(&blunt, 0.5);
    }
}

#[test]
fn sides_that_run_together_slowly_are_a_wall_down_to_nothing() {
    let slow = wedge(40.0, 2.0);
    for least in [0.01, 0.5, 1.9] {
        assert_eq!(thinnest(&slow, least), Some(0.0));
    }
}

#[test]
fn a_box_takes_the_walls_that_begin_in_it() {
    let shape = grooved(0.3);
    let look = |line: &str| thinnest_in(&shape, line).map(|(t, _)| t);
    assert_eq!(look("wall min 1 from 10 -1 -1 to 30 5 21"), Some(0.3));
    assert_eq!(look("wall min 1 from 0 -1 -1 to 15 5 21"), None);
    // a wedge that is thicker than asked in the box, and one that is not
    let blunt = plate(
        &[vec![[0.0, 0.0], [20.0, 0.0], [20.0, 0.5], [0.0, 4.5]]],
        [0.0, 12.0],
    );
    let look = |line: &str| thinnest_in(&blunt, line).map(|(t, _)| t);
    assert_eq!(look("wall min 1 from 0 -1 -1 to 15 5 21"), None);
    let cut = look("wall min 2 from 0 -1 -1 to 15 5 21").unwrap();
    assert!(
        (cut - 1.5 * (0.2_f64.atan()).cos()).abs() < 0.001 || (cut - 1.5).abs() < 0.001,
        "{cut}"
    );
    assert_eq!(
        thinnest_in(&wedge(20.0, 6.0), "wall min 2 from 0 -1 -1 to 15 9 21"),
        None
    );
}

#[test]
fn a_box_takes_a_wall_from_either_side() {
    // the way between two rooms goes from one corner to the other, and each box has one of them
    let step = 0.6 / 3.0_f64.sqrt();
    let rooms = [
        block([4.0, 4.0, 4.0], [5.0, 5.0, 5.0]),
        block([4.0, 4.0, 4.0], [9.0 + step, 9.0 + step, 9.0 + step]),
    ];
    let around = block([20.0, 20.0, 20.0], [0.0; 3]);
    let shape = all(&[around, inside_out(&rooms.concat())]);
    for line in [
        "wall min 1 from 8 8 8 to 9.1 9.1 9.1",
        "wall min 1 from 9.2 9.2 9.2 to 10 10 10",
    ] {
        assert_eq!(thinnest_in(&shape, line).map(|(t, _)| t), Some(0.6));
    }
    assert_eq!(thinnest_in(&shape, "wall min 1 from 5 5 5 to 8 8 8"), None);
    // the point of a hollow, whose way leads to the upper face outside of the box
    let hollow = gem([10.0, 10.0, 15.0], [2.0, 2.0, 4.6]);
    let shape = all(&[block([20.0, 20.0, 20.0], [0.0; 3]), inside_out(&hollow)]);
    let found = thinnest_in(&shape, "wall min 1 from 9 9 19 to 11 11 19.8");
    assert_eq!(found.map(|(t, _)| t), Some(0.4));
}

#[test]
fn the_place_is_in_the_middle_of_the_wall() {
    let (thick, [x, y, z]) = thinnest_in(&grooved(0.3), "wall min 1").unwrap();
    assert_eq!((thick, x, y), (0.3, 20.0, 0.15));
    assert!((0.0..=20.0).contains(&z));
    let (thick, [x, y, z]) = thinnest_in(&cup(), "wall min 4").unwrap();
    assert_eq!((thick, z), (3.0, 1.5));
    assert!(x.hypot(y) < 4.01, "{x} {y} {z}");
}

#[test]
fn walls_that_go_through_a_joint_are_not_known() {
    let half = |x: f64| block([10.0, 8.0, 6.0], [x, 0.0, 0.0]);
    let ask = |b: Shape, line: &str| {
        let parts = [("a", half(0.0)), ("b", b)];
        told(&parts as &Parts, &format!("part a + b\n{line}"))
    };
    // beside each other, on each other at a joint, and one through the other
    let apart = ask(half(10.5), "wall min 5.5");
    assert!(apart.contains("no wall is thinner than 5.5 mm"), "{apart}");
    for x in [10.0, 10.0005, 7.0] {
        let said = ask(half(x), "wall min 5.5");
        assert!(
            said.contains("????") && !said.contains("no wall is thinner"),
            "{said}"
        );
        // the joint is no side of a wall, and the upper and the lower side of both are
        let said = ask(half(x), "wall min 11");
        assert!(said.contains("a wall is only 6 mm thick"), "{said}");
    }
    // a plate on another one is thin alone and not with it
    let plates = |thick: f64| {
        let parts = [
            ("a", block([20.0, 20.0, thick], [0.0; 3])),
            ("b", block([20.0, 20.0, 5.0], [0.0, 0.0, thick])),
        ];
        told(&parts as &Parts, "part a + b\nwall min 3")
    };
    let said = plates(1.0);
    assert!(
        said.contains("????") && !said.contains("a wall is only"),
        "{said}"
    );
}

/// Only where the upper edge crosses the lower one is a way straight at both ends. Everywhere else the faces run together
#[test]
fn two_low_ridges_that_cross_are_as_thick_as_they_are_apart() {
    let crossing = |high: f64| {
        let points = [
            [-5.0, 0.0, 0.0],
            [5.0, 0.0, 0.0],
            [0.0, -5.0, high],
            [0.0, 5.0, high],
        ];
        faces(&points, &[[0, 1, 2], [1, 0, 3], [2, 3, 0], [3, 2, 1]])
    };
    for high in [0.7, 2.0, 2.3] {
        expect_thin(&crossing(high), high);
    }
    // edges that turn by more than 50 degrees are no ridges of a curve
    expect_thick(&crossing(2.4), 5.0);
}

/// A low roof with four sides is as thick as it is below its peak, and all around it runs out in sharp edges
#[test]
fn a_low_peak_is_as_thick_as_it_is_high() {
    let peak = |high: f64| {
        let points = [
            [-5.0, -5.0, 0.0],
            [5.0, -5.0, 0.0],
            [5.0, 5.0, 0.0],
            [-5.0, 5.0, 0.0],
            [0.3, -0.2, high],
        ];
        let sides = [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]];
        faces(&points, &[&sides[..], &[[0, 2, 1], [0, 3, 2]]].concat())
    };
    for high in [0.8, 1.5, 2.0] {
        expect_thin(&peak(high), high);
    }
    expect_thick(&peak(3.0), 5.0);
}

/// The same for a star, where ridges and valleys meet at the peak
#[test]
fn a_low_star_is_as_thick_as_it_is_high() {
    for inner in [3.0, 4.0] {
        for high in [0.6, 1.0, 1.2] {
            let rim = (0..12).map(|k| {
                let (y, x) = (PI * f64::from(k) / 6.0).sin_cos();
                let far = if k % 2 == 0 { 5.0 } else { inner };
                [far * x, far * y, 0.0]
            });
            let points: Vec<_> = rim.chain([[0.0; 3], [0.0, 0.0, high]]).collect();
            let sides = (0..12).flat_map(|k| {
                let next = (k + 1) % 12;
                [[k, next, 13], [next, k, 12]]
            });
            expect_thin(&faces(&points, &sides.collect::<Vec<_>>()), high);
        }
    }
}

/// A block 10 mm wide with a rib 2 mm thick along it, which stands out by so much
fn ribbed(out: f64) -> Shape {
    let side = vec![
        [0.0, 0.0],
        [20.0, 0.0],
        [20.0, 4.0],
        [20.0 + out, 4.0],
        [20.0 + out, 6.0],
        [20.0, 6.0],
        [20.0, 10.0],
        [0.0, 10.0],
    ];
    plate(&[side], [0.0, 30.0])
}

#[test]
fn a_low_step_is_no_wall_and_a_rib_is_one() {
    expect_thick(&ribbed(0.09), 5.0);
    for out in [0.11, 0.3, 0.6, 5.0] {
        expect_thin(&ribbed(out), 2.0);
    }
}

/// A plate whose lower side falls by 0.08 along it and by 0.01 across, with a slot that leans by 45 degrees and cuts off a
/// corner of it for 10 mm. The least that the upper and the lower face have between them is at that corner, where the slot is
/// in between. The thinnest wall is right behind the end of the slot
fn slotted() -> Shape {
    let below = |x: f64, y: f64| -(3.0 + 0.08 * x + 0.01 * y);
    let p = |x: f64, y: f64| [x, y, below(x, y)];
    let points = [
        // the upper face around the slot
        [0.0, 0.0, 0.0],
        [2.5, 0.0, 0.0],
        [2.5, 10.0, 0.0],
        [2.7, 10.0, 0.0],
        [2.7, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [20.0, 20.0, 0.0],
        [0.0, 20.0, 0.0],
        // where the slot comes out at the end
        [0.0, 0.0, -2.5],
        [0.0, 10.0, -2.5],
        [0.0, 10.0, -2.7],
        [0.0, 0.0, -2.7],
        // the lower face
        p(0.0, 0.0),
        p(20.0, 0.0),
        p(20.0, 20.0),
        p(0.0, 20.0),
    ];
    let corners = [
        // above, with one triangle beside the slot and behind it
        [0, 2, 7],
        [0, 1, 2],
        [2, 3, 6],
        [2, 6, 7],
        [3, 4, 5],
        [3, 5, 6],
        // in the slot
        [1, 0, 8],
        [2, 1, 8],
        [2, 8, 9],
        [4, 3, 10],
        [4, 10, 11],
        [3, 2, 9],
        [3, 9, 10],
        // the end that it comes out at
        [0, 7, 9],
        [0, 9, 8],
        [7, 15, 10],
        [7, 10, 9],
        [15, 12, 11],
        [15, 11, 10],
        // the other sides
        [5, 13, 14],
        [5, 14, 6],
        [6, 14, 15],
        [6, 15, 7],
        [4, 11, 5],
        // the lower face
        [11, 12, 13],
        [11, 13, 5],
        [12, 15, 14],
        [12, 14, 13],
    ];
    faces(&points, &corners)
}

/// A plate with a groove across its lower side, which nothing but its bottom edge is straight above, and with a slot that
/// stands nearly upright and goes over that edge for 10 mm. The groove is nearest to the upper face at that end, and the
/// thinnest wall is right behind the end of the slot
fn grooved_and_slotted(deep: f64) -> Shape {
    let below = |y: f64| -(3.0 + 0.005 * y);
    // along each side of the slot, which leans by 1 in 10
    let slot = |x: f64, y: f64| [x + 0.1 * below(y), y, below(y)];
    let low = |x: f64, y: f64| [x, y, below(y)];
    let points = [
        [0.0, 0.0, 0.0],
        [11.1, 0.0, 0.0],
        [11.1, 10.0, 0.0],
        [11.15, 10.0, 0.0],
        [11.15, 0.0, 0.0],
        [20.0, 0.0, 0.0],
        [20.0, 20.0, 0.0],
        [11.1, 20.0, 0.0],
        [0.0, 20.0, 0.0],
        // where the slot comes out below
        slot(11.1, 0.0),
        slot(11.1, 10.0),
        slot(11.15, 10.0),
        slot(11.15, 0.0),
        low(0.0, 0.0),
        low(20.0, 0.0),
        low(20.0, 20.0),
        low(0.0, 20.0),
        // the groove at both of its ends
        low(10.9, 0.0),
        [11.0, 0.0, below(0.0) + deep],
        low(11.1, 0.0),
        low(10.9, 20.0),
        [11.0, 20.0, below(20.0) + deep],
        low(11.1, 20.0),
    ];
    let mut corners = vec![
        // above
        [0, 2, 7],
        [0, 1, 2],
        [0, 7, 8],
        [2, 3, 7],
        [3, 6, 7],
        [3, 4, 5],
        [3, 5, 6],
        // the side that the slot begins at, and those to the left and to the right
        [13, 9, 1],
        [13, 1, 0],
        [12, 17, 18],
        [12, 18, 4],
        [18, 5, 4],
        [18, 14, 5],
        [18, 19, 14],
        [0, 8, 16],
        [0, 16, 13],
        [5, 14, 15],
        [5, 15, 6],
        // in the slot
        [1, 9, 10],
        [1, 10, 2],
        [4, 11, 12],
        [4, 3, 11],
        [2, 10, 11],
        [2, 11, 3],
    ];
    // below and at the far side, as seen from above and from the near one
    let turned_away = [
        [13, 9, 10],
        [13, 10, 16],
        [10, 20, 16],
        [10, 11, 20],
        [11, 12, 17],
        [11, 17, 20],
        [17, 18, 21],
        [17, 21, 20],
        [18, 19, 22],
        [18, 22, 21],
        [19, 14, 15],
        [19, 15, 22],
        [16, 20, 21],
        [16, 21, 8],
        [21, 7, 8],
        [21, 6, 7],
        [21, 15, 6],
        [21, 22, 15],
    ];
    corners.extend(turned_away.map(|[a, b, c]| [b, a, c]));
    faces(&points, &corners)
}

#[test]
fn what_a_slot_leaves_of_two_faces_is_still_a_wall() {
    expect_thin(&slotted(), 3.1);
    // sides of 43 degrees, which neither the upper face nor the slot has straight across from it
    let deep = 0.1 * (43.0 * PI / 180.0).tan();
    expect_thin(&grooved_and_slotted(deep), 3.05 - deep);
}

#[test]
fn multi_solid_part_still_finds_thin_walls_in_each_solid() {
    // a disjoint second solid must not cause `is_free` to reject a solid's own groove or pocket wall
    let far_block = block([10.0; 3], [100.0, 0.0, 0.0]);
    for (name, thin_part, want) in [
        ("grooved", grooved(0.3), 0.3),
        (
            "pocket",
            // 3 mm plate with a 90-degree vertical-walled pocket leaving a 0.3 mm floor
            plate(
                &[vec![
                    [0.0, 0.0],
                    [20.0, 0.0],
                    [20.0, 3.0],
                    [15.0, 3.0],
                    [15.0, 0.3],
                    [5.0, 0.3],
                    [5.0, 3.0],
                    [0.0, 3.0],
                ]],
                [0.0, 12.0],
            ),
            0.3,
        ),
    ] {
        let said = told(
            &[("a", thin_part), ("b", far_block.clone())] as &Parts,
            "part a + b\nwall min 1\n",
        );
        assert!(
            said.contains("FAIL") && said.contains(&format!("a wall is only {want} mm")),
            "{name}: {said}"
        );
    }

    // when a second solid actually backs the groove floor at a joint, that wall is no longer in the open
    let backing = block([40.0, 5.0, 20.0], [0.0, -5.0, 0.0]);
    let said = told(
        &[("a", grooved(0.3)), ("b", backing)] as &Parts,
        "part a + b\nwall min 1\n",
    );
    assert!(
        said.contains("????") && !said.contains("a wall is only 0.3 mm"),
        "joined backing should not report an open 0.3 mm wall: {said}"
    );
}

#[test]
fn thick_slowly_tapering_wedges_are_still_found() {
    // 1:20 wedges thicker than 3 mm must not be missed by `is_nothing_between` in `face_to_face`
    for (long, high) in [(80.0, 4.0), (160.0, 8.0)] {
        let w = wedge(long, high);
        for limit in [0.5, 1.9, 3.9] {
            for turn in TURNS {
                let shape = turned(&w, turn);
                let found = thinnest(&shape, limit);
                assert!(
                    found.is_some_and(|t| t <= 0.001),
                    "wedge({long}, {high}) limit {limit} turn {turn:?}: {found:?}"
                );
            }
        }
    }

    // a slowly sloping V-groove (1:20, fall < SLOW) whose floor rises from 0.0 to 4.0 mm
    // over 80 mm must also be caught even though `way` at `ASIDE` is > NEAR thick
    let points = [
        [0.0, 0.0, 0.0],
        [80.0, 0.0, 0.0],
        [80.0, 20.0, 0.0],
        [0.0, 20.0, 0.0],
        [0.0, 0.0, 5.0],
        [80.0, 0.0, 5.0],
        [80.0, 20.0, 5.0],
        [0.0, 20.0, 5.0],
        [0.0, 7.0, 5.0],
        [80.0, 7.0, 5.0],
        [80.0, 13.0, 5.0],
        [0.0, 13.0, 5.0],
        [0.0, 10.0, 0.00005],
        [80.0, 10.0, 4.0],
    ];
    let corners = [
        [0, 3, 2],
        [0, 2, 1],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [4, 5, 9],
        [4, 9, 8],
        [11, 10, 6],
        [11, 6, 7],
        [8, 9, 13],
        [8, 13, 12],
        [12, 13, 10],
        [12, 10, 11],
        [0, 4, 8],
        [0, 8, 12],
        [0, 12, 3],
        [3, 12, 11],
        [3, 11, 7],
        [1, 9, 5],
        [1, 13, 9],
        [1, 2, 13],
        [2, 10, 13],
        [2, 6, 10],
    ];
    let groove = faces(&points, &corners);
    for limit in [0.5, 1.9, 3.9] {
        let found = thinnest(&groove, limit);
        assert!(
            found.is_some_and(|t| t <= 0.001),
            "slow zero-thickness groove limit {limit}: {found:?}"
        );
    }
}

#[test]
fn sloping_groove_edge_to_face_is_found_accurately() {
    // a groove whose floor slopes from `low` to 4.0 mm exercises `along_line` where `way.thick != exact.thick`
    let sloping = |low: f64| {
        let p = |x, y, z| [x, y, z];
        let points = [
            p(0.0, 0.0, 0.0),
            p(40.0, 0.0, 0.0),
            p(40.0, 20.0, 0.0),
            p(0.0, 20.0, 0.0),
            p(0.0, 0.0, 5.0),
            p(40.0, 0.0, 5.0),
            p(40.0, 20.0, 5.0),
            p(0.0, 20.0, 5.0),
            p(0.0, 7.0, 5.0),
            p(40.0, 7.0, 5.0),
            p(40.0, 13.0, 5.0),
            p(0.0, 13.0, 5.0),
            p(0.0, 10.0, low),
            p(40.0, 10.0, 4.0),
        ];
        let corners = [
            [0, 3, 2],
            [0, 2, 1],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [4, 5, 9],
            [4, 9, 8],
            [11, 10, 6],
            [11, 6, 7],
            [8, 9, 13],
            [8, 13, 12],
            [12, 13, 10],
            [12, 10, 11],
            [0, 4, 8],
            [0, 8, 12],
            [0, 12, 3],
            [3, 12, 11],
            [3, 11, 7],
            [1, 9, 5],
            [1, 13, 9],
            [1, 2, 13],
            [2, 10, 13],
            [2, 6, 10],
        ];
        faces(&points, &corners)
    };
    expect_thin(&sloping(0.08), 0.08);

    // with a second solid separated by a 0.01 mm air gap (10x JOINT), a mismatched `Way { thick, ..way }` in `is_free`
    // would scale `past` by `way.thick / exact.thick` (~11x), hit the second solid, and falsely pass `wall min 0.01`
    let nearby = block([40.0, 20.0, 5.0], [0.0, 0.0, -5.01]);
    let said = told(
        &[("a", sloping(0.002)), ("b", nearby)] as &Parts,
        "part a + b\nwall min 0.01\n",
    );
    assert!(
        said.contains("FAIL") && said.contains("a wall is only 0.002 mm"),
        "nearby non-touching solid should not hide 0.002 mm sloping groove wall: {said}"
    );
}

#[test]
fn blunt_oblique_tapered_wall_is_found_within_curved_band() {
    // a convex 50-degree diamond prism (all vertical wall angles >= 50 deg > 40 deg FACING, zero dents)
    // with bottom z = 0 and sloped top z = 1.0 + 0.3*x has its unique 1.0 mm minimum at (0, 0) where both downhill edges
    // have `through = sin(25 deg) ~ 0.4226 < 0.5`; without scaling the AT_ONCE cap by `through`, the walk exceeds
    // AT_ONCE * thick, misclassifies the edge as Further::Same, and falsely passes `wall min 1.005`
    let half = 10.0 * (25.0 * PI / 180.0).tan();
    let points = [
        // bottom z = 0 (CCW viewed from +z)
        [0.0, 0.0, 0.0],
        [10.0, -half, 0.0],
        [20.0, 0.0, 0.0],
        [10.0, half, 0.0],
        // top z = 1.0 + 0.3 * x
        [0.0, 0.0, 1.0],
        [10.0, -half, 4.0],
        [20.0, 0.0, 7.0],
        [10.0, half, 4.0],
    ];
    let corners = [
        // bottom (-z)
        [0, 3, 1],
        [1, 3, 2],
        // top (+z)
        [4, 5, 7],
        [5, 6, 7],
        // four vertical walls
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let shape = faces(&points, &corners);
    let found = thinnest(&shape, 1.005);
    assert!(
        found.is_some_and(|t| (t - 1.0).abs() < 0.002),
        "expected oblique blunt 1.0 mm wall to fail wall min 1.005, got {found:?}"
    );
    assert_eq!(thinnest(&shape, 0.998), None);
}

#[test]
fn flush_boss_beside_sharp_wedge_tip_is_no_thin_wall() {
    // a flush-sided boss on x in [0..4], y in [0..6], z in [0..8] next to a 26.6 deg (1:2) sharp wedge on
    // x in [0..6], y in [-10..0], z = 3.0 - 0.5*x: the dent ends at (4, 0, 1) and the continuing wedge face
    // lies solely on the `y <= 0` (`plane.side <= 0`) side of the flush edge
    let points = [
        [0.0, -10.0, 0.0],
        [6.0, -10.0, 0.0],
        [6.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [4.0, 6.0, 0.0],
        [0.0, 6.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, -10.0, 3.0],
        [4.0, -10.0, 1.0],
        [4.0, 0.0, 1.0],
        [0.0, 0.0, 3.0],
        [0.0, 0.0, 8.0],
        [4.0, 0.0, 8.0],
        [4.0, 6.0, 8.0],
        [0.0, 6.0, 8.0],
    ];
    let corners = [
        // bottom (-z)
        [0, 6, 3],
        [0, 3, 2],
        [0, 2, 1],
        [6, 5, 4],
        [6, 4, 3],
        // wedge top (26.6 deg slope down to sharp tip at x = 6)
        [7, 8, 9],
        [7, 9, 10],
        [8, 1, 2],
        [8, 2, 9],
        // boss top (+z)
        [11, 12, 13],
        [11, 13, 14],
        // boss inner wall y = 0 (-y) meeting wedge top along dent 10 -> 9
        [10, 9, 12],
        [10, 12, 11],
        // flush outer side of wedge tip y = 0 (+y)
        [3, 9, 2],
        // boss right wall x = 4 (+x)
        [3, 4, 13],
        [3, 13, 12],
        [3, 12, 9],
        // boss back wall y = 6 (+y)
        [4, 5, 14],
        [4, 14, 13],
        // left outer wall x = 0 (-x)
        [6, 10, 5],
        [10, 11, 5],
        [11, 14, 5],
        [0, 7, 10],
        [0, 10, 6],
        // wedge front wall y = -10 (-y)
        [0, 1, 8],
        [0, 8, 7],
    ];
    let shape = faces(&points, &corners);
    // also test a subdivided flush wedge (split at x = 5) so rotated flush edges exercise in-plane
    // endpoint emission and continuation across multiple flush segments
    let sub_points = [
        [0.0, -10.0, 0.0],
        [6.0, -10.0, 0.0],
        [6.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [4.0, 6.0, 0.0],
        [0.0, 6.0, 0.0],
        [0.0, 0.0, 0.0],
        [0.0, -10.0, 3.0],
        [4.0, -10.0, 1.0],
        [4.0, 0.0, 1.0],
        [0.0, 0.0, 3.0],
        [0.0, 0.0, 8.0],
        [4.0, 0.0, 8.0],
        [4.0, 6.0, 8.0],
        [0.0, 6.0, 8.0],
        [5.0, -10.0, 0.0],
        [5.0, 0.0, 0.0],
        [5.0, -10.0, 0.5],
        [5.0, 0.0, 0.5],
    ];
    let sub_corners = [
        // bottom (-z)
        [0, 6, 3],
        [0, 3, 16],
        [0, 16, 15],
        [15, 16, 2],
        [15, 2, 1],
        [6, 5, 4],
        [6, 4, 3],
        // wedge top (26.6 deg slope subdivided at x = 5)
        [7, 8, 9],
        [7, 9, 10],
        [8, 17, 18],
        [8, 18, 9],
        [17, 1, 2],
        [17, 2, 18],
        // boss top (+z)
        [11, 12, 13],
        [11, 13, 14],
        // boss inner wall y = 0 (-y)
        [10, 9, 12],
        [10, 12, 11],
        // flush outer side of wedge tip y = 0 (+y), subdivided at x = 5
        [3, 9, 18],
        [3, 18, 16],
        [16, 18, 2],
        // boss right wall x = 4 (+x)
        [3, 4, 13],
        [3, 13, 12],
        [3, 12, 9],
        // boss back wall y = 6 (+y)
        [4, 5, 14],
        [4, 14, 13],
        // left outer wall x = 0 (-x)
        [6, 10, 5],
        [10, 11, 5],
        [11, 14, 5],
        [0, 7, 10],
        [0, 10, 6],
        // wedge front wall y = -10 (-y), subdivided at x = 5
        [0, 15, 17],
        [0, 17, 8],
        [15, 1, 17],
        [0, 8, 7],
    ];
    let subdivided = faces(&sub_points, &sub_corners);
    // check both orientations (y <= 0 and mirrored y >= 0) across all TURNS
    for base in [&shape, &subdivided] {
        let mirrored = inside_out(&moved(base, |[x, y, z]| [x, -y, z]));
        for s in [base, &mirrored] {
            expect_thick(s, 1.5);
        }
    }
}

#[test]
fn narrow_slowly_sloping_slot_is_still_found() {
    // a 200 x 1.0 mm (and 200 x 0.2 mm) flat-bottomed slot sloping 1:20 from z = 0.00005 to 10.0 mm
    // must stay centered between the vertical slot walls when probing `is_nothing_between`
    for width in [1.0, 0.2] {
        let y0 = 10.0;
        let y1 = y0 + width;
        let outer = 20.0 + width;
        let points = [
            // x = 0
            [0.0, 0.0, 0.0],
            [0.0, outer, 0.0],
            [0.0, outer, 12.0],
            [0.0, y1, 12.0],
            [0.0, y1, 0.00005],
            [0.0, y0, 0.00005],
            [0.0, y0, 12.0],
            [0.0, 0.0, 12.0],
            // x = 200
            [200.0, 0.0, 0.0],
            [200.0, outer, 0.0],
            [200.0, outer, 12.0],
            [200.0, y1, 12.0],
            [200.0, y1, 10.0],
            [200.0, y0, 10.0],
            [200.0, y0, 12.0],
            [200.0, 0.0, 12.0],
        ];
        let mut corners = vec![
            // x = 0 cap (-x)
            [0, 4, 1],
            [0, 5, 4],
            [1, 3, 2],
            [1, 4, 3],
            [0, 6, 5],
            [0, 7, 6],
            // x = 200 cap (+x)
            [8, 9, 12],
            [8, 12, 13],
            [9, 10, 11],
            [9, 11, 12],
            [8, 13, 14],
            [8, 14, 15],
        ];
        for k in 0..8 {
            let next = (k + 1) % 8;
            corners.push([k, next, next + 8]);
            corners.push([k, next + 8, k + 8]);
        }
        let slot = faces(&points, &corners);
        for limit in [0.5, 1.0, 3.9] {
            for turn in TURNS {
                let shape = turned(&slot, turn);
                let found = thinnest(&shape, limit);
                assert!(
                    found.is_some_and(|t| t <= 0.001),
                    "slot width {width} limit {limit} turn {turn:?}: {found:?}"
                );
            }
        }
    }
}
