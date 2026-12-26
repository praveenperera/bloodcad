//! Where the walls of holes and posts end

use std::f64::consts::PI;

use crate::asking::{expect_right, expect_told, expect_wrong, lathe};
use crate::shapes::{P, Shape, inside_out, moved};

/// How the answer about the ends of a post begins, whose ends in a request are often only those of a piece of it
const REAL_ENDS: &str = "`from` and `to` are where the material really ends. Its wall";
const ANY_END: &str = "(With `out` as an end, any end is right)";
const STEP: &str = "and ends in a step there. (With `out` as an end, any end is right)";

/// A ring with a hole of 20 mm, 10 mm high
fn ring() -> Shape {
    lathe(&[(10.0, 0.0), (12.0, 0.0), (12.0, 10.0), (10.0, 10.0)])
}

/// The same with a quarter of it only 6 mm high, which begins at `low`. The sides of the step are upright
fn stepped_ring(low: f64) -> Shape {
    moved(&ring(), |[x, y, z]| {
        let turn = y.atan2(x) * 180.0 / PI;
        if !(1.0..=89.0).contains(&turn) {
            return [x, y, z];
        }
        // the first and the last place of the quarter move right beside those of the rest
        let to = match turn {
            t if t < 5.0 => 0.001,
            t if t > 85.0 => 89.999,
            t => t,
        };
        let (r, (s, c)) = (x.hypot(y), (to * PI / 180.0).sin_cos());
        [r * c, r * s, if z > 5.0 { z - 4.0 } else { z + low }]
    })
}

#[test]
fn the_end_of_a_wall_may_slope_but_not_jump() {
    let sloped = moved(&ring(), |[x, y, z]| {
        [x, y, if z > 5.0 { z - 2.0 + x / 6.0 } else { z }]
    });
    let sloped = [("ring", sloped)];
    expect_right(
        &sloped,
        "hole d 20 at 0 0 from 0 to 8\npost d 24 at 0 0 from 0 to 8",
    );
    let said =
        format!("hole at 0, 0: its wall goes from 0 to 6.318..9.682, not from 0 to 11. {ANY_END}");
    expect_wrong(&sloped, &[("hole d 20 at 0 0 from 0 to 11", said)]);
    let stepped = [("ring", stepped_ring(0.0))];
    let up = |to: u32| format!("goes all the way around only up to 6, not {to}, {STEP}");
    expect_wrong(
        &stepped,
        &[
            (
                "hole d 20 at 0 0 from 0 to 10",
                format!("hole at 0, 0: its wall {}", up(10)),
            ),
            (
                "hole d 20 at 0 0 from 0 to 8",
                format!("hole at 0, 0: its wall {}", up(8)),
            ),
            (
                "post d 24 at 0 0 from 0 to 10",
                format!("post at 0, 0: {REAL_ENDS} {}", up(10)),
            ),
            (
                "post d 24 along z at 0 0 from 10 to 0",
                format!("post at 0, 0: {REAL_ENDS} {}", up(10)),
            ),
        ],
    );
    expect_right(
        &stepped,
        "hole d 20 at 0 0 from 0 to out\nhole d 20 at 0 0 from 0 to 6\npost d 24 at 0 0 from 0 to 6",
    );
}

type Outline = Vec<(f64, f64)>;

/// The outline of a round part of radius `r` with a neck 6 mm wide that goes out along x. Between the two angles of
/// `cut` its radius is `q`. A cut that begins at 0 begins at the neck
fn keyhole(r: f64, q: f64, (from, to): (f64, f64)) -> Outline {
    let neck = |r: f64| 3f64.atan2((r * r - 9.0).sqrt());
    let turn = PI / 180.0;
    let mut out = vec![(20.0, -3.0), (20.0, 3.0)];
    let mut arc = |count: u32, radius: f64, from: f64, to: f64| {
        out.extend((0..=count).map(|i| {
            let (s, c) = (from + (to - from) * f64::from(i) / f64::from(count)).sin_cos();
            (radius * c, radius * s)
        }));
    };
    if from > 0.0 {
        arc(4, r, neck(r), from * turn);
        arc(10, q, from * turn, to * turn);
    } else {
        arc(10, q, neck(q), to * turn);
    }
    arc(72, r, to * turn, 2.0 * PI - neck(r));
    out
}

