//! Ties between the bounds on a movement and `proofs/lean/Proofs/Movement.lean`
//!
//! The proofs there are about exact numbers and take two things for granted that they do not show: that `bend` is the most by
//! which a speed changes, and that one look finds a ball. Both are tried out here, which is evidence and no proof

use super::*;
use crate::facts::meet::Meeting;
use crate::overlap::{Owner, Solid};
use crate::test_support::{Dice, brick, mesh};

fn point(r: &mut Dice, wide: f64) -> Point {
    Point::new(
        r.between(-wide, wide),
        r.between(-wide, wide),
        r.between(-wide, wide),
    )
}

/// A way that some turn, some slide and some do both on
fn travel(r: &mut Dice) -> Travel {
    let axis = loop {
        let p = point(r, 1.0);
        if p.len() > 0.1 {
            break p * (1.0 / p.len());
        }
    };
    let (turns, slides) = (r.between(0.0, 1.0) < 0.8, r.between(0.0, 1.0) < 0.7);
    Travel {
        at: point(r, 50.0),
        axis,
        degrees: if turns { r.between(-360.0, 360.0) } else { 0.0 },
        slide: if slides {
            point(r, 80.0)
        } else {
            Point::ORIGIN
        },
    }
}

#[test]
fn a_gap_is_there_as_long_as_the_proofs_say() {
    // the two that come out even are the example in `Movement.lean`
    assert_eq!(used_up(4.0, -1.0, 1.0), 2.0);
    assert_eq!(used_up(3.0, 2.0, 2.0), 3.0);
    assert_eq!(used_up(3.0, 1.0, 2.0), (1.0 + 13.0_f64.sqrt()) / 2.0);
    assert_eq!(used_up(-1.0, 5.0, 1.0), 0.0);
    assert_eq!(used_up(3.0, -1.5, 0.0), 2.0);
    assert_eq!(used_up(3.0, 0.0, 0.0), f64::INFINITY);
    assert_eq!(time_of(4.0, 1.0, 1.0), 2.0);
    assert_eq!(time_of(4.0, 0.0, 0.0), f64::INFINITY);
    let mut r = Dice(21);
    let spread = |r: &mut Dice| 10.0_f64.powf(r.between(-6.0, 3.0));
    for _ in 0..200_000 {
        let (gap, bend) = (spread(&mut r), spread(&mut r));
        let speed = spread(&mut r) * if r.between(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
        let left = |t: f64| gap + speed * t - bend * t * t / 2.0;
        let until = used_up(gap, speed, bend);
        let size = gap + speed.abs() * until + bend * until * until;
        assert!(left(until * 0.5) >= -1e-14 * size);
        assert!(
            left(until).abs() <= 1e-14 * size,
            "{gap} {speed} {bend}: {until}"
        );
        assert!(left(until * 1.001) < 0.0, "{gap} {speed} {bend}: {until}");
        let time = time_of(gap, speed.abs(), bend);
        let gone = speed.abs() * time + bend * time * time / 2.0;
        assert!(
            (gone - gap).abs() <= 1e-14 * gap,
            "{gap} {speed} {bend}: {time}"
        );
    }
}

#[test]
fn no_place_leaves_its_straight_way_by_more_than_the_bend() {
    let mut r = Dice(22);
    let mut most: f64 = 0.0;
    for _ in 0..20_000 {
        let still = Travel {
            at: Point::ORIGIN,
            axis: Point::new(0.0, 0.0, 1.0),
            degrees: 0.0,
            slide: Point::ORIGIN,
        };
        let a = travel(&mut r);
        let b = if r.between(0.0, 1.0) < 0.5 {
            still
        } else {
            travel(&mut r)
        };
        let share = r.between(0.0, 0.8);
        let (one, two) = (Flow::of(&a, share), Flow::of(&b, share));
        let still = b.place(share);
        let drift = Drift::new(one, two, &still.back());
        let turn = one.spin.len().max(two.spin.len());
        // half of the size of a box around `middle` in which the place lies
        let (middle, wide) = (point(&mut r, 60.0), r.between(0.0, 20.0));
        let way = point(&mut r, 1.0);
        let place = middle + way * (wide / way.len());
        let bend = drift.bend(
            middle,
            wide,
            drift.at(middle).len() + drift.spin.len() * wide,
        );
        let own = a.place(share).back().point(still.point(place));
        for k in 1..=8 {
            let time = (MOST_TURN / turn.max(1e-3)).min(0.2) * f64::from(k) / 8.0;
            let now = b
                .place(share + time)
                .back()
                .point(a.place(share + time).point(own));
            let off = (now - place - drift.at(place) * time).len();
            let bound = bend * time * time / 2.0;
            assert!(off <= bound + 1e-9, "{off} and {bound} after {time}");
            if bound > 1e-3 {
                most = most.max(off / bound);
            }
        }
    }
    // the bound is used up to a good part, so a much smaller one would show
    assert!(most > 0.5, "{most}");
}

#[test]
fn a_box_stays_clear_for_the_time_that_is_told() {
    let mut r = Dice(25);
    let (mut told, mut most) = (0, 0.0_f64);
    while told < 20_000 {
        let (a, b) = (travel(&mut r), travel(&mut r));
        let share = r.between(0.0, 0.8);
        let (one, two) = (Flow::of(&a, share), Flow::of(&b, share));
        let still = b.place(share);
        let drift = Drift::new(one, two, &still.back());
        let size = |r: &mut Dice| {
            Point::new(
                r.between(0.1, 15.0),
                r.between(0.1, 15.0),
                r.between(0.1, 15.0),
            )
        };
        let around = |middle: Point, half: Point| Bounds {
            low: middle - half,
            high: middle + half,
        };
        let own = around(point(&mut r, 30.0), size(&mut r));
        let other = around(point(&mut r, 60.0), size(&mut r));
        let gap = r.between(0.0, 1.0);
        let time = drift.clear_of(&drift.sweep(own), other, gap);
        let turn = one.spin.len().max(two.spin.len());
        let until = (1.0 - share).min(MOST_TURN / turn.max(1e-9));
        if time <= 0.0 || time >= until {
            continue;
        }
        told += 1;
        // how far all corners are beyond the other box at least, along the best axis
        let room = |time: f64| {
            let corners = own.corners().map(|p| {
                let start = a.place(share).back().point(still.point(p));
                b.place(share + time)
                    .back()
                    .point(a.place(share + time).point(start))
            });
            let far = |k: usize| {
                let at = corners.map(|p| p.part(k));
                let (low, high) = (
                    at.into_iter().fold(f64::INFINITY, f64::min),
                    at.into_iter().fold(f64::NEG_INFINITY, f64::max),
                );
                (low - other.high.part(k)).max(other.low.part(k) - high)
            };
            far(0).max(far(1)).max(far(2))
        };
        for k in 1..=4 {
            let left = room(time * f64::from(k) / 4.0);
            assert!(left >= gap - 1e-9, "{left} of {gap} is left");
        }
        let before = room(0.0) - gap;
        most = most.max((before - (room(time) - gap)) / before);
    }
    // the time is used up nearly to its end, so a longer one would show
    assert!(most > 0.95, "{most}");
}

/// A body with four corners
fn wedge(mut p: [Point; 4]) -> [[Point; 3]; 4] {
    if (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) < 0.0 {
        p.swap(1, 2);
    }
    let [a, b, c, d] = p;
    [[a, c, b], [a, b, d], [b, c, d], [c, a, d]]
}

fn solid(faces: &[[Point; 3]]) -> Solid {
    Solid::new(mesh(faces), Owner::Nobody)
}

fn look(a: &Solid, b: &Solid, place: Place) -> Meeting {
    let mut moved = Moved::new(&a.tree);
    moved.move_to(place);
    let (ours, theirs) = (&a.mesh.triangles()[..1], &b.mesh.triangles()[..1]);
    moved.meets(&b.tree, ours, theirs, 200.0)
}

#[test]
fn a_gap_is_kept_for_the_time_that_is_told() {
    let mut r = Dice(23);
    let (mut sure, mut close) = (0, 0);
    while sure < 1500 {
        let body = |r: &mut Dice| wedge(std::array::from_fn(|_| point(r, 20.0)));
        let (a, b) = (solid(&body(&mut r)), solid(&body(&mut r)));
        let mut way = travel(&mut r);
        way.degrees *= 0.3;
        way.slide = way.slide + point(&mut r, 40.0);
        let share = r.between(0.0, 0.9);
        let Meeting::Close(x) = look(&a, &b, way.place(share)) else {
            continue;
        };
        // either there is room, or the two are as close as they may get
        let least = if r.between(0.0, 1.0) < 0.7 {
            r.between(0.01, 2.0)
        } else {
            x.far - r.between(0.0, 0.004)
        };
        if x.far < least || least < 0.01 {
            continue;
        }
        let drift = Drift::new(Flow::of(&way, share), Flow::STILL, &Place::AS_IT_IS);
        let turn = Flow::of(&way, share).spin.len();
        let until = (1.0 - share).min(MOST_TURN / turn.max(1e-9));
        let mut moved = Moved::new(&a.tree);
        moved.move_to(way.place(share));
        let reach = Reach {
            least,
            stride: STRIDE,
            until,
        };
        let steady = moved.steady(&b.tree, None, &drift, reach);
        assert!(steady.time > 0.0 && steady.time <= until);
        if steady.passed > 0.0 {
            assert!(steady.passed <= STRIDE);
            close += 1;
            continue;
        }
        sure += 1;
        for k in 1..=10 {
            let at = share + steady.time * f64::from(k) / 10.0;
            match look(&a, &b, way.place(at)) {
                Meeting::Clear => {}
                Meeting::Close(x) => assert!(x.far >= least - 2.0 * SHORT, "{} {least}", x.far),
                Meeting::Unsure(x) => panic!("nobody can tell at {:?}", x.at),
                Meeting::Overlap(p) => panic!("they meet at {p:?}"),
            }
        }
    }
    assert!(close > 10, "{close}");
}

/// The planes of a body without dents, with their normals to the outside
fn sides(faces: &[[Point; 3]]) -> Vec<(Point, f64)> {
    faces
        .iter()
        .map(|f| {
            let n = (f[1] - f[0]).cross(f[2] - f[0]);
            let n = n * (1.0 / n.len());
            (n, n.dot(f[0]))
        })
        .collect()
}

fn det(mut m: [[f64; 4]; 4]) -> f64 {
    let mut out = 1.0;
    for i in 0..4 {
        let best = (i..4)
            .max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs()))
            .expect("there are rows left");
        if m[best][i] == 0.0 {
            return 0.0;
        }
        if best != i {
            m.swap(best, i);
            out = -out;
        }
        out *= m[i][i];
        for r in i + 1..4 {
            let part = m[r][i] / m[i][i];
            for c in i..4 {
                m[r][c] -= part * m[i][c];
            }
        }
    }
    out
}

