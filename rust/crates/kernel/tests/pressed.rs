//! How deep two pressed parts are in each other, against a search that shares no code with the kernel

use std::f64::consts::TAU;

use bloodcad_kernel::{
    Affine, BallOver, BoxPosition, InnerBall, ORIGIN, PressedCorners, RoundOptions, Solid, V3,
    block, cone, cylinder,
    trig::{atan, atan2, cos, sin, tan},
    v3,
};

/// Numbers that look like chance and are the same on every computer
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ self.0 >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ z >> 31
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * ((self.roll() >> 11) as f64 / (1u64 << 53) as f64)
    }

    fn one_of<const N: usize>(&mut self, all: [f64; N]) -> f64 {
        all[(self.roll() % N as u64) as usize]
    }

    fn within(&mut self, far: f64) -> V3 {
        v3(
            self.between(-far, far),
            self.between(-far, far),
            self.between(-far, far),
        )
    }
}

/// A block that stands on a height, in the middle of the other two axes
fn slab(x: f64, y: f64, height: f64, z: f64) -> Solid {
    block(
        v3(x, y, height),
        BoxPosition::Corner(v3(-x / 2.0, -y / 2.0, z)),
    )
    .unwrap()
}

fn rod(radius: f64, height: f64, z: f64) -> Solid {
    let at = RoundOptions {
        at: v3(0.0, 0.0, z),
        ..RoundOptions::default()
    };
    cylinder(radius, height, at).unwrap()
}

/// A post with as many flat sides, each so far from its middle
fn prism(sides: usize, apart: f64, height: f64, z: f64) -> Solid {
    let half = std::f64::consts::PI / sides as f64;
    let far = apart / cos(half);
    let corners: Vec<V3> = (0..2 * sides)
        .map(|k| {
            let turn = half * (2 * (k % sides) + 1) as f64;
            let up = if k < sides { z } else { z + height };
            v3(far * cos(turn), far * sin(turn), up)
        })
        .collect();
    Solid::hull_of_points(&corners).unwrap()
}

/// The kinds of pressed parts
const KINDS: [&str; 12] = [
    "straight pin",
    "tapered pin",
    "square peg",
    "square peg to the floor",
    "wedge",
    "tilted pin",
    "block set down askew",
    "square peg in a round hole",
    "tapered square peg",
    "peg with three sides",
    "peg with six sides",
    "slotted square peg",
];

