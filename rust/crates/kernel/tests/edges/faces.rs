//! The exact surfaces that rounds record, and how close their points lie to them

use std::collections::HashSet;

use bloodcad_kernel::{
    Axis, Direction, Drawing, Loop, ORIGIN, Plane, PlaneName, RectanglePosition, RingOptions,
    Sampling, Solid, Surface, V3, sphere, v3,
};

use super::support::{STANDARD, around, bar, every_edge, rod, round, sound, stood};

fn upright(through: V3) -> Axis {
    Axis {
        through,
        direction: Direction::Z,
    }
}

/// How many triangles lie on a face with a surface that passes a check
fn triangles_on(s: &Solid, wanted: impl Fn(Surface) -> bool) -> usize {
    let t = s.topology().unwrap();
    let on = t.faces().iter().filter(|f| wanted(f.surface()));
    on.map(|f| f.triangles().len()).sum()
}

fn is_on_line(axis: Axis, wanted: Axis) -> bool {
    let along = wanted.direction.vector();
    let off = (axis.through - wanted.through).cross(along).len();
    off < 1e-9 && axis.direction.vector().cross(along).len() < 1e-9
}

fn is_cylinder(s: Surface, at: Axis, r: f64) -> bool {
    matches!(s, Surface::Cylinder { axis, radius, hollow: false }
        if is_on_line(axis, at) && (radius - r).abs() < 1e-9)
}

fn is_ball(s: Surface, at: V3, r: f64) -> bool {
    matches!(s, Surface::Sphere { center, radius, hollow: false }
        if center.distance_to(at) < 1e-9 && (radius - r).abs() < 1e-9)
}

/// Whether a surface is a torus around an upright axis through its middle
fn is_torus(s: Surface, at: V3, [ring, tube]: [f64; 2], inside: bool) -> bool {
    matches!(s, Surface::Torus { axis, ring_radius, tube_radius, hollow }
        if axis.through.distance_to(at) < 1e-9
            && is_on_line(axis, upright(at))
            && (ring_radius - ring).abs() < 1e-9
            && (tube_radius - tube).abs() < 1e-9
            && hollow == inside)
}

#[test]
fn a_round_knows_its_surface() {
    let b = stood(40.0, 30.0, 20.0);
    let soft = round(&b, &[v3(0.0, 0.0, 10.0)], 4.0).unwrap();
    let axis = upright(v3(4.0, 4.0, 0.0));
    assert!(triangles_on(&soft, |s| is_cylinder(s, axis, 4.0)) > 20);
    let all = b.fillet(&every_edge(&b), 4.0, STANDARD).unwrap();
    let corner = v3(4.0, 4.0, 4.0);
    assert!(triangles_on(&all, |s| is_ball(s, corner, 4.0)) > 50);
    let whole = rod(15.0, 30.0, ORIGIN);
    let cup = round(&whole, &[v3(15.0, 0.0, 0.0)], 5.0).unwrap();
    let middle = v3(0.0, 0.0, 5.0);
    assert!(triangles_on(&cup, |s| is_torus(s, middle, [10.0, 5.0], false)) > 1000);
    // the foot of a boss is hollow, and its ring runs around outside of the boss
    let boss = stood(40.0, 40.0, 5.0)
        .union(&rod(8.0, 20.0, v3(20.0, 20.0, 0.0)))
        .unwrap();
    let foot = round(&boss, &[v3(28.0, 20.0, 5.0)], 3.0).unwrap();
    let middle = v3(20.0, 20.0, 8.0);
    assert!(triangles_on(&foot, |s| is_torus(s, middle, [11.0, 3.0], true)) > 1000);
}

#[test]
fn a_rod_that_ends_in_half_a_ball_knows_it() {
    let whole = rod(5.0, 20.0, ORIGIN);
    let made = round(&whole, &[v3(5.0, 0.0, 20.0)], 5.0).unwrap();
    let middle = v3(0.0, 0.0, 15.0);
    assert!(triangles_on(&made, |s| is_ball(s, middle, 5.0)) > 500);
}

#[test]
fn the_round_where_two_rods_cross_is_one_free_face() {
    let s = bar(10.0, 60.0, Direction::X)
        .union(&rod(6.0, 40.0, ORIGIN))
        .unwrap();
    let made = round(&s, &[v3(6.0, 0.0, 10.0)], 2.0).unwrap();
    let t = made.topology().unwrap();
    let free: Vec<_> = t
        .faces()
        .iter()
        .filter(|f| f.surface() == Surface::Free)
        .collect();
    assert!(free.iter().map(|f| f.triangles().len()).sum::<usize>() > 500);
    let numbers: HashSet<_> = free.iter().map(|f| f.number()).collect();
    assert_eq!(numbers.len(), 1);
    let axis = Axis {
        through: ORIGIN,
        direction: Direction::X,
    };
    assert!(triangles_on(&made, |s| is_cylinder(s, axis, 10.0)) > 100);
}