/// The radius of the largest ball behind all planes, which touches four of them
fn largest_ball(planes: &[(Point, f64)]) -> f64 {
    let n = planes.len();
    let mut best = f64::NEG_INFINITY;
    for code in 0..n.pow(4) {
        let own = [code % n, code / n % n, code / n / n % n, code / n / n / n];
        if !own.is_sorted_by(|a, b| a < b) {
            continue;
        }
        let rows = own.map(|i| planes[i]);
        let whole = rows.map(|(n, _)| [n.x, n.y, n.z, 1.0]);
        let size = det(whole);
        if size.abs() < 1e-12 {
            continue;
        }
        let [x, y, z, radius] = std::array::from_fn(|k| {
            let mut m = whole;
            for (row, (_, level)) in m.iter_mut().zip(rows) {
                row[k] = level;
            }
            det(m) / size
        });
        let p = Point::new(x, y, z);
        if radius > best
            && planes
                .iter()
                .all(|(n, level)| n.dot(p) + radius <= level + 1e-9)
        {
            best = radius;
        }
    }
    best
}

/// How far up the second body has to go until the largest ball in both has this radius
fn height_for(a: &[[Point; 3]], b: &[[Point; 3]], radius: f64) -> Option<f64> {
    let own = sides(a);
    let ball = |up: f64| {
        let raised: Vec<[Point; 3]> = b
            .iter()
            .map(|f| f.map(|p| p + Point::new(0.0, 0.0, up)))
            .collect();
        largest_ball(&[own.clone(), sides(&raised)].concat())
    };
    let (mut low, mut high) = (0.0, 200.0);
    if ball(low) < radius {
        return None;
    }
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if ball(middle) >= radius {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low)
}