/// What two parts share that are pressed by `deep`, as somebody would draw them
fn shared(kind: usize, d: &mut Dice, deep: f64) -> Solid {
    let r = d.one_of([2.0, 5.0, 10.0]);
    let h = d.one_of([5.0, 10.0, 20.0]);
    let around = slab(4.0 * r, 4.0 * r, h, 0.0);
    let round_hole = || around.cut(&rod(r, h + 2.0, -1.0)).unwrap();
    let square_hole = |z: f64| around.cut(&slab(2.0 * r, 2.0 * r, h + 2.0, z)).unwrap();
    let wide = 2.0 * (r + deep);
    let lean = atan(deep / h).to_degrees();
    let (first, second) = match kind {
        0 => (round_hole(), rod(r + deep, h, 0.0)),
        1 => (
            round_hole(),
            cone(r, r + deep, h, RoundOptions::default()).unwrap(),
        ),
        2 => (square_hole(-1.0), slab(wide, wide, h, 0.0)),
        3 => (square_hole(2.0), slab(wide, wide, h, 2.0 - deep)),
        4 => {
            let slot = around.cut(&slab(2.0 * r, 6.0 * r, h + 2.0, -1.0)).unwrap();
            let wedge = slab(2.0 * r, 2.0 * r, h, 0.0);
            (slot, wedge.moved(Affine::turn_y(lean)).unwrap())
        }
        5 => {
            let turn = Affine::turn_x(d.between(0.1, 1.5));
            (round_hole(), rod(r + deep, h, 0.0).moved(turn).unwrap())
        }
        6 => {
            let (a, b) = (d.between(0.1, 1.0), d.between(0.1, 1.0));
            let low = r * (a + b).to_radians();
            let turn = Affine::turn_x(a).then(Affine::turn_y(b));
            let to = turn.then(Affine::shift(v3(0.0, 0.0, h + low - deep)));
            let top = slab(2.0 * r, 2.0 * r, 5.0, 0.0).moved(to).unwrap();
            (around.clone(), top)
        }
        7 => (round_hole(), {
            let side = wide / 2f64.sqrt();
            slab(side, side, h, 0.0)
        }),
        9 | 10 => {
            let sides = if kind == 9 { 3 } else { 6 };
            (
                around.cut(&prism(sides, r / 2.0, h + 2.0, -1.0)).unwrap(),
                prism(sides, r / 2.0 + deep, h, 0.0),
            )
        }
        11 => {
            let slot = slab(r / 2.0, 6.0 * r, h, h / 3.0);
            (
                square_hole(-1.0),
                slab(wide, wide, h, 0.0).cut(&slot).unwrap(),
            )
        }
        _ => {
            let side = block(
                v3(4.0 * r, 4.0 * r, 4.0 * h),
                BoxPosition::Corner(v3(0.0, -2.0 * r, -2.0 * h)),
            )
            .unwrap();
            let peg = (0..4).fold(slab(wide, wide, h, 0.0), |peg, k| {
                let to = Affine::turn_y(lean)
                    .then(Affine::shift(v3(r, 0.0, 0.0)))
                    .then(Affine::turn_z(90.0 * f64::from(k)));
                peg.cut(&side.moved(to).unwrap()).unwrap()
            });
            (square_hole(-1.0), peg)
        }
    };
    // how the parts lie decides which way their flats are cut into triangles
    let turn = Affine::turn_x(d.between(0.0, 360.0)).then(Affine::turn_y(d.between(0.0, 360.0)));
    let turn = if d.roll().is_multiple_of(2) {
        Affine::IDENTITY
    } else {
        turn
    };
    let [first, second] = [first, second].map(|s| s.moved(turn).unwrap());
    first.intersect(&second).unwrap()
}

/// Squared distance to a triangle: to the foot of the point on its plane, or to one of its sides
fn apart2(p: V3, [a, b, c]: [V3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let is_left = |a: V3, b: V3| (b - a).cross(p - a).dot(n) >= 0.0;
    if is_left(a, b) && is_left(b, c) && is_left(c, a) {
        let h = (p - a).dot(n);
        return h * h / n.dot(n);
    }
    let side = |a: V3, b: V3| {
        let d = b - a;
        let way = p - (a + d * ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0));
        way.dot(way)
    };
    side(a, b).min(side(b, c)).min(side(c, a))
}

/// The distance to the surface, or below zero outside
fn depth_at(p: V3, all: &[[V3; 3]]) -> f64 {
    let gap = all
        .iter()
        .map(|&t| apart2(p, t))
        .fold(f64::INFINITY, f64::min);
    let turns: f64 = all
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|x| x - p);
            let (x, y, z) = (a.len(), b.len(), c.len());
            let low = x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y;
            2.0 * atan2(a.dot(b.cross(c)), low)
        })
        .sum();
    if turns.abs() > TAU { gap.sqrt() } else { -1.0 }
}

/// The balls at which a climb ends that starts at many places below the surface
fn wide_balls(d: &mut Dice, all: &[[V3; 3]], deep: f64) -> Vec<InnerBall> {
    let mut starts = Vec::new();
    for i in 0..600.max(2 * all.len()) {
        let [a, b, c] = all[i % all.len()];
        let (u, v) = (d.between(0.0, 1.0), d.between(0.0, 1.0));
        let (u, v) = if u + v > 1.0 {
            (1.0 - u, 1.0 - v)
        } else {
            (u, v)
        };
        let inward = (b - a).cross(c - a).unit() * -1.0;
        let p = a + (b - a) * u + (c - a) * v + inward * (deep * d.between(0.1, 0.9));
        starts.push((depth_at(p, all), p));
    }
    starts.sort_by(|a, b| b.0.total_cmp(&a.0));
    starts.truncate(8);
    let climbed = starts.into_iter().map(|(mut radius, mut center)| {
        let mut far = 4.0;
        while far > 1e-6 {
            let mut has_moved = false;
            for _ in 0..40 {
                let p = center + d.within(far);
                let there = depth_at(p, all);
                if there > radius {
                    (radius, center, has_moved) = (there, p, true);
                }
            }
            if !has_moved {
                far /= 2.0;
            }
        }
        InnerBall { center, radius }
    });
    climbed.collect()
}