/// A post 8 mm high that is 19 mm wide in the middle and 16 mm at both ends, with a neck. As a hole, the same shape is
/// cut out of a disk. Within the `cut`, its wall ends `low` above the lower end and `high` below the upper one
fn keyed(is_hole: bool, low: f64, high: f64, cut: (f64, f64)) -> Shape {
    let flank = |z: f64| 9.5 - 1.5 * (z - 4.0).abs() / 4.0;
    let ledge = if is_hole { 12.0 } else { 6.0 };
    let mut levels = Vec::new();
    if low > 0.0 {
        levels.extend([
            (0.0, keyhole(8.0, ledge, cut)),
            (low, keyhole(flank(low), ledge, cut)),
        ]);
    }
    // both are multiples of 0.5, so that one level lies at 4
    let steps = ((8.0 - high - low) * 2.0) as u32;
    levels.extend(
        (0..=steps)
            .map(|k| low + f64::from(k) / 2.0)
            .map(|z| (z, keyhole(flank(z), flank(z), cut))),
    );
    if high > 0.0 {
        levels.extend([
            (8.0 - high, keyhole(flank(8.0 - high), ledge, cut)),
            (8.0, keyhole(8.0, ledge, cut)),
        ]);
    }
    stacked(&levels, is_hole)
}

/// A body from its outlines at some heights, which all have the same number of places. As a hole, they are cut out of
/// a disk
fn stacked(levels: &[(f64, Outline)], is_hole: bool) -> Shape {
    let n = levels[0].1.len();
    let at = |level: &(f64, Outline), i: usize| {
        let (x, y) = level.1[i % n];
        [x, y, level.0]
    };
    // both ends reach to the axis of the post, or to the edge of the disk
    let reach = if is_hole { 30.0 } else { 0.0 };
    let far = |level: &(f64, Outline), i: usize| {
        let [x, y, z] = at(level, i);
        let by = reach / x.hypot(y);
        [x * by, y * by, z]
    };
    let (first, last) = (&levels[0], &levels[levels.len() - 1]);
    let mut out = Shape::new();
    for i in 0..n {
        for w in levels.windows(2) {
            four(
                &mut out,
                [
                    at(&w[0], i),
                    at(&w[0], i + 1),
                    at(&w[1], i + 1),
                    at(&w[1], i),
                ],
            );
        }
        four(
            &mut out,
            [
                at(first, i + 1),
                at(first, i),
                far(first, i),
                far(first, i + 1),
            ],
        );
        four(
            &mut out,
            [at(last, i), at(last, i + 1), far(last, i + 1), far(last, i)],
        );
        if is_hole {
            four(
                &mut out,
                [
                    far(first, i + 1),
                    far(first, i),
                    far(last, i),
                    far(last, i + 1),
                ],
            );
        }
    }
    if is_hole { inside_out(&out) } else { out }
}