#[test]
fn a_look_finds_a_ball_that_is_wider_by_a_third() {
    let mut r = Dice(24);
    let mut seen = 0;
    while seen < 1500 {
        let long = 10.0_f64.powf(r.between(0.0, 2.0));
        let body = |r: &mut Dice| {
            wedge(std::array::from_fn(|_| {
                let p = point(r, 1.0);
                Point::new(p.x * long, p.y * 10.0, p.z * 10.0)
            }))
        };
        let (a, b) = (body(&mut r), body(&mut r));
        if largest_ball(&sides(&a)) < 0.1 || largest_ball(&sides(&b)) < 0.1 {
            continue;
        }
        let Some(up) = height_for(&a, &b, 0.0067) else {
            continue;
        };
        let raised = Place {
            at: Point::new(0.0, 0.0, up),
            ..Place::AS_IT_IS
        };
        let found = look(&solid(&b), &solid(&a), raised);
        assert!(
            matches!(found, Meeting::Overlap(_)),
            "{a:?} {b:?} up {up}: {found:?}"
        );
        seen += 1;
    }
}

/// The ball lies between the stops along the line in which two faces cross, when they are a quarter of it apart
#[test]
fn a_look_finds_every_ball_that_it_asks_for() {
    let at = |p: [[f64; 3]; 4]| wedge(p.map(|[x, y, z]| Point::new(x, y, z)));
    let a = at([
        [-28.0, -10.0, 7.0],
        [-11.0, -46.0, -9.0],
        [4.0, 28.0, -7.0],
        [37.0, -2.0, 1.0],
    ]);
    let b = at([
        [-21.0, 38.0, -36.0],
        [-5.0, -54.0, -38.0],
        [29.0, 36.0, -37.0],
        [-17.0, 9.0, 55.0],
    ]);
    let up = 42.6044;
    let raised: Vec<[Point; 3]> = b
        .iter()
        .map(|f| f.map(|p| p + Point::new(0.0, 0.0, up)))
        .collect();
    let ball = largest_ball(&[sides(&a), sides(&raised)].concat());
    assert!(ball > 0.0055, "{ball}");
    let found = look(&solid(&a), &solid(&raised), Place::AS_IT_IS);
    assert!(matches!(found, Meeting::Overlap(_)), "{found:?}");
}