/// How far a ball may reach at most in a corner of flat walls that are pressed by `most`: the walls
/// straight below its middle, and the point that is `most` away from all of them. None without such
/// a corner
fn corner_limit(ball: &InnerBall, all: &[[V3; 3]], most: f64) -> Option<f64> {
    let mut walls: Vec<V3> = Vec::new();
    for &[a, b, c] in all {
        let inward = (b - a).cross(c - a).unit() * -1.0;
        let high = (ball.center - a).dot(inward);
        let is_below =
            high > 0.0 && high < 2.0 * most && apart2(ball.center, [a, b, c]).sqrt() < high + 1e-7;
        if is_below && walls.iter().all(|w| w.dot(inward) < 0.999_999) {
            walls.push(inward);
        }
    }
    let is_corner = walls
        .iter()
        .enumerate()
        .all(|(i, a)| walls[i + 1..].iter().all(|b| a.dot(*b) > -0.51));
    // the ball touches the walls and the point at the depth of all of them, and that point is so many
    // times as far from the tip of the corner as from the walls. Two or three walls decide it
    let mut times: f64 = 0.0;
    for (i, &a) in walls.iter().enumerate() {
        for (j, &b) in walls.iter().enumerate().skip(i + 1) {
            times = times.max((2.0 / (1.0 + a.dot(b))).sqrt());
            for &c in &walls[j + 1..] {
                let ways = [b.cross(c), c.cross(a), a.cross(b)];
                let far = (ways[0] + ways[1] + ways[2]) * (1.0 / a.dot(ways[0]));
                let shares = ways.map(|w| far.dot(w) / a.dot(ways[0]));
                if shares.iter().all(|&s| s >= 0.0) {
                    times = times.max(far.len());
                }
            }
        }
    }
    (is_corner && times > 0.0).then_some(most * 2.0 * times / (1.0 + times))
}

fn is_inside(ball: &InnerBall, all: &[[V3; 3]]) -> bool {
    depth_at(ball.center, all) >= ball.radius - 1e-7
}