#[test]
fn a_round_beside_facets_keeps_to_the_curves_that_they_stand_for() {
    let outline = Loop::rounded_rectangle(100.0, 64.0, 10.0, RectanglePosition::default()).unwrap();
    let body = Drawing::filled(&[outline])
        .unwrap()
        .on(Plane::named(PlaneName::Xy, 0.0).unwrap())
        .extrude(28.0, STANDARD)
        .unwrap();
    // on the facets themselves the ball lies up to 0.0095 mm deeper
    for (r, most) in [
        (1.0, 1e-4),
        (2.5, 6e-4),
        (4.0, 0.0022),
        (7.0, 0.0055),
        (9.0, 7e-4),
    ] {
        let made = sound(round(&body, &[v3(50.0, 0.0, 0.0)], r));
        let (mut off, mut count) = (0.0_f64, 0);
        for p in made
            .points()
            .iter()
            .filter(|p| p.z > 1e-6 && p.z < r - 1e-6)
        {
            let (x, y) = (p.x.abs() - 40.0, p.y.abs() - 22.0);
            // how far out from the straight lines through the centers of the corners
            let out = if x > 0.0 && y > 0.0 {
                v3(x, y, 0.0).len()
            } else {
                x.max(y)
            };
            off = off.max((v3(out - 10.0 + r, p.z - r, 0.0).len() - r).abs());
            count += 1;
        }
        assert!(count > 100 && off < most, "{r}: {off} at {count}");
    }
}

/// How far the points strictly between two heights stand off a torus around z, and how many there
/// are
fn off_torus(s: &Solid, ring: f64, z: f64, r: f64, [low, high]: [f64; 2]) -> (f64, usize) {
    let off: Vec<f64> = s
        .points()
        .iter()
        .filter(|p| p.z > low + 1e-6 && p.z < high - 1e-6)
        .map(|p| {
            let out = v3(p.x, p.y, 0.0).len();
            (v3(out - ring, p.z - z, 0.0).len() - r).abs()
        })
        .collect();
    (off.iter().copied().fold(0.0, f64::max), off.len())
}

#[test]
fn the_round_at_the_rim_of_a_cylinder_is_a_torus() {
    let whole = rod(20.0, 30.0, ORIGIN);
    let made = sound(round(&whole, &[v3(20.0, 0.0, 30.0)], 5.0));
    let (off, count) = off_torus(&made, 15.0, 25.0, 5.0, [25.0, 30.0]);
    assert!(count > 100 && off < 1e-6, "{off} at {count}");
    let hole = around(60.0, 60.0, 10.0, ORIGIN)
        .cut(&rod(10.0, 30.0, v3(0.0, 0.0, -15.0)))
        .unwrap();
    let rim = sound(round(&hole, &[v3(10.0, 0.0, 5.0)], 3.0));
    let (off, count) = off_torus(&rim, 13.0, 2.0, 3.0, [2.0, 5.0]);
    assert!(count > 100 && off < 0.0096, "{off} at {count}");
}

#[test]
fn a_round_beside_a_face_from_a_grid_is_no_more_exact_than_that_face() {
    let block = stood(20.0, 20.0, 20.0);
    let ball = sphere(
        6.0,
        RingOptions {
            at: v3(10.0, 10.0, 20.0),
            ..RingOptions::default()
        },
    );
    let cells = Sampling::cell(0.5).unwrap();
    // the ball comes from a grid, and the block stays exact
    let ball = ball.unwrap().voxel_offset(1.0, cells).unwrap();
    let off = ball.most_grid_error();
    let part = block.union(&ball).unwrap();
    let errors = |s: &Solid| {
        let mut all: Vec<f64> = s.face_numbers().iter().map(|&f| s.grid_error(f)).collect();
        all.sort_by(f64::total_cmp);
        all.dedup();
        all
    };
    assert_eq!(errors(&part), [0.0, off]);
    // far away from it a round is exact
    let away = round(&part, &[v3(0.0, 0.0, 10.0)], 2.0).unwrap();
    assert_eq!(errors(&away), [0.0, off]);
    let beside = round(&part, &[v3(17.0, 10.0, 20.0)], 0.5).unwrap();
    let [_, _, more] = errors(&beside)[..] else {
        panic!("{:?}", errors(&beside));
    };
    assert!(more > off && more < 3.0 * off, "{more} {off}");
}