/// The top of the plate lies right above the sharp edge of the gem. The lower faces of the gem then hide every stop beside a
/// line, and only the search from the line itself finds the overlap
#[test]
fn a_gem_that_is_deep_in_a_plate_is_no_touch() {
    let p = Point::new;
    let edge = [
        p(5.0, 0.0, 0.0),
        p(0.0, 5.0, 0.0),
        p(-5.0, 0.0, 0.0),
        p(0.0, -5.0, 0.0),
    ];
    let (above, below) = (p(0.0, 0.0, 2.0), p(0.0, 0.0, -2.0));
    let sides = |k: usize| [edge[k], edge[(k + 1) % 4]];
    let upper = (0..4).map(|k| [sides(k)[0], sides(k)[1], above]);
    let lower = (0..4).map(|k| [sides(k)[1], sides(k)[0], below]);
    let gem = solid(&upper.chain(lower).collect::<Vec<_>>());
    for high in [0.01, 0.0001] {
        let plate = solid(&brick([-20.0, -25.0, -30.0], [70.0, 55.0, high]));
        let found = look(&gem, &plate, Place::AS_IT_IS);
        assert!(matches!(found, Meeting::Overlap(_)), "{high}: {found:?}");
    }
}

/// Ties the new unified search (`shared.rs`, `tree.rs::leaving`) and updated `STRIDE` / `UNSEEN` constants to `Movement.lean`
/// and `Look.lean`
#[test]
fn a_look_finds_every_ball_of_bite_without_dents() {
    assert_eq!(PROMISED, 0.02);
    assert!((UNSEEN - 0.01 / 0.9).abs() < 1e-15, "UNSEEN {UNSEEN}");
    assert!(
        (STRIDE - 2.0 * (PROMISED - UNSEEN)).abs() < 1e-15 && STRIDE <= 0.02,
        "STRIDE {STRIDE}"
    );
    // 1. dentless pairs with a ball of diameter 0.0102 mm (just above BITE = 0.01 mm) are all found
    let mut r = Dice(37);
    let mut seen = 0;
    while seen < 600 {
        let long = 10.0_f64.powf(r.between(0.0, 2.0));
        let body = |r: &mut Dice| {
            wedge(std::array::from_fn(|_| {
                let p = point(r, 1.0);
                Point::new(p.x * long, p.y * 10.0, p.z * 10.0)
            }))
        };
        let (a, b) = (body(&mut r), body(&mut r));
        if largest_ball(&sides(&a)) < 0.1 || largest_ball(&sides(&b)) < 0.1 {
            continue;
        }
        let Some(up) = height_for(&a, &b, 0.0051) else {
            continue;
        };
        let raised = Place {
            at: Point::new(0.0, 0.0, up),
            ..Place::AS_IT_IS
        };
        let found = look(&solid(&b), &solid(&a), raised);
        assert!(
            matches!(found, Meeting::Overlap(_)),
            "dentless pair with bite ball missed: {a:?} {b:?} up {up}: {found:?}"
        );
        seen += 1;
    }
}