/// Looks at parts of every kind, `count` of each. Gives the proofs that were missing
fn compare(first: u64, count: u64) -> usize {
    let mut unproven = 0;
    for (kind, name) in KINDS.iter().enumerate() {
        let (mut worst, mut spent): (f64, f64) = (1.0, 0.0);
        for seed in first..first + count {
            let mut d = Dice(seed * KINDS.len() as u64 + kind as u64);
            let deep = d.one_of([0.05, 0.1, 0.2, 0.3, 0.5]);
            let s = shared(kind, &mut d, deep);
            let all: Vec<[V3; 3]> = s.places().collect();
            let balls = wide_balls(&mut d, &all, deep);
            let real = balls.iter().map(|b| b.radius).fold(0.0, f64::max);
            let at = format!("{name}, seed {seed}, pressed by {deep}, ball {real}");
            let told = s.widest_ball(0.0, f64::INFINITY).unwrap().radius;
            worst = worst.max(real / told);
            for share in [0.8, 0.95, 0.999, 1.001, 1.05, 1.3] {
                let radius = real * share;
                let start = std::time::Instant::now();
                match s.ball_over(radius, PressedCorners::Count).unwrap() {
                    BallOver::Nowhere { .. } => assert!(share > 1.0, "{at}: none over {radius}"),
                    BallOver::Found(b) => {
                        assert!(b.radius > radius && is_inside(&b, &all), "{at}: {b:?}");
                    }
                    BallOver::Unclear(p) => {
                        println!("{at}: no answer near {p:?}");
                        unproven += 1;
                    }
                    other @ BallOver::OnlyInCorners { .. } => panic!("{at}: {other:?}"),
                }
                spent = spent.max(start.elapsed().as_secs_f64());
            }
            // the limit of a printer leaves 0.02 mm, then half of that and then nothing
            for most in [deep + 0.02, deep + 0.01, deep, deep * 0.9] {
                let start = std::time::Instant::now();
                match s.ball_over(most / 2.0, PressedCorners::LeaveOut).unwrap() {
                    BallOver::Nowhere { most } => {
                        assert!(real <= most + 1e-7, "{at}: at most {most}");
                    }
                    BallOver::OnlyInCorners {
                        elsewhere,
                        most: in_corner,
                        ..
                    } => {
                        assert!(real <= in_corner + 1e-7, "{at}: at most {in_corner}");
                        assert!(in_corner < 0.7 * most, "{at}: {in_corner} over {most}");
                        for b in balls.iter().filter(|b| b.radius > elsewhere) {
                            let limit = corner_limit(b, &all, most * 1.0075);
                            let is_left_out = limit.is_some_and(|x| 2.0 * b.radius <= x + 1e-5);
                            assert!(is_left_out, "{at}: none over {most}, and {b:?}, {limit:?}");
                        }
                    }
                    BallOver::Found(b) => {
                        assert!(2.0 * b.radius > most && is_inside(&b, &all), "{at}: {b:?}");
                        // pressed no deeper than drawn, except where a tilt adds to it, or a
                        // little between the facets of a round wall
                        assert!(
                            most < deep || kind == 5 || 2.0 * b.radius < 1.008 * deep,
                            "{at}: {b:?} over {most}"
                        );
                    }
                    BallOver::Unclear(p) => {
                        println!("{at}: no answer near {p:?}");
                        unproven += 1;
                    }
                }
                spent = spent.max(start.elapsed().as_secs_f64());
            }
        }
        println!(
            "{name}: the first search is off by up to {worst:.3} times, slowest proof {:.2} ms",
            spent * 1e3
        );
    }
    unproven
}

#[test]
fn no_wide_ball_of_any_kind_of_pressed_parts_is_missed() {
    let count = std::env::var("PRESSED_PAIRS").map_or(3, |n| n.parse().unwrap());
    let first = std::env::var("PRESSED_FIRST").map_or(0, |n| n.parse().unwrap());
    let unproven = compare(first, count);
    println!("{unproven} without an answer");
    assert_eq!(unproven, 0);
}

/// Whether it is proven that no ball is larger, by more than rounding
fn has_none_over(s: &Solid, radius: f64, corners: PressedCorners) -> bool {
    let found = s.ball_over(radius, corners).unwrap();
    matches!(found, BallOver::Nowhere { most } if most > radius && most < radius + 3e-6)
}

#[test]
fn a_block_set_down_askew_is_twice_as_deep_as_the_first_search_tells() {
    let (x, y) = (0.77f64.to_radians(), 0.34f64.to_radians());
    let low = 5.0 * (sin(x) * cos(y) + sin(y));
    let lean = Affine::turn_x(0.77).then(Affine::turn_y(0.34));
    let top = slab(10.0, 10.0, 5.0, 0.0).moved(lean).unwrap();
    let under = top.bounds().low.z;
    assert!((under + low).abs() < 0.001);
    let top = top
        .moved(Affine::shift(v3(0.0, 0.0, 19.95 - under)))
        .unwrap();
    let common = slab(20.0, 20.0, 20.0, 0.0).intersect(&top).unwrap();
    assert!((common.bounds().size().z - 0.05).abs() < 1e-9);
    let told = 2.0 * common.widest_ball(0.0, f64::INFINITY).unwrap().radius;
    assert!(told < 0.03, "{told}");
    for corners in [PressedCorners::Count, PressedCorners::LeaveOut] {
        let BallOver::Found(ball) = common.ball_over(0.0243, corners).unwrap() else {
            panic!("a ball of 0.0486 mm fits");
        };
        assert!(2.0 * ball.radius > 0.0486 && 2.0 * ball.radius < 0.05);
        assert!(has_none_over(&common, 0.025, corners));
    }
}