/// Adds the two triangles between four corners, without those that have no width
fn four(out: &mut Shape, [a, b, c, d]: [P; 4]) {
    let apart = |a: P, b: P| (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt() > 1e-9;
    let has_width = |t: &[P; 3]| apart(t[0], t[1]) && apart(t[1], t[2]) && apart(t[2], t[0]);
    out.extend([[a, b, c], [a, c, d]].into_iter().filter(has_width));
}

#[test]
fn beside_a_neck_or_a_slot_the_end_of_a_wall_that_widens_is_no_step() {
    for (is_hole, name, wall) in [(false, "post", REAL_ENDS), (true, "hole", "its wall")] {
        let right = [("a", keyed(is_hole, 0.0, 0.0, (0.0, 50.0)))];
        for within in ["0.02", "0.05", "0.1"] {
            expect_right(
                &right,
                &format!(
                    "within {within}
{name} d 19 to 16 at 0 0 from 4 to 8 arc 300
{name} d 16 to 19 at 0 0 from 8 to 4 arc 300
{name} d 16 to 19 at 0 0 from 0 to 4 arc 300
{name} d 19 to 16 at 0 0 from 4 to 0 arc 300"
                ),
            );
        }
        let line = |ends: &str, arc: u32| format!("{name} d {ends} arc {arc} within 0.05");
        expect_told(
            &right,
            &line("19 to 16 at 0 0 from 4 to 8", 300),
            &[" to 8\n"],
        );
        // the neck takes 44 degrees at the end, so there are no 328 degrees of the wall
        let said = "wall goes up to 8 for only 313 degrees in one piece of the 328 asked. ";
        expect_told(&right, &line("19 to 16 at 0 0 from 4 to 8", 328), &[said]);
        // a real step beside the neck, just before the end. 270 degrees of the wall do go on to the end
        let up =
            format!("{name} at 0, 0: {wall} goes all the way around only up to 7.5, not 8, {STEP}");
        let down = format!(
            "{name} at 0, 0: {wall} goes all the way around only down to 0.5, not 0, {STEP}"
        );
        expect_wrong(
            &[("a", keyed(is_hole, 0.0, 0.5, (0.0, 50.0)))],
            &[
                (line("19 to 16 at 0 0 from 4 to 8", 270), &up),
                (line("16 to 19 at 0 0 from 8 to 4", 270), &up),
            ],
        );
        expect_wrong(
            &[("a", keyed(is_hole, 0.5, 0.0, (0.0, 50.0)))],
            &[
                (line("16 to 19 at 0 0 from 0 to 4", 270), &down),
                (line("19 to 16 at 0 0 from 4 to 0", 270), &down),
            ],
        );
        // a notch of 3 degrees, with a piece of the wall that goes on to the end between it and the neck
        for (cut, arc) in [
            ((25.0, 28.0), 300),
            ((24.0, 27.0), 300),
            ((25.0, 28.0), 270),
        ] {
            let notched = [("a", keyed(is_hole, 0.0, 0.5, cut))];
            expect_wrong(&notched, &[(line("19 to 16 at 0 0 from 4 to 8", arc), &up)]);
        }
    }
}

/// The outline of a post 10 mm square with a neck that goes out along x, `c` to both sides
fn square(c: f64) -> Outline {
    vec![
        (20.0, -c),
        (20.0, c),
        (5.0, c),
        (5.0, 5.0),
        (-5.0, 5.0),
        (-5.0, -5.0),
        (5.0, -5.0),
        (5.0, -c),
    ]
}

#[test]
fn a_neck_may_take_all_of_one_face_at_one_end() {
    // a square post with a neck that is as wide as the post at the lower end, and 6 mm wide at the upper one
    let post = [(
        "a",
        stacked(&[(0.0, square(5.0)), (10.0, square(3.0))], false),
    )];
    for within in ["0.02", "0.05", "0.1"] {
        expect_right(
            &post,
            &format!("post rect 10 10 at 0 0 from 0 to 10 arc 250 within {within}"),
        );
    }
    // the side of this neck goes straight up from 7 to 7.5, which makes a step of 0.5 mm beside a much steeper piece
    let sides = [
        (0.0, 3.0),
        (5.0, 3.0),
        (7.0, 3.41),
        (7.5, 3.41),
        (7.6, 3.418),
        (9.9, 3.428),
        (10.0, 4.3),
    ];
    let stepped = [("a", stacked(&sides.map(|(z, c)| (z, square(c))), false))];
    for ends in ["0 to 10", "10 to 0"] {
        let line = format!("post rect 10 10 at 0 0 from {ends} arc 250 within 0.05");
        expect_told(&stepped, &line, &["FAIL ", "only up to 7, not "]);
    }
}

#[test]
fn a_wall_that_is_wrong_at_both_ends_names_both() {
    let down = "goes all the way around only down to 1, not 0, and ends in a step there";
    let up = "goes all the way around only up to 6, not 10, and ends in a step there";
    expect_wrong(
        &[("ring", stepped_ring(1.0))],
        &[
            (
                "hole d 20 at 0 0 from 0 to 10",
                format!("hole at 0, 0: its wall {down}. It {up}. {ANY_END}"),
            ),
            (
                "post d 24 at 0 0 from 10 to 0",
                format!("post at 0, 0: {REAL_ENDS} {up}. It {down}. {ANY_END}"),
            ),
            (
                "post d 24 at 0 0 from 0 to 10 arc 300",
                format!("post at 0, 0: {REAL_ENDS} {down}. It {up}. {ANY_END}"),
            ),
        ],
    );
    let said = format!("post at 0, 0: {REAL_ENDS} {up}. It goes down to 0, not to -1. {ANY_END}");
    expect_wrong(
        &[("ring", stepped_ring(0.0))],
        &[("post d 24 at 0 0 from -1 to 10", said)],
    );
    let said = format!("post at 0, 0: {REAL_ENDS} goes from 0 to 10, not from -1 to 12. {ANY_END}");
    expect_wrong(
        &[("ring", ring())],
        &[("post d 24 at 0 0 from -1 to 12", said)],
    );
}