/// Ties `Tree::leaving` and `Triangle::nearest` separating planes to `Look.lean`
#[test]
fn tree_leaving_and_nearest_separate_as_in_the_proofs() {
    use crate::shared::ON;
    let mut r = Dice(43);
    // `Tree::leaving` satisfies `way_out` / `exit_exists` on dentless bodies
    let mut exits = 0;
    while exits < 1_000 {
        let body = wedge(std::array::from_fn(|_| point(&mut r, 10.0)));
        if largest_ball(&sides(&body)) < 0.2 {
            continue;
        }
        let s = solid(&body);
        let p = (body[0][0] + body[0][1] + body[0][2] + body[1][2]) * 0.25;
        if !s.tree.has_inside(p) {
            continue;
        }
        let q = point(&mut r, 30.0);
        if s.tree.has_inside(q) {
            continue;
        }
        let face = s
            .tree
            .leaving(p, q, ON)
            .expect("leaving: no face found from inside to outside");
        let n = face.unit_normal().expect("face has area");
        let level = n.dot(face.at[0] - p);
        let steep = n.dot(q - p);
        assert!(
            level >= -ON && steep > level + ON,
            "leaving: face did not separate inside from outside: {level} {steep}"
        );
        exits += 1;
    }
    // `nearest_separates`: the plane through `t.nearest(p)` keeps all of `t` on its far side
    for _ in 0..2_000 {
        let t = Triangle::new(
            [
                point(&mut r, 10.0),
                point(&mut r, 10.0),
                point(&mut r, 10.0),
            ],
            [0, 1, 2],
        );
        let p = point(&mut r, 10.0);
        let x = t.nearest(p);
        let v = x - p;
        if v.len() <= 1e-9 {
            continue;
        }
        let v2 = v.dot(v);
        for c in t.at {
            assert!(
                v.dot(c - p) >= v2 - 1e-10,
                "corner crossed separating plane"
            );
        }
        let u = r.between(0.0, 1.0);
        let w = r.between(0.0, 1.0 - u);
        let y = (t.at[0] * u).along(t.at[1], w).along(t.at[2], 1.0 - u - w);
        assert!(v.dot(y - p) >= v2 - 1e-10, "point crossed separating plane");
    }
}