#[test]
fn only_corners_of_pressed_walls_may_hold_a_wider_ball() {
    // skins of 0.1 mm around a peg, and below it
    let skin = |z: f64| {
        let hole = slab(20.0, 20.0, 10.0, 0.0)
            .cut(&slab(8.0, 8.0, 12.0, z))
            .unwrap();
        hole.intersect(&slab(8.2, 8.2, 8.0, 1.9)).unwrap()
    };
    let (through, floor) = (skin(-1.0), skin(2.0));
    let (two, three) = (2.0 - 2f64.sqrt(), 1.5 - 0.75f64.sqrt());
    for (s, share) in [(&through, two), (&floor, three)] {
        let wide = 0.1 * share;
        assert!(has_none_over(s, wide + 1e-5, PressedCorners::Count));
        let found = s.ball_over(wide - 1e-5, PressedCorners::Count).unwrap();
        assert!(
            matches!(found, BallOver::Found(b) if (b.radius - wide).abs() < 1.1e-5),
            "{found:?}"
        );
        // the walls themselves are as deep as the limit, and only the corners are deeper
        let found = s.ball_over(0.05, PressedCorners::LeaveOut).unwrap();
        let BallOver::OnlyInCorners {
            elsewhere,
            most,
            corner,
        } = found
        else {
            panic!("{found:?}");
        };
        assert!(elsewhere < 0.050_003);
        assert!(most > wide && most < 1.0076 * wide, "{most} for {wide}");
        let is_there = |x: f64| (3.9..4.1).contains(&x.abs());
        assert!(is_there(corner.x) && is_there(corner.y), "{corner:?}");
        let found = s.ball_over(0.0499, PressedCorners::LeaveOut).unwrap();
        assert!(matches!(found, BallOver::Found(_)), "{found:?}");
    }
    // as wide a ball next to one wall counts, and so does one at the open end of a skin
    for at in [v3(0.0, -4.05, 6.0), v3(1.3, -4.05, 9.7)] {
        let bump = block(v3(0.5, 0.117, 0.4), BoxPosition::Center(at)).unwrap();
        let bumped = through.union(&bump).unwrap();
        let found = bumped.ball_over(0.05, PressedCorners::LeaveOut).unwrap();
        assert!(
            matches!(found, BallOver::Found(b) if b.radius > 0.058),
            "{found:?}"
        );
    }
    let sheet = block(v3(9.0, 9.0, 0.1), BoxPosition::Center(ORIGIN)).unwrap();
    for corners in [PressedCorners::Count, PressedCorners::LeaveOut] {
        assert!(has_none_over(&sheet, 0.05, corners));
        assert!(matches!(
            sheet.ball_over(0.0499, corners),
            Ok(BallOver::Found(_))
        ));
    }
}

#[test]
fn a_tooth_in_the_corner_of_pressed_walls_is_told() {
    let hole = slab(20.0, 20.0, 10.0, 0.0)
        .cut(&slab(8.0, 8.0, 12.0, -1.0))
        .unwrap();
    // it goes 0.1 mm into each wall, with one tooth that goes 0.3 mm into one of them or into both
    let peg = slab(8.2, 8.2, 8.0, 1.0);
    let limit = 0.06;
    let plain = hole.intersect(&peg).unwrap();
    let found = plain.ball_over(limit, PressedCorners::LeaveOut).unwrap();
    assert!(
        matches!(found, BallOver::Nowhere { .. }),
        "0.117 mm fit into the corner: {found:?}"
    );
    for (what, low, high) in [
        ("right in it", [3.9, 3.9, 4.0], [4.3, 4.3, 6.0]),
        ("on one wall of it", [3.6, 3.9, 4.0], [4.1, 4.3, 6.0]),
        ("0.05 mm beside it", [3.55, 3.9, 4.0], [4.05, 4.3, 6.0]),
        ("narrow, in it", [3.97, 3.9, 4.0], [4.1, 4.3, 6.0]),
        ("narrow, beside it", [3.92, 3.9, 4.0], [4.05, 4.3, 6.0]),
        ("low, right in it", [3.9, 3.9, 4.0], [4.3, 4.3, 4.2]),
        ("at the end of the peg", [3.9, 3.9, 8.7], [4.3, 4.3, 9.0]),
    ] {
        let [low, high] = [low, high].map(|[x, y, z]| v3(x, y, z));
        let tooth = block(high - low, BoxPosition::Corner(low)).unwrap();
        let common = hole.intersect(&peg.union(&tooth).unwrap()).unwrap();
        let found = common.ball_over(limit, PressedCorners::LeaveOut).unwrap();
        assert!(matches!(found, BallOver::Found(_)), "{what}: {found:?}");
    }
}

#[test]
fn ribs_that_cross_between_two_skins_are_found() {
    // each part has a rib of 0.1 mm on a flat that is pressed by 0.1 mm, so they share a skin of
    // 0.2 mm below each rib, and 0.3 mm where these cross
    let at = |low: V3, high: V3| block(high - low, BoxPosition::Corner(low)).unwrap();
    let low = at(v3(-10.0, -10.0, -5.0), v3(10.0, 10.0, 0.0))
        .union(&at(v3(-9.5, 1.8, -0.1), v3(9.5, 2.8, 0.1)))
        .unwrap();
    let up = at(v3(-9.0, -9.0, -0.1), v3(9.0, 9.0, 5.0))
        .union(&at(v3(2.6, -8.0, -0.2), v3(3.6, 8.0, 0.0)))
        .unwrap();
    let common = up.intersect(&low).unwrap();
    let told = 2.0 * common.widest_ball(0.0, f64::INFINITY).unwrap().radius;
    assert!(told < 0.21, "the first search tells {told}");
    for corners in [PressedCorners::Count, PressedCorners::LeaveOut] {
        let BallOver::Found(ball) = common.ball_over(0.1499, corners).unwrap() else {
            panic!("a ball of 0.2998 mm fits where they cross");
        };
        let c = ball.center;
        assert!(
            (2.6..3.6).contains(&c.x) && (1.8..2.8).contains(&c.y),
            "{c:?}"
        );
        assert!(has_none_over(&common, 0.15, corners));
    }
}

#[test]
fn three_walls_leave_room_for_a_ball_that_is_40_percent_wider_at_most() {
    // a peg with three sides that is pressed to the floor of its hole: two walls at 60 degrees, and
    // the floor square to both
    let around = slab(20.0, 20.0, 10.0, 0.0);
    let hole = around.cut(&prism(3, 2.0, 10.0, 2.0)).unwrap();
    let common = hole.intersect(&prism(3, 2.1, 9.0, 1.9)).unwrap();
    let found = common.ball_over(0.05, PressedCorners::LeaveOut).unwrap();
    let BallOver::OnlyInCorners { most, corner, .. } = found else {
        panic!("{found:?}");
    };
    assert!(most > 1.38 * 0.05 && most < 1.4 * 0.05, "{most}");
    assert!(corner.z < 2.1, "{corner:?}");

    // a spike in a hole of the same shape. In front of its point, a ball is as wide as two skins
    let spike = |z: f64| {
        let high = 1.0 / tan(1f64.to_radians());
        let foot = prism(3, 1.0, 1.0, z - 1.0);
        let corners = foot.points().iter().filter(|p| p.z > z - 0.5).copied();
        let all: Vec<V3> = corners.chain([v3(0.0, 0.0, z + high)]).collect();
        Solid::hull_of_points(&all).unwrap()
    };
    let common = spike(0.0)
        .cut(&spike(-0.1 / sin(1f64.to_radians())))
        .unwrap();
    // the skins are 0.1 mm thick, so 0.07 mm exceeds every two-wall edge and only the point holds a
    // wider ball
    let found = common.ball_over(0.07, PressedCorners::LeaveOut).unwrap();
    assert!(
        matches!(found, BallOver::Found(b) if b.radius > 0.07),
        "{found:?}"
    );
}
